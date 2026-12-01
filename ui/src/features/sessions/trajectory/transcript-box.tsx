/**
 * One tab of the transcript region: a scroll box and the scroll engine that
 * keeps its place (`scroll-engine.ts`). The main transcript and each
 * subagent tab is one, under a transcript key of its own, so each keeps its
 * own place and follows the end through its own engine (008, rule 53).
 *
 * A tab that is not shown stays drawn and hidden, with its engine detached.
 * When it shows again, the engine puts back the place it kept for its key.
 *
 * A drag in the box is no click (`drag-guard.ts`). A click on a control that
 * opens or closes a block holds that block's head
 * in place, and so does a click on the control that shows the folded lines
 * of a text. `Jump to latest` shows while the view holds, marked `New
 * output` once new content arrives under it.
 */

import { ArrowDownIcon } from "lucide-react"
import { type ReactNode, useLayoutEffect, useRef, useSyncExternalStore } from "react"

import { IconButton } from "@/components/icon-button"
import { cn } from "@/lib/format"

import { readViewState } from "../console/console-view-state"
import { useDragGuard } from "./drag-guard"
import { ViewKeyContext } from "./row-folds"
import type { ScrollEngine } from "./scroll-engine"
import { StickyPrompt } from "./sticky-prompt"
import { ReaderGrowthContext } from "./stream-growth"

export function TranscriptBox({
  engine,
  viewKey,
  active,
  label,
  onScroll,
  restoreFirst = false,
  ready = true,
  children,
}: {
  engine: ScrollEngine
  /** The transcript key: the engine keeps the place under it, and the rows their folds. */
  viewKey: string
  /** True while this tab shows. */
  active: boolean
  label: string
  /** Told of each scroll of the box, after the engine. */
  onScroll?: (box: HTMLElement) => void
  /**
   * Put the kept place back when the box first shows too, as a subagent tab
   * of a pane mounted again does; main puts its own back once it loaded back.
   */
  restoreFirst?: boolean
  /** False while the rows of the box are still to read: the kept place waits for them. */
  ready?: boolean
  children: ReactNode
}) {
  const log = useRef<HTMLDivElement>(null)
  const rows = useRef<HTMLDivElement>(null)
  const spacer = useRef<HTMLDivElement>(null)
  const scroll = useSyncExternalStore(engine.subscribe, engine.state)
  /** Whether the box was shown at the last commit: a box shown again puts its place back. */
  const shown = useRef(active && !restoreFirst)
  const guard = useDragGuard()

  // The engine watches the box while it shows. A new key draws a new box.
  // biome-ignore lint/correctness/useExhaustiveDependencies: a new key draws a new box
  useLayoutEffect(() => {
    if (!active) {
      shown.current = false
      return
    }
    engine.attach(log.current, rows.current, spacer.current)
    return () => engine.attach(null, null, null)
  }, [engine, active, viewKey])

  // A box shown again puts its kept place back, once its rows are drawn.
  useLayoutEffect(() => {
    if (!active || !ready || shown.current) return
    const kept = readViewState(viewKey)
    engine.restore({ following: kept.following, scrollTop: kept.scrollTop, anchor: kept.anchor })
    shown.current = true
  }, [engine, active, viewKey, ready])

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
        onScroll={(event) => {
          engine.scrolled()
          onScroll?.(event.currentTarget)
        }}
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
          const head =
            target.closest("[aria-expanded]") ??
            target.closest("[data-fold-control]")?.closest("[data-section]")
          if (head && event.currentTarget.contains(head)) engine.hold(head)
        }}
      >
        <div ref={rows} className="space-y-3">
          <ViewKeyContext.Provider value={viewKey}>
            <ReaderGrowthContext.Provider value={engine.noteReader}>
              {children}
            </ReaderGrowthContext.Provider>
          </ViewKeyContext.Provider>
        </div>
        {/* The room a held block needs where the rows under it are too short. */}
        <div ref={spacer} aria-hidden />
      </div>
      <StickyPrompt engine={engine} active={active} box={log} rows={rows} />
      {active && !scroll.following ? (
        <IconButton
          variant="secondary"
          icon={<ArrowDownIcon />}
          label="Jump to latest"
          mark={scroll.newOutput ? "New output" : undefined}
          onClick={() => engine.follow()}
          className="absolute right-3 bottom-2 shadow-md"
        />
      ) : null}
    </div>
  )
}
