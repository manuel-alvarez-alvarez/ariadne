/**
 * A drag is no click (008, rules 48 and 68, in their browser form): a press
 * and a release more than 4 CSS pixels apart, or a release that leaves text
 * selected, does nothing. So a drag that starts on an option answers nothing,
 * and a drag that starts on a head row opens and closes nothing. Native text
 * selection stays the browser's.
 *
 * A click from the keyboard has no press (`detail` is 0), and is a click.
 */

import { type MouseEvent, type PointerEvent, useRef } from "react"

/** How far a press may move, in CSS pixels, and still be a click. */
const DRAG_PX = 4

export function useDragGuard() {
  const down = useRef<{ x: number; y: number } | null>(null)
  return {
    onPointerDown: (event: PointerEvent) => {
      down.current = { x: event.clientX, y: event.clientY }
    },
    /** True where the press that ends in `event` was a drag, or left text selected. */
    dragged: (event: MouseEvent) => {
      const from = down.current
      down.current = null
      if (event.detail === 0) return false
      const moved =
        from !== null && Math.hypot(event.clientX - from.x, event.clientY - from.y) > DRAG_PX
      const selected = (window.getSelection?.()?.toString() ?? "").length > 0
      return moved || selected
    },
  }
}
