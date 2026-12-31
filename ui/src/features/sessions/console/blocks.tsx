/**
 * The message blocks of the transcript, in the design of the terminal console
 * (sessions-terminals-and-logs,
 * "Start time on a turn divider"). Each message shows whole as Markdown, and its first column
 * says who speaks:
 *
 * - a typed prompt (User) has a bar down its left edge in the accent colour,
 *   and no label;
 * - a daemon prompt (Developer) has the same bar in the information colour,
 *   under a head row `Developer`;
 * - an agent message (Assistant) has no head row;
 * - an open question has the head `◇ Question` in the warning colour.
 *
 * All bodies share one indent, and prose wraps at 100 characters at most
 * ("Width of message prose"). A prompt longer than 12 lines shows its first 8 and a row
 * `… N more lines`, which shows it whole.
 */

import type { ReactNode } from "react"
import { Markdown } from "@/components/markdown"
import { cn } from "@/lib/format"

/** Who a message is from: a person, the daemon, the agent, or a question the agent asks. */
type Actor = "Developer" | "User" | "Assistant" | "Question"

/** The left edge of each actor: every body starts at the same column. */
const ACTOR_EDGES: Record<Actor, string> = {
  User: "border-l-2 border-primary pl-2.5",
  Developer: "border-l-2 border-status-active pl-2.5",
  Assistant: "border-l-2 border-transparent pl-2.5",
  Question: "border-l-2 border-transparent pl-2.5",
}

/** A prompt longer than this many lines shows the first `FOLDED_LINES` of them. */
const LONG_LINES = 12
const FOLDED_LINES = 8

/** One message, whole, as Markdown. Text between the `untrusted` marks keeps its highlight. */
export function MessageBox({
  actor,
  text,
  queued,
  time,
  fold,
  children,
}: {
  actor: Actor
  text: string
  queued?: boolean
  time?: string
  /** For a long prompt: whether it shows whole, and the way to change it. */
  fold?: { open: boolean; onToggle: () => void }
  /** What the message shows under its text: its media blocks, or a question's choices. */
  children?: ReactNode
}) {
  const lines = text.split("\n")
  const long = fold !== undefined && lines.length > LONG_LINES
  const shown = long && !fold.open ? lines.slice(0, FOLDED_LINES).join("\n") : text
  return (
    <section
      aria-label={`${actor} message`}
      data-actor={actor}
      data-section={actor}
      className={cn("min-w-0", ACTOR_EDGES[actor])}
    >
      {actor === "Developer" || actor === "Question" || time ? (
        <div
          className={cn(
            "flex items-center gap-1.5 font-mono text-xs",
            actor === "Question" ? "text-status-warn-fg" : "text-status-active-fg",
          )}
        >
          {actor === "Question" ? (
            <span>
              <span aria-hidden>◇ </span>Question
            </span>
          ) : actor === "Developer" ? (
            <span>Developer</span>
          ) : null}
          {time ? (
            <span data-block-time className="ml-auto shrink-0 text-muted-foreground tabular-nums">
              {time}
            </span>
          ) : null}
        </div>
      ) : null}
      <div data-message-body className="min-w-0 max-w-[100ch]">
        <Markdown>{shown}</Markdown>
        {long ? (
          <button
            type="button"
            data-fold-control
            aria-expanded={fold.open}
            onClick={fold.onToggle}
            className="cursor-pointer font-mono text-xs text-muted-foreground hover:text-foreground"
          >
            {fold.open ? "Show fewer lines" : `… ${lines.length - FOLDED_LINES} more lines`}
          </button>
        ) : null}
        {children}
      </div>
      {queued ? (
        <p className="font-mono text-xs text-muted-foreground">
          <span aria-hidden>○ </span>queued
        </p>
      ) : null}
    </section>
  )
}

/** A prompt: a person's (User) or the daemon's (Developer). */
export function PromptBox({
  text,
  actor = "User",
  time,
  queued,
  fold,
  children,
}: {
  text: string
  actor?: "User" | "Developer"
  time?: string
  queued?: boolean
  fold?: { open: boolean; onToggle: () => void }
  /** What shows under the text. */
  children?: ReactNode
}) {
  return (
    <MessageBox actor={actor} text={text} time={time} queued={queued} fold={fold}>
      {children}
    </MessageBox>
  )
}
