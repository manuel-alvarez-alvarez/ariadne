/**
 * The daemon's browse routes, as the worktree browser's tests answer them:
 * `GET …/tree`, `…/diff?path=` and `…/files?path=` of one task or one pull
 * request. Every request is recorded, so a test says what the browser asked
 * for and what it left alone.
 */

import type { components, TreeEntryDto } from "@/api"

type FileContentsDto = components["schemas"]["FileContentsDto"]
type ExplanationDto = components["schemas"]["ExplanationDto"]

import { errorResponse, jsonResponse } from "./harness"
import { daemonFetch } from "./setup"

export interface WorktreeStub {
  /** The files of the change, as `GET …/tree` lists them. */
  entries: TreeEntryDto[]
  /** What `GET …/diff?path=<key>` answers; the key `""` is the whole diff. */
  diffs: Record<string, string>
  /** What `GET …/files?path=<key>` answers. */
  files: Record<string, Partial<FileContentsDto>>
  /** What `GET …/diff?stat=true` answers: `git diff --stat` of the whole change. */
  stat?: string
  /** The status the three routes answer with instead of their body, as the daemon's `409`. */
  refuse?: number
  /** Every read of the change the browser made, in order. */
  seen: URL[]
  /** What `GET …/explanation` answers; `404` where there is none. */
  explanation?: ExplanationDto
  /** What `POST …/explanations` answers: the started explanation, or the daemon's `409` in these words. */
  start?: ExplanationDto | string
  /** The path of each `POST …/explanations`. */
  posted: string[]
}

export function aWorktree(overrides: Partial<WorktreeStub> = {}): WorktreeStub {
  return { entries: [], diffs: {}, files: {}, seen: [], posted: [], ...overrides }
}

/** The path of each request that ended in `route`, with its `path=` where it has one. */
export function asked(stub: WorktreeStub, route: "tree" | "diff" | "files" | "stat"): string[] {
  return stub.seen
    .filter((url) =>
      route === "stat"
        ? url.pathname.endsWith("/diff") && url.searchParams.has("stat")
        : url.pathname.endsWith(`/${route}`) && !url.searchParams.has("stat"),
    )
    .map((url) => url.searchParams.get("path") ?? "")
}

/**
 * Answer the browse routes of `prefix` (`/v1/tasks/<id>`) from `stub`; anything
 * else goes to `otherwise`, and stays unanswered where there is none.
 */
export function stubWorktree(
  prefix: string,
  stub: WorktreeStub,
  otherwise?: (input: Request) => Promise<Response>,
): void {
  daemonFetch.mockImplementation(async (input) => {
    const url = new URL((input as Request).url)
    if (!url.pathname.startsWith(`${prefix}/`)) {
      return otherwise ? otherwise(input as Request) : new Promise(() => {})
    }
    if (url.pathname === `${prefix}/explanation`) {
      return stub.explanation
        ? jsonResponse(stub.explanation)
        : errorResponse(404, "not_found", "the change has no explanation")
    }
    if (url.pathname === `${prefix}/explanations`) {
      stub.posted.push(url.pathname)
      return typeof stub.start === "object"
        ? jsonResponse(stub.start, 202)
        : errorResponse(409, "conflict", stub.start ?? "no start was stubbed")
    }
    stub.seen.push(url)
    if (stub.refuse) {
      return errorResponse(stub.refuse, "illegal_transition", "The task has no branch yet")
    }
    const path = url.searchParams.get("path") ?? ""
    if (url.pathname.endsWith("/tree")) {
      return jsonResponse({
        base_sha: "b".repeat(40),
        head_sha: "a".repeat(40),
        entries: stub.entries,
      })
    }
    if (url.pathname.endsWith("/diff") && url.searchParams.has("stat")) {
      return new Response(stub.stat ?? "", { headers: { "content-type": "text/plain" } })
    }
    if (url.pathname.endsWith("/diff")) {
      return new Response(stub.diffs[path] ?? "", { headers: { "content-type": "text/plain" } })
    }
    const file = stub.files[path]
    if (!file) return errorResponse(404, "not_found", `no file ${path}`)
    return jsonResponse({
      binary: false,
      head_sha: "a".repeat(40),
      path,
      size: file.text?.length ?? 0,
      text: null,
      truncated: false,
      ...file,
    })
  })
}
