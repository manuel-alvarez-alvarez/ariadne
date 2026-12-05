/**
 * Every daemon call the task screens make.
 *
 * Reads are `queryOptions` so a screen and its children can share one key, and
 * writes are hooks that patch/invalidate the same keys the event dispatcher
 * uses — the stream will say the same thing a moment later, but an action
 * should not look like it did nothing until then.
 */

import { queryOptions, useMutation, useQueryClient } from "@tanstack/react-query"
import type { Client } from "openapi-fetch"

import {
  api,
  type CreateStandaloneTaskRequest,
  type CreateTaskRequest,
  cacheRow,
  type Host,
  LOCAL_HOST,
  qk,
  type TaskDto,
  type TaskStatus,
  type UpdateTaskRequest,
  unwrap,
  useRowAction,
} from "@/api"

/** The filters `GET /v1/tasks` actually supports. */
interface TaskListFilters {
  goal?: string
  status?: TaskStatus
}

export function taskListQueryOptions(host: Host, filters: TaskListFilters = {}) {
  return queryOptions({
    queryKey: qk.tasks.list(host, filters),
    queryFn: () =>
      unwrap(
        api(host).GET("/v1/tasks", {
          params: { query: { goal: filters.goal, status: filters.status } },
        }),
      ),
  })
}

export function taskQueryOptions(host: Host, taskId: string) {
  return queryOptions({
    queryKey: qk.tasks.detail(host, taskId),
    queryFn: () => unwrap(api(host).GET("/v1/tasks/{id}", { params: { path: { id: taskId } } })),
  })
}

export function taskTransitionsQueryOptions(host: Host, taskId: string) {
  return queryOptions({
    queryKey: qk.tasks.transitions(host, taskId),
    queryFn: () =>
      unwrap(api(host).GET("/v1/tasks/{id}/transitions", { params: { path: { id: taskId } } })),
  })
}

/**
 * The branch diff, as `git diff base...branch` prints it.
 *
 * `text/plain`, so the client is told not to parse it as JSON; an empty diff
 * comes back with no body at all, hence the `?? ""`. It is refetched on
 * `task_branch_updated`, the daemon's word that a commit landed on the branch,
 * and on the transition that lands the task — so it follows the app's default
 * staleness like every other read, with no refresh of its own.
 */
export function taskDiffQueryOptions(host: Host, taskId: string) {
  return queryOptions({
    queryKey: qk.tasks.diff(host, taskId),
    queryFn: async () =>
      (await unwrap(
        api(host).GET("/v1/tasks/{id}/diff", {
          params: { path: { id: taskId } },
          parseAs: "text",
        }),
      )) ?? "",
  })
}

/**
 * `POST /v1/goals/{goal_id}/tasks` — the create-task form's submit.
 *
 * The daemon owns the validation (profile roles, repo membership, dep cycles,
 * dep cycles), so a failure surfaces as the `ApiError` the form renders. On
 * success the new task is cached and the lists refetched — the `task_created`
 * event will say the same thing, but the stream may be down.
 */
export function useCreateTask(host: Host, goalId: string) {
  const queryClient = useQueryClient()
  return useMutation({
    mutationFn: (body: CreateTaskRequest) =>
      unwrap(
        api(host).POST("/v1/goals/{goal_id}/tasks", {
          params: { path: { goal_id: goalId } },
          body,
        }),
      ),
    onSuccess: (task) => cacheRow(queryClient, qk.tasks, host, task),
  })
}

/**
 * `POST /v1/tasks` — a task with no goal. The local daemon takes it, runs it
 * on the `host` the body names, and owns the validation, so a refusal (a far host it cannot run on yet)
 * surfaces as the `ApiError` the dialog renders.
 */
export function useCreateStandaloneTask() {
  const queryClient = useQueryClient()
  return useMutation({
    mutationFn: (body: CreateStandaloneTaskRequest) =>
      unwrap(api(LOCAL_HOST).POST("/v1/tasks", { body })),
    onSuccess: (task) => cacheRow(queryClient, qk.tasks, LOCAL_HOST, task),
  })
}

/**
 * `PATCH /v1/tasks/{id}` — the edit-task form's submit.
 *
 * Only legal while the task is pending/ready; once it has moved on the daemon
 * answers `409` and the form shows that envelope. On success the answered task
 * replaces the cached one — the `task_updated` event will say the same thing,
 * but the stream may be down. Transitions are invalidated too: adding a
 * dependency to a `ready` task moves it back to `pending`.
 */
export function useUpdateTask(host: Host, taskId: string) {
  const queryClient = useQueryClient()
  return useMutation({
    mutationFn: (body: UpdateTaskRequest) =>
      unwrap(api(host).PATCH("/v1/tasks/{id}", { params: { path: { id: taskId } }, body })),
    onSuccess: (task) => {
      cacheRow(queryClient, qk.tasks, host, task)
      // Adding a dependency to a `ready` task moves it back to `pending`.
      void queryClient.invalidateQueries({ queryKey: qk.tasks.transitions(host, taskId) })
    },
  })
}

/**
 * Where the row can stay mounted, cancel is optimistic: it is a confirmed, terminal state flip, so the card
 * moves to `cancelled` on the click and only comes back if the daemon refuses
 * (it does, with a `409`, when the task already left a cancellable state).
 */
export function useCancelTask(host: Host, taskId: string, optimistic: boolean) {
  return useTaskAction(
    host,
    taskId,
    () => unwrap(api(host).POST("/v1/tasks/{id}/cancel", { params: { path: { id: taskId } } })),
    optimistic ? "cancelled" : undefined,
  )
}

/**
 * Retry is not optimistic. The daemon does not just flip a status: it schedules
 * a fresh agent session, and the task's next status is its answer, not ours.
 */
export function useRetryTask(host: Host, taskId: string) {
  return useTaskAction(host, taskId, () =>
    unwrap(api(host).POST("/v1/tasks/{id}/retry", { params: { path: { id: taskId } } })),
  )
}

/** The move route by its contract: the generated schema does not list it yet. */
type MovePaths = {
  "/v1/tasks/{id}/move": {
    post: {
      parameters: { path: { id: string } }
      requestBody: { content: { "application/json": { host?: string } } }
      responses: { 200: { content: { "application/json": TaskDto } } }
    }
  }
}

/**
 * `POST /v1/tasks/{id}/move` — "Move to host". No host asks the daemon to
 * place the task itself. Not optimistic: the host is the daemon's answer.
 */
export function useMoveTask(host: Host, taskId: string) {
  return useRowAction<TaskDto, string | null>(qk.tasks, host, taskId, (target) =>
    unwrap(
      (api(host) as unknown as Client<MovePaths>).POST("/v1/tasks/{id}/move", {
        params: { path: { id: taskId } },
        body: target === null ? {} : { host: target },
      }),
    ),
  )
}

/** Both user actions answer with the updated task and move it between columns. */
function useTaskAction(
  host: Host,
  taskId: string,
  mutationFn: () => Promise<TaskDto>,
  /** The status the task lands in, when the client can know it in advance. */
  optimistic?: TaskStatus,
) {
  return useRowAction(qk.tasks, host, taskId, mutationFn, {
    optimistic,
    // A cancel or a retry is a transition, and the history tab shows it.
    alsoInvalidates: (queryClient) =>
      void queryClient.invalidateQueries({ queryKey: qk.tasks.transitions(host, taskId) }),
  })
}
