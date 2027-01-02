import { Skeleton } from "@/components/ui/skeleton"
/**
 * One task, as it appears on the board and in any other list of tasks: three
 * contained rows, whatever the task's status and whatever the width. Row 1 is
 * the title (two lines, ellipsis) with what is wrong or being waited on — one
 * state badge, and the session attention badge when an agent wants a person;
 * the badges shrink to their dot when the card is narrow. Row 2 is the
 * workflow ({@link StepTrack}): circles, step names and arrows on one line,
 * for finished and cancelled tasks too. Row 3 is the task's `TokenFigure`
 * (`↑input share ↓output`, the goal lane header's own rendering, at every
 * width) at the left, the PR link beside it, and the last activity at the
 * right end; the figure is the part that is cut first. The figure's hover names Input and Output and lists one
 * row per workflow step.
 *
 * The card is an `@container`: its own width, not the window's, decides which
 * step names, labels and time wording are drawn, so it holds in a board cell
 * and in the goal panel alike. Models are only in tooltips and the hints.
 *
 * The card is drawn from the task's short list row. Who staffs each step and
 * what each one has spent are on the whole task alone, which is read when a
 * pointer or the focus comes to the card (`useLookedAtTask`).
 *
 * The card says each thing **once**. A session attention badge that repeats
 * the state badge's label is dropped rather than drawn twice (see
 * {@link repeatsCard}), which is what a stalled task saying "Stalled" beside
 * "⚠ Stalled" was.
 *
 * **The whole card is one tab stop.** Everything explanatory is a real
 * `Tooltip` for a pointer, and not one of them is focusable: the tooltip
 * primitive makes every trigger focusable (`components/ui/tooltip.tsx`), which
 * inside an anchor is an interactive node inside an interactive one. Every
 * hint is collected into one hidden line instead ({@link cardHints}) and hung
 * off the link with `aria-describedby`, so what was only in a tooltip is read
 * where the card is landed on. The PR link is the one real anchor on the card
 * and sits outside the link, as a sibling laid over row 3 where the row holds its
 * slot, with no tab stop of its own. The menu button at the end of row 1 is laid
 * over its slot the same way, with no tab stop either.
 */

import { GitPullRequestIcon } from "lucide-react"
import { type ReactNode, useId } from "react"
import { Link } from "react-router-dom"

import { type Host, type TaskDto, type TaskRowDto, type TokenUsage, taskActivity } from "@/api"
import { HostLabel } from "@/components/host-label"
import { PrLink, pullRequestNumber, pullRequestText } from "@/components/pr-link"
import { StatusBadge } from "@/components/status-badge"
import { stepUsageRows, TokenFigure } from "@/components/token-figure"
import { When, whenHint } from "@/components/when"
import {
  SESSION_ATTENTION_META,
  type SessionAttention,
  SessionAttentionBadge,
} from "@/features/sessions/session-display"
import { cn, formatCost, formatTokens, plural } from "@/lib/format"
import { useTaskPanelTo } from "@/routes/paths"
import { APPROVAL_META, waitsForYou } from "./approval"
import { useLookedAtTask } from "./queries"
import { useSourceHost } from "./source-host"
import { StackedBadge, stackedOn } from "./stacked"
import { STALLED_META } from "./stalled"
import { TASK_STATUS_META } from "./status"
import { StepTrack } from "./step-track"
import { agentSteps, describedSteps, findStep, stepAgent, stepTitle, type TrackStep } from "./steps"
import { TaskMenu } from "./task-actions"

/**
 * The card is one tab stop, so nothing drawn on it takes one of its own.
 * Every hint is read off the link's description instead ({@link cardHints}).
 */
const NOT_A_STOP = -1

/** How the PR link and its slot give way on a narrow card: both shrink, and neither takes more than 40% of the row. */
const PR_LINK_SIZING = "min-w-0 max-w-[40%] shrink"

/** A long host name is cut with an ellipsis, so the title keeps its room; the full name is in the card description. */
const HOST_LABEL_SIZING = "block min-w-0 max-w-[40%] shrink truncate"

/** The last activity time, short on a narrow card and in full on a wide one. */
function ActivityTime({ at, hintTabIndex }: { at: string; hintTabIndex: number }) {
  return (
    <>
      <When
        at={at}
        format="age"
        label="last activity"
        hintTabIndex={hintTabIndex}
        className="@[20rem]:hidden"
      />
      <When
        at={at}
        label="last activity"
        hintTabIndex={hintTabIndex}
        className="hidden @[20rem]:inline"
      />
    </>
  )
}

