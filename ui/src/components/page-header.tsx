/**
 * A screen's filters, fixed actions and title tooltip. The shell supplies
 * its name from the route and provides the slots through PageHeaderContext.
 * Without that context, the controls render where the screen mounts them.
 */

import { type ReactNode, useContext, useLayoutEffect } from "react"
import { createPortal } from "react-dom"

import { PageHeaderContext } from "@/components/page-header-context"
import { type PageHeaderFilter, PageHeaderFilters } from "@/components/page-header-filters"

/**
 * What says which part of the screen shows, right after its title: the tabs of
 * the screen, or a count. It never folds, so it stays small.
 */
export function PageHeaderLead({ children }: { children: ReactNode }) {
  const slot = useContext(PageHeaderContext)
  if (!slot) return <div className="flex items-center gap-2">{children}</div>
  return slot.leadSlot ? createPortal(children, slot.leadSlot) : null
}

/** More fixed actions, from a part of the screen; they follow the screen's own. */
export function PageHeaderActions({ children }: { children: ReactNode }) {
  const slot = useContext(PageHeaderContext)
  if (!slot) return <div className="flex items-center justify-end gap-2">{children}</div>
  return slot.actionsSlot ? createPortal(children, slot.actionsSlot) : null
}

export function PageHeader({
  description,
  actions,
  filters,
}: {
  /** The screen's name, the same one the shell's header shows. */
  title: string
  /** One line on what the screen is for, shown as the header title's tooltip. */
  description?: ReactNode
  filters?: readonly PageHeaderFilter[]
  /** Actions that always stay in the header. */
  actions?: ReactNode
}) {
  const slot = useContext(PageHeaderContext)

  useLayoutEffect(() => {
    if (!slot) return
    slot.setDescription(description ?? null)
    return () => slot.setDescription(null)
  }, [slot, description])

  return (
    <>
      {filters && <PageHeaderFilters filters={filters} />}
      {slot
        ? slot.actionsSlot && actions && createPortal(actions, slot.actionsSlot)
        : actions && <div className="flex flex-wrap items-center justify-end gap-2">{actions}</div>}
    </>
  )
}
