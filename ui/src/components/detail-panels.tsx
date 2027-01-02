/**
 * The URL-driven side panel: `?task=` (on any screen but the sessions one)
 * opens the task panel, and a `?session=` with no task around it opens that
 * session's own panel. One pane, one panel at a time: a subtask takes the place
 * of its parent rather than sitting over it (see `task-panel.tsx`'s breadcrumb
 * for the way back).
 * Mounted once by the shell, so a task or a session can be opened from the
 * board, a list or another panel without leaving the screen it was on.
 *
 * Inside a task's panel, `?session=` means something else — the session the
 * panel is drilled into (`?tab=sessions&session=`) — which is why the
 * standalone one is exactly the case where no panel owns it.
 *
 * Closing a panel unwinds the history entry that opened it — see
 * `routes/panel-history.ts` for why that is not the same as rewriting the URL.
 *
 * A pinned panel follows the sidebar (`app-sidebar.tsx`), so it can be open
 * over any screen. On the sessions screen a task panel is named by
 * `?panel_task=`, and filters nothing.
 */

import { useContext } from "react"
import { useLocation, useNavigate, useSearchParams } from "react-router-dom"
import { InspectorLayoutContext } from "@/components/inspector-layout-context"
import { PullRequestPanel } from "@/features/pull-requests/pull-request-panel"
import { SessionPanel } from "@/features/sessions/session-panel"
import { TaskPanel } from "@/features/tasks/task-panel"
import { closePanel, type Panel, useCloseOutright } from "@/routes/panel-history"
import { hostOf, shownPanel } from "@/routes/paths"

export function DetailPanels() {
  const location = useLocation()
  const navigate = useNavigate()
  const [search, setSearch] = useSearchParams()
  const layout = useContext(InspectorLayoutContext)
  const pinned = layout?.pinned ?? false

  // The host the panel's entity lives on; a link without `?host=` is `local`'s.
  const host = hostOf(search)
  // On the sessions screen `?task=` is what the list is narrowed to, with a chip
  // in the header saying so (`features/sessions/filters.ts`), and opens nothing.
  const shown = shownPanel(location.pathname, search)
  const closesOutright = useCloseOutright(shown !== null, pinned)

  if (!shown) return null

  const panel: Panel = shown.param === shown.kind ? shown.kind : "carried"

  function close() {
    const step = closePanel(panel, search, window.history.state, closesOutright())
    if (step.kind === "back") navigate(-1)
    else setSearch(step.search, { replace: true })
  }

  // Each panel is returned bare, so one that stays through a change of screen
  // stays mounted.
  switch (shown.kind) {
    case "pr":
      return <PullRequestPanel id={shown.id} onClose={close} />
    case "task":
      return <TaskPanel host={host} taskId={shown.id} onClose={close} />
    // Nothing else claims this `?session=`, so it is a session in its own
    // right: its panel opens over whichever screen it was picked from, list and
    // filters still behind it.
    case "session":
      return <SessionPanel host={host} sessionId={shown.id} onClose={close} />
  }
}