/**
 * An invisible stand-in the size of the {@link PrLink} for `url`, in the link's
 * own row. It shrinks and is capped exactly as the link is, so the two take
 * the same width at every card width.
 */
function PrLinkSlot({ url }: { url: string }) {
  return (
    <span
      aria-hidden
      data-pr-slot
      className={`invisible inline-flex h-4 items-center gap-1 ${PR_LINK_SIZING}`}
    >
      <GitPullRequestIcon className="size-3.5 shrink-0" />
      <span className="min-w-0 truncate">{pullRequestText(pullRequestNumber(url))}</span>
    </span>
  )
}

interface CardState {
  label: string
  hint: string
  tone: string
}

function CardBody({
  to,
  children,
  ...props
}: {
  to: ReturnType<typeof useTaskPanelTo> | null
  children: ReactNode
  "aria-describedby"?: string
  className: string
}) {
  if (!to) return <div {...props}>{children}</div>
  return (
    <Link to={to} replace={to.replace} {...props}>
      {children}
    </Link>
  )
}

export function TaskCard({
  host,
  task,
  steps,
  attention,
}: {
  /** The host the task runs on, which its panel link carries. */
  host: Host
  task: TaskRowDto
  /** The goal's workflow columns, which the step track draws one dot for each. */
  steps: readonly TrackStep[]
  /**
   * Why one of this task's sessions wants a person, when one does — the flag
   * the daemon raised, handed down by whoever is holding the sessions list
   * (`useBoardAttention`) rather than fetched per card.
   */
  attention?: SessionAttention | null
}) {
  const { look, ...looked } = useLookedAtTask(host, task.id)
  const { host: executionHost, isPending: executionPending } = useSourceHost(
    task.execution_context?.execution_owner,
  )
  const displayedHost = task.execution_context
    ? (executionHost ?? "Unconfigured worker")
    : task.host
  const activity = taskActivity(task)
  const state = cardState(task)
  const wait = waitReason(task)
  const terminal = task.status === "cancelled"
  // `to.replace` is set exactly when a goal panel is open — the card's own
  // link is replacing it rather than stacking on it, on the board behind it
  // or in the goal's own task list alike (`routes/paths.ts`'s `taskPanelTo`).
  const to = useTaskPanelTo(task.id, host)
  // The reason is still what outlines the card even where the badge for it is
  // dropped: it is the same fact, said once.
  const flagged = attention && !repeatsCard(attention, state) ? attention : null
  const hintsId = useId()
  const currentStep = task.status === "in_progress" ? findStep(steps, task.step) : undefined
  const hints = cardHints(
    { ...task, host: displayedHost },
    { state, flagged, currentStep, activity, steps, wait, whole: looked.task },
  )

  return (
    <div
      {...look}
      className={cn(
        "@container relative min-w-0 overflow-hidden rounded-lg border bg-card transition-colors hover:border-foreground/20 hover:bg-muted/50",
        cardBorder(task, attention),
      )}
    >
      <CardBody
        to={to}
        aria-describedby={hints.length > 0 ? hintsId : undefined}
        className="flex h-full flex-col rounded-lg px-2.5 pt-2.5 pb-1.5 focus-visible:ring-[3px] focus-visible:ring-ring/50 focus-visible:outline-none"
      >
        <div className="flex items-start gap-2">
          <p
            className={cn(
              "line-clamp-2 min-w-0 flex-1 [overflow-wrap:anywhere] text-sm leading-snug font-medium",
              terminal && "text-muted-foreground line-through decoration-muted-foreground/40",
            )}
          >
            {task.title}
          </p>
          {/* First among the badges: it is the one thing on the card that is
              addressed to the reader. Same pill as the attention strip and
              the sessions table, down to the wording. */}
          {flagged && (
            <SessionAttentionBadge
              size="sm"
              compact
              attention={flagged}
              hintTabIndex={NOT_A_STOP}
            />
          )}
          {state && (
            <StatusBadge
              size="sm"
              label={state.label}
              tone={state.tone}
              hint={state.hint}
              hintTabIndex={NOT_A_STOP}
              compact
            />
          )}
          {task.execution_context && executionPending ? (
            <Skeleton aria-label="Loading worker" className="h-3 w-24" />
          ) : task.execution_context && !executionHost ? (
            <span>Unconfigured worker</span>
          ) : displayedHost && (displayedHost !== "local" || task.execution_context) ? (
            <HostLabel
              host={displayedHost}
              className={HOST_LABEL_SIZING}
              title={
                task.host_unreachable
                  ? `Host ${displayedHost} cannot be reached; progress may be stale`
                  : displayedHost
              }
            />
          ) : null}
          {/* Holds the menu's place; the real button is laid over it below. */}
          <span aria-hidden className="size-5 shrink-0" />
        </div>

        <div className="mt-1.5 flex min-w-0 items-center text-xs text-muted-foreground">
          <StepTrack task={task} looked={looked} steps={steps} host={host} />
        </div>

        {stackedOn(task).length > 0 && (
          <div className="mt-1 flex min-w-0">
            <StackedBadge host={host} task={task} hintTabIndex={NOT_A_STOP} />
          </div>
        )}

        {wait && (
          <p
            data-task-wait
            title={wait}
            className="mt-1 min-w-0 truncate text-xs text-status-warn-fg"
          >
            {wait}
          </p>
        )}

        {/* Aligned at the bottom: a figure on two lines leaves the link and
            the time on the last one, where the link is laid. */}
        <div className="mt-auto flex min-w-0 items-end gap-x-2 pt-1 text-xs whitespace-nowrap text-muted-foreground">
          <span className="min-w-0 flex-1 truncate">
            <TokenFigure
              usage={task.usage}
              rows={
                looked.task && stepUsageRows(looked.task.usage, (step) => stepTitle(steps, step))
              }
              tabIndex={NOT_A_STOP}
              className="flex flex-wrap gap-y-0"
            />
          </span>
          {/* Holds the PR link's place in this row, so the token figure is
              the part that gives way; the real anchor is laid over it below. */}
          {task.pr_url && <PrLinkSlot url={task.pr_url} />}
          <span className="min-w-0 shrink truncate">
            <ActivityTime at={activity} hintTabIndex={NOT_A_STOP} />
          </span>
        </div>
      </CardBody>

      {/* Everything the link says only to a pointer, in one line for whoever
          is reading the link itself. Outside the anchor, so it describes the
          link rather than joining its name. */}
      {hints.length > 0 && (
        <p id={hintsId} className="sr-only">
          {hints.join(". ")}
        </p>
      )}

      {/* A button cannot sit inside the card's link either. */}
      <TaskMenu
        host={host}
        task={task}
        size="icon-xs"
        tabIndex={NOT_A_STOP}
        className="absolute top-2.5 right-2.5 size-5 text-muted-foreground"
      />

      {/* The PR link sits between the token figure and the time on row 3. A
          real anchor cannot sit inside the card's link, so it is laid over
          the row: this strip repeats the row's own layout, with the link
          where the row holds its slot and the time as an invisible copy that
          gives the link its place. */}
      {task.pr_url && (
        <div className="pointer-events-none absolute inset-x-2.5 bottom-1.5 flex h-4 items-center gap-x-2 text-xs whitespace-nowrap">
          <span className="min-w-0 flex-1" />
          <PrLink
            url={task.pr_url}
            context={task.title}
            tabIndex={NOT_A_STOP}
            className={`pointer-events-auto h-4 text-muted-foreground hover:text-foreground ${PR_LINK_SIZING}`}
          />
          <span aria-hidden className="invisible min-w-0 shrink truncate">
            <ActivityTime at={activity} hintTabIndex={NOT_A_STOP} />
          </span>
        </div>
      )}
    </div>
  )
}

