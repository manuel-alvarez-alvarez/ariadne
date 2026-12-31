/**
 * Every URL in the app, in one place. Link with these helpers instead of
 * hand-writing paths so a feature can move its routes without breaking the
 * links other features have to it.
 *
 * Goals, tasks and sessions have no pages of their own: their details open in
 * side panels driven by search params (`?goal=` on the goals board, `?task=`
 * on any screen but the sessions one, `?session=` on its own for a session's
 * own panel, and `?tab=sessions&session=` for a session *inside* a goal's or a
 * task's panel), which `src/components/detail-panels.tsx` reads. The sessions
 * screen is the exception because it claims `?goal=` and `?task=` as the
 * filters they are for the daemon's own list endpoint. A pinned goal or task
 * panel that the sidebar takes there travels in `?panel_goal=` or
 * `?panel_task=` instead (see {@link carriedPanelSearch}).
 *
 * Each panel param has a `?host=` beside it: the host the goal, task, session
 * or pull request lives on. Every helper that opens a panel takes that host,
 * and writes `?host=` for a named host only, so a link without one — every
 * link from before hosts, and every one to `local` — resolves to `local`.
 */

import { useEffect, useRef, useState } from "react"
import { useLocation, useSearchParams } from "react-router-dom"

import { type Host, LOCAL_HOST } from "@/api/client"

/** Which host the open panel's entity lives on, under `?host=`. */
const HOST_PARAM = "host"

/** The host a panel's params name: `local` without `?host=`. */
export function hostOf(current: URLSearchParams): Host {
  return current.get(HOST_PARAM) || LOCAL_HOST
}

/** The host of the panel open in the current URL, for a component inside it. */
export function usePanelHost(): Host {
  const [search] = useSearchParams()
  return hostOf(search)
}

/** `?host=` set for a named host, and dropped for `local`. */
function withHost(next: URLSearchParams, host: Host = LOCAL_HOST): URLSearchParams {
  if (host === LOCAL_HOST) next.delete(HOST_PARAM)
  else next.set(HOST_PARAM, host)
  return next
}

/**
 * Which skill is selected, on the skills screen: what {@link paths.skill}
 * points at, and where that screen keeps the selection its detail pane is
 * showing.
 */
export const SKILL_PARAM = "skill"
export const WORKFLOW_PARAM = "workflow"
/** Which dashboard the Dashboards screen shows, under `?dashboard=`. */
export const DASHBOARD_PARAM = "dashboard"

/**
 * What a link asks the screen it opens to hand the keyboard to, under
 * `?focus=`: a session's console.
 *
 * The attention list is where this comes from — a row that says an agent is
 * blocked on a prompt has to land on the console the answer is given in, not
 * merely on the screen that contains it. It is a request rather than a state:
 * it is read once by whichever control it names and dropped from the URL there
 * (see {@link useTerminalFocusRequest}), so a reload, a tab switch or a second
 * panel opened later never takes the keyboard again.
 */
const FOCUS_PARAM = "focus"

/**
 * The params a goal or task panel travels in on the sessions screen, which
 * reads `?goal=` and `?task=` as its list filters.
 */
const SESSIONS_PANEL_PARAMS = { goal: "panel_goal", task: "panel_task" } as const

