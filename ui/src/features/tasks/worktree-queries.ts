/**
 * The calls of the worktree browser: the files of a change, one file's diff
 * or contents, the change's explanation, and the forge comments of its request. A task and a pull
 * request answer the same routes under their own prefix, so one subject names
 * which.
 *
 * Every key hangs off the subject's detail key (`qk.tasks.detail`,
 * `qk.pullRequests.detail`), so an invalidation of the detail reaches them. The
 * dispatcher leaves a pull request's answered reads out of its own: the
 * Changes tab reads them again (`pull-request-panel.tsx`).
 * The daemon answers `409` while there is nothing to read yet: a task whose
 * branch does not exist, a request with no review or babysit session.
 */

import { queryOptions, useMutation, useQuery, useQueryClient } from "@tanstack/react-query"

import {
  ApiError,
  api,
  cacheExplanation,
  type ExplanationDto,
  type Host,
  qk,
  type StartExplanationRequest,
  unwrap,
} from "@/api"
import { useSettingsStore } from "@/stores/settings"

/** What the browser reads: a task's change or a pull request's, on one host. */
export interface WorktreeSubject {
  kind: "task" | "pull_request"
  id: string
  host: Host
}

export function worktreeTreeQueryOptions({ kind, id, host }: WorktreeSubject) {
  return queryOptions({
    queryKey: kind === "task" ? qk.tasks.tree(host, id) : qk.pullRequests.tree(host, id),
    queryFn: ({ signal }) =>
      kind === "task"
        ? unwrap(api(host).GET("/v1/tasks/{id}/tree", { params: { path: { id } }, signal }))
        : unwrap(
            api(host).GET("/v1/pull-requests/{id}/tree", { params: { path: { id } }, signal }),
          ),
  })
}

/** One unchanged file's contents at the head of the change. */
export function worktreeFileQueryOptions({ kind, id, host }: WorktreeSubject, path: string) {
  return queryOptions({
    queryKey:
      kind === "task" ? qk.tasks.file(host, id, path) : qk.pullRequests.file(host, id, path),
    queryFn: ({ signal }) =>
      kind === "task"
        ? unwrap(
            api(host).GET("/v1/tasks/{id}/files", {
              params: { path: { id }, query: { path } },
              signal,
            }),
          )
        : unwrap(
            api(host).GET("/v1/pull-requests/{id}/files", {
              params: { path: { id }, query: { path } },
              signal,
            }),
          ),
  })
}

/** `git diff --stat` of the whole change: one line of counts for each changed file. */
export function worktreeStatQueryOptions({ kind, id, host }: WorktreeSubject) {
  return queryOptions({
    queryKey: kind === "task" ? qk.tasks.stat(host, id) : qk.pullRequests.stat(host, id),
    queryFn: async ({ signal }) =>
      (await (kind === "task"
        ? unwrap(
            api(host).GET("/v1/tasks/{id}/diff", {
              params: { path: { id }, query: { stat: true } },
              signal,
              parseAs: "text",
            }),
          )
        : unwrap(
            api(host).GET("/v1/pull-requests/{id}/diff", {
              params: { path: { id }, query: { stat: true } },
              signal,
              parseAs: "text",
            }),
          ))) ?? "",
  })
}

/**
 * The diff of one file as `git diff` prints it.
 *
 * `text/plain`, so the client is told not to parse it as JSON; an empty diff
 * comes back with no body at all, hence the `?? ""`. It is refetched on
 * `task_branch_updated`, the daemon's word that a commit landed on the branch,
 * and on the transition that lands the task.
 */
export function worktreeDiffQueryOptions({ kind, id, host }: WorktreeSubject, path: string) {
  return queryOptions({
    queryKey:
      kind === "task" ? qk.tasks.diff(host, id, path) : qk.pullRequests.diff(host, id, path),
    queryFn: async ({ signal }) =>
      (await (kind === "task"
        ? unwrap(
            api(host).GET("/v1/tasks/{id}/diff", {
              params: { path: { id }, query: { path } },
              signal,
              parseAs: "text",
            }),
          )
        : unwrap(
            api(host).GET("/v1/pull-requests/{id}/diff", {
              params: { path: { id }, query: { path } },
              signal,
              parseAs: "text",
            }),
          ))) ?? "",
  })
}

