/**
 * A task's workflow steps as one compact row of dots, for the board card: a
 * check for a step the task has been through, a filled dot for the one it is
 * in, a ring for one still ahead. Each dot has a tooltip with what the step is
 * and who staffs it, which is only on the whole task (`useLookedAtTask`); the task panel's own track (`workflow-steps.tsx`) says
 * the same at full size, and shares its step states.
 *
 * The dots sit inside the card's link, so none of them is a tab stop
 * ({@link NOT_A_STOP}): the card's hidden hints line names the current step
 * for a keyboard. Each name is marked `data-step-name`, so a narrow goals
 * board can hide every name and keep the dots.
 */

import { CheckIcon, ChevronRightIcon } from "lucide-react"
import { useLocation, useSearchParams } from "react-router-dom"

import type { Host, TaskDto, TaskRowDto } from "@/api"
import { Skeleton } from "@/components/ui/skeleton"
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip"
import { cn } from "@/lib/format"
import { taskSessionPanelFrom } from "@/routes/paths"
import { describedSteps, stepAgent, stepTitle, type TrackStep } from "./steps"
import { SessionLink } from "./task-sessions"
import { type StepState, stepState } from "./workflow-steps"

const NOT_A_STOP = -1

const DOT: Record<StepState, string> = {
  done: "border-status-done bg-status-done text-background",
  current: "border-status-active bg-status-active",
  ahead: "border-border bg-background",
}

/** A workflow longer than this folds its steps far from the current one when the card is narrow. */
const FOLD_OVER = 5
/** How many steps either side of the current one stay drawn when it folds. */
const NEAR = 1

/** One dot (`size-3.5`), in rem. */
const DOT_REM = 0.875
/** What one more step adds before its dot: the gap, the arrow and the gap after it. */
const LINK_REM = 1.25
/** The ellipsis that stands for the folded steps, with its gap. */
const ELLIPSIS_REM = 1

/**
 * The width, in rem, the dots of a workflow of `count` steps need with every
 * name hidden: all of them, or the folded few and the ellipsis where the
 * workflow folds. The goals board keeps its step column at least this wide.
 */
export function stepDotsWidth(count: number): number {
  if (count === 0) return 0
  if (count <= FOLD_OVER) return count * DOT_REM + (count - 1) * LINK_REM
  // Folded: the current step and its neighbours, each behind an arrow at worst.
  const shown = 2 * NEAR + 1
  return shown * (DOT_REM + LINK_REM) + ELLIPSIS_REM
}

/** The whole task behind the dots, once its card is looked at. */
interface LookedAtTask {
  task: TaskDto | undefined
  /** The read of the task failed, so the tooltips cannot say who staffs a step. */
  failed: boolean
}

export function StepTrack({
  task,
  looked,
  steps: columns,
  host,
}: {
  task: TaskRowDto
  looked: LookedAtTask
  steps: readonly TrackStep[]
  /** The host the card's own panel link carries, which its session links share. */
  host: Host
}) {
  const steps = describedSteps(columns, looked.task)
  const current = steps.findIndex((step) => step.id === task.step)
  const folds = steps.length > FOLD_OVER
  const anchor = Math.max(current, 0)
  const far = (index: number) => folds && Math.abs(index - anchor) > NEAR
  return (
    <ol
      aria-label="Workflow steps"
      className="flex min-w-0 max-w-full flex-nowrap items-center gap-1 overflow-hidden whitespace-nowrap"
    >
      {steps.map((step, index) => {
        const state = stepState(task, index, current)
        const first = index === 0
        return (
          <li
            key={step.id}
            aria-current={state === "current" ? "step" : undefined}
            data-step-state={state}
            className={cn(
              "min-w-0 items-center gap-1",
              state === "current" ? "flex shrink" : "flex shrink-[2]",
              far(index) && "hidden @[26rem]:flex",
            )}
          >
            {!first && <Arrow />}
            <Tooltip>
              <TooltipTrigger
                tabIndex={NOT_A_STOP}
                aria-label={step.title}
                render={
                  <span
                    className={cn(
                      "flex size-3.5 shrink-0 items-center justify-center rounded-full border",
                      DOT[state],
                    )}
                  />
                }
              >
                {state === "done" ? <CheckIcon className="size-2" strokeWidth={4} /> : null}
              </TooltipTrigger>
              <TooltipContent className="max-w-64 flex-col items-start gap-0.5">
                <span className="font-medium">{step.title}</span>
                {step.description ? <span>{step.description}</span> : null}
                <AgentLines looked={looked} host={host} step={step} steps={steps} />
              </TooltipContent>
            </Tooltip>
            <span
              data-step-name
              className={cn(
                "min-w-0 truncate",
                state === "current"
                  ? "font-medium text-foreground"
                  : "hidden max-w-24 @[22rem]:inline",
              )}
            >
              {step.title}
            </span>
          </li>
        )
      })}
      {folds && (
        <li role="presentation" className="shrink-0 @[26rem]:hidden">
          <Tooltip>
            <TooltipTrigger
              tabIndex={NOT_A_STOP}
              aria-label={`${steps.filter((_, index) => far(index)).length} more steps`}
              render={<span />}
            >
              …
            </TooltipTrigger>
            <TooltipContent className="max-w-64 flex-col items-start gap-1">
              {steps.map((step, index) =>
                far(index) ? (
                  <span key={step.id} className="flex flex-col items-start gap-0.5">
                    <span className="font-medium">{step.title}</span>
                    {step.description ? <span>{step.description}</span> : null}
                    <AgentLines looked={looked} host={host} step={step} steps={steps} />
                  </span>
                ) : null,
              )}
            </TooltipContent>
          </Tooltip>
        </li>
      )}
    </ol>
  )
}

function Arrow() {
  return <ChevronRightIcon aria-hidden className="size-3 shrink-0 text-muted-foreground/60" />
}

function AgentLines({
  looked: { task, failed },
  host,
  step,
  steps,
}: {
  looked: LookedAtTask
  host: Host
  step: TrackStep
  steps: readonly TrackStep[]
}) {
  const { pathname } = useLocation()
  const [search] = useSearchParams()
  if (!task) {
    return failed ? (
      <span className="italic">agent not loaded</span>
    ) : (
      <Skeleton aria-label="Loading agent" className="h-3 w-32" />
    )
  }
  const agent = stepAgent(task, step)
  if (!agent) return <span className="italic">none staffed</span>
  return (
    <>
      {step.session ? <span>shares {stepTitle(steps, step.session)}</span> : null}
      <span>
        {agent.model}
        {agent.effort ? ` @ ${agent.effort}` : ""}
      </span>
      <span>{agent.skills.length > 0 ? agent.skills.join(", ") : "no skills"}</span>
      {agent.session_id ? (
        <SessionLink
          sessionId={agent.session_id}
          to={taskSessionPanelFrom(pathname, search, task.id, agent.session_id, host)}
        />
      ) : null}
    </>
  )
}