export const paths = {
  /** The Forge screen, which opens on its pull requests tab. */
  forge: () => "/forge",
  /** The requests that ask for the user's review, Forge's first tab (reviewing-a-request). */
  pullRequests: () => "/forge/pull-requests",
  pullRequest: (id: string, current = new URLSearchParams(), host: Host = LOCAL_HOST) => {
    const next = withHost(new URLSearchParams(current), host)
    for (const key of ["task", "goal", "session", "tab", ...Object.values(SESSIONS_PANEL_PARAMS)]) {
      next.delete(key)
    }
    next.set("pr", id)
    return `/forge/pull-requests?${next.toString()}`
  },
  /** The open issues of the enabled repositories, Forge's second tab (issues-and-goals). */
  issues: () => "/forge/issues",
  goals: () => "/goals",
  /** The goals board with this goal's panel open, on the goal's host. */
  goal: (goalId: string, host: Host = LOCAL_HOST) =>
    `/goals?${withHost(new URLSearchParams({ goal: goalId }), host).toString()}`,
  skills: () => "/skills",
  workflows: () => "/workflows",
  workflow: (name: string) => `/workflows?${WORKFLOW_PARAM}=${encodeURIComponent(name)}`,
  /**
   * The skills screen, opened on one skill: the screen is a list beside the
   * selected skill's editor rather than a page per skill, so the link
   * asks it to select that one and scroll the list to it (see
   * `features/skills/skills-page.tsx`).
   */
  skill: (name: string) => `/skills?${SKILL_PARAM}=${encodeURIComponent(name)}`,
  /**
   * Every session there is, filtered on the screen itself. A session's own
   * details are a `?session=` panel over whatever screen picked it (see
   * {@link sessionPanelFrom}), this being the one that lists them all.
   */
  sessions: () => "/sessions",
  agents: () => "/agents",
  hosts: () => "/hosts",
  aiGateways: () => "/ai-gateways",
  permissions: () => "/permissions",
  repositories: () => "/repositories",
  dashboards: () => "/dashboards",
  /**
   * The goals board with this goal's panel open on one of its sessions.
   *
   * The only way to show an orchestrator session, which belongs to no task: the goal
   * panel opens on the board and nowhere else (see `detail-panels.tsx`), so
   * this leaves whatever screen the link was on.
   */
  goalSession: (goalId: string, sessionId: string, host: Host = LOCAL_HOST) =>
    `/goals?${withHost(new URLSearchParams({ goal: goalId, tab: "sessions", session: sessionId }), host).toString()}`,
} as const

/** The panels one pane can hold, in the order a URL naming several is read. */
const PANEL_KINDS = ["pr", "task", "goal", "session"] as const

interface ShownPanel {
  kind: (typeof PANEL_KINDS)[number]
  id: string
  /** The param that names it: the kind itself, or the sessions screen's own for it. */
  param: string
}

function panelParam(pathname: string, kind: ShownPanel["kind"]): string {
  return pathname === paths.sessions() && (kind === "goal" || kind === "task")
    ? SESSIONS_PANEL_PARAMS[kind]
    : kind
}

/** Which panel the URL names on the screen at `pathname`, or `null` for none. */
export function shownPanel(pathname: string, current: URLSearchParams): ShownPanel | null {
  for (const kind of PANEL_KINDS) {
    const param = panelParam(pathname, kind)
    const id = current.get(param)
    if (id) return { kind, id, param }
  }
  return null
}

/**
 * The search that keeps the panel open at `from` open on the screen at `to`:
 * the panel's own params and nothing of the screen left behind. It is what a
 * pinned panel follows the sidebar with. `""` where no panel is open.
 */
export function carriedPanelSearch(from: string, current: URLSearchParams, to: string): string {
  const panel = shownPanel(from, current)
  if (!panel) return ""
  const next = new URLSearchParams({ [panelParam(to, panel.kind)]: panel.id })
  for (const key of ["tab", "session", HOST_PARAM]) {
    const value = current.get(key)
    if (value !== null) next.set(key, value)
  }
  return `?${next.toString()}`
}

/**
 * Where a panel opens: the same screen unless a `pathname` says otherwise.
 *
 * `replace` is set only where it matters — the caller's `navigate`/`Link`
 * otherwise pushes, which is right for opening a panel from a list. It is
 * true exactly where a target drops a `goal` that was open: a task panel
 * swaps into the goal's place in the same history entry rather than stacking
 * a new one over it, which is what keeps closing the task from stepping back
 * into the goal it replaced (`routes/panel-history.ts`).
 */
interface PanelTarget {
  pathname?: string
  search: string
  replace?: boolean
}

/**
 * The target that opens the task's panel over the current screen: same
 * pathname, `?task=` added, every other filter or panel param kept — so a
 * task opened from a goal's lane replaces that goal's panel in the pane.
 *
 * Right only on a screen where `?task=` *is* a panel, so every caller goes
 * through {@link taskPanelFrom}, which knows the one screen where it is not.
 *
 * The panel's own params go: `tab` and `session` belong to whichever panel
 * put them there, and would otherwise open the new one on a tab or a session
 * that is not its. `goal` goes too — a task panel replaces the goal's rather
 * than sitting over it, and the task's own `goal_id` is the way back (see
 * `features/tasks/task-panel.tsx`'s breadcrumb). Every caller gets the
 * `replace` this drop asks for by reading it off the returned target —
 * {@link PanelTarget} — rather than working it out again itself.
 */
