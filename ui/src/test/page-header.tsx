import { type ReactNode, useMemo, useState } from "react"

import { PageHeaderContext } from "@/components/page-header-context"

/** Mount a screen against the same slots as the shell, without its other UI. */
export function TestPageHeader({ children }: { children: ReactNode }) {
  const [leadSlot, setLeadSlot] = useState<HTMLDivElement | null>(null)
  const [actionsSlot, setActionsSlot] = useState<HTMLDivElement | null>(null)
  const [filtersSlot, setFiltersSlot] = useState<HTMLDivElement | null>(null)
  const slot = useMemo(
    () => ({ leadSlot, actionsSlot, filtersSlot, setDescription: () => {} }),
    [leadSlot, actionsSlot, filtersSlot],
  )
  return (
    <PageHeaderContext.Provider value={slot}>
      <header>
        <div ref={setLeadSlot} />
        <div ref={setFiltersSlot} />
        <div ref={setActionsSlot} />
      </header>
      <main>{children}</main>
    </PageHeaderContext.Provider>
  )
}
