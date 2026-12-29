/**
 * The forge's review comments in the worktree browser: one card for each
 * thread, which stands in the diff below the line it is about. They are read
 * alone; a reply and a resolve are the forge's.
 */

import { ChevronDownIcon, ChevronRightIcon } from "lucide-react"
import { useState } from "react"

import type { PullRequestCommentDto } from "@/api"
import { Markdown } from "@/components/markdown"
import { When } from "@/components/when"
import { plural } from "@/lib/format"

interface ReviewThread {
  id: string
  path: string
  /** `null` for a comment on the whole file. */
  line: number | null
  /** The side of the change `line` is of; `null` where the forge names none. */
  side: "old" | "new" | null
  /** The forge no longer places it: `line` is of an older head. */
  outdated: boolean
  resolved: boolean
  /** Oldest first. */
  comments: PullRequestCommentDto[]
}

/** The threads that are on a file. The conversation of the request is on none. */
export function threadsOf(comments: PullRequestCommentDto[]): ReviewThread[] {
  const byThread = new Map<string, PullRequestCommentDto[]>()
  for (const comment of comments) {
    if (!comment.path) continue
    const thread = byThread.get(comment.thread_id)
    if (thread) thread.push(comment)
    else byThread.set(comment.thread_id, [comment])
  }
  return [...byThread].flatMap(([id, unordered]) => {
    const thread = unordered.toSorted((a, b) => Date.parse(a.created_at) - Date.parse(b.created_at))
    const [first] = thread
    if (!first?.path) return []
    return {
      id,
      path: first.path,
      line: first.line ?? null,
      side: first.side ?? null,
      outdated: first.outdated ?? false,
      resolved: thread.every((comment) => comment.resolved),
      comments: thread,
    }
  })
}

export function ThreadCard({ thread }: { thread: ReviewThread }) {
  const [opened, setOpened] = useState(false)
  const open = !thread.resolved || opened
  const where = thread.line === null ? thread.path : `${thread.path}:${thread.line}`
  return (
    <section
      aria-label={`Review thread on ${where}`}
      className="rounded-md border bg-card text-sm text-card-foreground"
    >
      {thread.resolved ? (
        <button
          type="button"
          aria-expanded={open}
          onClick={() => setOpened(!opened)}
          className="flex w-full items-center gap-1 rounded-md px-2 py-1 text-left text-muted-foreground hover:bg-muted focus-visible:outline-2"
        >
          {open ? (
            <ChevronDownIcon className="size-3.5 shrink-0" />
          ) : (
            <ChevronRightIcon className="size-3.5 shrink-0" />
          )}
          <span className="min-w-0 truncate">
            Resolved · {thread.comments[0]?.author_login} ·{" "}
            {plural(thread.comments.length, "comment")}
          </span>
        </button>
      ) : null}
      {thread.outdated && thread.line !== null ? (
        <p className="px-2 pt-1 text-xs text-muted-foreground">Outdated · line {thread.line}</p>
      ) : null}
      {open ? (
        <ol className="divide-y">
          {thread.comments.map((comment) => (
            <li key={comment.id} className="p-2">
              <p className="flex flex-wrap items-baseline gap-x-2">
                <span className="font-medium">{comment.author_login}</span>
                <When at={comment.created_at} className="text-xs text-muted-foreground" />
              </p>
              <Markdown className="mt-1">{comment.body}</Markdown>
            </li>
          ))}
        </ol>
      ) : null}
    </section>
  )
}