function taskPanelTo(
  current: URLSearchParams,
  taskId: string,
  host: Host = LOCAL_HOST,
): PanelTarget {
  const next = withHost(withoutArrival(current), host)
  const replace = next.has("goal") || next.has("pr")
  next.delete("pr")
  next.set("task", taskId)
  next.delete("tab")
  next.delete("session")
  next.delete("goal")
  return replace ? { search: `?${next.toString()}`, replace } : { search: `?${next.toString()}` }
}

/**
 * The target that opens the goal's panel on the board, keeping the board's own
 * params. Every param of the panel open before goes: a `task` or a `pr` would
 * stay in the pane, and a `session` would open the new goal on a session that
 * is not its own, or that its host does not have.
 */
export function goalPanelTo(
  current: URLSearchParams,
  goalId: string,
  host: Host = LOCAL_HOST,
): PanelTarget {
  const next = withHost(withoutArrival(current), host)
  for (const param of ["pr", "task", "tab", "session"]) next.delete(param)
  next.set("goal", goalId)
  return { search: `?${next.toString()}` }
}

/**
 * Where a task's panel opens from the screen at `pathname` — over that screen,
 * with the one exception the app has.
 *
 * On the sessions screen `?task=` is that screen's own filter rather than a
 * panel (`features/sessions/filters.ts`), so the panel opens on the board
 * instead: something that says "task" has to show the task, not quietly narrow
 * the list underneath. Over a goal or pull request panel there, it replaces
 * that panel's entry, as {@link taskPanelTo} does everywhere else.
 *
 * The rule lives here because every way into a task panel has to obey it — the
 * palette's rows, the task a create dialog has just made, the links inside a
 * panel floating over that screen — and one caller that skipped it would be a
 * link that means something else on one screen.
 */
export function taskPanelFrom(
  pathname: string,
  current: URLSearchParams,
  taskId: string,
  host: Host = LOCAL_HOST,
): PanelTarget {
  if (pathname !== paths.sessions()) return taskPanelTo(current, taskId, host)
  const target = {
    pathname: paths.goals(),
    search: `?${withHost(new URLSearchParams({ task: taskId }), host).toString()}`,
  }
  const over = shownPanel(pathname, current)?.kind
  return over === "goal" || over === "pr" ? { ...target, replace: true } : target
}

/** `taskPanelFrom` against the current location, for links outside a list. */
export function useTaskPanelTo(taskId: string, host: Host = LOCAL_HOST): PanelTarget {
  const [search] = useSearchParams()
  const { pathname } = useLocation()
  return taskPanelFrom(pathname, search, taskId, host)
}

/**
 * Link target that opens a session's own panel over the screen at `pathname`:
 * same screen, `?session=` added, every filter that screen owns kept — so the
 * list it was picked from stays behind it, with the picked row still marked.
 *
 * Unlike {@link panelSessionTo}, the session here is not inside anything: a
 * `?session=` with no `?goal=` and no `?task=` around it *is* the panel (see
 * `detail-panels.tsx`), which is why those two give way. The sessions screen is
 * where they are not panels at all but the list's own filters
 * (`features/sessions/filters.ts`), and there they stay: a session picked out
 * of a narrowed list has to leave that list exactly as it was.
 */
export function sessionPanelFrom(
  pathname: string,
  current: URLSearchParams,
  sessionId: string,
  host: Host = LOCAL_HOST,
): { search: string } {
  const next = withHost(withoutArrival(current), host)
  next.set("session", sessionId)
  next.delete("pr")
  for (const param of Object.values(SESSIONS_PANEL_PARAMS)) next.delete(param)
  // The panel's own tab belongs to whichever session was open before this one.
  next.delete("tab")
  if (pathname !== paths.sessions()) {
    next.delete("goal")
    next.delete("task")
  }
  return { search: `?${next.toString()}` }
}

/**
 * Link target that shows a session inside the panel that is already open:
 * everything else is kept, `tab` and `session` point the panel at it. `null`
 * is the way back out of the session, onto the list it came from. The session
 * reads the same `tab` for its own, so `"plan"` opens it on its plan document.
 *
 * This is how a session id mentioned somewhere in a panel — a review's session
 * — becomes a way to watch that agent.
 */