/**
 * The one state badge of a card, or none: a task under way with no stall says
 * nothing, because its step track already says where it is.
 */
export function cardState(task: TaskRowDto): CardState | null {
  if (task.stalled) {
    return { label: STALLED_META.label, hint: STALLED_META.hint, tone: STALLED_META.badge }
  }
  if (waitsForYou(task)) {
    return { label: APPROVAL_META.label, hint: APPROVAL_META.hint, tone: APPROVAL_META.badge }
  }
  const meta = TASK_STATUS_META[task.status]
  const upstreams = task.depends_on?.length ?? 0
  switch (task.status) {
    case "pending":
    case "ready":
      return {
        label: upstreams > 0 ? `Waits for ${plural(upstreams, "task")}` : "Waits",
        hint: upstreams > 0 ? `Waits for ${plural(upstreams, "task")} to merge` : meta.hint,
        tone: meta.badge,
      }
    case "failed":
      return { label: meta.label, hint: task.reason || meta.hint, tone: meta.badge }
    case "cancelled":
      return { label: meta.label, hint: meta.hint, tone: meta.badge }
    default:
      return null
  }
}

/**
 * Why a task that has not ended waits to start, or to start its next column —
 * the daemon's own words, such as "Waiting: host over capacity (memory 92 %)"
 * for a held host. A failed or cancelled task's reason is its ending and stays
 * in the state badge's hint. The reason of a task that waits for the user is the
 * report of its agent, which the panel shows.
 */
