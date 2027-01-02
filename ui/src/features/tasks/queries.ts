/**
 * Every daemon call the task screens make.
 *
 * Reads are `queryOptions` so a screen and its children can share one key, and
 * writes are hooks that patch/invalidate the same keys the event dispatcher
 * uses — the stream will say the same thing a moment later, but an action
 * should not look like it did nothing until then.
 */

import {
  infiniteQueryOptions,
  queryOptions,
  useMutation,
  useQuery,
  useQueryClient,
} from "@tanstack/react-query"
import type { Client } from "openapi-fetch"
import { useCallback, useEffect, useMemo, useRef, useState } from "react"

import {
  api,
  type CreateStandaloneTaskRequest,
  type CreateTaskRequest,
  cacheRow,
  dropTask,
  type Host,
  type HostRow,
  hostStates,
  LOCAL_HOST,
  latestActivity,
  type MorePages,
  qk,
  type TaskDto,
  type TaskRowDto,
  type TaskStatus,
  taskPage,
  taskRows,
  type UpdateTaskRequest,
  unwrap,
  useHostPages,
  useRowAction,
} from "@/api"

/** The filters `GET /v1/tasks` actually supports. */
interface TaskListFilters {
  goal?: string
  status?: TaskStatus
  /**
   * Only the tasks of planning and active goals, ended ones too, and the tasks
   * with no goal that are pending, ready or in progress. A host with an older
   * Ariadne does not know it, and lists every task.
   */
  live?: true
  /** The subtasks of this task alone. */
  parent?: string
}

/** The most `GET /v1/tasks` hands back in one page. */
const PAGE_LIMIT = 200

/**
 * The short rows of `GET /v1/tasks`, newest task first, a page at a time. A
 * view that needs more of a task than its row reads {@link taskQueryOptions}.
 */
export function taskListQueryOptions(host: Host, filters: TaskListFilters = {}) {
  return infiniteQueryOptions({
    queryKey: qk.tasks.list(host, filters),
    queryFn: async ({ client, pageParam, signal }) => {
      const page = taskPage(
        await unwrap(
          api(host).GET("/v1/tasks", {
            params: {
              query: {
                goal: filters.goal,
                status: filters.status,
                live: filters.live,
                parent: filters.parent,
                limit: PAGE_LIMIT,
                cursor: pageParam ?? undefined,
              },
            },
            signal,
          }),
        ),
      )
      // The source daemon has no stored worker sessions. Reuse stamps from
      // relayed events when this is another view or page of the far task.
      return {
        ...page,
        tasks: page.tasks.map((row) => {
          if (!row.host || row.host === LOCAL_HOST) return row
          const at = client.getQueryData<string>(qk.tasks.farActivity(host, row.id))
          return at ? { ...row, last_activity_at: latestActivity(row.last_activity_at, at) } : row
        }),
      }
    },
    initialPageParam: null as string | null,
    getNextPageParam: (page) => page.next_cursor ?? null,
  })
}

/**
 * The loaded task rows of several hosts, each tagged with the host that lists
 * it, and the way to the pages that are not loaded. `partial` names the hosts
 * that have more pages: what a screen says of their tasks is not the whole.
 */
export function useTaskLists(hosts: readonly Host[], filters: TaskListFilters = {}) {
  const { names, results, pages, hasNextPage, isFetchingNextPage } = useHostPages(
    hosts,
    JSON.stringify(filters),
    (host) => taskListQueryOptions(host, filters),
  )
  const rows = useMemo(
    () =>
      results.flatMap((result, index) =>
        taskRows(result.data).map(
          (row): HostRow<TaskRowDto> => ({ ...row, host: names[index] as Host }),
        ),
      ),
    [results, names],
  )
  const partial = useMemo(
    () => names.filter((_, index) => results[index]?.hasNextPage),
    [results, names],
  )
  // The hosts whose next page can be read now, without a retry of a failed one.
  const readable = results.filter(
    (result) => result.hasNextPage && !result.isFetching && !result.isError,
  )
  return {
    rows,
    ...hostStates(names, results),
    partial,
    /** Nothing is left to read, but for the hosts that failed. */
    isComplete: results.every(
      (result) => !result.isPending && (!result.hasNextPage || result.isError),
    ),
    canReadOn: readable.length > 0,
    readOn: () => {
      for (const result of readable) void result.fetchNextPage()
    },
    pages,
    hasNextPage,
    // A host with no page left keeps nobody waiting.
    isFetching: results.some((result) => result.hasNextPage && result.isFetching),
    isFetchingNextPage,
    fetchNextPage: () => {
      for (const result of results) {
        if (result.hasNextPage && !result.isFetching) void result.fetchNextPage()
      }
    },
  } satisfies MorePages & Record<string, unknown>
}

