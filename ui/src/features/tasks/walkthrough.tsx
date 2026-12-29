/**
 * The walkthrough of a change in the worktree browser (044): the card of each
 * step, which stands in the diff at the lines the step is about, the bar that
 * moves from step to step, and where the explanation stands while it has none.
 */

import { ChevronDownIcon, ChevronUpIcon, LoaderCircleIcon } from "lucide-react"
import { Link } from "react-router-dom"

import type { ExplanationDto, TreeEntryDto } from "@/api"
import { ErrorState } from "@/components/error-state"
import { Markdown } from "@/components/markdown"
import { Button } from "@/components/ui/button"
import { cn, plural } from "@/lib/format"
import { usePanelSessionTo } from "@/routes/paths"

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

/** Where the explanation stands while it has no steps to show, or where they are of an older head. */
export function ExplanationNotice({
  explanation,
  error,
  onRetry,
  head,
  onExplain,
  explaining,
}: {
  explanation: ExplanationDto | null | undefined
  /** Why the explanation could not be read. */
  error: unknown
  onRetry: () => void
  /** The head of the change the browser shows. */
  head: string
  onExplain: () => void
  explaining: boolean
}) {
  const moved = explanation != null && explanation.head_sha !== head
  const running = explanation?.status === "running"
  const failed = explanation?.status === "failed"
  if (!error && !moved && !running && !failed) return null
  return (
    <section aria-label="Explanation" className="space-y-2 text-sm">
      {error ? (
        <ErrorState title="Could not load the explanation" error={error} onRetry={onRetry} />
      ) : null}
      {moved || running || failed ? (
        <div className="flex flex-wrap items-center gap-x-3 gap-y-1">
          {moved ? (
            <p className="text-muted-foreground">The change moved since this explanation.</p>
          ) : null}
          {running ? <Running sessionId={explanation.session_id} /> : null}
          {failed ? (
            <>
              <p className="font-medium">The explanation failed</p>
              <p className="min-w-0 break-words text-muted-foreground">{explanation.error}</p>
            </>
          ) : null}
          {running ? null : (
            <Button variant="outline" size="sm" pending={explaining} onClick={onExplain}>
              Explain again
            </Button>
          )}
        </div>
      ) : null}
    </section>
  )
}

function Running({ sessionId }: { sessionId: string }) {
  const to = usePanelSessionTo(sessionId)
  return (
    <>
      <p role="status" className="flex items-center gap-2 text-muted-foreground">
        <LoaderCircleIcon className="size-3.5 animate-spin" />
        Explaining the change…
      </p>
      <Link to={to} replace className="underline underline-offset-3">
        Explainer session
      </Link>
    </>
  )
}

/** The step the reader is on, and the way to the ones beside it. */
export function StepBar({
  count,
  current,
  onGo,
}: {
  count: number
  /** `-1` before the first step. */
  current: number
  onGo: (index: number) => void
}) {
  return (
    // biome-ignore lint/a11y/useSemanticElements: a fieldset is a form's
    <div role="group" aria-label="Steps" className="flex items-center gap-1">
      <span className="text-sm whitespace-nowrap text-muted-foreground">
        {current < 0 ? plural(count, "step") : `Step ${current + 1} of ${count}`}
      </span>
      <Button
        variant="ghost"
        size="icon-sm"
        aria-label="Previous step"
        disabled={current <= 0}
        onClick={() => onGo(current - 1)}
      >
        <ChevronUpIcon />
      </Button>
      <Button
        variant="ghost"
        size="icon-sm"
        aria-label="Next step"
        disabled={current >= count - 1}
        onClick={() => onGo(current + 1)}
      >
        <ChevronDownIcon />
      </Button>
    </div>
  )
}

export function StepCard({
  step,
  current,
  entries,
  onOpen,
}: {
  step: Step
  /** The step bar is on this step. */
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
      className={cn("rounded-md border bg-card p-2 text-card-foreground", current && "border-ring")}
    >
      <h3 className="text-sm font-medium">{step.title}</h3>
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
