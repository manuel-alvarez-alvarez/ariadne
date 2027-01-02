/**
 * The transition audit log — the `task history` equivalent.
 *
 * Every status change the store accepted, most recent first, with who asked
 * for it — and for a stepped task every move between workflow columns, by
 * column. The daemon sends them oldest first, so the panel reverses them. It
 * is the answer to "why is this task where it is", so the reason the daemon
 * recorded is never cut: it reads as the Markdown the agents write it in, the
 * newest one open and each older one of several lines folded to its first
 * line, one click from the rest. A move back to an earlier column says so.
 */

import { useQuery } from "@tanstack/react-query"
import { ArrowRightIcon, ChevronDownIcon, ChevronUpIcon } from "lucide-react"
import { useState } from "react"

import type { TaskStatus, TaskTransitionDto, WorkflowStepDto } from "@/api"
import { EmptyState } from "@/components/empty-state"
import { ErrorState, RefreshWarning } from "@/components/error-state"
import { Markdown } from "@/components/markdown"
import { StatusBadge } from "@/components/status-badge"
import { Button } from "@/components/ui/button"
import { Skeleton } from "@/components/ui/skeleton"
import { When } from "@/components/when"
import { cn } from "@/lib/format"
import { usePanelHost } from "@/routes/paths"
import { taskTransitionsQueryOptions } from "./queries"
import { TASK_STATUS_META } from "./status"
import { stepTitle } from "./steps"

export function TaskHistory({
  taskId,
  steps,
}: {
  taskId: string
  /** The columns of its workflow, which a step move is named by. */
  steps?: WorkflowStepDto[]
}) {
  const transitions = useQuery(taskTransitionsQueryOptions(usePanelHost(), taskId))

  if (transitions.isPending) {
    return (
      <div className="space-y-2">
        <Skeleton className="h-10 w-full" />
        <Skeleton className="h-10 w-full" />
        <Skeleton className="h-10 w-full" />
      </div>
    )
  }

  if (transitions.error && !transitions.data) {
    return (
      <ErrorState
        title="Could not load history"
        error={transitions.error}
        onRetry={() => void transitions.refetch()}
      />
    )
  }

  if (transitions.data.length === 0) {
    return (
      <div className="space-y-3">
        {transitions.error ? (
          <RefreshWarning
            what="history"
            error={transitions.error}
            onRetry={() => void transitions.refetch()}
          />
        ) : null}
        <EmptyState emphasis="quiet" title="The task has not moved yet" />
      </div>
    )
  }

  const newestFirst = transitions.data.toReversed()
  const newestReport = newestFirst.find((transition) => transition.reason?.trim())?.id

  return (
    <div className="space-y-3">
      {transitions.error ? (
        <RefreshWarning
          what="history"
          error={transitions.error}
          onRetry={() => void transitions.refetch()}
        />
      ) : null}
      <ol className="relative space-y-0 border-l pl-5">
        {newestFirst.map((transition) => (
          <TransitionRow
            key={transition.id}
            transition={transition}
            steps={steps}
            open={transition.id === newestReport}
          />
        ))}
      </ol>
    </div>
  )
}

function TransitionRow({
  transition,
  steps,
  open,
}: {
  transition: TaskTransitionDto
  steps: WorkflowStepDto[] | undefined
  /** Whether its report starts open, for the newest report alone. */
  open: boolean
}) {
  const back = sentBack(transition, steps)
  return (
    <li className="relative py-2">
      <span
        className={cn(
          "absolute top-3.5 -left-[calc(0.25rem+1px+1.25rem)] size-2 rounded-full ring-2 ring-background",
          back ? "bg-status-warn" : dotFor(transition.to_status),
        )}
      />
      <div className="flex items-start gap-2 text-sm">
        <span className="flex min-w-0 flex-wrap items-center gap-x-1.5 gap-y-1">
          <span className="text-muted-foreground">
            {label(transition.from_status, transition.from_step, steps)}
          </span>
          <ArrowRightIcon className="size-3 shrink-0 text-muted-foreground" />
          <span className="font-medium">
            {/* A status change inside one column names the status, not the column again. */}
            {transition.to_step === transition.from_step
              ? label(transition.to_status, null, steps)
              : label(transition.to_status, transition.to_step, steps)}
          </span>
          {back ? (
            <StatusBadge
              size="sm"
              label="Sent back"
              tone="bg-status-warn-soft text-status-warn-fg"
              hint="The task went back to an earlier column."
            />
          ) : null}
        </span>
        <span className="ml-auto flex shrink-0 items-center gap-1.5 whitespace-nowrap text-xs text-muted-foreground leading-5">
          <span>{transition.actor}</span>
          <span aria-hidden>·</span>
          <When at={transition.created_at} />
        </span>
      </div>
      {transition.reason?.trim() ? (
        <Report reason={transition.reason.trim()} defaultOpen={open} />
      ) : null}
    </li>
  )
}

