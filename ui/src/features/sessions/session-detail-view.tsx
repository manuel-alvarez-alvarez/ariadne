import { Skeleton } from "@/components/ui/skeleton"
/**
 * One agent session laid out in full: what it is, what it is saying, and
 * what it reported. No page chrome, so it renders the same inside the goal
 * panel and the task panel.
 *
 * What it is comes first and stays there — a compact block of facts, the same
 * shape as the task panel's — because it is what identifies the session, and
 * it is short. What it is *doing* is the long half, and the parts of that (the
 * console, the reported events and, for a goal's orchestrator, the plan
 * document) share the space as tabs rather than stacking into a page nobody reaches
 * the bottom of. The console is the tab that is open by default, since it is
 * why one opens a session at all.
 *
 * Switching tabs unmounts the console, which closes its stream. That is the
 * same trade `task-sessions.tsx` already takes for the selection itself:
 * every connection draws the newest page of the transcript afresh, so coming back costs a
 * reconnect and shows the same thing, where keeping it mounted would hold a
 * console open for nobody.
 *
 * The tab lives in the URL (`?tab=`), the way the goal and task panels keep
 * theirs: a reload stays on the tab the user was reading, and a link can point
 * at one agent's reported activity rather than at its console. It is the same
 * param those panels use — while one of them is drilled into a session it is
 * showing this view and nothing else, and coming back out sets `?tab=sessions`
 * again — so a value that is no tab of this session simply reads as the default.
 *
 * The metadata comes from the query cache, which the event dispatcher keeps
 * current — a session going idle or being killed elsewhere updates this view
 * without a refetch. The console is the exception: it is a live transcript,
 * not cacheable state, and owns its own stream (see `trajectory/trajectory-console.tsx`).
 *
 * The facts always show, in the design of every facts block (`FactList`). The
 * agent, the model and the effort are one fact, as on the goal panel. The host
 * is no fact: the heading shows its icon, as the other panels do. The stamps
 * that say when (`Started`, `Last activity`) sit on their own meta line under
 * the heading, the way the goal panel's own stamps do.
 *
 * This view is a flex column of a height its parent gives it: the tabs block
 * grows to fill whatever is left under the facts, and the console tab's
 * content grows inside *that*, so the console can ask for `h-full` and get a
 * real number rather than its own fallback height. The console takes the
 * space the pane leaves, even when the pane is short.
 */

import { useQuery } from "@tanstack/react-query"
import { useCallback, useRef, useState } from "react"
import { Link, type To, useSearchParams } from "react-router-dom"

import { api, type Host, qk, type SessionDto, type TrajectorySnapshotDto, unwrap } from "@/api"
import { CopyableId } from "@/components/copyable-id"
import { FACT_LINK, Fact, FactList } from "@/components/fact-list"
import { HostLabel } from "@/components/host-label"
import { PaneTabsList } from "@/components/pane-tabs"
import { PanelHeader } from "@/components/panel-header"
import { TokenFigure } from "@/components/token-figure"
import { Tabs, TabsContent, TabsTrigger } from "@/components/ui/tabs"
import { When } from "@/components/when"
// Both read at the module that owns them rather than through their feature's
// barrel: `@/features/tasks` re-exports the task panel, whose sessions tab
// leads back here, and the round trip is an import cycle.
import { goalQueryOptions } from "@/features/goals/queries"
import { ModelPin } from "@/features/models/model-pin"
import { pinLabel } from "@/features/models/model-ref"
import { PlanDocumentTab } from "@/features/plan-document/plan-document-tab"
import { PullRequestLink } from "@/features/pull-requests/pull-request-link"
import { taskQueryOptions } from "@/features/tasks/queries"
import { useSourceHost } from "@/features/tasks/source-host"
import { usePanelShowsHost } from "@/hooks/use-host-label"
import { cn } from "@/lib/format"
import { TAB_ICONS } from "@/lib/tab-icons"
import { paths, usePanelSessionTo, useTaskPanelTo, useTerminalFocusRequest } from "@/routes/paths"

