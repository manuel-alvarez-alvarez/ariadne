/**
 * A task's workflow as a mini pipeline, for a row of the goals board: one
 * small mark for each step, joined by a line, then the name of the step the
 * task is in. A check is a step the task has been through, a filled mark the
 * one it is in, a ring one still ahead. Every step has its mark, however long
 * the workflow is: marks that do not fit at their full size shrink together, but for the
 * current one.
 *
 * A task with no workflow has no step to mark: the cell names the model of its
 * one agent instead.
 *
 * Each mark's tooltip says what the step is and who works it, which only the
 * whole task has (`useLookedAtTask`). The marks sit inside the row's link, so
 * none is a tab stop: the row's hidden hints say the same.
 */

import { CheckIcon } from "lucide-react"
import { Fragment } from "react"

import type { Host, TaskRowDto } from "@/api"
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip"
import { cn } from "@/lib/format"
import { AgentLines, type LookedAtTask } from "./step-track"
import { describedSteps, soloAgent, type TrackStep } from "./steps"
import { type StepState, stepState } from "./workflow-steps"

const NOT_A_STOP = -1

const MARK: Record<StepState, string> = {
  done: "border-status-done bg-status-done text-background",
  current: "border-status-active bg-status-active",
  ahead: "border-muted-foreground/50 bg-background",
}

/** One mark (`size-3`), in rem. */
const MARK_REM = 0.75
/** The line between two marks, in rem; a long workflow has short ones. */
const linkRem = (count: number) => (count > 8 ? 0.125 : 0.375)

/** The width, in rem, that the marks of a workflow of `count` steps take at their full size. */
export function pipelineWidth(count: number): number {
  return count === 0 ? 0 : count * MARK_REM + (count - 1) * linkRem(count)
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
  const link = { width: `${linkRem(steps.length)}rem` }
  return (
    <>
      <ol aria-label="Workflow steps" className="flex min-w-0 items-center">
        {steps.map((step, index) => {
          const state = stepState(task, index, current)
          return (
            <Fragment key={step.id}>
              {index > 0 && (
                <li
                  role="presentation"
                  data-step-link
                  style={link}
                  className={cn(
                    "h-px min-w-0",
                    state === "ahead" ? "bg-muted-foreground/40" : "bg-status-done",
                  )}
                />
              )}
              <li
                aria-current={state === "current" ? "step" : undefined}
                data-step-state={state}
                className={cn("flex w-3 min-w-0", state === "current" && "shrink-0")}
              >
                <Tooltip>
                  <TooltipTrigger
                    tabIndex={NOT_A_STOP}
                    aria-label={step.title}
                    render={
                      <span
                        className={cn(
                          "flex aspect-square min-h-0 w-full items-center justify-center rounded-full border",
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
          // The name gives up its width before the marks do, down to a few letters.
          className="ml-2 min-w-14 shrink-999 truncate text-foreground @max-[60rem]/board:hidden"
        >
          {steps[current]?.title}
        </span>
      )}
    </>
  )
}
