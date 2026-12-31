/**
 * One goal in a side panel over the goals board: what it is, what it is
 * allowed to do, its tasks and the sessions it has run. `ariadne goal
 * inspect`.
 *
 * Everything reads the query cache, which the SSE dispatcher patches, so a
 * status change made from the CLI or by the daemon lands here on its own.
 *
 * The tab lives in the URL (like the panel itself), so a link can point at,
 * say, a session of a goal, and a reload stays where the user was. A session
 * (`?session=`) is a drill-down: it takes the panel over, goal header and tabs
 * included, with a link back to the goal.
 *
 * A task opened from here replaces this panel in the pane — see
 * `task-card.tsx` and `task-panel.tsx`'s breadcrumb for the way back.
 */

import { useInfiniteQuery, useQuery } from "@tanstack/react-query"
import { useRef, useState } from "react"
import { useLocation, useNavigate, useSearchParams } from "react-router-dom"

import { ApiError, type GoalDto, type Host } from "@/api"
import { CopyableId, CopyableIdMenu } from "@/components/copyable-id"
import { EmptyState } from "@/components/empty-state"
import { ErrorState, hostTitle, RefreshWarning } from "@/components/error-state"
import { FACT_LINK, Fact, FactList } from "@/components/fact-list"
import { BranchValue } from "@/components/git-value"
import { HostLabel } from "@/components/host-label"
import { Markdown } from "@/components/markdown"
import { PaneTabsList } from "@/components/pane-tabs"
import { PanelHeader } from "@/components/panel-header"
import { PanelSheet } from "@/components/panel-sheet"
import { StatusBadge } from "@/components/status-badge"
import { TabCount } from "@/components/tab-count"
import { goalUsageRows, TokenFigure } from "@/components/token-figure"
import { PaneBody } from "@/components/ui/docked-pane"
import { Skeleton } from "@/components/ui/skeleton"
import { Tabs, TabsContent, TabsTrigger } from "@/components/ui/tabs"
import { When } from "@/components/when"
import { ModelPin } from "@/features/models/model-pin"
import { pinLabel } from "@/features/models/model-ref"
import { sessionsQueryOptions } from "@/features/sessions/queries"
import { useWebConsole } from "@/features/sessions/web-console"
import { taskListQueryOptions } from "@/features/tasks/queries"
import { stepTitle } from "@/features/tasks/steps"
import { CreateTaskDialog } from "@/features/tasks/task-form-dialog"
import { useFocusReturn } from "@/hooks/use-focus-return"
import { usePanelShowsHost } from "@/hooks/use-host-label"
import { goalMenuEntries } from "@/lib/clipboard"
import { folderName } from "@/lib/format"
import { TAB_ICONS } from "@/lib/tab-icons"
import { paths, taskPanelFrom, usePanelSessionNavigation } from "@/routes/paths"
import { GoalActions } from "./goal-actions"
import { GoalSessions, GoalSessionView } from "./goal-sessions"
import { GoalTasks } from "./goal-tasks"
import { PlanningGuide } from "./planning-guide"
import { goalQueryOptions } from "./queries"
import { GOAL_STATUS_META } from "./status"

// Description leads the strip — it is what the goal *is* — but the panel opens
// on the tasks, which is what the goal comes down to, whatever its status.
const TABS = ["description", "tasks", "sessions"] as const
type Tab = (typeof TABS)[number]

/** Where the panel opens when the URL does not say: the tasks, always. */
const DEFAULT_TAB: Tab = "tasks"

