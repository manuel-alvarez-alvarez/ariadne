/**
 * The plan document of a goal, in the orchestrator's session: rendered, as a
 * difference from the last revision of the other author, or as text with a
 * mark on the line of each problem. It is not the agent's own plan, which is
 * the checklist above the console's composer.
 *
 * The event stream keeps the last revision and live review state in the query
 * cache, so a save of the orchestrator or the start and end of a review shows
 * by itself. An open draft follows a new revision only while the draft holds
 * no edit. A draft with edits stays as it is, and a notice offers the two ways
 * on: the new version, or the draft on top of it. The daemon refuses a save on
 * an old revision, so the notice is the only way to overwrite one.
 *
 * Send back hands the edited revision to the orchestrator for review; while
 * the review turn runs, saving and approving are paused. Approve starts the
 * plan of the revision on screen. The approved revision then stays here as a
 * record that nobody edits.
 */

import { markdown } from "@codemirror/lang-markdown"
import { EditorView } from "@codemirror/view"
import { useQuery } from "@tanstack/react-query"
import {
  CheckIcon,
  GitCompareArrowsIcon,
  PencilIcon,
  PlayIcon,
  RefreshCwIcon,
  SendIcon,
  TriangleAlertIcon,
  XIcon,
} from "lucide-react"
import { useEffect, useMemo, useRef, useState } from "react"

import type { Host, PlanDocumentDto } from "@/api"
import { DocumentEditor } from "@/components/document-editor"
import { EmptyState } from "@/components/empty-state"
import { ErrorState } from "@/components/error-state"
import { Markdown } from "@/components/markdown"
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert"
import { Badge } from "@/components/ui/badge"
import { Button } from "@/components/ui/button"
import { Skeleton } from "@/components/ui/skeleton"
// Read at the module that owns it: the goals barrel leads back to the session view.
import { goalQueryOptions } from "@/features/goals/queries"
import { describeError, plural } from "@/lib/format"

import { draftKey, moveProblems, type PlanDraft, usePlanDrafts } from "./drafts"
import { PlanChangesView } from "./plan-changes-view"
import {
  planDocumentQueryOptions,
  planDocumentRevisionQueryOptions,
  useApprovePlanDocument,
  useReviewPlanDocument,
  useSavePlanDocument,
} from "./queries"

const LANGUAGE = [markdown(), EditorView.lineWrapping]
const AUTHORS = { user: "You", orchestrator: "Orchestrator" } as const

export function PlanDocumentTab({ host, goalId }: { host: Host; goalId: string }) {
  // The tab of another goal is another tab: it takes no approval, review, or
  // changes-view state over.
  return <GoalPlan key={draftKey(host, goalId)} host={host} goalId={goalId} />
}

