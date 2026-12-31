/**
 * A drag is no click (sessions-terminals-and-logs,
 * "Permission picker under its call", "Drag selection", in their browser form): a press
 * that moves more than 4 CSS pixels from where it started, at any time before
 * its release, or a release that leaves text selected, does nothing. So a
 * drag that starts on an option answers nothing, also where it comes back
 * to the option before its release, and a drag that starts on a head row
 * opens and closes nothing. Native text selection stays the browser's.
 *
 * A click from the keyboard has no press (`detail` is 0), and is a click.
 */

import { type MouseEvent, type PointerEvent, useRef } from "react"

/** How far a press may move, in CSS pixels, and still be a click. */
const DRAG_PX = 4

export function useDragGuard() {
  const press = useRef<{ x: number; y: number; moved: boolean } | null>(null)
  return {
    onPointerDown: (event: PointerEvent) => {
      press.current = { x: event.clientX, y: event.clientY, moved: false }
    },
    onPointerMove: (event: PointerEvent) => {
      const from = press.current
      if (from && Math.hypot(event.clientX - from.x, event.clientY - from.y) > DRAG_PX)
        from.moved = true
    },
    /** True where the press that ends in `event` was a drag, or left text selected. */
    dragged: (event: MouseEvent) => {
      const from = press.current
      press.current = null
      if (event.detail === 0) return false
      const moved =
        from !== null &&
        (from.moved || Math.hypot(event.clientX - from.x, event.clientY - from.y) > DRAG_PX)
      const selected = (window.getSelection?.()?.toString() ?? "").length > 0
      return moved || selected
    },
  }
}
