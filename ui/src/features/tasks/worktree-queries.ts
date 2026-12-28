/**
 * The reads of the worktree browser: the files of a change, one file's diff
 * or contents, and the whole diff. A task and a pull request answer the same
 * three routes under their own prefix, so one subject names which.
 *
 * Every key hangs off the subject's detail key (`qk.tasks.detail`,
 * `qk.pullRequests.detail`), so an invalidation of the detail reaches them.
 * The daemon answers `409` while there is nothing to read yet: a task whose
 * branch does not exist, a request with no review or babysit session.
 */

import { queryOptions } from "@tanstack/react-query"

import { api, type Host, qk, unwrap } from "@/api"

/** What the browser reads: a task's change or a pull request's, on one host. */
export interface WorktreeSubject {
  kind: "task" | "pull_request"
  id: string
  host: Host
}

export function worktreeTreeQueryOptions({ kind, id, host }: WorktreeSubject) {
  return queryOptions({
    queryKey: kind === "task" ? qk.tasks.tree(host, id) : qk.pullRequests.tree(host, id),
    queryFn: () =>
      kind === "task"
        ? unwrap(api(host).GET("/v1/tasks/{id}/tree", { params: { path: { id } } }))
        : unwrap(api(host).GET("/v1/pull-requests/{id}/tree", { params: { path: { id } } })),
  })
}

/** One unchanged file's contents at the head of the change. */
export function worktreeFileQueryOptions({ kind, id, host }: WorktreeSubject, path: string) {
  return queryOptions({
    queryKey:
      kind === "task" ? qk.tasks.file(host, id, path) : qk.pullRequests.file(host, id, path),
    queryFn: () =>
      kind === "task"
        ? unwrap(
            api(host).GET("/v1/tasks/{id}/files", { params: { path: { id }, query: { path } } }),
          )
        : unwrap(
            api(host).GET("/v1/pull-requests/{id}/files", {
              params: { path: { id }, query: { path } },
            }),
          ),
  })
}

/** `git diff --stat` of the whole change: one line of counts for each changed file. */
export function worktreeStatQueryOptions({ kind, id, host }: WorktreeSubject) {
  return queryOptions({
    queryKey: kind === "task" ? qk.tasks.stat(host, id) : qk.pullRequests.stat(host, id),
    queryFn: async () =>
      (await (kind === "task"
        ? unwrap(
            api(host).GET("/v1/tasks/{id}/diff", {
              params: { path: { id }, query: { stat: true } },
              parseAs: "text",
            }),
          )
        : unwrap(
            api(host).GET("/v1/pull-requests/{id}/diff", {
              params: { path: { id }, query: { stat: true } },
              parseAs: "text",
            }),
          ))) ?? "",
  })
}

/**
 * The diff as `git diff` prints it, narrowed to `path` or whole.
 *
 * `text/plain`, so the client is told not to parse it as JSON; an empty diff
 * comes back with no body at all, hence the `?? ""`. It is refetched on
 * `task_branch_updated`, the daemon's word that a commit landed on the branch,
 * and on the transition that lands the task.
 */
export function worktreeDiffQueryOptions({ kind, id, host }: WorktreeSubject, path?: string) {
  return queryOptions({
    queryKey:
      kind === "task" ? qk.tasks.diff(host, id, path) : qk.pullRequests.diff(host, id, path),
    queryFn: async () =>
      (await (kind === "task"
        ? unwrap(
            api(host).GET("/v1/tasks/{id}/diff", {
              params: { path: { id }, query: { path } },
              parseAs: "text",
            }),
          )
        : unwrap(
            api(host).GET("/v1/pull-requests/{id}/diff", {
              params: { path: { id }, query: { path } },
              parseAs: "text",
            }),
          ))) ?? "",
  })
}