function GoalPlan({ host, goalId }: { host: Host; goalId: string }) {
  const read = useQuery(planDocumentQueryOptions(host, goalId))
  const goal = useQuery(goalQueryOptions(host, goalId))
  const approval = useApprovePlanDocument(host, goalId)
  const review = useReviewPlanDocument(host, goalId)
  const [showChanges, setShowChanges] = useState(false)
  const key = draftKey(host, goalId)
  const draft = usePlanDrafts((state) => state.drafts[key])
  const setDraft = usePlanDrafts((state) => state.setDraft)
  const dropDraft = usePlanDrafts((state) => state.dropDraft)
  const document = read.data
  const otherRevision = document?.other_author_revision ?? null
  const comparing = showChanges && otherRevision != null && !draft
  const previous = useQuery({
    ...planDocumentRevisionQueryOptions(host, goalId, otherRevision ?? 0),
    enabled: comparing,
  })
  // A draft with no edit holds nothing that the approved record does not show.
  const spent = document?.approved_revision != null && draft?.text === draft?.base.text
  useEffect(() => {
    if (spent) dropDraft(key)
  }, [spent, key, dropDraft])

  if (!document) {
    return read.isError ? (
      <ErrorState
        title="Could not load the plan document"
        error={read.error}
        onRetry={() => void read.refetch()}
      />
    ) : (
      <Skeleton aria-label="Loading the plan document" className="h-40 w-full" />
    )
  }

  const editable = goal.data?.status === "planning" && document.approved_revision == null
  const reviewing = document.review != null || review.isPending
  if (draft && !spent) {
    return (
      <PlanDocumentEditor
        host={host}
        document={document}
        draft={draft}
        editable={editable}
        approval={approval}
        review={review}
      />
    )
  }

  const edit = editable ? (
    <Button
      size="sm"
      variant="outline"
      disabled={reviewing}
      onClick={() => {
        setShowChanges(false)
        setDraft(key, { base: document, text: document.text })
      }}
    >
      <PencilIcon />
      Edit
    </Button>
  ) : null
  if (document.revision === 0) {
    return (
      <EmptyState
        title="No plan document yet"
        description="The orchestrator writes the plan of this goal here. You can write it too, while the goal is in planning."
        action={edit}
      />
    )
  }

  const currentAuthor = document.author ? AUTHORS[document.author] : null
  const previousAuthor = previous.data?.author ? AUTHORS[previous.data.author] : null
  const comparisonCaption =
    otherRevision != null
      ? `Revision ${otherRevision}${previousAuthor ? ` (${previousAuthor})` : ""} → Revision ${document.revision}${currentAuthor ? ` (${currentAuthor})` : ""}`
      : null

  return (
    <div className="flex min-h-0 flex-1 flex-col gap-3">
      <div className="flex min-h-7 flex-wrap items-center gap-2">
        <RevisionFacts document={document} />
        <div className="ml-auto flex flex-wrap items-center gap-2">
          <Button
            size="sm"
            variant={comparing ? "secondary" : "outline"}
            aria-pressed={comparing}
            disabled={otherRevision == null}
            onClick={() => setShowChanges((on) => !on)}
          >
            <GitCompareArrowsIcon />
            Changes
          </Button>
          {editable ? (
            <>
              {edit}
              <SendBackButton
                document={document}
                review={review}
                reviewing={reviewing}
                approvalPending={approval.isPending}
              />
              <ApproveButton document={document} approval={approval} reviewing={reviewing} />
            </>
          ) : null}
        </div>
      </div>
      <ReviewNotice document={document} />
      <ReviewError document={document} review={review} />
      <ApprovalError document={document} approval={approval} />
      <Problems document={document} />
      {comparing ? (
        <div className="flex min-h-0 flex-1 flex-col gap-2">
          {comparisonCaption ? (
            <p className="shrink-0 text-muted-foreground text-xs">{comparisonCaption}</p>
          ) : null}
          {previous.data ? (
            <PlanChangesView
              original={previous.data.text}
              current={document.text}
              label={`Changes from revision ${previous.data.revision} to revision ${document.revision}`}
            />
          ) : previous.isError ? (
            <ErrorState
              title="Could not load the previous revision"
              error={previous.error}
              onRetry={() => void previous.refetch()}
            />
          ) : (
            <Skeleton aria-label="Loading changes" className="h-40 w-full" />
          )}
        </div>
      ) : (
        <div className="min-h-0 flex-1 overflow-y-auto">
          <Markdown>{document.text}</Markdown>
        </div>
      )}
    </div>
  )
}

/** Which revision it is, who saved it, and how many problems it has. */
function RevisionFacts({ document }: { document: PlanDocumentDto }) {
  if (document.revision === 0) return <Badge variant="outline">Not saved yet</Badge>
  const count = document.problems.length
  return (
    <>
      <Badge variant="outline">Revision {document.revision}</Badge>
      {document.author ? <Badge variant="secondary">{AUTHORS[document.author]}</Badge> : null}
      {document.approved_revision === document.revision ? <Badge>Approved</Badge> : null}
      <Badge variant={count ? "destructive" : "secondary"}>{plural(count, "problem")}</Badge>
    </>
  )
}

type Approval = ReturnType<typeof useApprovePlanDocument>
type Review = ReturnType<typeof useReviewPlanDocument>

