import type { ReactNode } from "react"

import { TabsList } from "@/components/ui/tabs"

/**
 * The tabs of a panel. They stay at the top of the panel body while it
 * scrolls. `PaneBody` keeps their height clear of what is scrolled into view.
 */
export function PaneTabsList({ children }: { children: ReactNode }) {
  return (
    <div data-slot="pane-tabs" className="sticky top-0 z-20 -my-1 shrink-0 bg-background py-1">
      <TabsList>{children}</TabsList>
    </div>
  )
}
