/**
 * What this window and its daemon let the user set, in named sections with one
 * pane each (desktop-app, "One settings section at a time"). The hosts the daemon is configured
 * with live
 * on the Hosts screen.
 *
 * Only the daemon URL waits for a save. The other settings are written the
 * moment they change, and each pane says which of the two it does.
 */

import { isTauri } from "@tauri-apps/api/core"
import { RotateCcwIcon, Undo2Icon } from "lucide-react"
import { type ReactNode, useEffect, useState } from "react"
import { toast } from "sonner"

import { DEFAULT_BASE_URL, normalizeBaseUrl } from "@/api"
import { DisplaySettings } from "@/components/display-settings"
import { IconButton } from "@/components/icon-button"
import { ReleaseUpdates } from "@/components/release-updates"
import { SectionTitle } from "@/components/section-title"
import { TerminalSettings } from "@/components/terminal-settings"
import { Button } from "@/components/ui/button"
import { Dialog, DialogClose, DialogContent, DialogFooter } from "@/components/ui/dialog"
import { Field, FieldDescription, FieldError, FieldLabel } from "@/components/ui/field"
import { Input } from "@/components/ui/input"
import { OverlayHeader } from "@/components/ui/overlay-header"
import { Switch } from "@/components/ui/switch"
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs"
import { TunnelSettings } from "@/features/repositories/tunnel-settings"
import { useConnection } from "@/hooks/use-connection"
import { cn } from "@/lib/format"
import { TAB_ICONS } from "@/lib/tab-icons"
import { useSettingsStore } from "@/stores/settings"

interface Section {
  id: "connection" | "display" | "updates" | "terminal" | "webhookTunnel" | "diagnostics"
  title: string
  description: string
  /** When a change in the pane takes effect. */
  applies: string
  content: ReactNode
}

export function SettingsDialog({
  open,
  onOpenChange,
}: {
  open: boolean
  onOpenChange: (open: boolean) => void
}) {
  const [section, setSection] = useState<Section["id"]>("connection")

  // Each open starts on Connection. Set while it renders and not in an effect:
  // the dialog puts the focus on the current section as it opens.
  const [wasOpen, setWasOpen] = useState(open)
  if (open !== wasOpen) {
    setWasOpen(open)
    if (open) setSection("connection")
  }

  const desktop = isTauri()
  const sections: Section[] = [
    {
      id: "connection",
      title: "Connection",
      description: "Ariadne Desktop talks to the daemon over HTTP, at the address it listens on.",
      applies: "Applies when you save the address.",
      content: <ConnectionSettings open={open} onSaved={() => onOpenChange(false)} />,
    },
    {
      id: "display",
      title: "Display",
      description: "The theme of this window, and the host that its screens show.",
      applies: "Applies immediately.",
      content: <DisplaySettings onManageHosts={() => onOpenChange(false)} />,
    },
    // A browser tab installs no release and opens no terminal.
    ...(desktop
      ? ([
          {
            id: "updates",
            title: "Updates",
            description: "Check for a new release on this machine, the daemon or a host.",
            applies: "Applies immediately. An install starts only when you click it.",
            content: <ReleaseUpdates />,
          },
          {
            id: "terminal",
            title: "Terminal",
            description: "The terminal that shows a session console on this machine.",
            applies: "Applies immediately. A custom command applies when you save it.",
            content: <TerminalSettings />,
          },
        ] satisfies Section[])
      : []),
    {
      id: "webhookTunnel",
      title: "Webhook tunnel",
      description: "How changes on GitHub reach the daemon.",
      applies: "Applies immediately.",
      content: <TunnelSettings open={open} />,
    },
    {
      id: "diagnostics",
      title: "Diagnostics",
      description: "What this app reports for troubleshooting.",
      applies: "Applies immediately.",
      content: <DiagnosticsSettings />,
    },
  ]

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      {/* A fixed height: the dialog keeps its size and the pane scrolls. */}
      <DialogContent className="h-[min(34rem,calc(100dvh-2rem))] gap-0 sm:max-w-3xl">
        <OverlayHeader title="Settings" className="-mx-4 border-b px-4 pb-3" />
        <div className="@container/pane -mx-4 flex min-h-0 flex-1">
          <Tabs
            orientation="vertical"
            value={section}
            onValueChange={(value) => setSection(value as Section["id"])}
            className="min-w-0 flex-1 gap-0"
          >
            <TabsList
              activateOnFocus
              aria-label="Settings sections"
              className="w-44 shrink-0 justify-start gap-1 self-stretch rounded-none border-r bg-transparent p-2 group-data-vertical/tabs:h-auto @max-[26rem]/pane:w-auto"
            >
              {sections.map(({ id, title }) => {
                const Icon = TAB_ICONS[id]
                return (
                  <TabsTrigger
                    key={id}
                    value={id}
                    icon={<Icon />}
                    label={title}
                    className="h-8 flex-none gap-2 px-2 group-data-[variant=default]/tabs-list:data-active:shadow-none hover:bg-muted/50 data-active:bg-sidebar-accent dark:data-active:border-transparent dark:data-active:bg-sidebar-accent"
                  />
                )
              })}
            </TabsList>
            {sections.map(({ id, title, description, applies, content }) => (
              // Mounted while hidden, so that a draft, a check under way and its
              // progress survive a look at another section. The pane that goes is
              // `inert` at once and `hidden` a frame later, so `inert` hides it.
              <TabsContent
                key={id}
                value={id}
                keepMounted
                className="flex min-w-0 flex-col inert:hidden gap-5 overflow-y-auto p-4 wrap-anywhere focus-visible:ring-[3px] focus-visible:ring-ring/50 focus-visible:ring-inset"
              >
                <header className="flex flex-col gap-1">
                  <SectionTitle className="text-base">{title}</SectionTitle>
                  <p className="text-muted-foreground">{description}</p>
                  <p data-slot="settings-apply" className="text-xs text-muted-foreground">
                    {applies}
                  </p>
                </header>
                {content}
              </TabsContent>
            ))}
          </Tabs>
        </div>
        <DialogFooter>
          <DialogClose render={<Button type="button" variant="outline" />}>Close</DialogClose>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}