/** Sends `document`, the revision on screen, back to the orchestrator for review. */
function SendBackButton({
  document,
  review,
  reviewing,
  approvalPending,
  unsaved = false,
}: {
  document: PlanDocumentDto
  review: Review
  reviewing: boolean
  approvalPending: boolean
  /** Whether the screen shows an edit that no revision holds. */
  unsaved?: boolean
}) {
  return (
    <Button
      size="sm"
      variant="outline"
      disabled={unsaved || document.revision === 0 || reviewing || approvalPending}
      onClick={() => review.mutate(document.revision)}
    >
      <SendIcon />
      {review.isPending ? "Sending back…" : "Send back"}
    </Button>
  )
}

/** Starts the plan of `document`, the revision on screen. */
function ApproveButton({
  document,
  approval,
  reviewing,
  unsaved = false,
}: {
  document: PlanDocumentDto
  approval: Approval
  reviewing: boolean
  /** Whether the screen shows an edit that no revision holds. */
  unsaved?: boolean
}) {
  return (
    <Button
      size="sm"
      disabled={
        unsaved ||
        document.revision === 0 ||
        document.problems.length > 0 ||
        reviewing ||
        approval.isPending
      }
      onClick={() => approval.mutate(document.revision)}
    >
      <PlayIcon />
      {approval.isPending ? "Approving…" : "Approve"}
    </Button>
  )
}

/** Shown while the orchestrator is reviewing the plan document. */
function ReviewNotice({ document }: { document: PlanDocumentDto }) {
  if (!document.review) return null
  return (
    <Alert role="status">
      <RefreshCwIcon className="animate-spin" />
      <AlertTitle>Review in progress</AlertTitle>
      <AlertDescription>
        The orchestrator is reviewing revision {document.review.revision}. Saving and approving are
        paused until the review ends.
      </AlertDescription>
    </Alert>
  )
}

/** Why the daemon refused a send back of `document`, until a new revision replaces it. */
function ReviewError({ document, review }: { document: PlanDocumentDto; review: Review }) {
  if (!review.error || review.variables !== document.revision) return null
  return (
    <p role="alert" className="max-h-32 shrink-0 overflow-y-auto text-destructive text-sm">
      {describeError(review.error)}
    </p>
  )
}

/** Why the daemon refused the approval of `document`, until a new revision replaces it. */
function ApprovalError({ document, approval }: { document: PlanDocumentDto; approval: Approval }) {
  if (!approval.error || approval.variables !== document.revision) return null
  return (
    <p role="alert" className="max-h-32 shrink-0 overflow-y-auto text-destructive text-sm">
      {describeError(approval.error)}
    </p>
  )
}

/** The problems of a revision in words, for a reader the marks do not reach. */
function Problems({ document }: { document: PlanDocumentDto }) {
  if (document.problems.length === 0) return null
  return (
    <ul
      aria-label={`Problems of revision ${document.revision}`}
      className="max-h-32 shrink-0 overflow-y-auto rounded-md border px-3 py-2 text-sm"
    >
      {document.problems.map(({ line, message }, index) => (
        // biome-ignore lint/suspicious/noArrayIndexKey: two problems can say the same of one line
        <li key={`${line} ${index} ${message}`} className="flex gap-2">
          <span className="shrink-0 text-muted-foreground tabular-nums">Line {line}</span>
          <span className="min-w-0 break-words">{message}</span>
        </li>
      ))}
    </ul>
  )
}

