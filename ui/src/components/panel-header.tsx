/**
 * The header every detail panel opens on: the goal, task and session panels,
 * and the session drill-downs inside the goal's and the task's own — five
 * places that used to each lay the same three rows out by hand, and drift
 * apart the way the goal's and the task's already had (a status badge on the
 * title row in one and the meta row in the other, a title that wrapped in one
 * and had no tooltip in the other).
 *
 * The rows, top to bottom, every one but the title optional:
 *
 * - a link back to the ancestor this panel is drilled into — a goal, for a
 *   task's or a session's own panel; a task, for one of its sessions. It names
 *   the ancestor alone: the title is on the next line;
 * - the title, which always truncates to one line with the full text as its
 *   `title` attribute, then the one menu with the panel's own actions, then
 *   Pin, Expand and Close, and no other icon;
 * - the dense meta row: the entity's status first, then its id, then when it
 *   was made and when it last moved.
 *
 * The frame's controls are last in the DOM and drawn on the title row, so
 * Close is the last tab stop of the header, after the id of the meta row.
 */

import { ChevronLeftIcon } from "lucide-react"
import type { ReactNode } from "react"

import { HEADER_TITLE } from "@/components/title-style"
import { PaneControls, usePaneTitleId } from "@/components/ui/docked-pane"
import { cn } from "@/lib/format"

export function PanelHeader({
  breadcrumb,
  title,
  titleHidden = false,
  actions,
  status,
  id,
  stamps,
}: {
  /** The entity this panel is drilled into; omitted where the panel is top-level. */
  breadcrumb?: {
    /** What the ancestor is called. */
    label: ReactNode
    /** Opens the ancestor in this panel's place. Absent while the ancestor loads: the label is then no button. */
    onClick?: () => void
  }
  title: string
  /** Keeps the title for a screen reader, while the body says that it loads or failed. */
  titleHidden?: boolean
  /** The menu of what can be done to the entity, before the controls of the frame. */
  actions?: ReactNode
  /** The entity's own status badge, or badges, leading the meta row. */
  status?: ReactNode
  /** The entity's id, after its status. */
  id?: ReactNode
  /** When it was made and when it last moved, after the id. */
  stamps?: ReactNode
}) {
  const titleId = usePaneTitleId()
  return (
    <div
      data-slot="pane-header"
      className="grid shrink-0 grid-cols-[minmax(0,1fr)_auto] items-center gap-x-1 gap-y-1.5"
    >
      {breadcrumb ? (
        <nav
          aria-label="Breadcrumb"
          className="col-span-2 flex min-w-0 items-center gap-1 text-xs text-muted-foreground"
        >
          <ChevronLeftIcon className="size-3 shrink-0" aria-hidden />
          {breadcrumb.onClick ? (
            <button
              type="button"
              onClick={breadcrumb.onClick}
              // The ring every other control in the app wears: this one is the
              // first thing focused when a deep link opens the panel, and it
              // was showing the browser's own outline there.
              className="min-w-0 truncate rounded-xs underline-offset-3 outline-none hover:text-foreground hover:underline focus-visible:ring-3 focus-visible:ring-ring/50"
            >
              {breadcrumb.label}
            </button>
          ) : (
            <span className="min-w-0 truncate">{breadcrumb.label}</span>
          )}
        </nav>
      ) : null}
      <div className="col-start-1 flex min-w-0 items-center gap-2">
        <h2
          id={titleId}
          className={cn(HEADER_TITLE, titleHidden ? "sr-only" : "min-w-0 flex-1 truncate")}
          title={title}
        >
          {title}
        </h2>
        {actions}
      </div>
      {status || id || stamps ? (
        <div className="col-span-2 flex flex-wrap items-center gap-1.5 text-xs text-muted-foreground">
          {status}
          {id}
          {stamps}
        </div>
      ) : null}
      <PaneControls className={cn("col-start-2", breadcrumb ? "row-start-2" : "row-start-1")} />
    </div>
  )
}
