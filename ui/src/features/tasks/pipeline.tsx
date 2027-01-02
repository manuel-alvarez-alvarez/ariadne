/**
 * A task's workflow as a mini pipeline, for a row of the goals board: one
 * small mark for each step, joined by a line, then the name of the step the
 * task is in. A check is a step the task has been through, a filled mark the
 * one it is in, a ring one still ahead. Every step has its mark, however long
 * the workflow is: a long one has smaller marks, on several lines of the row,
 * which run from left to right and back in turn.
 *
 * A task with no workflow has no step to mark: the cell names the model of its
 * one agent instead. A review or babysit is named by its operation beside the
 * mark of its one column, at every width and in every state. A fan-out step
 * has the count of its subtasks beside its mark, `<done>/<all>`, once it has
 * one (desktop-app, "Mark of a fan-out step").
 *
 * A parallel step is one mark as wide as the others, which stacks one small
 * mark for each member with its own state (desktop-app, "Mark of a parallel
 * step").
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
import { APPROVAL_META, needsApproval, waitsForYou } from "./approval"
import { AgentLines, type LookedAtTask, WorkerLines } from "./step-track"
import {
  describedSteps,
  type MemberState,
  memberState,
  type StepState,
  soloAgent,
  stepState,
  type TrackStep,
} from "./steps"

const NOT_A_STOP = -1

const OPERATION_NAMES = { review: "Review", babysit: "Babysit" } as const

const MARK: Record<MemberState, string> = {
  // A ring inside the mark, not a border, which would keep a small mark at 2 px.
  done: "bg-status-done text-background",
  current: "bg-status-active",
  ahead: "bg-background inset-ring inset-ring-muted-foreground/50",
  failed: "bg-status-danger",
}

/** The most small marks in one stack; a step with more members has more stacks. */
const STACK = 4

/** One mark at its full size, in rem. */
const MARK_REM = 0.75
/** The line between two marks, in rem; a long workflow has short ones. */
const linkRem = (count: number) => (count > 8 ? 0.125 : 0.375)

/** What the marks take of the height of a row, in rem. */
const HEIGHT_REM = 1.6
/** The width that the narrowest board has for the marks, in rem. */
const NARROWEST_REM = 6.75
/** A mark with its line that is this wide is easy to see, so no more lines are made. */
const CLEAR_REM = 0.5

/**
 * How the marks of a workflow of `count` steps stand: on one line, or for a
 * long one on several, so that up to 200 steps no mark is too small to see or
 * to point at (desktop-app, "Marks up to 200 steps").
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

/** The subtasks of one fan-out step, counted by the daemon. */
type SubtaskCount = NonNullable<TaskRowDto["subtasks"]>[number]

/** The subtasks of each fan-out step that has one, by the id of the step. */
export function stepCounts(task: Pick<TaskRowDto, "subtasks">): Map<string, SubtaskCount> {
  return new Map(
    (task.subtasks ?? []).filter((count) => count.all > 0).map((count) => [count.step, count]),
  )
}

/** A count as its mark shows it: a finished or cancelled subtask is done. */
const countText = (count: SubtaskCount) => `${count.done}/${count.all}`
/** What a count takes beside its mark, in rem: its figures of 10 px and the space before them. */
const countRem = (count: SubtaskCount) => countText(count).length * 0.375 + 0.125

/** The width, in rem, that the subtask counts of a task take beside its marks. */
export function countsWidth(task: Pick<TaskRowDto, "subtasks">): number {
  return [...stepCounts(task).values()].reduce((width, count) => width + countRem(count), 0)
}

/** The width, in rem, that the marks of a workflow of `count` steps take at their full size. */
export function pipelineWidth(count: number): number {
  if (count === 0) return 0
  const { perLine, rem } = marksLayout(count)
  return perLine * rem
}

/** The width of one mark, from the unit of its grid. */
const dotWidth = (mark: number) => `calc(var(--unit) * ${mark})`

/**
 * The grid of the marks and the lines between them; `--room` is the width they
 * may take, less `--counts`. `beside` is the width of the count that stands
 * beside each mark, in rem: the column of that mark is as much wider.
 */
function marksStyle(count: number, beside: readonly number[], counts: number): CSSProperties {
  const { lines, perLine, rem, mark } = marksLayout(count)
  const link = `calc(var(--unit) * ${1 - mark})`
  const dot = dotWidth(mark)
  const tracks = (marks: number) =>
    marks > 1 ? `${dot} repeat(${marks - 1}, ${link} ${dot})` : dot
  const column = (index: number) => (beside[index] ? `calc(${dot} + ${beside[index]}rem)` : dot)
  return {
    "--unit": `min(var(--room) / ${perLine}, ${rem}rem)`,
    "--counts": `${counts}rem`,
    gridTemplateColumns: beside.some(Boolean)
      ? Array.from({ length: perLine }, (_, index) =>
          index > 0 ? `${link} ${column(index)}` : column(index),
        ).join(" ")
      : tracks(perLine),
    gridTemplateRows: tracks(lines),
  } as CSSProperties
}

/**
 * The cells of a step's mark and of the line that leads to it. Every second
 * line of marks runs back from right to left, so that the first mark of a line
 * stands under the last one of the line before, and a short line joins them.
 */
function markPlace(index: number, perLine: number) {
  const line = Math.floor(index / perLine)
  const along = index % perLine
  const back = line % 2 === 1
  const column = 2 * (back ? perLine - 1 - along : along) + 1
  const row = 2 * line + 1
  const down = along === 0
  return {
    mark: { gridColumn: column, gridRow: row },
    down,
    link: down
      ? { gridColumn: column, gridRow: row - 1 }
      : { gridColumn: back ? column + 1 : column - 1, gridRow: row },
  }
}