function explanationKey({ kind, id, host }: WorktreeSubject) {
  return kind === "task" ? qk.tasks.explanation(host, id) : qk.pullRequests.explanation(host, id)
}

/**
 * The newest explanation of the change, or `null` where it has none yet, which
 * the daemon answers with a `404`. `explanation_updated` writes it from then on.
 */
export function worktreeExplanationQueryOptions(subject: WorktreeSubject) {
  const { kind, id, host } = subject
  return queryOptions({
    queryKey: explanationKey(subject),
    queryFn: async (): Promise<ExplanationDto | null> => {
      try {
        return await (kind === "task"
          ? unwrap(api(host).GET("/v1/tasks/{id}/explanation", { params: { path: { id } } }))
          : unwrap(
              api(host).GET("/v1/pull-requests/{id}/explanation", { params: { path: { id } } }),
            ))
      } catch (error) {
        if (ApiError.is(error) && error.status === 404) return null
        throw error
      }
    },
  })
}

/**
 * Explain the change on the picked model: a fresh explainer session, or the
 * explanation the daemon keeps of the same change, model and effort.
 */
export function useExplain(subject: WorktreeSubject) {
  const queryClient = useQueryClient()
  const { kind, id, host } = subject
  return useMutation({
    mutationFn: (body: StartExplanationRequest) =>
      kind === "task"
        ? unwrap(api(host).POST("/v1/tasks/{id}/explanations", { params: { path: { id } }, body }))
        : unwrap(
            api(host).POST("/v1/pull-requests/{id}/explanations", {
              params: { path: { id } },
              body,
            }),
          ),
    onSuccess: (started, { model, effort }) => {
      // Remembered here, and not by the caller, who may have left the panel
      // before the daemon answered.
      useSettingsStore.getState().setExplainPin({ model, effort: effort ?? "" })
      // Its own end may have arrived on the stream first: the start does not undo it.
      const held = queryClient.getQueryData<ExplanationDto | null>(explanationKey(subject))
      if (held?.id === started.id && held.status !== "running") return
      cacheExplanation(queryClient, host, started)
    },
  })
}

/** The request a task opened, by Ariadne's id; `null` where it opened none. */
function taskRequestQueryOptions(host: Host, task: string) {
  return queryOptions({
    queryKey: qk.pullRequests.list(host, { task }),
    queryFn: () => unwrap(api(host).GET("/v1/pull-requests", { params: { query: { task } } })),
    select: (page) => page.pull_requests[0]?.id ?? null,
  })
}

function commentsQueryOptions(host: Host, id: string) {
  return queryOptions({
    queryKey: qk.pullRequests.comments(host, id),
    queryFn: ({ signal }) =>
      unwrap(
        api(host).GET("/v1/pull-requests/{id}/comments", { params: { path: { id } }, signal }),
      ),
  })
}

/**
 * The forge comments of the change: a request's own, or those of the request a
 * task opened. A task with no request has none, and asks the forge nothing.
 */
export function useWorktreeComments({ kind, id, host }: WorktreeSubject, enabled: boolean) {
  const ofTask = kind === "task"
  const request = useQuery({ ...taskRequestQueryOptions(host, id), enabled: enabled && ofTask })
  const requestId = ofTask ? request.data : id
  const comments = useQuery({
    ...commentsQueryOptions(host, requestId ?? ""),
    enabled: enabled && !!requestId,
  })
  const read = ofTask && !requestId ? request : comments
  return {
    comments: comments.data,
    error: read.error,
    pending: read.isPending,
    retry: () => void read.refetch(),
  }
}
