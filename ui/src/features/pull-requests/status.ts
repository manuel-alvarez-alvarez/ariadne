/**
 * How a request's checks and review decision read as pills, in the table
 * and in its panel alike. The table labels missing and unknown states explicitly.
 */

/** What a table pill reads for a value this app does not know. */
export const UNKNOWN = "Unknown"

/** What the table's CI pill reads where it names a state the panel does not. */
export const TABLE_CHECKS_LABEL: Record<string, string | undefined> = {
  pending: "Pending",
  none: "No checks",
}

/**
 * The request's own state, the third pill of the table's Status column. An
 * open request is the list's usual case, so Draft and Active wear no colour
 * and leave it to the checks and the approval; their icons tell them apart.
 */
export const REQUEST_STATE: Record<string, { label: string; tone?: string } | undefined> = {
  draft: { label: "Draft" },
  active: { label: "Active" },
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

/**
 * The pill of a Review or Babysit line of the table's Ariadne column: Approved
 * once its work is approved, else Ongoing.
 */
export const SESSION_PROGRESS = {
  ongoing: { label: "Ongoing", tone: "bg-status-review-soft text-status-review-fg" },
  approved: { label: "Approved", tone: "bg-status-done-soft text-status-done-fg" },
}

export const ARIADNE_RESULT: Record<string, string | undefined> = {
  no_changes_required: "Ariadne: no changes required",
  findings: "Ariadne: findings",
  incomplete: "Ariadne: incomplete review",
}