export function GoalPanel({
  host,
  goalId,
  onClose,
}: {
  /** The host the goal lives on: its tasks and its agents run there too. */
  host: Host
  goalId: string
  onClose: () => void
}) {
  const goal = useQuery(goalQueryOptions(host, goalId))
  const error = ApiError.is(goal.error) ? goal.error : null
  const [search] = useSearchParams()
  const selectSession = usePanelSessionNavigation()
  const sessionId = search.get("session")
  // Going back from a session hands focus to the row that opened it, which the
  // frame cannot do for us — nothing closed. See `useFocusReturn`.
  const panel = useRef<HTMLDivElement>(null)
  useFocusReturn(sessionId, panel)

  // A selected session replaces the goal view entirely — the panel is that
  // session's now, and the way back is the link it carries. It is checked
  // before the goal query so a link into a session opens on it instead of
  // waiting for the goal it hangs off.
  if (sessionId) {
    return (
      <PanelSheet onClose={onClose} panelRef={panel}>
        <GoalSessionView
          host={host}
          goalId={goalId}
          goalTitle={goal.data?.title}
          sessionId={sessionId}
          onSelect={selectSession}
        />
      </PanelSheet>
    )
  }

  return (
    <PanelSheet onClose={onClose} panelRef={panel}>
      {goal.data ? (
        <GoalView
          host={host}
          goal={goal.data}
          error={error}
          onRetry={() => void goal.refetch()}
          onSelectSession={(id) => selectSession(id)}
          onOpenPlan={(id) => selectSession(id, "plan")}
          onDeleted={onClose}
        />
      ) : (
        <>
          <PanelHeader titleHidden title={error ? `Goal ${goalId}` : "Loading goal"} />
          <PaneBody>
            {error ? (
              <ErrorState
                showIcon
                title={hostTitle(
                  error.status === 404 ? "No such goal" : "Could not load goal",
                  host,
                  1,
                )}
                error={error}
                // A goal that does not exist will not start existing on a retry.
                onRetry={error.status === 404 ? undefined : () => void goal.refetch()}
              />
            ) : (
              <>
                <Skeleton className="h-7 w-2/3" />
                <Skeleton className="h-40 w-full" />
              </>
            )}
          </PaneBody>
        </>
      )}
    </PanelSheet>
  )
}

function GoalView({
  host,
  goal,
  error,
  onRetry,
  onSelectSession,
  onOpenPlan,
  onDeleted,
}: {
  host: Host
  goal: GoalDto
  /** A refetch that failed with this goal already cached; the stale data below is still shown. */
  error: ApiError | null
  onRetry: () => void
  /** Opens a session over the whole panel; owned by {@link GoalPanel}. */
  onSelectSession: (sessionId: string) => void
  /** Opens the orchestrator's session the same way, on its plan document. */
  onOpenPlan: (sessionId: string) => void
  /** Closes the panel once the goal it is showing has been deleted. */
  onDeleted: () => void
}) {
  const [search, setSearch] = useSearchParams()
  const { pathname } = useLocation()
  const navigate = useNavigate()
  const [newTaskOpen, setNewTaskOpen] = useState(false)
  const webConsole = useWebConsole({ kind: "goal", id: goal.id }, host)
  const tab = TABS.find((value) => value === search.get("tab")) ?? DEFAULT_TAB
  // The two counted tabs, on the very keys their own tabs read, so the numbers
  // cost nothing beyond the first tab that is opened — and stay live with it,
  // since the dispatcher invalidates both lists.
  const tasks = useInfiniteQuery(taskListQueryOptions(host, { goal: goal.id }))
  const sessions = useQuery(sessionsQueryOptions(host, { goal: goal.id, seat: "orchestrator" }))

  function setTab(next: Tab) {
    const params = new URLSearchParams(search)
    params.set("tab", next)
    setSearch(params, { replace: true })
  }

  // Only an active goal takes a task. In planning the plan document holds the
  // tasks, and the daemon refuses one from here. On a terminal goal a task
  // would only ever sit in pending.
  const canCreateTask = goal.status === "active"
  const showHost = usePanelShowsHost()

  return (
    <>
      <PanelHeader
        title={goal.title}
        actions={
          // Deleting takes the goal out from under this panel, so the panel's
          // own close is what the action ends on.
          <GoalActions
            host={host}
            goal={goal}
            onNewTask={canCreateTask ? () => setNewTaskOpen(true) : undefined}
            onDeleted={onDeleted}
          />
        }
        status={
          <>
            <StatusBadge
              box="badge"
              label={GOAL_STATUS_META[goal.status].label}
              tone={GOAL_STATUS_META[goal.status].badge}
            />
            {showHost ? <HostLabel host={host} /> : null}
          </>
        }
        id={
          <CopyableIdMenu
            value={goal.id}
            label="goal id"
            entries={goalMenuEntries(goal.id, host, webConsole)}
          />
        }
        stamps={
          <>
            <span>created</span>
            <When at={goal.created_at} label="created" />
            <span aria-hidden="true">·</span>
            <span>updated</span>
            <When at={goal.updated_at} label="updated" />
          </>
        }
      />

      <PaneBody>
        {/* A refetch can fail with the goal already cached — the dashboard
            keeps polling it — and the stale data is still worth showing, with
            one notice above it rather than losing the panel to the error. */}
        {error ? <RefreshWarning what="this goal" error={error} onRetry={onRetry} /> : null}

        <GoalMetadata goal={goal} />

        {goal.status === "planning" && goal.orchestrated ? (
          <PlanningGuide
            host={host}
            goal={goal}
            onOpenConversation={onSelectSession}
            onOpenPlan={onOpenPlan}
          />
        ) : null}

        <Tabs value={tab} onValueChange={(value) => setTab(value as Tab)}>
          <PaneTabsList>
            <TabsTrigger value="description" icon={<TAB_ICONS.description />} label="Description" />
            <TabsTrigger value="tasks" icon={<TAB_ICONS.tasks />} label="Tasks">
              <TabCount count={tasks.data?.pages.at(-1)?.total} noun="task" />
            </TabsTrigger>
            {/* The goal's own sessions: its orchestrator, once per resume or
              restart. The sessions its tasks have run are each task panel's,
              which is why the count here is a small number. */}
            <TabsTrigger value="sessions" icon={<TAB_ICONS.sessions />} label="Sessions">
              <TabCount count={sessions.data?.length} noun="session" />
            </TabsTrigger>
          </PaneTabsList>
          <TabsContent value="description" className="pt-3">
            {goal.description.trim() ? (
              <Markdown>{goal.description}</Markdown>
            ) : (
              <EmptyState emphasis="quiet" title="This goal has no description" />
            )}
          </TabsContent>
          <TabsContent value="tasks" className="pt-3">
            <GoalTasks
              host={host}
              goalId={goal.id}
              steps={goal.steps}
              onNewTask={canCreateTask ? () => setNewTaskOpen(true) : undefined}
            />
          </TabsContent>
          <TabsContent value="sessions" className="pt-3">
            <GoalSessions host={host} goalId={goal.id} onSelect={onSelectSession} />
          </TabsContent>
        </Tabs>
      </PaneBody>

      {/* Only for a goal that takes a task from here (`canCreateTask`). */}
      <CreateTaskDialog
        host={host}
        goal={goal}
        open={canCreateTask && newTaskOpen}
        onOpenChange={setNewTaskOpen}
        // Opening the new task's panel is the same gesture as opening it from
        // a lane: `?task=` replaces this goal's panel (see `detail-panels.tsx`).
        // Replaced rather than pushed — the task's panel takes this goal's
        // place in the pane, not a step stacked over it.
        onCreated={(task) =>
          void navigate(taskPanelFrom(pathname, search, task.id, host), { replace: true })
        }
      />
    </>
  )
}

