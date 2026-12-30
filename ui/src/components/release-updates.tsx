import { useIsMutating, useMutation, useQuery, useQueryClient } from "@tanstack/react-query"
import { Channel, invoke, isTauri } from "@tauri-apps/api/core"
import { useEffect, useRef, useState } from "react"
import { toast } from "sonner"
import { useHosts } from "@/api"
import { ValueSelect } from "@/components/form-select"
import { HostLabel, HostName } from "@/components/host-label"
import { Button } from "@/components/ui/button"
import { useSettingsStore } from "@/stores/settings"

const DAY = 24 * 60 * 60 * 1000
const INSTALL = ["releaseUpdates", "install"] as const

function releaseKey(target: ReleaseTarget) {
  return [target.host ?? "local", "releaseUpdates", "detail", target.endpoint ?? null] as const
}

interface ReleaseTarget {
  endpoint?: string
  host?: string
}

interface ReleaseCheck {
  target: string
  current: string
  available: string | null
  repository: string | null
  can_install: boolean
  relaunch_desktop: boolean
  status: string
  message: string
}

async function releaseUpdate(
  target: ReleaseTarget,
  tag?: string,
  onProgress?: (message: string) => void,
): Promise<ReleaseCheck> {
  const progress = new Channel<string>()
  if (onProgress) progress.onmessage = onProgress
  try {
    return await invoke<ReleaseCheck>("release_update", { ...target, tag, progress })
  } catch (error) {
    throw new Error(String(error))
  }
}

function useLocalRelease(poll = false) {
  return useQuery({
    queryKey: releaseKey({}),
    queryFn: () => releaseUpdate({}),
    enabled: isTauri(),
    staleTime: DAY,
    refetchInterval: poll ? DAY : false,
    refetchIntervalInBackground: true,
    refetchOnWindowFocus: false,
    refetchOnReconnect: false,
    retry: false,
  })
}

export function ReleaseUpdateNotifications() {
  const { data } = useLocalRelease(true)
  const notified = useRef<string | null>(null)
  useEffect(() => {
    if (data?.status === "available" && data.available && notified.current !== data.available) {
      notified.current = data.available
      toast.info(`Ariadne ${data.available} is available`, {
        description: "Open Settings to review the update for this machine.",
      })
    }
  }, [data])
  return null
}

export function ReleaseUpdates() {
  if (!isTauri()) return null
  return <ReleaseUpdateControls />
}

function ReleaseUpdateControls() {
  const queryClient = useQueryClient()
  const endpoint = useSettingsStore((state) => state.baseUrl)
  const { hosts } = useHosts()
  const [selected, setSelected] = useState("local")
  const [progress, setProgress] = useState("")
  const local = useLocalRelease()
  const choices = hosts.filter((host) => host.kind !== "local")
  const options = [
    { value: "local", label: "This machine" },
    { value: "connected", label: `Connected daemon (${endpoint})` },
    ...choices.map((host) => ({
      value: `host:${host.name}`,
      label: `${host.name} (${host.kind === "ssh" ? "SSH" : "direct"})`,
    })),
  ]
  const host = choices.find((host) => `host:${host.name}` === selected)
  const target = host ? { host: host.name, endpoint } : selected === "connected" ? { endpoint } : {}
  const targetKey = JSON.stringify(target)
  const remote = useQuery({
    queryKey: target.endpoint ? releaseKey(target) : ["releaseUpdates", "unselected"],
    queryFn: () => releaseUpdate(target),
    enabled: false,
    retry: false,
  })
  const install = useMutation({
    mutationKey: INSTALL,
    mutationFn: ({ target, tag }: { target: ReleaseTarget; tag: string; key: string }) =>
      releaseUpdate(target, tag, setProgress),
    onSuccess: (result, { target }) => {
      queryClient.setQueryData(releaseKey(target), result)
    },
    onError: (error) => toast.error("Release installation failed", { description: error.message }),
  })
  const installing = useIsMutating({ mutationKey: INSTALL }) > 0
  const current = target.endpoint ? remote : local
  const result =
    install.variables?.key === targetKey ? (install.data ?? current.data) : current.data
  const error = (install.variables?.key === targetKey && install.error) || current.error
  const pending = installing || current.isFetching

  return (
    <section aria-label="Release updates" className="space-y-3 text-sm">
      <div className="flex items-center gap-2 whitespace-nowrap">
        <span>Update target</span>
        <ValueSelect
          ariaLabel="Update target"
          className="w-auto min-w-0"
          disabled={pending}
          value={selected}
          onChange={(value) => value && setSelected(value)}
          options={options}
          renderOption={({ value, label }) => {
            const row = choices.find((host) => `host:${host.name}` === value)
            return row ? (
              <span className="flex min-w-0 items-center gap-1">
                <HostName host={row.name} /> <span>({row.kind === "ssh" ? "SSH" : "direct"})</span>
              </span>
            ) : (
              label
            )
          }}
        />
      </div>
      <div className="flex flex-wrap gap-2">
        <Button
          type="button"
          variant="outline"
          disabled={pending}
          onClick={() => {
            install.reset()
            void current.refetch()
          }}
        >
          Check for updates
        </Button>
        {result?.can_install && result.available && (
          <Button
            type="button"
            // The name of the target can be longer than the row.
            className="h-auto min-h-8 max-w-full whitespace-normal"
            disabled={pending || current.isError}
            onClick={() => {
              if (!result.available) return
              setProgress("Starting installation…")
              install.mutate({ target, tag: result.available, key: targetKey })
            }}
          >
            Install {result.available} on{" "}
            {host ? (
              <HostLabel host={host.name} />
            ) : target.endpoint ? (
              result.target
            ) : (
              "this machine"
            )}
          </Button>
        )}
      </div>
      <div role="status" aria-live="polite">
        {result && (
          <p>
            {host ? <HostLabel host={host.name} /> : result.target} · Current {result.current}
            {result.available && ` · Latest stable ${result.available}`}
            {result.repository && ` · ${result.repository}`}
          </p>
        )}
        {result && <p>{result.message}</p>}
        {installing && <p>{install.isPending ? progress : "Installation in progress…"}</p>}
        {!install.isPending && current.isFetching && <p>Checking for releases…</p>}
      </div>
      {error && <p role="alert">{error.message}</p>}
    </section>
  )
}
