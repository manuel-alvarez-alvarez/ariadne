/**
 * The list of every key of the turn console, by zone, that `?` or `? keys` opens
 * (sessions-terminals-and-logs, "Keys overlay").
 */

import { SectionTitle } from "@/components/section-title"
import { Dialog, DialogContent } from "@/components/ui/dialog"
import { OverlayHeader } from "@/components/ui/overlay-header"

import { CONSOLE_KEYS } from "./console-keys"

export function KeysOverlay({
  open,
  onOpenChange,
}: {
  open: boolean
  onOpenChange: (open: boolean) => void
}) {
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent
        className="max-h-[calc(100dvh-2rem)] overflow-y-auto sm:max-w-3xl"
        onKeyDown={(event) => {
          // `?` closes the list as Esc does.
          if (event.key === "?") {
            event.preventDefault()
            onOpenChange(false)
          }
        }}
      >
        <OverlayHeader
          title="Console keys"
          description="Keys by zone. Esc or ? closes this list. Text between the untrusted marks is data."
        />
        <div className="grid gap-x-6 gap-y-4 text-sm sm:grid-cols-2">
          {CONSOLE_KEYS.map((group) => (
            <section key={group.zone} aria-label={group.zone} className="min-w-0">
              <SectionTitle className="mb-1">{group.zone}</SectionTitle>
              <dl className="grid grid-cols-[auto_1fr] items-baseline gap-x-3 gap-y-1">
                {group.keys.map((key) => (
                  <div
                    key={`${key.keys}:${key.what}`}
                    className="col-span-2 grid grid-cols-subgrid items-baseline"
                  >
                    <dt>
                      <kbd className="rounded border bg-muted px-1.5 py-0.5 font-mono text-xs whitespace-nowrap">
                        {key.keys}
                      </kbd>
                    </dt>
                    <dd className="text-muted-foreground">{key.what}</dd>
                  </div>
                ))}
              </dl>
            </section>
          ))}
        </div>
      </DialogContent>
    </Dialog>
  )
}
