/**
 * The walkthrough of a change in the worktree browser (explanations): the card of each
 * step, which stands in the diff at the lines the step is about, and why there
 * is none of the head on show. The control of the toolbar, which starts an
 * explanation and moves over its steps, is `explain-control.tsx`.
 */

import { LightbulbIcon } from "lucide-react"

import type { ExplanationDto, TreeEntryDto } from "@/api"
import { ErrorState } from "@/components/error-state"
import { Markdown } from "@/components/markdown"
import { SectionTitle } from "@/components/section-title"
import { Button } from "@/components/ui/button"
import { cn } from "@/lib/format"

type Step = ExplanationDto["steps"][number]

/** A file and the lines of it to open, as the browser's `open` takes them. */
interface StepTarget {
  path: string
  start: number
  end: number
  side: "old" | "new"
}

/**
 * The entry of the tree a path names. A renamed file is listed under its new
 * path, and an anchor or a reference may name the path it had.
 */
export function entryOf(
  entries: TreeEntryDto[],
  path: string,
  side: StepTarget["side"],
): TreeEntryDto | undefined {
  const current = entries.find((entry) => entry.path === path)
  const renamed = entries.find((entry) => entry.from_path === path)
  return side === "old" ? (renamed ?? current) : (current ?? renamed)
}

/** Why there is no explanation of the head on show: it failed, it is of an older head, or it could not be read. */
export function ExplanationNotice({
  explanation,
  error,
  onRetry,
  head,
  onExplain,
}: {
  explanation: ExplanationDto | null | undefined
  /** Why the explanation could not be read. */
  error: unknown
  onRetry: () => void
  /** The head of the change the browser shows. */
  head: string
  /** Opens the picker of the control. */
  onExplain: () => void
}) {
  // A running one shows in the control alone.
  const ended = explanation && explanation.status !== "running" ? explanation : undefined
  const moved = ended !== undefined && ended.head_sha !== head
  const failed = ended?.status === "failed"
  if (!error && !moved && !failed) return null
  return (
    <section aria-label="Explanation" className="space-y-2 text-sm">
      {error ? (
        <ErrorState title="Could not load the explanation" error={error} onRetry={onRetry} />
      ) : null}
      {moved || failed ? (
        <div className="flex flex-wrap items-center gap-x-3 gap-y-1">
          {moved ? (
            <p className="text-muted-foreground">The change moved since this explanation.</p>
          ) : null}
          {failed ? (
            <>
              <p className="font-medium">The explanation failed</p>
              <p className="min-w-0 break-words text-muted-foreground">{ended.error}</p>
            </>
          ) : null}
          <Button variant="outline" size="sm" onClick={onExplain}>
            Explain again
          </Button>
        </div>
      ) : null}
    </section>
  )
}

export function StepCard({
  step,
  number,
  count,
  current,
  entries,
  onOpen,
}: {
  step: Step
  /** Its place in the walkthrough, from 1, of `count` steps. */
  number: number
  count: number
  /** The control is on this step. */
  current: boolean
  entries: TreeEntryDto[]
  /** A reference in the body was picked. */
  onOpen: (target: StepTarget) => void
}) {
  function openReference(path: string, start: number, end: number) {
    const entry = entryOf(entries, path, "new")
    if (!entry) return
    // A deleted file, and the path a renamed one had, are of the old side alone.
    const side = entry.change === "deleted" || entry.path !== path ? "old" : "new"
    onOpen({ path: entry.path, start, end, side })
  }

  return (
    <article
      aria-label={step.title}
      aria-current={current ? "step" : undefined}
      className={cn(
        "rounded-md border border-l-4 border-l-primary bg-card p-2 text-card-foreground",
        current && "border-ring",
      )}
    >
      <div className="flex items-start gap-1.5 text-sm">
        <LightbulbIcon className="mt-0.5 size-4 shrink-0 text-primary" />
        <SectionTitle className="min-w-0 flex-1 break-words">{step.title}</SectionTitle>
        <span className="shrink-0 font-mono text-xs leading-5 text-muted-foreground">
          {number}/{count}
        </span>
      </div>
      <Markdown
        className="mt-1"
        references={{
          known: (path) => entryOf(entries, path, "new") !== undefined,
          open: openReference,
        }}
      >
        {step.body}
      </Markdown>
    </article>
  )
}