/**
 * What the goal is allowed to do and what it has cost. The stamps that say when
 * are on the meta line above this, beside the id, rather than a fact apiece
 * down here.
 */
function GoalMetadata({ goal }: { goal: GoalDto }) {
  return (
    <FactList>
      {/* The goal's pin: what its orchestrator runs on, frozen when the goal
          was created. */}
      {goal.orchestrated ? (
        <Fact label="Orchestrator" text={pinLabel(goal.model, goal.effort)}>
          <ModelPin model={goal.model} effort={goal.effort} mode="line" />
        </Fact>
      ) : null}
      <Fact label="Tokens">
        {/* Every session of the goal, its orchestrator's included, with the hint
            breaking the same total down by the seat that spent it. */}
        <TokenFigure
          usage={goal.usage.total}
          rows={goalUsageRows(goal.usage, (step) => stepTitle(goal.steps, step))}
        />
      </Fact>
      {goal.issue_url ? (
        <Fact label="Issue">
          <a
            href={goal.issue_url}
            target="_blank"
            rel="noreferrer"
            title={goal.issue_url}
            className={FACT_LINK}
          >
            {issueText(goal.issue_url)}
          </a>
        </Fact>
      ) : null}
      {goal.repos.length > 0 ? (
        <Fact label="Repositories" wide>
          {/* Named by its folder: the copy button and the tooltip hold the full
              path. The base branch is beside it. */}
          <ul className="flex flex-col gap-1">
            {goal.repos.map((repo) => (
              <li key={repo.id} className="flex min-w-0 flex-wrap items-center gap-x-3">
                <CopyableId
                  value={repo.path}
                  display={folderName}
                  label="repository path"
                  to={paths.repositories()}
                />
                <BranchValue branch={repo.base_branch} label="base branch" />
              </li>
            ))}
          </ul>
        </Fact>
      ) : null}
    </FactList>
  )
}

/** The short text of a forge's issue link: `#12`, or `Issue` where the URL names no number. */
function issueText(url: string): string {
  const number = /\/issues\/(\d+)(?:[/?#]|$)/.exec(url)?.[1]
  return number ? `#${number}` : "Issue"
}
