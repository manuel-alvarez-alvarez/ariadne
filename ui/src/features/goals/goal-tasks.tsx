/**
 * The goal's own tasks, inside its panel.
 *
 * They are on the board too — but the board is behind the panel that covers
 * it, so a goal that is open has to be able to show what it is made of. The
 * cards are the board's own {@link TaskCard}, which links a task into the
 * panel that opens on top of this one, so opening one from here is the same
 * gesture as opening it from a lane.
 *
 * The list is one query with the rest of the tasks screens
 * (`GET /v1/tasks?goal=`), a page at a time, which the SSE dispatcher keeps
 * current, so a status changes here on its own.
 */

import { useInfiniteQuery } from "@tanstack/react-query"
import { PlusIcon } from "lucide-react"
import { useMemo } from "react"

import { type Host, taskRows, type WorkflowStepDto } from "@/api"
import { EmptyState } from "@/components/empty-state"
import { ErrorState, RefreshWarning } from "@/components/error-state"
import { IconButton } from "@/components/icon-button"
import { Skeleton } from "@/components/ui/skeleton"
import { MoreTasks } from "@/features/tasks/more-tasks"
import { taskListQueryOptions } from "@/features/tasks/queries"
import { compareByAttention } from "@/features/tasks/status"
import { TaskCard } from "@/features/tasks/task-card"

import { NO_BOARD_ATTENTION, useBoardAttention } from "./attention"

export function GoalTasks({
  host,
  goalId,
  steps,
  onNewTask,
}: {
  host: Host
  goalId: string
  /** The goal's workflow columns, which every card draws its step track from. */
  steps: WorkflowStepDto[]
  /** Opens the create-task dialog; absent when the goal no longer takes one. */
  onNewTask?: () => void
}) {
  const tasks = useInfiniteQuery(taskListQueryOptions(host, { goal: goalId }))
  // The board's own badges, from the board's own sessions query: a card in the
  // panel says the same thing about a blocked agent as the card in the lane
  // behind it.
  const hosts = useMemo(() => [host], [host])
  const attention = useBoardAttention(hosts).get(host) ?? NO_BOARD_ATTENTION
  // What needs a person comes first: the panel is a small window, and the task
  // that is stuck should not be the one below the fold.
  const ordered = useMemo(() => taskRows(tasks.data).sort(compareByAttention), [tasks.data])

  const stale = tasks.error && tasks.data !== undefined
  if (tasks.error && !stale) {
    return (
      <ErrorState
        showIcon
        title="Could not load tasks"
        error={tasks.error}
        onRetry={() => void tasks.refetch()}
      />
    )
  }

  if (tasks.isPending) {
    return (
      <div className="flex flex-col gap-2">
        {[0, 1, 2].map((row) => (
          <Skeleton key={row} className="h-14 w-full" />
        ))}
      </div>
    )
  }

  if (ordered.length === 0) {
    return (
      <div className="flex flex-col gap-2">
        {stale ? (
          <RefreshWarning what="tasks" error={tasks.error} onRetry={() => void tasks.refetch()} />
        ) : null}
        <EmptyState
          emphasis="quiet"
          title="No tasks yet"
          action={
            onNewTask ? (
              <IconButton icon={<PlusIcon />} label="New task" onClick={onNewTask} />
            ) : undefined
          }
        />
      </div>
    )
  }

  return (
    <div className="flex flex-col gap-2">
      {stale ? (
        <RefreshWarning what="tasks" error={tasks.error} onRetry={() => void tasks.refetch()} />
      ) : null}
      <ul className="flex flex-col gap-2">
        {ordered.map((task) => (
          <li key={task.id}>
            <TaskCard
              host={host}
              task={task}
              steps={steps}
              attention={attention.byTask.get(task.id)}
              lastActivityAt={attention.lastActivity.get(task.id)}
            />
          </li>
        ))}
      </ul>
      <MoreTasks
        lists={{
          ...tasks,
          pages: tasks.data.pages.length,
          fetchNextPage: () => void tasks.fetchNextPage(),
        }}
      />
    </div>
  )
}
