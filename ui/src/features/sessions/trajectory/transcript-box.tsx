/**
 * One tab of the transcript region: a scroll box, owned by its
 * `TranscriptScroll` (`transcript-scroll.ts`). The main transcript and each
 * subagent tab is one, under a transcript key of its own, so each keeps its
 * own place and follows the end on its own (sessions-terminals-and-logs,
 * "Strip of subagent links").
 *
 * A tab that is not shown stays drawn and hidden, and lets its box go. When
 * it shows again, its scroll puts back the place it holds.
 *
 * A drag in the box is no click (`drag-guard.ts`). A click on the head of a
 * block that opens or closes holds that head in place (desktop-app,
 * "Head of a block that opens or closes"):
 * the head is a control with `aria-expanded`, or the section of the control
 * that shows the folded lines of a text. `Jump to latest` shows while the
 * view does not follow, marked `New output` once the agent wrote output.
 * The box ends with room for that button, so it does not cover the last row
 * at the end. While its corner lies over an option of an open question or a
 * permission, the button does not show: a click there goes to the option.
 */

import { ArrowDownIcon } from "lucide-react"
import {
  type ReactNode,
  type RefObject,
  useLayoutEffect,
  useRef,
  useState,
  useSyncExternalStore,
} from "react"

import { IconButton } from "@/components/icon-button"
import { cn } from "@/lib/format"

import { useDragGuard } from "./drag-guard"
import { REQUEST_OPTIONS } from "./live-request"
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
  const corner = useRef<HTMLDivElement>(null)
  const jump = active && !state.following
  /** The corner of `Jump to latest` lies over an option of an open request. */
  const covering = useOverOption(jump, corner, log, rows)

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
        // biome-ignore lint/a11y/noNoninteractiveTabindex: the transcript zone takes focus for its cursor keys (sessions-terminals-and-logs, "Two zones of the screen")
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
      {jump ? (
        // The corner keeps its place while the button is not drawn, and takes no click.
        <div ref={corner} className="pointer-events-none absolute right-3 bottom-2 size-7">
          {covering ? null : (
            <IconButton
              variant="secondary"
              icon={<ArrowDownIcon />}
              label="Jump to latest"
              mark={state.newOutput ? "New output" : undefined}
              onClick={() => scroll.follow("jump to latest")}
              className="pointer-events-auto shadow-md"
            />
          )}
        </div>
      ) : null}
    </div>
  )
}

/**
 * Whether `corner` lies over an option of an open request in the box: on
 * each scroll, each change of the rows and each resize, while `shown`.
 */
function useOverOption(
  shown: boolean,
  corner: RefObject<HTMLElement | null>,
  log: RefObject<HTMLElement | null>,
  rows: RefObject<HTMLElement | null>,
): boolean {
  const [over, setOver] = useState(false)
  useLayoutEffect(() => {
    const box = log.current
    const button = corner.current
    if (!shown || !box || !button) {
      setOver(false)
      return
    }
    const check = () => {
      const at = button.getBoundingClientRect()
      setOver(
        Array.from(box.querySelectorAll(REQUEST_OPTIONS)).some((option) => {
          const place = option.getBoundingClientRect()
          return (
            place.top < at.bottom &&
            place.bottom > at.top &&
            place.left < at.right &&
            place.right > at.left
          )
        }),
      )
    }
    check()
    box.addEventListener("scroll", check, { passive: true })
    const changes = typeof MutationObserver === "undefined" ? null : new MutationObserver(check)
    if (rows.current) changes?.observe(rows.current, { childList: true, subtree: true })
    const sizes = typeof ResizeObserver === "undefined" ? null : new ResizeObserver(check)
    sizes?.observe(box)
    return () => {
      box.removeEventListener("scroll", check)
      changes?.disconnect()
      sizes?.disconnect()
    }
  }, [shown, corner, log, rows])
  return over
}
