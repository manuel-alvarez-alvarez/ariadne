/**
 * The dock above the composer: the plan line, while a plan has an open
 * entry, then the card of a pending permission and the answer bar of each
 * open question, in a box that scrolls. With none, it draws nothing. It
 * shrinks before the composer and the status row do, so a short console
 * keeps them in view and a tall bar scrolls inside the dock.
 */

import { Children, type ReactNode } from "react"

export function TrajectoryDock({ children }: { children?: ReactNode }) {
  if (Children.toArray(children).length === 0) return null
  return (
    <section
      aria-label="Console dock"
      className="max-h-[45vh] min-h-0 space-y-2 overflow-y-auto px-3 pt-2"
    >
      {children}
    </section>
  )
}
