/**
 * How a request's checks and review decision read as pills, in the table
 * and in its panel alike. The table labels missing and unknown states explicitly.
 */

/** What the table's CI block reads where it names a state the panel does not. */
export const TABLE_CHECKS_LABEL: Record<string, string | undefined> = {
  pending: "Pending",
  none: "No checks",
}

/** The request's own state, the third block of the table's Status column. */
export const REQUEST_STATE: Record<string, { label: string; tone?: string } | undefined> = {
  draft: { label: "Draft" },
  active: { label: "Active", tone: "bg-status-active-soft text-status-active-fg" },
  merged: { label: "Merged", tone: "bg-status-review-soft text-status-review-fg" },
  closed: { label: "Closed", tone: "bg-status-danger-soft text-status-danger-fg" },
}

/** Which {@link REQUEST_STATE} a request is in: an open one is a draft or active. */
export function requestState(pull: { state: string; draft: boolean }): string {
  return pull.state === "open" ? (pull.draft ? "draft" : "active") : pull.state
}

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

/** The pill of the Ariadne result beside the table's Reviewing pill, for the current head. */
export const REVIEWING_RESULT: Record<string, { label: string; tone?: string } | undefined> = {
  no_changes_required: { label: "Approved", tone: "bg-status-done-soft text-status-done-fg" },
  findings: { label: "Findings", tone: "bg-status-warn-soft text-status-warn-fg" },
  incomplete: { label: "Incomplete" },
}

export const ARIADNE_RESULT: Record<string, string | undefined> = {
  no_changes_required: "Ariadne: no changes required",
  findings: "Ariadne: findings",
  incomplete: "Ariadne: incomplete review",
}
