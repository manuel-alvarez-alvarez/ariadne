/**
 * How the facts of a request read: as pills, in its panel and in the table,
 * where a mark says the same in every column. The state is an icon in the table.
 */

import {
  CheckIcon,
  CircleHelpIcon,
  ClockIcon,
  GitMergeIcon,
  GitPullRequestClosedIcon,
  GitPullRequestDraftIcon,
  GitPullRequestIcon,
  LoaderCircleIcon,
  type LucideIcon,
  MinusIcon,
  TriangleAlertIcon,
  XIcon,
} from "lucide-react"

import type { PullRequestDto } from "@/api"

export const CHECKS: Record<string, { label: string; tone: string; dot: string } | undefined> = {
  success: {
    label: "Passing",
    tone: "bg-status-done-soft text-status-done-fg",
    dot: "bg-status-done",
  },
  failure: {
    label: "Failing",
    tone: "bg-status-danger-soft text-status-danger-fg",
    dot: "bg-status-danger",
  },
  pending: {
    label: "Running",
    tone: "bg-status-active-soft text-status-active-fg",
    dot: "bg-status-active",
  },
}

export const REVIEW: Record<string, { label: string; tone: string } | undefined> = {
  approved: { label: "Approved", tone: "bg-status-done-soft text-status-done-fg" },
  changes_requested: {
    label: "Changes requested",
    tone: "bg-status-danger-soft text-status-danger-fg",
  },
  review_required: { label: "Review required", tone: "bg-status-warn-soft text-status-warn-fg" },
}

/** The pill an Ariadne review of the request wears while it is asked. */
export const ARIADNE_REVIEWING = {
  label: "Ariadne reviewing",
  tone: "bg-status-review-soft text-status-review-fg",
}

/** The pill a keeper session wears while it babysits the request by hand. */
export const ARIADNE_BABYSITTING = {
  label: "Ariadne babysitting",
  tone: "bg-status-review-soft text-status-review-fg",
}

export const ARIADNE_RESULT: Record<string, string | undefined> = {
  no_changes_required: "Ariadne: no changes required",
  findings: "Ariadne: findings",
  incomplete: "Ariadne: incomplete review",
}

/**
 * One fact of a table row: its word, its shape and its colour. The colour is the
 * tint and the text of a pill, or the text colour of the state icon.
 */
export type Mark = { label: string; icon: LucideIcon; tone: string }

/**
 * The marks of the table's pills. Each has its own shape. A turning ring is work
 * under way, a clock waits for a person, and a triangle is work cut short.
 */
const good = (label: string): Mark => ({
  label,
  icon: CheckIcon,
  tone: "bg-status-done-soft text-status-done-fg",
})
const bad = (label: string): Mark => ({
  label,
  icon: XIcon,
  tone: "bg-status-danger-soft text-status-danger-fg",
})
const running = (label: string): Mark => ({
  label,
  icon: LoaderCircleIcon,
  tone: "bg-status-active-soft text-status-active-fg",
})
const waiting = (label: string): Mark => ({
  label,
  icon: ClockIcon,
  tone: "bg-status-warn-soft text-status-warn-fg",
})
const cutShort = (label: string): Mark => ({ ...waiting(label), icon: TriangleAlertIcon })
// The muted text colour is under AA contrast on the muted fill.
const none = (label: string): Mark => ({
  label,
  icon: MinusIcon,
  tone: "bg-muted text-foreground/75",
})

/** The mark of a value this app does not know. */
const UNKNOWN: Mark = { ...none("Unknown"), icon: CircleHelpIcon }

const CHECKS_MARKS: Record<string, Mark | undefined> = {
  success: good("Passing"),
  failure: bad("Failing"),
  pending: running("Running"),
  none: none("No checks"),
}

const REVIEW_MARKS: Record<string, Mark | undefined> = {
  approved: good("Approved"),
  changes_requested: bad("Changes requested"),
  review_required: waiting("Review required"),
  none: none("No decision"),
}

const STATE_MARKS: Record<string, Mark | undefined> = {
  open: { label: "Open", icon: GitPullRequestIcon, tone: "text-foreground" },
  draft: { label: "Draft", icon: GitPullRequestDraftIcon, tone: "text-muted-foreground" },
  merged: { label: "Merged", icon: GitMergeIcon, tone: "text-status-review" },
  closed: { label: "Closed", icon: GitPullRequestClosedIcon, tone: "text-status-danger" },
}

const UNKNOWN_STATE: Mark = { ...UNKNOWN, tone: "text-muted-foreground" }

/** The results of an Ariadne review, the worst first: the order hosts are read in. */
const ARIADNE_MARKS = {
  findings: bad("Findings"),
  asked: running("In progress"),
  incomplete: cutShort("Incomplete"),
  unknown: UNKNOWN,
  no_changes_required: good("No changes required"),
  none: none("No review"),
}
const WORST_FIRST = Object.keys(ARIADNE_MARKS) as (keyof typeof ARIADNE_MARKS)[]

export function checksMark(pull: PullRequestDto): Mark {
  return CHECKS_MARKS[pull.checks] ?? UNKNOWN
}

export function reviewMark(pull: PullRequestDto): Mark {
  return REVIEW_MARKS[pull.review_decision] ?? UNKNOWN
}

export function stateMark(pull: PullRequestDto): Mark {
  return STATE_MARKS[pull.state === "open" && pull.draft ? "draft" : pull.state] ?? UNKNOWN_STATE
}

/**
 * The Ariadne review of the newest commit of a request, over the copies of it
 * the hosts hold, the newest first: the worst result among them. A copy still
 * on another commit has no result for this one.
 */
export function ariadneMark(copies: readonly PullRequestDto[]): Mark {
  const results = copies.map((copy): keyof typeof ARIADNE_MARKS => {
    const result = copy.head_sha === copies[0]?.head_sha ? copy.ariadne_review_result : null
    if (!result) return copy.review_asked ? "asked" : "none"
    return result === "findings" || result === "incomplete" || result === "no_changes_required"
      ? result
      : "unknown"
  })
  return ARIADNE_MARKS[WORST_FIRST.find((each) => results.includes(each)) ?? "none"]
}