const CONNECTION = {
  connected: { label: "Connected", dot: "bg-status-done" },
  connecting: { label: "Connecting", dot: "bg-muted-foreground" },
  disconnected: { label: "Disconnected", dot: "bg-status-danger" },
} as const

function ConnectionSettings({ open, onSaved }: { open: boolean; onSaved: () => void }) {
  const { status, retry } = useConnection()
  const baseUrl = useSettingsStore((state) => state.baseUrl)
  const setBaseUrl = useSettingsStore((state) => state.setBaseUrl)

  const [draft, setDraft] = useState(baseUrl)
  const [error, setError] = useState<string | null>(null)

  // Re-open always shows what is actually configured, not a stale draft.
  useEffect(() => {
    if (open) {
      setDraft(baseUrl)
      setError(null)
    }
  }, [open, baseUrl])

  function submit(event: React.FormEvent) {
    event.preventDefault()
    const problem = validateBaseUrl(draft)
    if (problem) {
      setError(problem)
      return
    }
    const normalized = normalizeBaseUrl(draft)
    setBaseUrl(normalized)
    toast.success("Daemon URL updated", { description: normalized })
    onSaved()
  }

  return (
    <>
      <section
        aria-label="Connection recovery"
        className="flex items-start gap-3 rounded-md border p-3"
      >
        <div className="flex min-w-0 flex-1 flex-col gap-1">
          <p role="status" aria-live="polite" className="flex items-center gap-2">
            <span
              aria-hidden="true"
              className={cn("size-2 shrink-0 rounded-full", CONNECTION[status].dot)}
            />
            <span>Connection: {CONNECTION[status].label}</span>
          </p>
          <p className="text-muted-foreground">
            Configured address: <span className="font-mono text-foreground">{baseUrl}</span>
          </p>
          {status === "disconnected" && (
            <p>The connection failed. Check the address and daemon setup, then retry.</p>
          )}
        </div>
        <IconButton
          type="button"
          icon={<RotateCcwIcon />}
          label="Retry connection"
          onClick={retry}
        />
      </section>
      <form onSubmit={submit}>
        <Field data-invalid={error ? "" : undefined}>
          <FieldLabel htmlFor="daemon-base-url">Daemon URL</FieldLabel>
          <div className="flex flex-wrap gap-2">
            <div className="flex min-w-48 flex-1 gap-1">
              <Input
                id="daemon-base-url"
                value={draft}
                onChange={(event) => {
                  setDraft(event.target.value)
                  setError(null)
                }}
                placeholder={DEFAULT_BASE_URL}
                spellCheck={false}
                autoComplete="off"
                aria-invalid={error ? true : undefined}
              />
              <IconButton
                type="button"
                variant="ghost"
                size="icon"
                icon={<Undo2Icon />}
                label="Reset to default"
                onClick={() => {
                  setDraft(DEFAULT_BASE_URL)
                  setError(null)
                }}
              />
            </div>
            {/* No `pending`: this writes to the local store and nothing else.
                There is no request to wait for, so a spinner would be a lie. */}
            <Button type="submit">Save address</Button>
          </div>
          {error ? (
            <FieldError>{error}</FieldError>
          ) : (
            <FieldDescription>
              Saving the address starts a connection attempt; it does not confirm a connection. The{" "}
              <code className="font-mono">tcp_listen</code> address is from{" "}
              <code className="font-mono">~/.ariadne/config.toml</code>. Changing it clears
              everything cached from the previous daemon.
            </FieldDescription>
          )}
        </Field>
      </form>
      <details>
        <summary className="w-fit cursor-pointer font-medium">Daemon setup help</summary>
        <div className="mt-2 flex flex-col gap-2 text-muted-foreground">
          <p>
            Start the daemon with <code>ariadne daemon start</code>. Enable{" "}
            <code>tcp_listen = "127.0.0.1:7676"</code> in <code>~/.ariadne/config.toml</code> and
            restart the daemon.
          </p>
          <p>Open daemon logs from the connection status at the bottom of the sidebar.</p>
        </div>
      </details>
    </>
  )
}

function DiagnosticsSettings() {
  const enabled = useSettingsStore((state) => state.diagnosticsEnabled)
  const setEnabled = useSettingsStore((state) => state.setDiagnosticsEnabled)
  return (
    <Field orientation="horizontal">
      <div className="flex-1">
        <FieldLabel htmlFor="send-app-diagnostics">Send app diagnostics to the daemon</FieldLabel>
        <FieldDescription>
          Send app logs and performance metrics to this daemon for troubleshooting.
        </FieldDescription>
      </div>
      <Switch id="send-app-diagnostics" checked={enabled} onCheckedChange={setEnabled} />
    </Field>
  )
}

/** Accept only absolute http(s) URLs — that is all `fetch`/`EventSource` take. */
function validateBaseUrl(value: string): string | null {
  const trimmed = value.trim()
  if (trimmed.length === 0) return "Enter the daemon URL."
  let parsed: URL
  try {
    parsed = new URL(trimmed)
  } catch {
    return "Not a valid URL, e.g. http://127.0.0.1:7676"
  }
  if (parsed.protocol !== "http:" && parsed.protocol !== "https:") {
    return "Only http:// and https:// URLs are supported."
  }
  return null
}
