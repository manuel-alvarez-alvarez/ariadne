/**
 * The agents that worked this task — the `session ls --task` equivalent, in
 * the task's own panel: the sessions table filtered to this task, and the
 * session that was picked from it, in full.
 *
 * Just the table: what the task has spent is the figure in its facts, and the
 * split by who spent it is the hint behind that figure (see
 * {@link import("@/components/token-figure").TokenFigure}). Every row here
 * carries its own session's figure besides.
 *
 * Picking one is drilling into it: {@link TaskSessionView} takes over the whole
 * panel (see `task-panel.tsx`), header and tabs included, with a link back to
 * the task. Both pieces are the sessions feature's own components, so a session
 * shown here is the same one the rest of the app shows, console and actions
 * included.
 *
 * The selection lives in the URL (`?session=`), like the tab itself: a link
 * can point at one agent's console inside a task, and the panel closing takes
 * it away again (see `detail-panels.tsx`).
 *
 * The console only exists while a session is the selected one — going back to
 * the list unmounts it, which drops its stream. That is the default and it
 * is kept: the stream opens on the transcript's newest page, so coming back costs a
 * reconnect and shows the same thing, where keeping it mounted would hold a
 * stream open for a session nobody is looking at.
 */

import { useQueries, useQuery } from "@tanstack/react-query"
import type { ReactNode } from "react"
import { Link } from "react-router-dom"

import type { Host, SessionDto, TaskDto, WorkflowStepDto } from "@/api"
import { ErrorState } from "@/components/error-state"
import { PanelHeader } from "@/components/panel-header"
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert"
import { PaneBody } from "@/components/ui/docked-pane"
import { Skeleton } from "@/components/ui/skeleton"
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip"
import { goalQueryOptions } from "@/features/goals/queries"
import { sessionQueryOptions } from "@/features/sessions/queries"
import { SessionDetailView, SessionPanelHeader } from "@/features/sessions/session-detail-view"
import { SessionsList } from "@/features/sessions/sessions-list"
import { shortId } from "@/lib/format"
import { usePanelHost, usePanelSessionTo } from "@/routes/paths"

import { taskQueryOptions } from "./queries"
import { stepsNeedGoal, taskSteps } from "./steps"

export function TaskSessions({
  task,
  steps,
  onSelect,
}: {
  task: TaskDto
  /** The goal's workflow columns, which name a session's step by title. */
  steps: WorkflowStepDto[]
  /** Selects a session, which opens it over the whole panel. */
  onSelect: (sessionId: string) => void
}) {
  const host = usePanelHost()
  // The selected row marks itself: `SessionsList` reads the same `?session=`
  // this panel drives, so nothing has to be threaded through the panel.
  return (
    <SessionsList
      host={host}
      filters={{ task: task.id }}
      sessionStep={(session) => sessionStepTitle(task, steps, session)}
      onSelect={(session) => onSelect(session.id)}
    />
  )
}

/**
 * The title of the workflow step a session's agent works, found through the
 * task's own `agents` rather than a daemon call: a session names the agent
 * it runs by id (`task_agent_id`), an agent names its column by id (`step`),
 * and the goal's workflow names that column's title.
 *
 * A session with no staffed agent — an orchestrator —
 * has no `task_agent_id`, and so no step. A step id the workflow no longer
 * carries (an edited workflow, or a stale agent) falls back to the id itself
 * rather than showing nothing for a session that plainly has a step.
 */
function sessionStepTitle(
  task: TaskDto,
  steps: WorkflowStepDto[],
  session: SessionDto,
): string | undefined {
  const agent = task.agents.find((candidate) => candidate.id === session.task_agent_id)
  if (!agent) return undefined
  return steps.find((step) => step.id === agent.step)?.title ?? agent.step
}

/**
 * What a sessions table outside the task panel names the step of a row by:
 * the same title as {@link TaskSessions}, for the sessions of `tasks`, each
 * read on its own host. A Skeleton stands in while the task or its goal
 * loads, and the session's own step id where the task cannot be read.
 */
