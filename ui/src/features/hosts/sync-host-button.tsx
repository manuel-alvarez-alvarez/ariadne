/**
 * The "Sync now" button of a named host, in the Hosts screen:
 * `POST /v1/hosts/{name}/sync` of the settings daemon, which starts a full
 * push to the host. The answer is the host's row, and `host_updated` is what
 * moves it on screen. The daemon refuses a host that is not `ready`, so the
 * button is disabled then and says why; it stays focusable, for its tooltip.
 * `local` has no button.
 */

import { useMutation } from "@tanstack/react-query"
import { UploadIcon } from "lucide-react"
import { useId } from "react"
import { toast } from "sonner"

import { api, type HostView, LOCAL_HOST, unwrap } from "@/api"
import { IconButton } from "@/components/icon-button"
import { describeError } from "@/lib/format"

export function SyncHostButton({ host }: { host: HostView }) {
  const { name, status } = host
  const sync = useMutation({
    mutationFn: () =>
      unwrap(api(LOCAL_HOST).POST("/v1/hosts/{name}/sync", { params: { path: { name } } })),
    onError: (error) =>
      toast.error(`Could not sync ${name}`, { description: describeError(error) }),
  })
  const reasonId = useId()
  if (name === LOCAL_HOST) return null

  const reason = status === "ready" ? null : `Sync now needs a ready host. ${name} is ${status}.`
  return (
    <>
      <IconButton
        variant="ghost"
        size="icon-xs"
        icon={<UploadIcon />}
        label={`Sync now ${name}`}
        tooltip={reason ?? "Sync now"}
        pending={sync.isPending}
        disabled={reason !== null}
        focusableWhenDisabled
        aria-describedby={reason ? reasonId : undefined}
        className="aria-disabled:not-aria-[busy]:opacity-50"
        onClick={() => sync.mutate()}
      />
      {reason ? (
        <span id={reasonId} className="sr-only">
          {reason}
        </span>
      ) : null}
    </>
  )
}
