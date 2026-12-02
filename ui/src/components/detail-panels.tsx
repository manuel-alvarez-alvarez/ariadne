/**
 * The URL-driven side panel: `?goal=` (on the goals board) opens the goal
 * panel, `?task=` (on any screen but the sessions one) opens the task panel,
 * and a `?session=` with neither of those around it opens that session's own
 * panel. One pane, one panel at a time — a `?task=` takes it whatever else the
 * URL also names, since a task replaces its goal rather than sitting over it
 * (see `features/tasks/task-card.tsx` and `task-panel.tsx`'s breadcrumb for
 * the other side of that navigation).
 * Mounted once by the shell, so a task or a session can be opened from the
 * board, a list or another panel without leaving the screen it was on.
 *
 * Inside a goal's or a task's panel, `?session=` means something else — the
 * session the panel is drilled into (`?tab=sessions&session=`) — which is why
 * the standalone one is exactly the case where no panel owns it.
 *
 * Closing a panel unwinds the history entry that opened it — see
 * `routes/panel-history.ts` for why that is not the same as rewriting the URL.
 *
 * A pinned panel follows the sidebar (`app-sidebar.tsx`), so it can be open
 * over any screen, a goal's included. On the sessions screen a goal or task
 * panel is named by `?panel_goal=` or `?panel_task=`, and filters nothing.
 */

import { useContext, useEffect, useRef } from "react"
import { Navigate, useLocation, useNavigate, useSearchParams } from "react-router-dom"
import { InspectorLayoutContext } from "@/components/inspector-layout-context"
import { GoalPanel } from "@/features/goals/goal-panel"
import { PullRequestPanel } from "@/features/pull-requests/pull-request-panel"
import { SessionPanel } from "@/features/sessions/session-panel"
import { TaskPanel } from "@/features/tasks"
import { closePanel, type Panel, useCloseOutright } from "@/routes/panel-history"
import { hostOf, paths, shownPanel } from "@/routes/paths"

export function DetailPanels() {
  const location = useLocation()
  const navigate = useNavigate()
  const [search, setSearch] = useSearchParams()
  const layout = useContext(InspectorLayoutContext)
  const pinned = layout?.pinned ?? false
  const setPinned = layout?.setPinned

  // The host the panel's entity lives on; a link without `?host=` is `local`'s.
  const host = hostOf(search)
  // A task names itself regardless of what else the URL carries — a stray
  // `?goal=` included, which a hand-written link can still hold even though
  // nothing in the app opens the two together. On the sessions screen
  // `?goal=` and `?task=` are what the list is narrowed to, with a chip above
  // the table saying so (`features/sessions/filters.ts`), and open nothing.
  const shown = shownPanel(location.pathname, search)
  const goalKey = shown?.kind === "goal" ? `${host}/${shown.id}` : null
  // The goal panel the pane holds: unpinned on another screen, it stays there.
  const held = useRef<string | null>(null)
  // The goal panel belongs to the board, so a `?goal=` link followed from
  // anywhere else goes there rather than doing nothing where it was clicked.
  const stray =
    shown?.param === "goal" &&
    location.pathname !== paths.goals() &&
    !pinned &&
    held.current !== goalKey
  const open = shown !== null && !stray
  const closesOutright = useCloseOutright(open, pinned)

  useEffect(() => {
    held.current = stray ? null : goalKey
  })

  // A close forgets the pin: the next pane opens as an overlay.
  useEffect(() => {
    if (!open) setPinned?.(false)
  }, [open, setPinned])

  // Replaced, so Back returns to the screen the link was on.
  if (stray) {
    return <Navigate to={{ pathname: paths.goals(), search: location.search }} replace />
  }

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
    case "goal":
      return <GoalPanel host={host} goalId={shown.id} onClose={close} />
    // Nothing else claims this `?session=`, so it is a session in its own
    // right: its panel opens over whichever screen it was picked from, list and
    // filters still behind it.
    case "session":
      return <SessionPanel host={host} sessionId={shown.id} onClose={close} />
  }
}
