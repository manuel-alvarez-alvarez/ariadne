/**
 * One task in full, in a side panel over whatever screen it was opened from —
 * the `task inspect` equivalent, plus everything hanging off it: its
 * transition log, its branch diff and the agents that ran it.
 *
 * The tab lives in the URL (like the panel itself) so a link can point at,
 * say, the diff of a task, and a reload stays where the user was. The sessions
 * tab keeps its selection there too, under `?session=` — and a selected
 * session is a drill-down: it takes the panel over, task header and tabs
 * included, with a link back to the task.
 *
 * The breadcrumb to its goal is the task's own `goal_id`, not where the panel
 * was opened from — every task has one, whatever opened this panel — and
 * clicking it replaces this panel with the goal's in the same pane. A subtask
 * has the breadcrumb to its parent in its place.
 *
 * A task with a fan-out step also has the Subtasks tab, and takes a new
 * subtask while it is in progress on that step (`subtasks.ts`).
 */

import { useInfiniteQuery, useQuery } from "@tanstack/react-query"
import { FileDiffIcon, ListPlusIcon, TerminalIcon } from "lucide-react"
import { useRef, useState } from "react"
import { useLocation, useNavigate, useSearchParams } from "react-router-dom"

import { type Host, type TaskDto, taskRow } from "@/api"
import { CopyableId } from "@/components/copyable-id"
import { EmptyState } from "@/components/empty-state"
import { ErrorState, hostTitle, RefreshWarning } from "@/components/error-state"
import { HostLabel } from "@/components/host-label"
import { Markdown } from "@/components/markdown"
import { PaneTabsList } from "@/components/pane-tabs"
import { PanelHeader } from "@/components/panel-header"
import { PanelSheet } from "@/components/panel-sheet"
import { StatusBadge } from "@/components/status-badge"
import { TabCount } from "@/components/tab-count"
import { PaneBody } from "@/components/ui/docked-pane"
import { Skeleton } from "@/components/ui/skeleton"
import { Tabs, TabsContent, TabsTrigger } from "@/components/ui/tabs"
import { When } from "@/components/when"
import { goalQueryOptions } from "@/features/goals/queries"
// Not the barrel: `@/features/sessions` re-exports the sessions table, which
// imports this feature back (see `sessions-list.tsx`).
import { sessionsQueryOptions } from "@/features/sessions/queries"
import { useFocusReturn } from "@/hooks/use-focus-return"
import { usePanelShowsHost } from "@/hooks/use-host-label"
import { copyDiffCommand, openConsole } from "@/lib/clipboard"
import { plural } from "@/lib/format"
import { TAB_ICONS } from "@/lib/tab-icons"
import { paths, taskPanelFrom, usePanelSessionNavigation } from "@/routes/paths"
import { APPROVAL_META, waitsForYou } from "./approval"
import { ApprovalBlock } from "./approval-block"
import { taskListQueryOptions, taskQueryOptions } from "./queries"
import { useSourceHost } from "./source-host"
import { StackedLinks } from "./stacked"
import { StalledBadge } from "./stalled"
import { TASK_STATUS_META } from "./status"
import { stepsNeedGoal, taskSteps } from "./steps"
import { awaitedSubtasks, hasFanOut, type SubtaskPlace, subtaskPlace } from "./subtasks"
import { TaskMenu } from "./task-actions"
import { TaskDiff } from "./task-diff"
import { TaskFacts } from "./task-facts"
import { CreateSubtaskDialog } from "./task-form-dialog"
import { TaskHistory } from "./task-history"
import { TaskSessions, TaskSessionView } from "./task-sessions"
import { TaskSubtasks } from "./task-subtasks"
import { TaskSummary } from "./task-summary"
import { WorkflowSteps } from "./workflow-steps"

// Description leads the strip and is where the panel opens: it is what the
// task *is*, and the first thing to read on a task just landed on. Subtasks is
// only on a task with a fan-out step.
const TABS = ["description", "subtasks", "history", "diff", "sessions"] as const
type Tab = (typeof TABS)[number]