function panelSessionTo(
  current: URLSearchParams,
  sessionId: string | null,
  tab: "sessions" | "plan" = "sessions",
): { search: string } {
  const next = withoutArrival(current)
  next.set("tab", tab)
  if (sessionId === null) next.delete("session")
  else next.set("session", sessionId)
  return { search: `?${next.toString()}` }
}

/** `panelSessionTo` against the current location. */
export function usePanelSessionTo(sessionId: string): { search: string } {
  const [search] = useSearchParams()
  return panelSessionTo(search, sessionId)
}

/**
 * Drilling the open panel into a session (and back out of it with `null`) as
 * something to call rather than to link: the sessions list hands back the row
 * that was clicked, not a target.
 *
 * Replaces rather than pushes — where the user is *inside* a panel is not a
 * step of its own, and Back should leave the panel, not walk its tabs.
 */
export function usePanelSessionNavigation(): (
  sessionId: string | null,
  tab?: "sessions" | "plan",
) => void {
  const [search, setSearch] = useSearchParams()
  return (sessionId, tab) =>
    setSearch(panelSessionTo(search, sessionId, tab).search, { replace: true })
}

/**
 * Link target that opens a session inside its *task's* panel from outside any
 * panel — the command palette: `?task=` first, then the panel's own
 * `?tab=sessions&session=`.
 *
 * The screen underneath keeps its filters, and stays on screen behind the
 * panel — which is {@link taskPanelFrom}'s call, so this lands on the board
 * from the one screen where the task panel does not open. Where the session is
 * the thing being opened rather than the task it ran, {@link sessionPanelFrom}
 * gives it a panel of its own instead.
 */
export function taskSessionPanelFrom(
  pathname: string,
  current: URLSearchParams,
  taskId: string,
  sessionId: string,
  host: Host = LOCAL_HOST,
): PanelTarget {
  const task = taskPanelFrom(pathname, current, taskId, host)
  return { ...task, search: panelSessionTo(new URLSearchParams(task.search), sessionId).search }
}

/**
 * The same params with any unread arrival request dropped.
 *
 * Every panel link goes through this: a request belongs to the one link that
 * made it, and one left behind — the panel it named failed to load, so nothing
 * ever read it — must not be picked up by the next panel opened over it.
 */
function withoutArrival(current: URLSearchParams): URLSearchParams {
  const next = new URLSearchParams(current)
  next.delete(FOCUS_PARAM)
  return next
}

/** A panel link that also asks for a control on the way in. */
function arriving(target: { search: string }, focus: "terminal"): { search: string } {
  const next = new URLSearchParams(target.search)
  next.set(FOCUS_PARAM, focus)
  return { search: `?${next.toString()}` }
}

/**
 * Link target that opens a session's own panel on its console, with the
 * console focused — where an agent blocked on a prompt is answered, since what
 * it is waiting for is an answer in that console and nothing else.
 */
export function sessionTerminalFrom(
  pathname: string,
  current: URLSearchParams,
  sessionId: string,
  host: Host = LOCAL_HOST,
): { search: string } {
  const next = new URLSearchParams(sessionPanelFrom(pathname, current, sessionId, host).search)
  next.set("tab", "terminal")
  return arriving({ search: `?${next.toString()}` }, "terminal")
}

/**
 * Whether the link that opened this screen asked for a control, read once.
 *
 * Frozen at mount and dropped from the URL in the same breath, which is what
 * makes it a request and not a state: the control it names may not exist yet
 * (a console has a snapshot to wait for), so the answer has to survive until
 * it does — and once it has been given, a re-render, a tab switch or a reload
 * must not give it again.
 */
function useArrival(target: "terminal"): boolean {
  const [search, setSearch] = useSearchParams()
  const [asked] = useState(() => search.get(FOCUS_PARAM) === target)
  // The effect below runs once, and the params it rewrites are whatever they
  // are by then — not the ones this render closed over.
  const latest = useRef({ search, setSearch })
  latest.current = { search, setSearch }

  useEffect(() => {
    if (!asked) return
    const { search, setSearch } = latest.current
    setSearch(withoutArrival(search), { replace: true })
  }, [asked])

  return asked
}

/** Whether a link asked this session's console to take the keyboard. */
export function useTerminalFocusRequest(): boolean {
  return useArrival("terminal")
}
