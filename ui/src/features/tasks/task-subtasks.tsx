/**
 * The subtasks of a task, inside its panel: one {@link TaskCard} for each, in
 * the order of their creation. A card links its subtask into the pane, where
 * its panel takes the place of this one, with a breadcrumb back.
 *
 * The list is one query with the rest of the task lists
 * (`GET /v1/tasks?parent=`), a page at a time, which the SSE dispatcher keeps
 * current. The daemon gives the newest subtask first, so a next page holds the
 * older ones, and they go before the loaded ones.
 */

import { useInfiniteQuery } from "@tanstack/react-query"
import { PlusIcon } from "lucide-react"
import { useMemo } from "react"

import { type Host, type TaskDto, taskRows, type WorkflowStepDto } from "@/api"
import { EmptyState } from "@/components/empty-state"
import { ErrorState, RefreshWarning } from "@/components/error-state"
import { IconButton } from "@/components/icon-button"
import { MoreRows } from "@/components/more-rows"
import { Skeleton } from "@/components/ui/skeleton"
import { useBoardAttention } from "@/features/board/attention"
import { taskListQueryOptions } from "./queries"
import { findStep } from "./steps"
import { subflowSteps } from "./subtasks"
import { TaskCard } from "./task-card"

export function TaskSubtasks({
  host,
  task,
  steps,
  onNew,
}: {
  host: Host
  task: TaskDto
  /** The steps of the task: a fan-out step of them has the steps of its subtasks. */
  steps: readonly WorkflowStepDto[]
  /** Opens the form of a new subtask. Absent while the task takes none. */
  onNew?: () => void
}) {
  const subtasks = useInfiniteQuery(taskListQueryOptions(host, { parent: task.id }))
  const hosts = useMemo(() => [host], [host])
  const attention = useBoardAttention(hosts).get(host)
  const ordered = useMemo(() => taskRows(subtasks.data).reverse(), [subtasks.data])

  const stale = subtasks.error && subtasks.data !== undefined
  if (subtasks.error && !stale) {
    return (
      <ErrorState
        showIcon
        title="Could not load subtasks"
        error={subtasks.error}
        onRetry={() => void subtasks.refetch()}
      />
    )
  }

  if (subtasks.isPending) {
    return (
      <div className="flex flex-col gap-2">
        {[0, 1, 2].map((row) => (
          <Skeleton key={row} className="h-14 w-full" />
        ))}
      </div>
    )
  }

  const warning = stale ? (
    <RefreshWarning
      what="subtasks"
      error={subtasks.error}
      onRetry={() => void subtasks.refetch()}
    />
  ) : null

  if (ordered.length === 0) {
    return (
      <div className="flex flex-col gap-2">
        {warning}
        <EmptyState
          emphasis="quiet"
          title="No subtasks yet"
          action={
            onNew ? (
              <IconButton icon={<PlusIcon />} label="New subtask" onClick={onNew} />
            ) : undefined
          }
        />
      </div>
    )
  }

  return (
    <div className="flex flex-col gap-2">
      {warning}
      <ul aria-label="Subtasks" className="flex flex-col gap-2">
        {ordered.map((subtask) => (
          <li key={subtask.id}>
            <TaskCard
              host={host}
              task={subtask}
              attention={attention?.byTask.get(subtask.id)}
              // A row of a daemon that gives no steps has those of its fan-out step.
              steps={
                subtask.steps ??
                subflowSteps(findStep(steps, subtask.parent_step) ?? { subflow: null })
              }
            />
          </li>
        ))}
      </ul>
      <MoreRows
        lists={{
          ...subtasks,
          pages: subtasks.data.pages.length,
          fetchNextPage: () => void subtasks.fetchNextPage(),
        }}
        what="subtasks"
      />
    </div>
  )
}