export function TaskPanel({
  host,
  taskId,
  onClose,
}: {
  host: Host
  taskId: string
  onClose: () => void
}) {
  const [search, setSearch] = useSearchParams()
  const { pathname } = useLocation()
  const navigate = useNavigate()
  const task = useQuery(taskQueryOptions(host, taskId))
  const session = search.get("session") ?? undefined
  const selectSession = usePanelSessionNavigation()
  // Going back from a session hands focus to the row that opened it, which the
  // frame cannot do for us — nothing closed. See `useFocusReturn`.
  const panel = useRef<HTMLDivElement>(null)
  useFocusReturn(session ?? null, panel)
  // The counted tab, on the very key its own tab reads, so the number costs
  // nothing beyond the tab itself — and stays live with it, since the
  // dispatcher patches the sessions lists. The filter is the one
  // `TaskSessions` itself passes, or the tab's count and the tab's list would
  // be two cache entries and two requests.
  const sessions = useQuery(sessionsQueryOptions(host, { task: taskId }))
  // The goal's workflow columns, which a stepped task is drawn and named by:
  // the same detail entry the header's breadcrumb reads.
  const goal = useQuery({
    ...goalQueryOptions(host, task.data?.goal_id ?? ""),
    enabled: stepsNeedGoal(task.data),
  })
  const steps = taskSteps(task.data, goal.data)
  const fanOut = task.data !== undefined && hasFanOut(task.data, steps)
  // The counted tab, on the key that the tab itself reads.
  const subtasks = useInfiniteQuery({
    ...taskListQueryOptions(host, { parent: taskId }),
    enabled: fanOut,
  })
  // Where a new subtask goes, while the task takes one. The open form keeps the
  // place that it opened on: the daemon refuses it when the task left the step.
  const place = subtaskPlace(task.data, steps)
  const [newSubtask, setNewSubtask] = useState<SubtaskPlace | null>(null)
  const onNewSubtask = place ? () => setNewSubtask(place) : undefined
  const tab =
    TABS.find((value) => value === search.get("tab") && (value !== "subtasks" || fanOut)) ??
    "description"

  function setTab(next: Tab) {
    const params = new URLSearchParams(search)
    params.set("tab", next)
    setSearch(params, { replace: true })
  }

  return (
    <PanelSheet onClose={onClose} panelRef={panel}>
      {/* A selected session replaces the task view entirely — the panel is
            that session's now, and the way back is the link it carries. It is
            checked before the task query so a link into a session opens on it
            instead of waiting for the task it hangs off. */}
      {session ? (
        <TaskSessionView
          taskId={taskId}
          taskTitle={task.data?.title}
          sessionId={session}
          onSelect={selectSession}
        />
      ) : task.isPending ? (
        <>
          <PanelHeader titleHidden title="Loading task" />
          <PaneBody>
            <Skeleton className="h-7 w-2/3" />
            <Skeleton className="h-28 w-full" />
            <Skeleton className="h-64 w-full" />
          </PaneBody>
        </>
      ) : task.error && !task.data ? (
        <>
          <PanelHeader titleHidden title={`Task ${taskId}`} />
          <PaneBody>
            <ErrorState
              title={hostTitle(`Could not load task ${taskId}`, host, 1)}
              error={task.error}
              onRetry={() => void task.refetch()}
            />
          </PaneBody>
        </>
      ) : (
        <>
          <TaskHeader
            host={host}
            task={task.data}
            onDeleted={onClose}
            onNewSubtask={onNewSubtask}
          />
          {waitsForYou(task.data) ? (
            // Another task starts with an empty note.
            <ApprovalBlock
              key={taskId}
              host={host}
              task={task.data}
              steps={steps}
              onChanges={() => setTab("diff")}
            />
          ) : null}
          <PaneBody>
            {task.error ? (
              <RefreshWarning
                what="this task"
                error={task.error}
                onRetry={() => void task.refetch()}
              />
            ) : null}
            {task.data.host_unreachable ? (
              <p role="status">The worker cannot be reached; progress may be stale.</p>
            ) : null}
            <TaskSummary task={task.data} steps={steps} sessions={sessions.data} />
            <TaskFacts task={task.data} steps={steps} />
            {steps.length > 0 ? <WorkflowSteps task={task.data} steps={steps} /> : null}

            <Tabs value={tab} onValueChange={(value) => setTab(value as Tab)}>
              <PaneTabsList>
                <TabsTrigger
                  value="description"
                  icon={<TAB_ICONS.description />}
                  label="Description"
                />
                {fanOut ? (
                  <TabsTrigger value="subtasks" icon={<TAB_ICONS.tasks />} label="Subtasks">
                    <TabCount count={subtasks.data?.pages.at(-1)?.total} noun="subtask" />
                  </TabsTrigger>
                ) : null}
                <TabsTrigger value="history" icon={<TAB_ICONS.history />} label="History" />
                <TabsTrigger value="diff" icon={<TAB_ICONS.diff />} label="Diff" />
                <TabsTrigger value="sessions" icon={<TAB_ICONS.sessions />} label="Sessions">
                  <TabCount count={sessions.data?.length} noun="session" />
                </TabsTrigger>
              </PaneTabsList>
              <TabsContent value="description" className="pt-3">
                {task.data.description.trim() ? (
                  <Markdown>{task.data.description}</Markdown>
                ) : (
                  <EmptyState emphasis="quiet" title="This task has no description" />
                )}
              </TabsContent>
              {fanOut ? (
                <TabsContent value="subtasks" className="pt-3">
                  <TaskSubtasks host={host} task={task.data} steps={steps} onNew={onNewSubtask} />
                </TabsContent>
              ) : null}
              <TabsContent value="history" className="pt-3">
                <TaskHistory taskId={taskId} steps={steps} />
              </TabsContent>
              <TabsContent value="diff" className="pt-3">
                <TaskDiff taskId={taskId} />
              </TabsContent>
              <TabsContent value="sessions" className="pt-3">
                <TaskSessions task={task.data} steps={steps} onSelect={selectSession} />
              </TabsContent>
            </Tabs>
          </PaneBody>
          {newSubtask ? (
            <CreateSubtaskDialog
              host={host}
              parent={newSubtask}
              open
              onOpenChange={(open) => open || setNewSubtask(null)}
              // The panel of the new subtask takes the place of this one in
              // the pane, as a subtask picked in the list does.
              onCreated={(subtask) =>
                void navigate(taskPanelFrom(pathname, search, subtask.id, host), { replace: true })
              }
            />
          ) : null}
        </>
      )}
    </PanelSheet>
  )
}

