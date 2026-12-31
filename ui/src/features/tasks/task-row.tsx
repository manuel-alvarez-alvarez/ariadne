/**
 * One task as one 28 px line of the goals board, in the columns of
 * `board-columns.tsx`: the state icon, the title and the attention badge, the
 * goal where no goal line stands over the row, the host, the workflow as a mini pipeline, the tokens, the cost, the last
 * activity, the pull request and the row's menu. On a board drawn as a tree,
 * the row is indented under the task it depends on, and lines join the two. A
 * review or babysit row is indented under its original task in the same way,
 * on every board; where it stands apart, a mark links to that task.
 *
 * The row has no border and no fill; hover and keyboard focus tint it. Like
 * the {@link TaskCard} it is one link to the task panel and one tab stop.
 * Every hint is read off the link's description, and the goal link, the PR
 * link and the menu button are real controls in columns of their own, outside the row's link,
 * with no tab stop of their own.
 */

import { useId } from "react"
import { Link } from "react-router-dom"

import {
  type GoalDto,
  type Host,
  type HostRow,
  type TaskRowDto,
  type TaskUsage,
  UNKNOWN_HOST,
} from "@/api"
import { HostLabel } from "@/components/host-label"
import { PrLink } from "@/components/pr-link"
import { StatusIcon } from "@/components/status-icon"
import { CostTotal, stepUsageRows, TokenFigure, type UsageRow } from "@/components/token-figure"
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip"
import { When } from "@/components/when"
import { type SessionAttention, SessionAttentionBadge } from "@/features/sessions/session-display"
import { cn } from "@/lib/format"
import { paths, useTaskPanelTo } from "@/routes/paths"
import { BOARD_FIGURE, BOARD_LINE, COLUMN, rowStart } from "./board-columns"
import { type Dependency, DependencyMark } from "./dependency-mark"
import { OriginalMark, type OriginalTask } from "./original-mark"
import { Pipeline } from "./pipeline"
import { useLookedAtTask } from "./queries"
import { STALLED_META } from "./stalled"
import { TASK_STATUS_META } from "./status"
import { findStep, soloAgent, stepTitle, type TrackStep } from "./steps"
import { TaskMenu } from "./task-actions"
import { cardHints, cardState, repeatsCard, waitReason } from "./task-card"
import { LEVEL_REM, TreeLines, type TreePlace } from "./tree-lines"

/** Nothing inside the row's link takes a tab stop of its own. */
const NOT_A_STOP = -1

/** The latest thing that happened to a task: its own change, or a session's activity. */
export function taskActivity(task: TaskRowDto, lastActivityAt?: string | null): string {
  return lastActivityAt && Date.parse(lastActivityAt) > Date.parse(task.updated_at)
    ? lastActivityAt
    : task.updated_at
}

/**
 * Whether a row names its host: where the screen shows hosts (desktop-app,
 * "Host on a row under All hosts"), and for an unknown one.
 */
export function rowNamesHost(task: TaskRowDto, showHost: boolean): boolean {
  return showHost || task.host === UNKNOWN_HOST
}

/** One line for each step of the workflow, then what an agent off it spent. */
function stepLines(usage: TaskUsage, steps: readonly TrackStep[]): UsageRow[] {
  const spent = stepUsageRows(usage, (step) => stepTitle(steps, step))
  const agentOf = (step: TrackStep) => usage.agents.find((agent) => agent.step === step.id)
  const lines = steps.map(
    (step): UsageRow => ({
      key: step.id,
      label: step.title,
      usage:
        agentOf(step)?.usage ??
        (step.session ? `shares ${stepTitle(steps, step.session)}` : "not started"),
    }),
  )
  const onStep = new Set(steps.map((step) => agentOf(step)?.agent_id))
  return [...lines, ...spent.filter((row) => !onStep.has(row.key))]
}