import { SessionActions, useSessionGoalCancelled } from "./session-actions"
import { SessionActivity } from "./session-activity"
import { SessionBlockedBanner } from "./session-blocked-banner"
import {
  SessionAttentionBadge,
  SessionStatusBadge,
  sessionHeading,
  shownAttention,
} from "./session-display"
import { TrajectoryConsole } from "./trajectory/trajectory-console"

/**
 * The session panel's own header: the breadcrumb back to whichever goal or
 * task it is drilled into, its heading, its actions, and the dense line of
 * its status, id and when it last moved — the one piece of a session's view
 * that is not shared between its three homes (the standalone session panel,
 * and the goal's and the task's own drill-downs), since each wraps a
 * different breadcrumb — or none — around the same content.
 */
export function SessionPanelHeader({
  host,
  session,
  breadcrumb,
  onResumed,
  onSwitched,
}: {
  /** The host the session runs on. */
  host: Host
  session: SessionDto
  /** The goal or task this session is shown inside; omitted for the standalone panel. */
  breadcrumb?: { label: string; onClick: () => void }
  /** Where to go once a resume hands the session back; see {@link SessionActions}. */
  onResumed?: (session: SessionDto) => void
  /** Where to go once a switch creates a successor session. */
  onSwitched?: (session: SessionDto) => void
}) {
  const { cancelled } = useSessionGoalCancelled(host, session)
  const attention = shownAttention(session)
  const showHost = usePanelShowsHost()
  return (
    <PanelHeader
      breadcrumb={breadcrumb}
      title={sessionHeading(session)}
      actions={
        <SessionActions
          host={host}
          session={session}
          onResumed={onResumed}
          onSwitched={onSwitched}
          goalCancelled={cancelled}
        />
      }
      status={
        <>
          <SessionStatusBadge status={session.status} />
          {/* Next to the status rather than instead of it: the two are
              orthogonal — an agent blocked on a permission prompt is still
              running — and the pair is what says what to do about it. */}
          {attention ? <SessionAttentionBadge attention={attention} /> : null}
          {showHost ? <HostLabel host={host} /> : null}
        </>
      }
      id={<CopyableId value={session.id} label="session id" />}
      stamps={
        <>
          <span>started</span>
          <When at={session.created_at} label="started" />
          <span aria-hidden="true">·</span>
          <span>{session.ended_at ? "ended" : "last activity"}</span>
          <When
            at={session.ended_at ?? session.last_activity_at}
            label={session.ended_at ? "ended" : "last activity"}
          />
        </>
      }
    />
  )
}

/**
 * What a session is doing; the console is what is opened for. Only the
 * orchestrator of a goal has the plan document of that goal. The console's tab is still `terminal` on the wire, so links made before the
 * console keep working — see `paths.ts`'s `sessionTerminalFrom`.
 */
const TABS = ["terminal", "activity", "plan"] as const
type Tab = (typeof TABS)[number]