/**
 * The task's header: the breadcrumb back to its goal, the title and its
 * actions, and the dense line of its status, id and when it last moved.
 *
 * The breadcrumb is the task's own `goal_id`, not where the panel was opened
 * from — a task with a goal has one, whatever opened this panel — and clicking it
 * replaces this panel with the goal's in the same pane. The breadcrumb of a
 * subtask names its parent alone, and opens the panel of the parent in the
 * place of this one. It is a Skeleton, and no button, while the parent loads.
 */
function TaskHeader({
  host,
  task,
  onDeleted,
  onNewSubtask,
}: {
  host: Host
  task: TaskDto
  onDeleted: () => void
  /** Opens the form of a new subtask. Absent while the task takes none. */
  onNewSubtask?: () => void
}) {
  const goal = useQuery({
    ...goalQueryOptions(host, task.goal_id ?? ""),
    enabled: !task.execution_context && !!task.goal_id,
  })
  const goalId = task.goal_id
  const parentId = task.parent_id
  const parent = useQuery({ ...taskQueryOptions(host, parentId ?? ""), enabled: !!parentId })
  const [search] = useSearchParams()
  const { pathname } = useLocation()
  const { host: sourceHost, isPending: sourcePending } = useSourceHost(
    task.execution_context?.source_goal?.daemon_id,
  )
  const { host: executionHost, isPending: executionPending } = useSourceHost(
    task.execution_context?.execution_owner,
  )
  const navigate = useNavigate()
  const status = TASK_STATUS_META[task.status]
  const showHost = usePanelShowsHost()
  const awaited = awaitedSubtasks(task)
  return (
    <PanelHeader
      breadcrumb={
        parentId
          ? {
              label:
                parent.data?.title ??
                (parent.isPending ? (
                  <Skeleton aria-label="Loading parent" className="h-3 w-24" />
                ) : (
                  "Parent task"
                )),
              // Replaces rather than pushes: the panel of the parent takes the
              // place of this one in the pane.
              onClick: parent.isPending
                ? undefined
                : () =>
                    navigate(taskPanelFrom(pathname, search, parentId, host), { replace: true }),
            }
          : !goalId || (task.execution_context?.source_goal && !sourceHost)
            ? undefined
            : {
                label:
                  !task.execution_context && goal.isPending ? (
                    <Skeleton aria-label="Loading goal" className="h-3 w-24" />
                  ) : (
                    (task.execution_context?.source_goal?.title ?? goal.data?.title ?? "Goal")
                  ),
                // Replaces rather than pushes: the goal panel takes this one's place
                // in the pane, not a step stacked over it.
                onClick: () => navigate(paths.goal(goalId, sourceHost ?? host), { replace: true }),
              }
      }
      title={task.title}
      actions={
        <TaskMenu
          host={host}
          task={taskRow(task)}
          variant="outline"
          onDeleted={onDeleted}
          leading={[
            {
              label: "Open console",
              icon: <TerminalIcon />,
              onSelect: () => void openConsole(task.id, host),
            },
            {
              label: "Copy diff command",
              icon: <FileDiffIcon />,
              onSelect: () => void copyDiffCommand(task.id, host),
            },
            ...(onNewSubtask
              ? [{ label: "New subtask", icon: <ListPlusIcon />, onSelect: onNewSubtask }]
              : []),
          ]}
        />
      }
      status={
        <>
          {waitsForYou(task) ? (
            <StatusBadge
              label={`${status.label} · ${APPROVAL_META.label.toLowerCase()}`}
              tone={APPROVAL_META.badge}
              hint={APPROVAL_META.hint}
            />
          ) : awaited !== null ? (
            <StatusBadge
              label={`${status.label} · waits for ${plural(awaited, "subtask")}`}
              tone={status.badge}
              hint="The agent passed the step. The task waits there for its subtasks."
            />
          ) : (
            <StatusBadge label={status.label} tone={status.badge} hint={status.hint} />
          )}
          {task.execution_context?.source_goal && sourcePending ? (
            <Skeleton aria-label="Loading source" className="h-3 w-24" />
          ) : task.execution_context?.source_goal && !sourceHost ? (
            <span>
              {task.execution_context.source_goal?.title} (source{" "}
              {task.execution_context.source_goal?.daemon_id} unavailable)
            </span>
          ) : null}
          {task.stalled && <StalledBadge />}
          <StackedLinks host={host} task={task} />
          {showHost ? <HostLabel host={host} /> : null}
          {task.execution_context ? (
            executionPending ? (
              <Skeleton aria-label="Loading worker" className="h-3 w-24" />
            ) : executionHost ? (
              <HostLabel host={executionHost} />
            ) : (
              <span>Unconfigured worker</span>
            )
          ) : task.host && task.host !== "local" ? (
            <HostLabel host={task.host} />
          ) : null}
        </>
      }
      id={<CopyableId value={task.id} label="task id" />}
      stamps={
        <>
          <span>created</span>
          <When at={task.created_at} label="created" />
          <span aria-hidden="true">·</span>
          <span>updated</span>
          <When at={task.updated_at} label="updated" />
        </>
      }
    />
  )
}
