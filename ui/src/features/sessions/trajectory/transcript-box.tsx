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
 * closes a block holds that block's head in place. A click on a control that
 * opens one, or that shows the folded lines of a text, holds the head and
 * shows as much of the body as the view can (`ScrollEngine.open`). A wheel
 * turn and a scroll key tell the engine before the box moves, and so does a
 * press in the box, as on its scroll bar, and the focus that moves into it.
 * `Jump to latest` shows while the view holds, marked `New output` once new
 * content arrives under it.
 */

import { ArrowDownIcon } from "lucide-react"
import { type ReactNode, useLayoutEffect, useRef, useSyncExternalStore } from "react"

import { IconButton } from "@/components/icon-button"
import { cn } from "@/lib/format"

import { readViewState } from "../console/console-view-state"
import { useDragGuard } from "./drag-guard"
import { ViewKeyContext } from "./row-folds"
import type { ScrollEngine } from "./scroll-engine"
import { ReaderGrowthContext } from "./stream-growth"

/** The keys that scroll a box that has the focus, and whether each moves it up. */
const SCROLL_KEYS: Record<string, boolean> = {
  ArrowUp: true,
  PageUp: true,
  Home: true,
  ArrowDown: false,
  PageDown: false,
  End: false,
}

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
        onWheel={(event) => {
          // A pinch is a zoom, not a scroll.
          if (event.deltaY !== 0 && !event.ctrlKey) engine.input(event.deltaY < 0)
        }}
        onKeyDown={(event) => {
          const up = event.key === " " ? event.shiftKey : SCROLL_KEYS[event.key]
          const target = event.target as Element
          if (up === undefined || target.closest("input, textarea, select, [contenteditable]"))
            return
          engine.input(up)
        }}
        onFocusCapture={() => engine.focused()}
        onPointerDownCapture={(event) => {
          engine.press()
          guard.onPointerDown(event)
        }}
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
          if (control.getAttribute("aria-expanded") === "true") engine.hold(head)
          else engine.open(head)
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
