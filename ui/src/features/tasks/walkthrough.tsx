/**
 * The walkthrough of a change beside the worktree browser (044): the steps the
 * explainer submitted, each opening its file at its lines, or where the
 * explanation stands while it has none.
 */

import { ChevronDownIcon, ChevronUpIcon, LoaderCircleIcon } from "lucide-react"
import { useEffect, useRef } from "react"
import { Link } from "react-router-dom"

import type { AnchorDto, ExplanationDto, TreeEntryDto } from "@/api"
import { ErrorState } from "@/components/error-state"
import { Markdown } from "@/components/markdown"
import { Button } from "@/components/ui/button"
import { cn, plural } from "@/lib/format"
import { usePanelSessionTo } from "@/routes/paths"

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
function entryOf(
  entries: TreeEntryDto[],
  path: string,
  side: StepTarget["side"],
): TreeEntryDto | undefined {
  const current = entries.find((entry) => entry.path === path)
  const renamed = entries.find((entry) => entry.from_path === path)
  return side === "old" ? (renamed ?? current) : (current ?? renamed)
}

export function Walkthrough({
  explanation,
  error,
  onRetry,
  head,
  entries,
  step,
  onStep,
  onOpen,
  onExplain,
  explaining,
}: {
  explanation: ExplanationDto | null | undefined
  /** Why the explanation could not be read. */
  error: unknown
  onRetry: () => void
  /** The head of the change the browser shows. */
  head: string
  entries: TreeEntryDto[]
  /** The step the reader is on; `-1` before the first. */
  step: number
  onStep: (index: number) => void
  onOpen: (target: StepTarget) => void
  onExplain: () => void
  explaining: boolean
}) {
  const moved = explanation != null && explanation.head_sha !== head
  const running = explanation?.status === "running"
  const failed = explanation?.status === "failed"
  const again = (
    <Button variant="outline" size="sm" pending={explaining} onClick={onExplain}>
      Explain again
    </Button>
  )
  return (
    <section aria-label="Walkthrough" className="flex min-h-0 flex-col gap-2 rounded-lg border p-3">
      <h3 className="text-sm font-medium">Walkthrough</h3>
      {error ? (
        <ErrorState title="Could not load the explanation" error={error} onRetry={onRetry} />
      ) : null}
      {moved ? (
        <div className="flex flex-col items-start gap-2 text-sm text-muted-foreground">
          <p>The change moved since this explanation.</p>
          {running || failed ? null : again}
        </div>
      ) : null}
      {running ? <Running sessionId={explanation.session_id} /> : null}
      {failed ? (
        <div className="flex flex-col items-start gap-2 text-sm">
          <p className="font-medium">The explanation failed</p>
          <p className="break-words text-muted-foreground">{explanation.error}</p>
          {again}
        </div>
      ) : null}
      {explanation?.status === "done" ? (
        <Steps
          steps={explanation.steps}
          entries={entries}
          current={step}
          onStep={onStep}
          onOpen={onOpen}
        />
      ) : null}
    </section>
  )
}

function Running({ sessionId }: { sessionId: string }) {
  const to = usePanelSessionTo(sessionId)
  return (
    <div className="flex flex-col items-start gap-2 text-sm">
      <p role="status" className="flex items-center gap-2 text-muted-foreground">
        <LoaderCircleIcon className="size-3.5 animate-spin" />
        Explaining the change…
      </p>
      <Link to={to} replace className="underline underline-offset-3">
        Explainer session
      </Link>
    </div>
  )
}

function Steps({
  steps,
  entries,
  current,
  onStep,
  onOpen,
}: {
  steps: ExplanationDto["steps"]
  entries: TreeEntryDto[]
  current: number
  onStep: (index: number) => void
  onOpen: (target: StepTarget) => void
}) {
  const list = useRef<HTMLOListElement>(null)

  // Scrolls the list's own box alone: the panel's scroll belongs to the opened file.
  useEffect(() => {
    const item = list.current?.children[current]
    if (item instanceof HTMLElement) list.current?.scrollTo?.({ top: item.offsetTop })
  }, [current])

  function openAnchor({ path, start_line, end_line, side }: AnchorDto) {
    onOpen({
      path: entryOf(entries, path, side)?.path ?? path,
      start: start_line,
      end: end_line,
      side,
    })
  }

  function go(index: number) {
    onStep(index)
    const anchor = steps[index]?.anchors[0]
    if (anchor) openAnchor(anchor)
  }

  function openReference(path: string, start: number, end: number) {
    const entry = entryOf(entries, path, "new")
    if (!entry) return
    // A deleted file, and the path a renamed one had, are of the old side alone.
    const side = entry.change === "deleted" || entry.path !== path ? "old" : "new"
    onOpen({ path: entry.path, start, end, side })
  }

  return (
    <>
      <div className="flex items-center gap-1">
        <span className="mr-auto text-xs text-muted-foreground">
          {current < 0 ? plural(steps.length, "step") : `Step ${current + 1} of ${steps.length}`}
        </span>
        <Button
          variant="ghost"
          size="icon-sm"
          aria-label="Previous step"
          disabled={current <= 0}
          onClick={() => go(current - 1)}
        >
          <ChevronUpIcon />
        </Button>
        <Button
          variant="ghost"
          size="icon-sm"
          aria-label="Next step"
          disabled={current >= steps.length - 1}
          onClick={() => go(current + 1)}
        >
          <ChevronDownIcon />
        </Button>
      </div>
      <ol ref={list} className="relative flex min-h-0 flex-col gap-2 overflow-y-auto">
        {steps.map((each, index) => (
          <li
            // The steps of one explanation never move.
            // biome-ignore lint/suspicious/noArrayIndexKey: a step has no id
            key={index}
            aria-current={index === current ? "step" : undefined}
            className={cn("rounded-md border p-2", index === current && "border-ring bg-muted/40")}
          >
            <button
              type="button"
              onClick={() => go(index)}
              className="w-full rounded text-left text-sm font-medium hover:underline focus-visible:outline-2"
            >
              {each.title}
            </button>
            <Markdown
              className="mt-1"
              references={{
                known: (path) => entryOf(entries, path, "new") !== undefined,
                open: (path, start, end) => {
                  onStep(index)
                  openReference(path, start, end)
                },
              }}
            >
              {each.body}
            </Markdown>
            {each.anchors.length > 0 ? (
              <ul aria-label="Anchors" className="mt-2 flex flex-col items-start gap-1">
                {each.anchors.map((anchor) => {
                  const lines =
                    anchor.end_line === anchor.start_line
                      ? `${anchor.start_line}`
                      : `${anchor.start_line}-${anchor.end_line}`
                  const label = `${anchor.path}:${lines}${anchor.side === "old" ? " (old)" : ""}`
                  return (
                    <li key={label}>
                      <button
                        type="button"
                        onClick={() => {
                          onStep(index)
                          openAnchor(anchor)
                        }}
                        className="rounded text-left font-mono text-xs break-all text-muted-foreground hover:underline focus-visible:outline-2"
                      >
                        {label}
                      </button>
                    </li>
                  )
                })}
              </ul>
            ) : null}
          </li>
        ))}
      </ol>
    </>
  )
}