/**
 * The report a move carries, in a box of its own at the size of body text.
 *
 * A report of one line shows whole. A longer one — a column's report, a
 * review's findings — folds to its first line, so the moves stay readable as
 * a list, and a button opens the rest. The newest report starts open.
 */
function Report({ reason, defaultOpen }: { reason: string; defaultOpen: boolean }) {
  const [open, setOpen] = useState(defaultOpen)
  const firstBreak = reason.indexOf("\n")
  const folds = firstBreak >= 0

  return (
    <div className="mt-1.5 rounded-md border bg-muted/30 px-3 py-2">
      <Markdown className={REPORT}>
        {folds && !open ? reason.slice(0, firstBreak) : reason}
      </Markdown>
      {folds ? (
        <Button
          variant="link"
          size="xs"
          className="mt-1 h-auto px-0 text-muted-foreground"
          aria-expanded={open}
          onClick={() => setOpen(!open)}
        >
          {open ? <ChevronUpIcon /> : <ChevronDownIcon />}
          {open ? "Hide the full report" : "Show the full report"}
        </Button>
      ) : null}
    </div>
  )
}

/**
 * The prose of a report: body text, with headings at the size of the text
 * around them. A report is one entry of a list, and an agent's `##` there is
 * a label, not the title of a page.
 */
const REPORT = cn(
  "text-[0.8125rem] [&>*+*]:mt-2",
  "[&_h1]:text-[0.8125rem] [&_h2]:text-[0.8125rem] [&_h3]:text-[0.8125rem]",
  "[&_h1]:font-semibold [&_h2]:font-semibold [&_h3]:font-semibold",
)

/**
 * Whether a move took the task back to an earlier column of its workflow —
 * a review that asked for changes, say. Only a move between two columns the
 * workflow lists can say so.
 */
function sentBack(transition: TaskTransitionDto, steps: WorkflowStepDto[] | undefined): boolean {
  const from = steps?.findIndex((step) => step.id === transition.from_step) ?? -1
  const to = steps?.findIndex((step) => step.id === transition.to_step) ?? -1
  return from >= 0 && to >= 0 && to < from
}

/**
 * Transitions carry their statuses as plain strings, so an unknown one — a
 * daemon newer than this build — falls back to the raw value.
 */
function meta(status: string) {
  return TASK_STATUS_META[status as TaskStatus] as (typeof TASK_STATUS_META)[TaskStatus] | undefined
}

/**
 * The status the daemon recorded, spelled as itself.
 *
 * Not the board's composition ("Pending · Ready"): the fold exists so `ready`
 * and `changes_requested` have a column to be drawn in, and a log of
 * transitions has no columns. Composed here it read as a mistake — a task went
 * from "Pending" to "Pending · Ready", and from "In progress · Changes
 * requested" back to "In progress" — where what actually happened is that it
 * became ready, and that a round of review asked for changes.
 */
function label(
  status: string,
  step: string | null | undefined,
  steps: WorkflowStepDto[] | undefined,
): string {
  // A stepped task stays `in_progress` from column to column, so the column
  // is what says where it went.
  if (step) return stepTitle(steps, step)
  return meta(status)?.label ?? status
}

function dotFor(status: string): string {
  return meta(status)?.dot ?? "bg-muted-foreground"
}
