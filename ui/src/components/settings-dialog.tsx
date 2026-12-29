/**
 * Where the daemon lives — the one thing the UI itself needs configured: the
 * address of `tcp_listen` in `~/.ariadne/config.toml` — and the daemon's own
 * webhook tunnel switch, which is written the moment it is flipped rather than
 * on Save, since it is the daemon's setting and not this window's. The hosts
 * that daemon is configured with live on the Hosts screen.
 */

import { RotateCcwIcon, Undo2Icon } from "lucide-react"
import { useEffect, useState } from "react"
import { toast } from "sonner"

import { DEFAULT_BASE_URL, normalizeBaseUrl } from "@/api"
import { IconButton } from "@/components/icon-button"
import { ReleaseUpdates } from "@/components/release-updates"
import { TerminalSettings } from "@/components/terminal-settings"
import { Button } from "@/components/ui/button"
import {
  Dialog,
  DialogClose,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog"
import { Field, FieldDescription, FieldError, FieldLabel } from "@/components/ui/field"
import { Input } from "@/components/ui/input"
import { Switch } from "@/components/ui/switch"
import { TunnelSettings } from "@/features/repositories/tunnel-settings"
import { useConnection } from "@/hooks/use-connection"
import { useSettingsStore } from "@/stores/settings"

export function SettingsDialog({
  open,
  onOpenChange,
}: {
  open: boolean
  onOpenChange: (open: boolean) => void
}) {
  const { status, retry } = useConnection()
  const baseUrl = useSettingsStore((state) => state.baseUrl)
  const setBaseUrl = useSettingsStore((state) => state.setBaseUrl)
  const diagnosticsEnabled = useSettingsStore((state) => state.diagnosticsEnabled)
  const setDiagnosticsEnabled = useSettingsStore((state) => state.setDiagnosticsEnabled)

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
    onOpenChange(false)
  }

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="max-h-[calc(100dvh-2rem)] overflow-y-auto sm:max-w-2xl">
        <form onSubmit={submit}>
          <DialogHeader>
            <DialogTitle>Settings</DialogTitle>
            <DialogDescription>
              Ariadne Desktop talks to the daemon over HTTP only, so it needs the address the daemon
              listens on.
            </DialogDescription>
          </DialogHeader>
          <div className="flex flex-col gap-6 py-4">
            <section aria-label="Connection recovery" className="rounded-md border p-3 text-sm">
              <h3 className="font-medium">Connection recovery</h3>
              <p>
                Configured address: <span className="font-mono">{baseUrl}</span>
              </p>
              <p role="status" aria-live="polite">
                Connection:{" "}
                {status === "connected"
                  ? "Connected"
                  : status === "connecting"
                    ? "Connecting"
                    : "Disconnected"}
              </p>
              {status === "disconnected" && (
                <p>The connection failed. Check the address and daemon setup, then retry.</p>
              )}
              <details>
                <summary className="cursor-pointer">Daemon setup help</summary>
                <p>
                  Start the daemon with <code>ariadne daemon start</code>. Enable{" "}
                  <code>tcp_listen = "127.0.0.1:7676"</code> in <code>~/.ariadne/config.toml</code>{" "}
                  and restart the daemon.
                </p>
                <p>Open daemon logs from the connection status at the bottom of the sidebar.</p>
              </details>
              <IconButton
                type="button"
                icon={<RotateCcwIcon />}
                label="Retry connection"
                onClick={retry}
              />
            </section>
            <Field data-invalid={error ? "" : undefined}>
              <FieldLabel htmlFor="daemon-base-url">Daemon URL</FieldLabel>
              <div className="flex gap-2">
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
                {/* No `pending`: this writes to the local store and nothing else.
                    There is no request to wait for, so a spinner would be a lie. */}
                <Button type="submit">Save address</Button>
              </div>
              {error ? (
                <FieldError>{error}</FieldError>
              ) : (
                <FieldDescription>
                  Saving the address starts a connection attempt; it does not confirm a connection.
                  The <code className="font-mono">tcp_listen</code> address is from{" "}
                  <code className="font-mono">~/.ariadne/config.toml</code>. Changing it clears
                  everything cached from the previous daemon.
                </FieldDescription>
              )}
            </Field>
            <ReleaseUpdates />
            <p className="text-sm text-muted-foreground">The settings below apply immediately.</p>
            <Field orientation="horizontal">
              <div className="flex-1">
                <FieldLabel htmlFor="send-app-diagnostics">
                  Send app diagnostics to the daemon
                </FieldLabel>
                <FieldDescription>
                  Send app logs and performance metrics to this daemon for troubleshooting.
                </FieldDescription>
              </div>
              <Switch
                id="send-app-diagnostics"
                checked={diagnosticsEnabled}
                onCheckedChange={setDiagnosticsEnabled}
              />
            </Field>
            <TerminalSettings />
            <div className="border-t pt-4">
              <TunnelSettings open={open} />
            </div>
          </div>
          <DialogFooter>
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
            <DialogClose render={<Button type="button" variant="outline" />}>Close</DialogClose>
          </DialogFooter>
        </form>
      </DialogContent>
    </Dialog>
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
