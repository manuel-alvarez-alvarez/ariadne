/**
 * Everything the goal screens ask the daemon for.
 *
 * Keys are built from the `qk` helpers, so the SSE dispatcher keeps reaching
 * them: it invalidates `qk.goals.lists(host)` and patches `qk.goals.detail(host, id)`,
 * and every key below is either exactly one of those or nested under it. The
 * cache work each write does is `@/api`'s — see `cacheRow`, `dropRow` and
 * `useRowAction` — and what is left here is what only a goal knows: which
 * endpoint, and what else it moved.
 *
 * Two lists here are filtered server-side (`?status=`, `?seat=orchestrator`) but the
 * shared filter types carry no `status` / `seat` field, so their filter segment
 * is appended to `qk.<entity>.lists()` rather than produced by
 * `qk.<entity>.list()`. Same shape, same prefix.
 */

import { queryOptions, useMutation, useQueryClient } from "@tanstack/react-query"

import {
  api,
  type CreateGoalRequest,
  cacheRow,
  dropRow,
  type GoalDto,
  type GoalStatus,
  type Host,
  qk,
  unwrap,
  useRowAction,
} from "@/api"

interface GoalListFilters {
  /** Statuses to match, any of them; empty or absent is every status. */
  statuses?: readonly GoalStatus[]
}

/** `[host, "goals", "list", {statuses?}]` — under `qk.goals.lists(host)`. */
function goalListKey(host: Host, { statuses }: GoalListFilters) {
  // An empty selection is no filter at all, so it keys the same as `{}`: the
  // unfiltered board and the callers that pass nothing share one cache entry.
  return [...qk.goals.lists(host), statuses?.length ? { statuses: [...statuses] } : {}] as const
}

export function goalsQueryOptions(host: Host, filters: GoalListFilters = {}) {
  // `GET /v1/goals` takes the selection as one comma-separated `status`, and
  // matches a goal in any of them.
  const status = filters.statuses?.length ? filters.statuses.join(",") : undefined
  return queryOptions({
    queryKey: goalListKey(host, filters),
    queryFn: ({ signal }) =>
      unwrap(api(host).GET("/v1/goals", { params: { query: { status } }, signal })),
    // The daemon orders by id (creation order); the screen shows newest first.
    select: (goals: GoalDto[]) => [...goals].sort((a, b) => b.id.localeCompare(a.id)),
  })
}

export function goalQueryOptions(host: Host, goalId: string) {
  return queryOptions({
    queryKey: qk.goals.detail(host, goalId),
    queryFn: () => unwrap(api(host).GET("/v1/goals/{id}", { params: { path: { id: goalId } } })),
  })
}

/** Orchestrator profiles, for the orchestrator picker on the create form. */

/**
 * `POST /v1/goals` on the host the goal is to live on: its tasks and its
 * agents run there. The created goal comes back tagged with that host.
 */
export function useCreateGoal() {
  const queryClient = useQueryClient()
  return useMutation({
    mutationFn: async ({ host, body }: { host: Host; body: CreateGoalRequest }) => ({
      ...(await unwrap(api(host).POST("/v1/goals", { body }))),
      host,
    }),
    onSuccess: ({ host, ...goal }) => cacheRow(queryClient, qk.goals, host, goal),
  })
}

/**
 * Cancelling is optimistic on the goal itself: the user confirmed it, the
 * status it lands in is known, and the goal header should stop saying "active"
 * on the click. The tear-down it triggers (sessions, unfinished tasks) is not
 * guessed at — those lists are invalidated once the daemon has answered.
 */
export function useCancelGoal(host: Host, goalId: string) {
  return useRowAction(
    qk.goals,
    host,
    goalId,
    () => unwrap(api(host).POST("/v1/goals/{id}/cancel", { params: { path: { id: goalId } } })),
    {
      optimistic: "cancelled" satisfies GoalStatus,
      alsoInvalidates: (queryClient) => {
        // Cancelling tears the goal's sessions and tasks down.
        void queryClient.invalidateQueries({ queryKey: qk.tasks.lists(host) })
        void queryClient.invalidateQueries({ queryKey: qk.sessions.lists(host) })
      },
    },
  )
}

/**
 * `POST /v1/goals/{id}/complete` — the goal is met and nothing of it is left
 * running.
 *
 * The orchestrator normally makes this call itself once its plan did what the
 * goal asked for. This is the same call from here, for a goal whose
 * orchestrator is gone or will not start. The daemon refuses it while any task
 * is still going, so nothing is optimistic: what comes back is the answer.
 */
export function useCompleteGoal(host: Host, goalId: string) {
  return useRowAction(
    qk.goals,
    host,
    goalId,
    () =>
      unwrap(
        api(host).POST("/v1/goals/{id}/complete", { params: { path: { id: goalId } }, body: {} }),
      ),
    {
      alsoInvalidates: (queryClient) => {
        // Completing tears the goal's sessions down, and takes its tasks out of
        // the `live` lists.
        void queryClient.invalidateQueries({ queryKey: qk.tasks.list(host, { live: true }) })
        void queryClient.invalidateQueries({ queryKey: qk.sessions.lists(host) })
      },
    },
  )
}

/**
 * `DELETE /v1/goals/{id}` — the goal and its tasks, in one write that nothing
 * undoes.
 *
 * Nothing here is optimistic, unlike cancelling: the daemon refuses a goal that
 * is not terminal with a 409, and a goal taken off the board before that answer
 * arrived would have to be put back. The cache work afterwards is what the
 * dispatcher does for `goal_deleted` — this goal's own entries go, and the
 * lists that name it goal-first are refetched.
 */
export function useDeleteGoal(host: Host, goalId: string) {
  const queryClient = useQueryClient()
  return useMutation({
    mutationFn: () =>
      unwrap(api(host).DELETE("/v1/goals/{id}", { params: { path: { id: goalId } } })),
    onSuccess: () => {
      dropRow(queryClient, qk.goals, host, goalId)
      void queryClient.invalidateQueries({ queryKey: qk.tasks.all(host) })
      void queryClient.invalidateQueries({ queryKey: qk.sessions.all(host) })
    },
  })
}
