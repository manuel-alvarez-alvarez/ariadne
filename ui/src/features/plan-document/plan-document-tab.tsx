/**
 * The plan document of a goal, in the orchestrator's session: rendered, or as
 * text with a mark on the line of each problem. It is not the agent's own
 * plan, which is the checklist above the console's composer.
 *
 * The event stream keeps the last revision in the query cache, so a save of
 * the orchestrator shows by itself. An open draft follows it only while the
 * draft holds no edit. A draft with edits stays as it is, and a notice offers
 * the two ways on: the new version, or the draft on top of it. The daemon
 * refuses a save on an old revision, so the notice is the only way to
 * overwrite one.
 */

import { markdown } from "@codemirror/lang-markdown"
import { EditorView } from "@codemirror/view"
import { useQuery } from "@tanstack/react-query"
import { CheckIcon, PencilIcon, RefreshCwIcon, TriangleAlertIcon, XIcon } from "lucide-react"
import { useEffect, useMemo, useRef } from "react"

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
import { planDocumentQueryOptions, useSavePlanDocument } from "./queries"

const LANGUAGE = [markdown(), EditorView.lineWrapping]
const AUTHORS = { user: "You", orchestrator: "Orchestrator" } as const

export function PlanDocumentTab({ host, goalId }: { host: Host; goalId: string }) {
  const read = useQuery(planDocumentQueryOptions(host, goalId))
  const goal = useQuery(goalQueryOptions(host, goalId))
  const key = draftKey(host, goalId)
  const draft = usePlanDrafts((state) => state.drafts[key])
  const setDraft = usePlanDrafts((state) => state.setDraft)
  const document = read.data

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

  const editable = goal.data?.status === "planning"
  if (draft) {
    return (
      // A draft of another goal is another editor.
      <PlanDocumentEditor
        key={key}
        host={host}
        document={document}
        draft={draft}
        editable={editable}
      />
    )
  }

  const edit = editable ? (
    <Button
      size="sm"
      variant="outline"
      onClick={() => setDraft(key, { base: document, text: document.text })}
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
  return (
    <div className="flex min-h-0 flex-1 flex-col gap-3">
      <div className="flex min-h-7 flex-wrap items-center gap-2">
        <RevisionFacts document={document} />
        <div className="ml-auto flex gap-2">{edit}</div>
      </div>
      <Problems document={document} />
      <div className="min-h-0 flex-1 overflow-y-auto">
        <Markdown>{document.text}</Markdown>
      </div>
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
      <Badge variant={count ? "destructive" : "secondary"}>{plural(count, "problem")}</Badge>
    </>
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
}: {
  host: Host
  /** The last revision. */
  document: PlanDocumentDto
  draft: PlanDraft
  /** Whether the goal still takes a save. */
  editable: boolean
}) {
  const goalId = document.goal_id
  const key = draftKey(host, goalId)
  const setDraft = usePlanDrafts((state) => state.setDraft)
  const dropDraft = usePlanDrafts((state) => state.dropDraft)
  const save = useSavePlanDocument(host, goalId)

  const { base, text } = draft
  const dirty = text !== base.text
  const newer = document.revision > base.revision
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

  return (
    <div className="flex min-h-0 flex-1 flex-col gap-3">
      <div className="flex min-h-7 flex-wrap items-center gap-2">
        <RevisionFacts document={base} />
        {dirty ? <Badge variant="outline">Unsaved changes</Badge> : null}
        <div className="ml-auto flex gap-2">
          <Button
            size="sm"
            disabled={!dirty || !editable || changedElsewhere || save.isPending}
            onClick={() => save.mutate({ text, base_revision: base.revision })}
          >
            <CheckIcon />
            {save.isPending ? "Saving…" : "Save"}
          </Button>
          <Button size="sm" variant="ghost" onClick={() => dropDraft(key)}>
            <XIcon />
            {dirty ? "Discard" : "Close"}
          </Button>
        </div>
      </div>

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
