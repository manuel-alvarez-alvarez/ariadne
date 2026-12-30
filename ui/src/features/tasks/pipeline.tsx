/**
 * A task's workflow as a mini pipeline, for a row of the goals board: one
 * small mark for each step, joined by a line, then the name of the step the
 * task is in. A check is a step the task has been through, a filled mark the
 * one it is in, a ring one still ahead. Every step has its mark, however long
 * the workflow is: a long one has smaller marks, on several lines of the row.
 *
 * A task with no workflow has no step to mark: the cell names the model of its
 * one agent instead.
 *
 * Each mark's tooltip says what the step is and who works it, which only the
 * whole task has (`useLookedAtTask`). The marks sit inside the row's link, so
 * none is a tab stop: the row's hidden hints say the same.
 */

import { CheckIcon } from "lucide-react"
import { type CSSProperties, Fragment } from "react"

import type { Host, TaskRowDto } from "@/api"
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip"
import { cn } from "@/lib/format"
import { AgentLines, type LookedAtTask } from "./step-track"
import { describedSteps, soloAgent, type TrackStep } from "./steps"
import { type StepState, stepState } from "./workflow-steps"

const NOT_A_STOP = -1

const MARK: Record<StepState, string> = {
  // A ring inside the mark, not a border, which would keep a small mark at 2 px.
  done: "bg-status-done text-background",
  current: "bg-status-active",
  ahead: "bg-background inset-ring inset-ring-muted-foreground/50",
}

/** One mark at its full size, in rem. */
const MARK_REM = 0.75
/** The line between two marks, in rem; a long workflow has short ones. */
const linkRem = (count: number) => (count > 8 ? 0.125 : 0.375)

/** What the marks take of the height of a row, in rem. */
const HEIGHT_REM = 1.5
/** The width that the narrowest board has for the marks, in rem. */
const NARROWEST_REM = 8.5
/** A mark with its line that is this wide is easy to see, so no more lines are made. */
const CLEAR_REM = 0.5

/**
 * How the marks of a workflow of `count` steps stand: on one line, or for a
 * long one on several, so that no mark is too small to see or to point at.
 * `rem` is the most that one mark takes with its line.
 */
function marksLayout(count: number) {
  const full = MARK_REM + linkRem(count)
  const at = (lines: number) => {
    const perLine = Math.ceil(count / lines)
    const rem = lines === 1 ? full : Math.min(full, HEIGHT_REM / lines)
    return { lines, perLine, rem, narrowest: Math.min(rem, NARROWEST_REM / perLine) }
  }
  let best = at(1)
  while (best.narrowest < CLEAR_REM) {
    const next = at(best.lines + 1)
    if (next.narrowest <= best.narrowest) break
    best = next
  }
  return { ...best, mark: MARK_REM / full }
}

/** The width, in rem, that the marks of a workflow of `count` steps take at their full size. */
export function pipelineWidth(count: number): number {
  if (count === 0) return 0
  const { perLine, rem } = marksLayout(count)
  return perLine * rem
}

/** The grid of the marks, each after its line; `--room` is the width they may take. */
function marksStyle(count: number): CSSProperties {
  const { lines, perLine, rem, mark } = marksLayout(count)
  const link = `calc(var(--unit) * ${1 - mark})`
  const dot = `calc(var(--unit) * ${mark})`
  return {
    "--unit": `min(var(--room) / ${perLine}, ${rem}rem)`,
    gridAutoRows: "var(--unit)",
    // The first mark has no line before it. On several lines it keeps the
    // place of one, so that the marks stand in columns.
    gridTemplateColumns:
      lines > 1
        ? `repeat(${perLine}, ${link} ${dot})`
        : `${dot}${count > 1 ? ` repeat(${count - 1}, ${link} ${dot})` : ""}`,
  } as CSSProperties
}

/** The one agent of a task with no workflow works no column: its step is empty. */
const NO_STEP: TrackStep = { id: "", title: "" }

export function Pipeline({
  task,
  looked,
  steps: columns,
  host,
}: {
  task: TaskRowDto
  looked: LookedAtTask
  steps: readonly TrackStep[]
  /** The host the row's own panel link carries, which its session links share. */
  host: Host
}) {
  if (columns.length === 0) {
    const agent = soloAgent(task, looked.task)
    if (!agent) return null
    return (
      <Tooltip>
        <TooltipTrigger
          tabIndex={NOT_A_STOP}
          render={<span data-model className="min-w-0 truncate" />}
        >
          {agent.model}
        </TooltipTrigger>
        <TooltipContent className="max-w-64 flex-col items-start gap-0.5">
          <AgentLines looked={looked} host={host} step={NO_STEP} steps={[]} />
        </TooltipContent>
      </Tooltip>
    )
  }
  const steps = describedSteps(columns, looked.task)
  const current = steps.findIndex((step) => step.id === task.step)
  const marksOnLines = marksLayout(steps.length).lines > 1
  return (
    <>
      <ol
        aria-label="Workflow steps"
        style={marksStyle(steps.length)}
        className={cn(
          "grid shrink-0 items-center [--room:100cqw]",
          // From this width on the name of the step stands beside the marks.
          current >= 0 && "@min-[60rem]/board:[--room:calc(100cqw-4rem)]",
        )}
      >
        {steps.map((step, index) => {
          const state = stepState(task, index, current)
          return (
            <Fragment key={step.id}>
              {index > 0 && (
                <li
                  role="presentation"
                  data-step-link
                  className={cn(
                    "h-px min-w-0",
                    state === "ahead" ? "bg-muted-foreground/40" : "bg-status-done",
                  )}
                />
              )}
              <li
                aria-current={state === "current" ? "step" : undefined}
                data-step-state={state}
                className={cn("flex min-w-0", index === 0 && marksOnLines && "col-start-2")}
              >
                <Tooltip>
                  <TooltipTrigger
                    tabIndex={NOT_A_STOP}
                    aria-label={step.title}
                    render={
                      <span
                        className={cn(
                          "flex aspect-square min-h-0 w-full items-center justify-center rounded-full",
                          MARK[state],
                        )}
                      />
                    }
                  >
                    {state === "done" ? <CheckIcon className="size-2/3" strokeWidth={4} /> : null}
                  </TooltipTrigger>
                  <TooltipContent className="max-w-64 flex-col items-start gap-0.5">
                    <span className="font-medium">{step.title}</span>
                    {step.description ? <span>{step.description}</span> : null}
                    <AgentLines looked={looked} host={host} step={step} steps={steps} />
                  </TooltipContent>
                </Tooltip>
              </li>
            </Fragment>
          )
        })}
      </ol>
      {current >= 0 && (
        <span
          data-step-name
          className="ml-2 min-w-0 truncate text-foreground @max-[60rem]/board:hidden"
        >
          {steps[current]?.title}
        </span>
      )}
    </>
  )
}