export function SessionDetailView({
  host,
  session,
  context,
  onResumed,
  onSwitched,
}: {
  /** The host the session runs on. */
  host: Host
  session: SessionDto
  /** Where to go once the console's Resume hands the session back. */
  onResumed?: (session: SessionDto) => void
  /** Where to go once the console's Switch creates a successor session. */
  onSwitched?: (session: SessionDto) => void
  /**
   * What the view is embedded in. The link back to that goal or task is
   * dropped, since inside its own panel it would only point at itself.
   */
  context?: "goal" | "task"
}) {
  const task = useQuery({
    ...taskQueryOptions(host, session.task_id ?? ""),
    enabled: Boolean(session.task_id),
  })
  const goal = useQuery({
    ...goalQueryOptions(host, session.goal_id ?? ""),
    enabled:
      Boolean(session.goal_id) &&
      (!session.task_id || !!task.data || task.isError) &&
      !task.data?.execution_context,
  })
  const { host: sourceHost, isPending: sourcePending } = useSourceHost(
    task.data?.execution_context?.source_goal?.daemon_id,
  )
  const taskTo = useTaskPanelTo(session.task_id ?? "", host)
  const switchedFromTo = usePanelSessionTo(session.switched_from ?? "")
  const [search, setSearch] = useSearchParams()
  const planGoal = session.seat === "orchestrator" ? session.goal_id : null
  const tab =
    TABS.find((value) => value === search.get("tab") && (value !== "plan" || planGoal)) ??
    "terminal"
  // The console and the plan document scroll inside themselves; the activity is as tall as its rows.
  const fills = tab !== "activity"
  // Set when the panel was opened by a row that said this agent is blocked on
  // a prompt: what it is waiting for is an answer, so the console takes the
  // keyboard rather than waiting to be clicked. Read once, on arrival.
  const focusTerminal = useTerminalFocusRequest()
  // The session state of the trajectory, once the console has read it: it follows the
  // step, the model, the effort and the tokens as they change.
  // Kept with the host and session it was read for: the panel can switch to another session
  // before that one's first snapshot, and the old facts are not the new session's.
  const [reading, setReading] = useState<{
    key: string
    session: TrajectorySnapshotDto["session"]
  }>()
  const liveKey = `${host}/${session.id}`
  const live = reading?.key === liveKey ? reading.session : undefined
  // A stable callback: the console tells again each time the callback changes, and the state it
  // still holds right after a switch would then be taken for the new session's.
  const currentKey = useRef(liveKey)
  currentKey.current = liveKey
  const setLive = useCallback(
    (next: TrajectorySnapshotDto["session"]) =>
      setReading({ key: currentKey.current, session: next }),
    [],
  )
  // A login wait and a question raise the same reason: the session state tells them apart. Only
  // the Console tab mounts the console, so another tab reads the state itself.
  const loginRead = useQuery({
    queryKey: qk.sessions.login(host, session.id, session.attention_since ?? null),
    queryFn: () =>
      unwrap(
        api(host).GET("/v1/sessions/{id}/trajectory", {
          params: { path: { id: session.id }, query: { limit: 1 } },
        }),
      ),
    enabled: tab !== "terminal" && session.attention_reason === "waiting_input",
  })
  const login = tab === "terminal" ? live?.login : loginRead.data?.session.login
  const step = live?.step ?? session.step
  const model = live?.model ? withAgent(live.agent, live.model) : session.model
  const effort = live?.effort ?? session.effort

  const source = task.data?.execution_context?.source_goal
  const goalPending =
    (session.task_id && task.isPending) ||
    sourcePending ||
    (!task.data?.execution_context && goal.isPending)
  const goalText =
    source && !sourceHost
      ? `${source.title} (source ${source.daemon_id} unavailable)`
      : (source?.title ?? goal.data?.title)

  // Replaces rather than pushes: which half of a session is on screen is not a
  // step of its own, and Back should leave the session, not walk its tabs.
  function setTab(next: Tab) {
    const params = new URLSearchParams(search)
    params.set("tab", next)
    setSearch(params, { replace: true })
  }

  return (
    // While a tab that fills the pane shows, only its own content scrolls: the pane body does not.
    <div
      data-session-detail
      className={cn("flex flex-col gap-4", fills ? "h-full min-h-0 overflow-hidden" : "min-h-full")}
    >
      {/* Under the header rather than beside the badge: what to do about a
          blocked agent is a sentence, and the console it is about is below. */}
      <SessionBlockedBanner session={session} login={!!login} />

      <FactList>
        {context === "goal" || !session.goal_id ? null : (
          <Fact label="Goal" text={goalPending ? null : goalText}>
            {goalPending ? (
              <Skeleton aria-label="Loading source" className="h-3 w-24" />
            ) : source && !sourceHost ? (
              goalText
            ) : (
              <TitleOrId
                title={goalText}
                id={session.goal_id}
                label="goal id"
                to={paths.goal(session.goal_id, sourceHost ?? host)}
              />
            )}
          </Fact>
        )}
        {context === "task" || !session.task_id ? null : (
          <Fact label="Task" text={task.data?.title}>
            {/* Replaces rather than pushes exactly when this session is a
                    goal's own drill-down (`taskTo.replace`): the task panel
                    takes the goal's place in the pane rather than stacking on
                    it, same as the task panel's own breadcrumb. */}
            <TitleOrId
              title={task.data?.title}
              id={session.task_id}
              label="task id"
              to={taskTo}
              replace={taskTo.replace}
            />
          </Fact>
        )}
        {/* A pull request session works for no goal and no task: the
                request it watches is what it is about, linked to the forge. */}
        {session.pull_request_id ? (
          <Fact label="Pull request">
            <PullRequestLink id={session.pull_request_id} host={host} />
          </Fact>
        ) : null}
        {step ? (
          <Fact label="Step" text={step}>
            {step}
          </Fact>
        ) : null}
        <Fact label="Model" text={pinLabel(model, effort)}>
          <ModelPin model={model} effort={effort} mode="line" />
        </Fact>
        {session.switched_from ? (
          <Fact label="Continues">
            <CopyableId
              value={session.switched_from}
              label="continued session id"
              to={switchedFromTo}
              replace
            />
          </Fact>
        ) : null}
        {session.worktree_path ? (
          <Fact label="Directory" wide>
            <CopyableId value={session.worktree_path} label="working directory" wrap />
          </Fact>
        ) : null}
        {session.internal_session_id ? (
          <Fact label="Agent session id" text={session.internal_session_id}>
            <CopyableId value={session.internal_session_id} label="agent session id" />
          </Fact>
        ) : null}
        {/* Every transcript this agent reported under, summed — so a session
                resumed into the same agent conversation reads as one figure. Zeros
                until it reports anything, which is a number and not a blank: an
                agent that has spent nothing is what a session just spawned is. */}
        <Fact label="Tokens">
          <TokenFigure usage={live?.usage ?? session.usage} />
        </Fact>
        {session.attention_reason && session.attention_since ? (
          <Fact label="Needs attention since">
            <When at={session.attention_since} label="since" />
          </Fact>
        ) : null}
      </FactList>

      {/* `min-h-0 flex-1` so this block, not the view's own height, is what
          grows to fill the panel — and the console tab's content below
          inherits the same contract, which is how it ends up with a real
          height to hand `TrajectoryConsole` instead of its own fallback.
          The activity tab is as tall as its rows, so its tabs stay in view for
          all of them. */}
      <Tabs
        value={tab}
        onValueChange={(value) => setTab(value as Tab)}
        className={cn("flex flex-1 flex-col", fills && "min-h-0")}
      >
        <PaneTabsList>
          <TabsTrigger value="terminal" icon={<TAB_ICONS.console />} label="Console" />
          <TabsTrigger value="activity" icon={<TAB_ICONS.activity />} label="Agent activity" />
          {planGoal ? <TabsTrigger value="plan" icon={<TAB_ICONS.plan />} label="Plan" /> : null}
        </PaneTabsList>
        <TabsContent value="terminal" className="min-h-0 flex flex-1 flex-col pt-3">
          <TrajectoryConsole
            host={host}
            sessionId={session.id}
            status={session.status}
            autoFocus={focusTerminal}
            onSessionState={setLive}
            className="h-full min-h-0"
            session={session}
            canSwitch={goal.data?.status !== "cancelled"}
            onResumed={onResumed}
            onSwitched={onSwitched}
          />
        </TabsContent>
        <TabsContent value="activity" className="pt-3">
          <SessionActivity host={host} sessionId={session.id} />
        </TabsContent>
        {planGoal ? (
          <TabsContent value="plan" className="flex min-h-0 flex-1 flex-col pt-3">
            <PlanDocumentTab host={host} goalId={planGoal} />
          </TabsContent>
        ) : null}
      </Tabs>
    </div>
  )
}

/** A goal or a task by its title. Until the title is read, by its id. */
function TitleOrId({
  title,
  id,
  label,
  to,
  replace,
}: {
  title: string | undefined
  id: string
  label: string
  to: To
  replace?: boolean
}) {
  if (!title) return <CopyableId value={id} label={label} to={to} replace={replace} />
  return (
    <Link to={to} replace={replace} className={FACT_LINK}>
      {title}
    </Link>
  )
}

/** The model of the trajectory in the form of a pin: `<agent>:<model>`. */
function withAgent(agent: string, model: string): string {
  return model.startsWith(`${agent}:`) ? model : `${agent}:${model}`
}