export function waitReason(task: TaskRowDto): string | null {
  if (
    !task.reason ||
    waitsForYou(task) ||
    ["finished", "failed", "cancelled"].includes(task.status)
  )
    return null
  return task.reason
}

/**
 * The outline the card wears, when it wears one — one colour for however many
 * things are wrong with the task at once.
 *
 * In the order `taskAttentionReason` and `compareByAttention` rank them: an
 * agent waiting on a *person* leads, because it is the only one of the three
 * that says what to do about it; then the failure, which is where the task
 * actually is and which has to stand out in a Pending column full of tasks
 * that have simply not started; then the stall, which is a flag on top of
 * whatever status the task is parked in.
 */
function cardBorder(task: TaskRowDto, attention?: SessionAttention | null): string | undefined {
  if (["finished", "cancelled", "failed"].includes(task.status))
    return TASK_STATUS_META[task.status].border
  if (attention) return SESSION_ATTENTION_META[attention].border
  if (waitsForYou(task)) return APPROVAL_META.border
  return TASK_STATUS_META[task.status].border ?? (task.stalled ? STALLED_META.border : undefined)
}

/**
 * Whether the attention badge would only say again what the card already says.
 *
 * Compared by label rather than by naming the one pair that collides today:
 * two vocabularies that share a word will share it again.
 */
export function repeatsCard(attention: SessionAttention, state: CardState | null): boolean {
  return state?.label === SESSION_ATTENTION_META[attention].label
}

/** A spend in words, for the link's description, with its cost where there is one. */
function spendHint(usage: TokenUsage): string {
  const spent = `${formatTokens(usage.input_tokens)} input, ${formatTokens(usage.output_tokens)} output`
  const cost = formatCost(usage)
  if (!cost) return spent
  return `${spent}, ${usage.cost_estimated ? "estimated cost" : "cost"} ${cost}`
}

/**
 * Every hint on the card, in reading order — the whole of what the tooltips
 * say, since none of them can be focused: the state, the current step, the
 * pull request and when the task was updated. Who staffs each step, the current
 * model and each agent's tokens join them once the whole task is loaded.
 */
export function cardHints(
  task: TaskRowDto,
  {
    state,
    flagged,
    currentStep,
    activity,
    steps: columns,
    wait,
    whole,
  }: {
    wait?: string | null
    activity: string
    steps: readonly TrackStep[]
    state: CardState | null
    flagged: SessionAttention | null
    currentStep?: TrackStep
    whole: TaskDto | undefined
  },
): string[] {
  const steps = describedSteps(columns, whole)
  const currentAgents = (whole && currentStep ? agentSteps([currentStep]) : []).flatMap(
    (step) => (whole && stepAgent(whole, step)) ?? [],
  )
  const hints: string[] = []
  if (flagged) hints.push(SESSION_ATTENTION_META[flagged].hint)
  if (state) hints.push(`${state.label}. ${state.hint}`)
  if (wait) hints.push(wait)
  if (steps.length > 0)
    hints.push(
      `Workflow: ${steps.map((step) => (step.id === currentStep?.id ? `${step.title} (current)` : step.title)).join(", ")}`,
    )
  for (const step of agentSteps(steps)) {
    const staffed = whole && stepAgent(whole, step)
    const agent = staffed
      ? `; ${staffed.model} @ ${staffed.effort ?? "default"}; skills ${staffed.skills.length > 0 ? staffed.skills.join(", ") : "none"}${staffed.session_id ? `; session ${staffed.session_id}` : ""}`
      : whole
        ? "; none staffed"
        : ""
    hints.push(
      `Step ${step.title}${step.description ? `: ${step.description}` : ""}${
        step.session ? `; shares ${stepTitle(steps, step.session)}` : ""
      }${agent}`,
    )
  }
  if (currentStep) hints.push(`Current step ${currentStep.title}`)
  for (const currentAgent of currentAgents)
    hints.push(
      `Current model ${currentAgent.model}; reasoning effort ${currentAgent.effort ?? "default"}`,
    )
  for (const agent of whole?.usage.agents ?? []) {
    const staffed = whole?.agents.find((item) => item.id === agent.agent_id)
    hints.push(`${staffed?.step ?? agent.step ?? "Workflow"} usage: ${spendHint(agent.usage)}`)
  }
  hints.push(`Task tokens: ${spendHint(task.usage)}`)
  if (task.host && task.host !== "local")
    hints.push(
      task.host_unreachable
        ? `Host ${task.host} cannot be reached; progress may be stale`
        : `Host ${task.host}`,
    )
  if (task.pr_url) hints.push("Has a pull request")
  hints.push(whenHint(activity, "last activity"))
  return hints
}
