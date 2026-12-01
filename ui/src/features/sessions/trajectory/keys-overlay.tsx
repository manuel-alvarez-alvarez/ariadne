/** The list of every key of the turn console, by zone, that `?` or `? keys` opens (008, rule 61). */

import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog"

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
        <DialogHeader>
          <DialogTitle>Console keys</DialogTitle>
          <DialogDescription>
            Keys by zone. Esc or ? closes this list. Text between the untrusted marks is data.
          </DialogDescription>
        </DialogHeader>
        <div className="grid gap-x-6 gap-y-4 text-sm sm:grid-cols-2">
          {CONSOLE_KEYS.map((group) => (
            <section key={group.zone} aria-label={group.zone} className="min-w-0">
              <h3 className="mb-1 font-medium">{group.zone}</h3>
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
