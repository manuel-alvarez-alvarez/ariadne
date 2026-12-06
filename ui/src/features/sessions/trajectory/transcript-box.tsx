/**
 * One tab of the transcript region: a scroll box, owned by its
 * `TranscriptScroll` (`transcript-scroll.ts`). The main transcript and each
 * subagent tab is one, under a transcript key of its own, so each keeps its
 * own place and follows the end on its own (008, rule 53).
 *
 * A tab that is not shown stays drawn and hidden, and lets its box go. When
 * it shows again, its scroll puts back the place it holds.
 *
 * A drag in the box is no click (`drag-guard.ts`). A click on the head of a
 * block that opens or closes holds that head in place (spec 015, rule 96g):
 * the head is a control with `aria-expanded`, or the section of the control
 * that shows the folded lines of a text. `Jump to latest` shows while the
 * view does not follow, marked `New output` once the agent wrote output.
 * The box ends with room for that button and the console's waiting row, so
 * neither covers the last row at the end.
 */

import { ArrowDownIcon } from "lucide-react"
import { type ReactNode, useLayoutEffect, useRef, useSyncExternalStore } from "react"

import { IconButton } from "@/components/icon-button"
import { cn } from "@/lib/format"

import { useDragGuard } from "./drag-guard"
import { ViewKeyContext } from "./row-folds"
import type { TranscriptScroll } from "./transcript-scroll"

export function TranscriptBox({
  scroll,
  viewKey,
  active,
  label,
  children,
}: {
  scroll: TranscriptScroll
  /** The transcript key: the scroll keeps the place under it, and the rows their folds. */
  viewKey: string
  /** True while this tab shows. */
  active: boolean
  label: string
  children: ReactNode
}) {
  const log = useRef<HTMLDivElement>(null)
  const rows = useRef<HTMLDivElement>(null)
  const state = useSyncExternalStore(scroll.subscribe, scroll.state)
  const guard = useDragGuard()

  // The scroll owns the box while it shows. A new key draws a new box.
  // biome-ignore lint/correctness/useExhaustiveDependencies: a new key draws a new box
  useLayoutEffect(() => {
    if (!active) return
    scroll.attach(log.current, rows.current)
    return () => scroll.attach(null, null)
  }, [scroll, active, viewKey])

  return (
    <div hidden={!active} className={cn("relative min-h-0 flex-1", !active && "hidden")}>
      <div
        ref={log}
        role="log"
        aria-label={label}
        data-transcript={viewKey}
        data-active={active || undefined}
        // biome-ignore lint/a11y/noNoninteractiveTabindex: the transcript zone takes focus for its cursor keys (008, rule 43)
        tabIndex={0}
        className="h-full overflow-y-auto px-3 py-2 outline-none focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-ring/40 [overflow-anchor:none] [&_[data-cursor]]:rounded-md [&_[data-cursor]]:bg-muted/70"
        onPointerDownCapture={guard.onPointerDown}
        onPointerMoveCapture={guard.onPointerMove}
        onClickCapture={(event) => {
          // A drag answers nothing, and opens and closes nothing.
          if (guard.dragged(event)) {
            event.stopPropagation()
            event.preventDefault()
            return
          }
          const target = event.target as Element
          // The control that shows the folded lines of a text: its section is the head.
          const fold = target.closest("[data-fold-control]")
          const head = fold?.closest("[data-section]") ?? target.closest("[aria-expanded]")
          if (!head || !event.currentTarget.contains(head)) return
          const control = fold ?? head
          scroll.hold(head, control.getAttribute("aria-expanded") === "true" ? "close" : "open")
        }}
      >
        <div ref={rows} className="space-y-3 pb-9">
          <ViewKeyContext.Provider value={viewKey}>{children}</ViewKeyContext.Provider>
        </div>
      </div>
      {active && !state.following ? (
        <IconButton
          variant="secondary"
          icon={<ArrowDownIcon />}
          label="Jump to latest"
          mark={state.newOutput ? "New output" : undefined}
          onClick={() => scroll.follow("jump to latest")}
          className="absolute right-3 bottom-2 shadow-md"
        />
      ) : null}
    </div>
  )
}