function PlanDocumentEditor({
  host,
  document,
  draft,
  editable,
  approval,
  review,
}: {
  host: Host
  /** The last revision. */
  document: PlanDocumentDto
  draft: PlanDraft
  /** Whether the goal still takes a save. */
  editable: boolean
  approval: Approval
  review: Review
}) {
  const goalId = document.goal_id
  const key = draftKey(host, goalId)
  const setDraft = usePlanDrafts((state) => state.setDraft)
  const dropDraft = usePlanDrafts((state) => state.dropDraft)
  const save = useSavePlanDocument(host, goalId)

  const { base, text } = draft
  const dirty = text !== base.text
  const newer = document.revision > base.revision
  const reviewing = document.review != null || review.isPending
  // The new revision holds this very text, or the draft holds no edit to lose.
  const follows = newer && (!dirty || document.text === text)
  // The refusal of a save was of the old revision, so it goes with it.
  const { isError: refused, reset: dropRefusal } = save
  useEffect(() => {
    if (!follows) return
    if (refused) dropRefusal()
    setDraft(key, { base: document, text: document.text })
  }, [follows, key, document, setDraft, refused, dropRefusal])
  function rebase(next: string) {
    dropRefusal()
    setDraft(key, { base: document, text: next })
  }
  // While a save is under way, a new revision is likely the one it made.
  const changedElsewhere = newer && !follows && !save.isPending

  // The editor moves its marks with each edit. They are placed on the draft
  // once for each base, so they are not read against the text it became.
  const latest = useRef(text)
  latest.current = text
  const problems = useMemo(() => moveProblems(base.problems, base.text, latest.current), [base])
  const unsaved = dirty || newer || save.isPending

  return (
    <div className="flex min-h-0 flex-1 flex-col gap-3">
      <div className="flex min-h-7 flex-wrap items-center gap-2">
        <RevisionFacts document={base} />
        {dirty ? <Badge variant="outline">Unsaved changes</Badge> : null}
        <div className="ml-auto flex flex-wrap items-center gap-2">
          <Button
            size="sm"
            disabled={!dirty || !editable || changedElsewhere || reviewing || save.isPending}
            onClick={() => save.mutate({ text, base_revision: base.revision })}
          >
            <CheckIcon />
            {save.isPending ? "Saving…" : "Save"}
          </Button>
          <Button size="sm" variant="ghost" onClick={() => dropDraft(key)}>
            <XIcon />
            {dirty ? "Discard" : "Close"}
          </Button>
          {editable ? (
            <>
              <SendBackButton
                document={base}
                review={review}
                reviewing={reviewing}
                approvalPending={approval.isPending}
                unsaved={unsaved}
              />
              <ApproveButton
                document={base}
                approval={approval}
                reviewing={reviewing}
                unsaved={unsaved}
              />
            </>
          ) : null}
        </div>
      </div>

      <ReviewNotice document={document} />
      {changedElsewhere ? (
        <Alert>
          <RefreshCwIcon />
          <AlertTitle>The plan document changed elsewhere</AlertTitle>
          <AlertDescription>
            <p>
              Revision {document.revision} is newer than your draft. Your edits are kept here. A
              save of your draft replaces the new version.
            </p>
            <div className="mt-2 flex flex-wrap gap-2">
              <Button size="sm" variant="outline" onClick={() => rebase(document.text)}>
                Load new version
              </Button>
              <Button size="sm" variant="outline" onClick={() => rebase(text)}>
                Keep my draft
              </Button>
            </div>
          </AlertDescription>
        </Alert>
      ) : null}
      {editable ? null : (
        <Alert>
          <TriangleAlertIcon />
          <AlertTitle>The goal is not in planning</AlertTitle>
          <AlertDescription>The plan document takes no more saves.</AlertDescription>
        </Alert>
      )}
      {save.error && !changedElsewhere ? (
        <p role="alert" className="text-destructive text-sm">
          {describeError(save.error)}
        </p>
      ) : null}
      <ReviewError document={base} review={review} />
      <ApprovalError document={base} approval={approval} />
      <Problems document={base} />

      <span id="plan-document-label" className="sr-only">
        Plan document
      </span>
      <div className="flex min-h-0 flex-1 flex-col">
        <DocumentEditor
          id="plan-document"
          labelId="plan-document-label"
          value={text}
          onChange={(next) => setDraft(key, { base: draftBase(key, base), text: next })}
          language={LANGUAGE}
          problems={problems}
        />
      </div>
    </div>
  )
}

/** The base of the draft now: the editor can tell of an edit before the next render. */
function draftBase(key: string, fallback: PlanDocumentDto): PlanDocumentDto {
  return usePlanDrafts.getState().drafts[key]?.base ?? fallback
}
