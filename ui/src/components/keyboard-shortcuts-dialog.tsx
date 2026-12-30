/**
 * Every chord the app answers to, on one sheet.
 *
 * The chords were only ever written down inside the command palette, which is
 * itself one of them: the palette says what `G S` does to somebody who already
 * knows to press ⌘K. `?` opens this instead — the convention every
 * keyboard-first app follows — and the palette lists it too, so the sheet is
 * reachable from either direction.
 *
 * The rows come from `SHORTCUT_HELP`, which the shell builds from the chords it
 * binds: what is on this sheet is what is bound, and neither can drift from the
 * other.
 */

import { SectionTitle } from "@/components/section-title"
import { Dialog, DialogContent } from "@/components/ui/dialog"
import { OverlayHeader } from "@/components/ui/overlay-header"
import { SHORTCUT_HELP } from "@/hooks/use-global-shortcuts"

/** The rows of the sheet in their order: the app's chords, then each zone of a console. */
function groups(): { zone?: string; rows: (typeof SHORTCUT_HELP)[number][] }[] {
  const out: { zone?: string; rows: (typeof SHORTCUT_HELP)[number][] }[] = []
  for (const row of SHORTCUT_HELP) {
    const last = out.at(-1)
    if (last && last.zone === row.zone) last.rows.push(row)
    else out.push({ zone: row.zone, rows: [row] })
  }
  return out
}

export function KeyboardShortcutsDialog({
  open,
  onOpenChange,
}: {
  open: boolean
  onOpenChange: (open: boolean) => void
}) {
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="max-h-[calc(100dvh-2rem)] overflow-y-auto sm:max-w-lg">
        <OverlayHeader
          title="Keyboard shortcuts"
          description={
            <>
              The ⌘ chords answer to Ctrl as well, on every platform. The typed ones are ignored
              while a field, an editor or a session's console has the keystroke.
            </>
          }
        />
        {/* A description list, because that is what this is: the chord names
            the row and the sentence defines it. */}
        {groups().map((group) => (
          <section
            key={group.zone ?? ""}
            aria-label={group.zone ? `Console: ${group.zone}` : "App"}
          >
            {group.zone ? (
              <SectionTitle className="pt-2">Console · {group.zone}</SectionTitle>
            ) : null}
            <dl className="grid grid-cols-[auto_1fr] items-center gap-x-4 gap-y-2 py-2 text-sm">
              {group.rows.map((shortcut) => (
                <div
                  key={`${shortcut.keys}:${shortcut.what}`}
                  className="col-span-2 grid grid-cols-subgrid items-center"
                >
                  <dt className="justify-self-end">
                    <kbd className="rounded border bg-muted px-1.5 py-0.5 font-mono text-xs whitespace-nowrap">
                      {shortcut.keys}
                    </kbd>
                  </dt>
                  <dd className="text-muted-foreground">{shortcut.what}</dd>
                </div>
              ))}
            </dl>
          </section>
        ))}
      </DialogContent>
    </Dialog>
  )
}