export function TaskRow({
  host,
  task,
  steps,
  attention,
  lastActivityAt,
  goal,
  inset = false,
  place,
  under,
  dependencies = [],
  original,
  apart = false,
  showHost = false,
  activeOnly = false,
}: {
  /** The host that lists the task, which its panel link carries. */
  host: Host
  task: TaskRowDto
  /** The workflow columns the pipeline draws one mark for each. */
  steps: readonly TrackStep[]
  /** Why one of this task's sessions wants a person, as on the card. */
  attention?: SessionAttention | null
  /** The latest session activity of the task, as on the card. */
  lastActivityAt?: string | null
  /** The goal that the row links to, where no goal line stands over it. */
  goal?: HostRow<GoalDto>
  /** The row stands under a line of its group, so it starts further in. */
  inset?: boolean
  /** Where the row stands in a tree: of dependencies, or under its original task. */
  place?: TreePlace
  /** The title of the dependency that the row stands under. */
  under?: string
  /** The other tasks it depends on, which its mark counts. */
  dependencies?: readonly Dependency[]
  /** The task that opened the request of this review or babysit. */
  original?: OriginalTask
  /** The row does not stand under its original task, so a mark links to it. */
  apart?: boolean
  /**
   * Name the row's host also where the task runs on that host itself, on a
   * board that shows more than one host.
   */
  showHost?: boolean
  activeOnly?: boolean
}) {
  // As on the card: the whole task is read when the row is looked at.
  const { look, ...looked } = useLookedAtTask(host, task.id)
  // `task.host` is the host the task runs on, as the board resolves it from the
  // task's daemon id.
  const displayedHost = task.host || host
  const activity = taskActivity(task, lastActivityAt)
  const state = cardState(task)
  const wait = waitReason(task)
  const statusMeta = TASK_STATUS_META[task.status]
  const to = useTaskPanelTo(task.id, host)
  const flagged = attention && !repeatsCard(attention, state) ? attention : null
  const hintsId = useId()
  const currentStep = task.status === "in_progress" ? findStep(steps, task.step) : undefined
  const hints = cardHints(
    { ...task, host: displayedHost },
    { state, flagged, currentStep, activity, steps, wait, whole: looked.task },
  )
  const solo = steps.length === 0 ? soloAgent(task, looked.task) : undefined
  if (solo) hints.push(`Model ${solo.model}; reasoning effort ${solo.effort ?? "default"}`)

  if (goal) hints.push(`Goal ${goal.title}`)
  if (original) hints.push(`Original task ${original.title}`)
  if (under) hints.push(`Under ${under}, which it depends on`)
  if (dependencies.length > 0)
    hints.push(`Depends on ${dependencies.map(({ id, title }) => title ?? id).join(", ")}`)

  return (
    <div
      {...look}
      data-task-row
      className={cn(
        BOARD_LINE,
        "relative min-w-0 rounded-md text-xs text-muted-foreground transition-colors hover:bg-muted/60 has-[a:focus-visible]:bg-muted/60",
      )}
    >
      {place && <TreeLines place={place} start={rowStart(inset)} />}
      <Link
        to={to}
        replace={to.replace}
        aria-describedby={hints.length > 0 ? hintsId : undefined}
        className={cn(
          BOARD_LINE,
          "row-start-1 h-7 rounded-md whitespace-nowrap focus-visible:outline-none",
        )}
      >
        {/* Its own container: with little room left, the badge is its dot. */}
        <span
          data-column="title"
          style={{ paddingLeft: `${rowStart(inset) + (place?.level ?? 0) * LEVEL_REM}rem` }}
          // The mark of an original task stands over the end of the cell.
          className={cn(COLUMN.title, "@container flex items-center gap-2", apart && "pr-6")}
        >
          <span data-column="state" className="flex shrink-0">
            <StatusIcon
              icon={task.stalled ? STALLED_META.icon : statusMeta.icon}
              label={task.stalled ? STALLED_META.label : statusMeta.label}
              hint={wait ?? state?.hint ?? statusMeta.hint}
              tone={task.stalled ? STALLED_META.text : statusMeta.text}
              hintTabIndex={NOT_A_STOP}
            />
          </span>
          <span
            data-row-title
            className={cn(
              "min-w-0 truncate text-sm font-medium text-foreground",
              task.status === "cancelled" &&
                "text-muted-foreground line-through decoration-muted-foreground/40",
            )}
          >
            {task.title}
          </span>
          {flagged && (
            <SessionAttentionBadge
              size="sm"
              compact
              attention={flagged}
              hintTabIndex={NOT_A_STOP}
            />
          )}
          <DependencyMark host={host} dependencies={dependencies} />
        </span>
        <span data-column="host" className={COLUMN.host}>
          {rowNamesHost({ ...task, host: displayedHost }, showHost) ? (
            <HostLabel
              host={displayedHost}
              className="block max-w-full truncate"
              title={
                task.host_unreachable
                  ? `Host ${displayedHost} cannot be reached; progress may be stale`
                  : displayedHost
              }
            />
          ) : null}
        </span>
        <span data-column="steps" className={cn(COLUMN.steps, "@container flex items-center")}>
          <Pipeline task={task} looked={looked} steps={steps} host={host} />
        </span>
        <span data-column="tokens" className={COLUMN.tokens}>
          <TokenFigure
            usage={task.usage}
            cost={false}
            className={BOARD_FIGURE}
            rows={looked.task && stepLines(looked.task.usage, steps)}
            loading={!looked.failed}
            tabIndex={NOT_A_STOP}
          />
        </span>
        <span data-column="cost" className={COLUMN.cost}>
          <CostTotal usage={task.usage} />
        </span>
        <span data-column="updated" className={COLUMN.updated}>
          <When at={activity} format="age" label="last activity" hintTabIndex={NOT_A_STOP} />
        </span>
      </Link>

      {hints.length > 0 && (
        <p id={hintsId} className="sr-only">
          {hints.join(". ")}
        </p>
      )}

      {/* A real anchor cannot sit inside the row's link, so each is the row's
          own cell, laid over the link's line in its column. */}
      {apart && original && (
        <span className={cn(COLUMN.title, "relative z-10 row-start-1 flex justify-self-end")}>
          <OriginalMark {...original} />
        </span>
      )}
      {goal && (
        <span data-column="goal" className={cn(COLUMN.goal, "relative z-10 row-start-1 flex")}>
          <Tooltip>
            <TooltipTrigger
              tabIndex={NOT_A_STOP}
              render={
                <Link
                  to={paths.goal(goal.id, goal.host)}
                  className="min-w-0 truncate underline-offset-3 hover:text-foreground hover:underline"
                />
              }
            >
              {goal.title}
            </TooltipTrigger>
            <TooltipContent>{goal.title}</TooltipContent>
          </Tooltip>
        </span>
      )}
      {task.pr_url && (
        <span data-column="pr" className={cn(COLUMN.pr, "relative z-10 row-start-1 flex")}>
          <PrLink
            url={task.pr_url}
            context={task.title}
            tabIndex={NOT_A_STOP}
            className="h-4 min-w-0 text-muted-foreground hover:text-foreground"
          />
        </span>
      )}
      <span
        data-column="menu"
        className={cn(COLUMN.menu, "relative z-10 row-start-1 flex items-center")}
      >
        <TaskMenu
          host={host}
          task={task}
          waitForCancel={activeOnly}
          size="icon-xs"
          tabIndex={NOT_A_STOP}
          className="size-5 text-muted-foreground"
        />
      </span>
    </div>
  )
}