export function useSessionStepTitles(
  tasks: readonly { host: Host; taskId: string }[],
): (session: SessionDto, host: Host) => ReactNode {
  const reads = useQueries({
    queries: tasks.map(({ host, taskId }) => taskQueryOptions(host, taskId)),
  })
  const goals = useQueries({
    queries: tasks.map(({ host }, index) => {
      const task = reads[index]?.data
      return {
        ...goalQueryOptions(host, task?.goal_id ?? ""),
        enabled: stepsNeedGoal(task),
      }
    }),
  })
  return (session, host) => {
    const index = tasks.findIndex((task) => task.host === host && task.taskId === session.task_id)
    const task = reads[index]
    const goal = goals[index]
    if (task?.isPending || (stepsNeedGoal(task?.data) && goal?.isPending)) {
      return <Skeleton aria-label="Loading step" className="h-4 w-16" />
    }
    if (!task?.data) return session.step
    return sessionStepTitle(task.data, taskSteps(task.data, goal?.data), session)
  }
}

/**
 * The selected session as the panel's whole body, fetched by id rather than
 * taken from the row that was clicked: the id can also come straight from a
 * link, and then there is no row — and there may be no such session at all,
 * which is an empty state and not a broken panel.
 */
export function TaskSessionView({
  taskId,
  taskTitle,
  sessionId,
  onSelect,
}: {
  taskId: string
  /** The task's own name, when it is already loaded, for the way back. */
  taskTitle?: string
  sessionId: string
  /** Selects another session, or goes back to the task with `null`. */
  onSelect: (sessionId: string | null) => void
}) {
  const host = usePanelHost()
  const session = useQuery(sessionQueryOptions(host, sessionId))
  // `GET /v1/sessions/{id}` is not scoped to a task, so a link can hand this
  // panel a session of some *other* task (or a goal's orchestrator session, which
  // is nobody's task). It is not one of this task's, and the panel would
  // present it as if it were — with kill and resume on it.
  const foreign = session.data !== undefined && session.data.task_id !== taskId
  const breadcrumb = {
    label: taskTitle ?? `task ${shortId(taskId)}`,
    // The way back to the task: replaces rather than pushes, same as every
    // other navigation inside a panel.
    onClick: () => onSelect(null),
  }

  return (
    <>
      {session.data && !foreign ? (
        <SessionPanelHeader
          host={host}
          session={session.data}
          breadcrumb={breadcrumb}
          // A resume hands back the session to attach to; the panel follows it.
          onResumed={(revived) => onSelect(revived.id)}
          onSwitched={(successor) => onSelect(successor.id)}
        />
      ) : (
        <PanelHeader breadcrumb={breadcrumb} title={`Session ${shortId(sessionId)}`} />
      )}

      <PaneBody>
        {session.isPending ? (
          <div className="space-y-3">
            <Skeleton className="h-8 w-64" />
            <Skeleton className="h-32 w-full" />
            <Skeleton className="h-72 w-full" />
          </div>
        ) : session.error ? (
          <ErrorState
            title={`Could not load session ${shortId(sessionId)}`}
            error={session.error}
            onRetry={() => void session.refetch()}
          />
        ) : foreign ? (
          <Alert variant="destructive">
            <AlertTitle>Not a session of this task</AlertTitle>
            <AlertDescription>
              Session {shortId(sessionId)} belongs to another task, so it is not shown here.
            </AlertDescription>
          </Alert>
        ) : (
          <SessionDetailView
            host={host}
            session={session.data}
            context="task"
            onResumed={(revived) => onSelect(revived.id)}
            onSwitched={(successor) => onSelect(successor.id)}
          />
        )}
      </PaneBody>
    </>
  )
}

/**
 * A session id mentioned elsewhere in the panel — who sent a message — as a
 * way into the view above.
 *
 * It replaces, like the rest of the navigation inside a panel: where the user
 * is within the panel is not a step of its own, and closing the panel has to
 * close it rather than step back out of the session.
 */
export function SessionLink({
  sessionId,
  to: target,
}: {
  sessionId: string
  /**
   * Where the link goes, for a place outside the panel: the board's task cards.
   * It carries its own `replace`, set where a panel is already open.
   */
  to?: { pathname?: string; search: string; replace?: boolean }
}) {
  const inPanel = usePanelSessionTo(sessionId)
  const to: { pathname?: string; search: string } = target ?? inPanel
  const replace = target ? target.replace : true
  return (
    // The short id is what fits in a sentence; the whole one is the hint, and
    // a hint in this app is a tooltip rather than a mouse-only `title=`.
    <Tooltip>
      <TooltipTrigger
        render={
          <Link
            to={{ pathname: to.pathname, search: to.search }}
            replace={replace}
            className="font-mono text-muted-foreground underline-offset-3 hover:text-foreground hover:underline"
          />
        }
      >
        session {shortId(sessionId)}
      </TooltipTrigger>
      <TooltipContent className="font-mono">{sessionId}</TooltipContent>
    </Tooltip>
  )
}