/** The sign of the `approved` gate: a small dot on the corner of the step's mark. */
function GateSign() {
  return (
    <span
      data-gate-sign
      aria-hidden
      className="absolute -top-px -right-px size-2/5 rounded-full bg-foreground ring-1 ring-background"
    />
  )
}

/** The small marks of a parallel step, one for each member, inside its one mark. */
function MemberMarks({
  task,
  members,
  state,
  mark,
}: {
  task: TaskRowDto
  members: NonNullable<TrackStep["members"]>
  /** The state of the step itself. */
  state: StepState
  /** The part of a unit of the grid that one mark takes. */
  mark: number
}) {
  const rows = Math.min(members.length, STACK)
  return (
    <span
      aria-hidden
      className="grid size-full grid-flow-col"
      style={{
        gridTemplateRows: `repeat(${rows}, minmax(0, 1fr))`,
        gridAutoColumns: "minmax(0, 1fr)",
        gap: `calc(var(--unit) * ${mark * 0.1})`,
      }}
    >
      {members.map((member) => {
        const own = memberState(task, member.id, state)
        return (
          <span
            key={member.id}
            data-member-state={own}
            className={cn("min-h-0 min-w-0 rounded-full", MARK[own])}
          />
        )
      })}
    </span>
  )
}

/** The count of the subtasks of a fan-out step: those that ended of all of them. */
function StepCount({ step, count }: { step: string; count: SubtaskCount }) {
  return (
    <span
      data-step-count={step}
      style={{ width: `${countRem(count)}rem` }}
      className="shrink-0 pl-0.5 text-[0.625rem] leading-none whitespace-nowrap text-foreground tabular-nums"
    >
      {countText(count)}
    </span>
  )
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
  const operation = task.operation ? OPERATION_NAMES[task.operation] : undefined
  const waiting = waitsForYou(task)
  const name = operation ?? (waiting ? APPROVAL_META.label.toLowerCase() : steps[current]?.title)
  const { lines, perLine, mark } = marksLayout(steps.length)
  const counts = stepCounts(task)
  const widths = steps.map((step) => {
    const count = counts.get(step.id)
    return count ? countRem(count) : 0
  })
  // Marks on several lines share their columns, so no count has room beside
  // its mark: the counts then stand after the marks.
  const inline = lines === 1
  const beside = inline ? widths : []
  return (
    <>
      <ol
        aria-label="Workflow steps"
        style={marksStyle(
          steps.length,
          beside,
          widths.reduce((all, width) => all + width, 0),
        )}
        className={cn(
          "grid shrink-0 items-center [--room:calc(100cqw_-_var(--counts))]",
          // From this width on the name of the step stands beside the marks.
          !operation &&
            current >= 0 &&
            "@min-[60rem]/board:[--room:calc(100cqw_-_4rem_-_var(--counts))]",
        )}
      >
        {steps.map((step, index) => {
          const state = stepState(task, index, current)
          const place = markPlace(index, perLine)
          const count = counts.get(step.id)
          return (
            <Fragment key={step.id}>
              {index > 0 && (
                <li
                  role="presentation"
                  data-step-link
                  style={place.link}
                  className={cn(
                    place.down ? "w-px self-stretch justify-self-center" : "h-px",
                    state === "ahead" ? "bg-muted-foreground/40" : "bg-status-done",
                  )}
                />
              )}
              <li
                aria-current={state === "current" ? "step" : undefined}
                data-step-state={state}
                style={place.mark}
                className={cn("flex min-w-0", beside[index] && "items-center")}
              >
                <Tooltip>
                  <TooltipTrigger
                    tabIndex={NOT_A_STOP}
                    aria-label={step.title}
                    render={
                      <span
                        // Beside a count, the mark keeps the width of the others.
                        style={beside[index] ? { width: dotWidth(mark) } : undefined}
                        className={cn(
                          "flex aspect-square min-h-0 items-center justify-center rounded-full",
                          beside[index] ? "shrink-0" : "w-full",
                          "relative",
                          // The small marks of a parallel step have the colours.
                          step.members
                            ? undefined
                            : state === "current" && waiting
                              ? "bg-status-warn"
                              : MARK[state],
                        )}
                      />
                    }
                  >
                    {step.members ? (
                      <MemberMarks task={task} members={step.members} state={state} mark={mark} />
                    ) : state === "done" ? (
                      <CheckIcon className="size-2/3" strokeWidth={4} />
                    ) : null}
                    {needsApproval(step) ? <GateSign /> : null}
                  </TooltipTrigger>
                  <TooltipContent className="max-w-64 flex-col items-start gap-0.5">
                    <span className="font-medium">{step.title}</span>
                    {step.description ? <span>{step.description}</span> : null}
                    {needsApproval(step) ? <span>Needs your approval</span> : null}
                    {count ? (
                      <span>
                        Subtasks: {count.done} of {count.all} done, {count.failed} failed
                      </span>
                    ) : null}
                    <WorkerLines
                      task={task}
                      state={state}
                      looked={looked}
                      host={host}
                      step={step}
                      steps={steps}
                    />
                  </TooltipContent>
                </Tooltip>
                {count && inline ? <StepCount step={step.id} count={count} /> : null}
              </li>
            </Fragment>
          )
        })}
      </ol>
      {inline
        ? null
        : steps.map((step) => {
            const count = counts.get(step.id)
            return count ? <StepCount key={step.id} step={step.id} count={count} /> : null
          })}
      {name !== undefined && (
        <span
          data-step-name
          className={cn(
            "ml-2 min-w-0 truncate text-foreground",
            !operation && "@max-[60rem]/board:hidden",
          )}
        >
          {name}
        </span>
      )}
    </>
  )
}