export function taskQueryOptions(host: Host, taskId: string) {
  return queryOptions({
    queryKey: qk.tasks.detail(host, taskId),
    queryFn: () => unwrap(api(host).GET("/v1/tasks/{id}", { params: { path: { id: taskId } } })),
  })
}

/**
 * Read every page of `tasks` that is left, while `enabled`: for a view that
 * searches or offers every task. A host whose read failed stops there, and the
 * others go on.
 */
export function useEveryTaskPage(tasks: ReturnType<typeof useTaskLists>, enabled: boolean): void {
  const { canReadOn, pages } = tasks
  const read = useRef(tasks.readOn)
  read.current = tasks.readOn
  // biome-ignore lint/correctness/useExhaustiveDependencies: each page that lands asks for the one after it
  useEffect(() => {
    if (enabled && canReadOn) read.current()
  }, [enabled, canReadOn, pages])
}

/**
 * The whole task behind a short row. It is read once a pointer or the keyboard
 * focus comes to the row, and the event stream keeps it current from there.
 */
export function useLookedAtTask(host: Host, taskId: string) {
  const [looked, setLooked] = useState(false)
  const task = useQuery({ ...taskQueryOptions(host, taskId), enabled: looked })
  const look = useCallback(() => setLooked(true), [])
  return {
    task: task.data,
    failed: task.isError && task.data === undefined,
    look: { onPointerEnter: look, onFocus: look },
  }
}

export function taskTransitionsQueryOptions(host: Host, taskId: string) {
  return queryOptions({
    queryKey: qk.tasks.transitions(host, taskId),
    queryFn: () =>
      unwrap(api(host).GET("/v1/tasks/{id}/transitions", { params: { path: { id: taskId } } })),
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
 * `POST /v1/tasks` with a `parent_id` — the submit of the form of a new
 * subtask. The subtask stays on the daemon of its parent, so the create goes
 * to `host`, where the parent is. The daemon refuses one whose parent has left
 * its fan-out step, and the form shows that refusal.
 */
export function useCreateSubtask(host: Host) {
  const queryClient = useQueryClient()
  return useMutation({
    mutationFn: (body: CreateStandaloneTaskRequest) =>
      unwrap(api(host).POST("/v1/tasks", { body })),
    onSuccess: (task) => cacheRow(queryClient, qk.tasks, host, task),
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

/** The user approves the step that the task waits on: the daemon says where it goes. */
export function useApproveStep(host: Host, taskId: string) {
  return useTaskAction(host, taskId, () =>
    unwrap(
      api(host).POST("/v1/tasks/{id}/approve", { params: { path: { id: taskId } }, body: {} }),
    ),
  )
}

/** The user sends the step back with a note for the agent that gets the work. */
export function useSendStepBack(host: Host, taskId: string) {
  return useTaskAction(host, taskId, (note: string) =>
    unwrap(
      api(host).POST("/v1/tasks/{id}/send-back", {
        params: { path: { id: taskId } },
        body: { note },
      }),
    ),
  )
}

/**
 * `DELETE /v1/tasks/{id}` — a task that ended, with its sessions. Not
 * optimistic: the daemon refuses a task that another one waits for. The cache
 * work is what the dispatcher does for `task_deleted`.
 */
export function useDeleteTask(host: Host, taskId: string) {
  const queryClient = useQueryClient()
  return useMutation({
    mutationFn: () =>
      unwrap(api(host).DELETE("/v1/tasks/{id}", { params: { path: { id: taskId } } })),
    onSuccess: () => dropTask(queryClient, host, taskId),
  })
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

/** Each user action answers with the updated task and moves it between columns. */
function useTaskAction<V = void>(
  host: Host,
  taskId: string,
  mutationFn: (variables: V) => Promise<TaskDto>,
  /** The status the task lands in, when the client can know it in advance. */
  optimistic?: TaskStatus,
) {
  return useRowAction<TaskDto, V>(qk.tasks, host, taskId, mutationFn, {
    optimistic,
    // A cancel or a retry is a transition, and the history tab shows it.
    alsoInvalidates: (queryClient) =>
      void queryClient.invalidateQueries({ queryKey: qk.tasks.transitions(host, taskId) }),
  })
}
