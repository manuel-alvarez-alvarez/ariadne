/**
 * What was spent, and by whom — the way tokens are shown on every screen.
 *
 * A figure is the pair, what went to the agent and what came back, and what
 * that cost, as `↑1.2M 89.1% ↓45k $1.42`. The pair is always there; the cost
 * only where the daemon has one, and in a column of its own on the goals board
 * ({@link CostTotal}). Two numbers rather than one because they are two different
 * costs and they move independently, and an arrow rather than a word because
 * this sits in a lane header, a table cell and a panel column, none of which
 * has room for "in" and "out" spelled out on every row. The arrows point the
 * way the tokens went: up is what was sent, down is what came back.
 *
 * The percent rides on the input half because it is a property of it: what
 * share of everything sent the cache served. Around nineteen of every twenty
 * input tokens are cache reads, so it is the number that says whether a figure
 * that looks expensive actually was — and reading it off the raw counts
 * means dividing one eight-digit number by another.
 *
 * What the arrows leave unsaid is in the hint behind it — the two halves
 * named, Input and Output, in the same rounded form the figure shows — and,
 * where the figure is a whole goal's or a whole task's, one line per agent
 * that spent part of it. That breakdown used to be a card above the sessions
 * list; it is a hover now, because it answers a question that is asked once
 * and read past forever.
 *
 * The figures are the daemon's own: the task and goal DTOs carry the split
 * already aggregated, and nothing here adds anything up. A total that
 * disagreed with the rows under it would be this component inventing the
 * disagreement.
 */

import { ArrowDownIcon, ArrowUpIcon } from "lucide-react"

import type { GoalUsage, TaskUsage, TokenUsage } from "@/api"
import { Skeleton } from "@/components/ui/skeleton"
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip"
import { cachedShare, cn, formatCost, formatTokens, shortId } from "@/lib/format"

/** One line of a total's breakdown: who spent it, and how much. */
export interface UsageRow {
  /** Stable across renders: a profile id where there is one, the seat otherwise. */
  key: string
  /** Who spent it — the orchestrator's seat, or one agent's workflow column. */
  label: string
  /** What it spent, or in words why it has no figure of its own. */
  usage: TokenUsage | string
}

/**
 * The layout of a figure: the two halves in a row, digits that line up.
 *
 * The gap between the halves is wider than the one inside them, which is what
 * makes the share read as part of the input rather than as a figure of its
 * own — see {@link TokenHalves}.
 */
const FIGURE = "inline-flex items-center gap-2 tabular-nums"

/**
 * One entity's tokens: a session's, a task's, a goal's.
 *
 * Every screen renders a figure this way, so a count reads the same in a table
 * cell as it does in a panel — and the pair is always both halves, zeros
 * included. A session that has reported nothing has spent nothing, which is a
 * number; a dash would say the daemon has no answer.
 */
export function TokenFigure({
  usage,
  rows,
  loading,
  cost = true,
  className,
  tabIndex,
}: {
  usage: TokenUsage
  /** The agents behind a total, listed under its named halves in the hint. */
  rows?: UsageRow[]
  /** The rows are being read. */
  loading?: boolean
  /** Pass false where the cost has a column of its own. */
  cost?: boolean
  className?: string
  /** Pass -1 where the figure sits inside a link and must not be a tab stop. */
  tabIndex?: number
}) {
  return (
    <Tooltip>
      <TooltipTrigger tabIndex={tabIndex} render={<span className={cn(FIGURE, className)} />}>
        <TokenHalves usage={usage} cost={cost} />
      </TooltipTrigger>
      <UsageHint usage={usage} rows={rows} loading={loading} />
    </Tooltip>
  )
}

/** The cost of a `usage` object in a column of its own, or a dash where the daemon has none. */
export function CostTotal({ usage }: { usage: TokenUsage }) {
  const cost = formatCost(usage)
  if (!cost)
    return (
      <span aria-hidden className="opacity-60">
        —
      </span>
    )
  return (
    <span data-cost className="tabular-nums">
      <span className="sr-only">{usage.cost_estimated ? "estimated cost " : "cost "}</span>
      {cost}
    </span>
  )
}

/** What a figure's tooltip says: the named halves, then who spent what. */
function UsageHint({
  usage,
  rows,
  loading = false,
}: {
  usage: TokenUsage
  rows?: UsageRow[]
  /** The rows are being read: a line holds their place. */
  loading?: boolean
}) {
  return (
    <TooltipContent className="flex-col items-start gap-2">
      <NamedHalves usage={usage} />
      {rows ? (
        // Full width whatever the block above it measures, so the figures
        // hang off the same right edge down the list however long the names
        // beside them are. The gap over them is what keeps them read as a
        // breakdown of the total rather than more lines of it.
        <dl className="w-full text-background/70">
          {rows.map((row) => (
            <div key={row.key} className="flex items-center gap-3">
              <dt className="truncate">{row.label}</dt>
              <dd className={cn(FIGURE, "ml-auto")}>
                {typeof row.usage === "string" ? row.usage : <TokenHalves usage={row.usage} />}
              </dd>
            </div>
          ))}
        </dl>
      ) : loading ? (
        <Skeleton aria-label="Loading usage" className="h-3 w-full" />
      ) : null}
    </TooltipContent>
  )
}

/**
 * The pair itself, without a hint of its own: it is also what the rows of a
 * hint are made of — and what the sessions table puts inside one, where a panel
 * has no room for a figure of its own — and a tooltip inside a tooltip is not a
 * thing.
 *
 * The arrows are decoration — the words they stand for are there for a screen
 * reader, so the element reads as "1.2M in, 89% cached, 45k out" and its text
 * comes out as that sentence rather than as three bare numbers. The cost
 * follows the pair, and its hidden words say what it is, and that it is an
 * estimate where it is one.
 *
 * The share sits inside the input half's own group, dimmed to the arrow's
 * weight and closer to the count than the two halves are to each other. That
 * spacing is the whole reading: loosen it and the figure becomes three numbers
 * in a row, one of which happens to be a percentage of another.
 */
export function TokenHalves({
  usage,
  cost: withCost = true,
}: {
  usage: TokenUsage
  /** Pass false where the cost has a column of its own. */
  cost?: boolean
}) {
  const cost = withCost && formatCost(usage)
  return (
    <>
      <span className="inline-flex items-center gap-0.5">
        <ArrowUpIcon className="size-3 shrink-0 opacity-60" aria-hidden />
        {formatTokens(usage.input_tokens)}
        <span className="sr-only">{" in, "}</span>
        <span className="ml-0.5 opacity-60">{cachedShare(usage)}</span>
        <span className="sr-only">{" cached, "}</span>
      </span>
      <span className="inline-flex items-center gap-0.5">
        <ArrowDownIcon className="size-3 shrink-0 opacity-60" aria-hidden />
        {formatTokens(usage.output_tokens)}
        <span className="sr-only">{" out"}</span>
      </span>
      {cost && (
        <span data-cost>
          <span className="sr-only">{usage.cost_estimated ? ", estimated cost " : ", cost "}</span>
          {cost}
        </span>
      )}
    </>
  )
}

/**
 * The total again, with the words the arrows stand in for: two labels down the
 * left, the counts right-aligned against each other. Same figures as the
 * trigger, so the hint never shows a number the thing it hangs off disagrees
 * with — it spells out which half is which, and what the rows below it add up
 * towards.
 *
 * The share stays where it is on the figure, beside the input count and dimmed
 * against it. It is a property of that half rather than a count of its own, so
 * it is never given a label and never given a line.
 */
function NamedHalves({ usage }: { usage: TokenUsage }) {
  const cost = formatCost(usage)
  return (
    <div className="grid grid-cols-[auto_1fr_auto] gap-x-4 tabular-nums">
      <span>Input</span>
      <span className="text-right">{formatTokens(usage.input_tokens)}</span>
      <span className="text-background/70">{cachedShare(usage)}</span>
      <span>Output</span>
      <span className="text-right">{formatTokens(usage.output_tokens)}</span>
      {/* The share's column, empty on the half that has none. */}
      <span />
      {cost && (
        <>
          <span>Cost</span>
          <span className="text-right">{cost}</span>
          <span className="text-background/70">{usage.cost_estimated ? "estimate" : null}</span>
        </>
      )}
    </div>
  )
}

/**
 * A goal's usage, in the order the work goes through it: the orchestrator
 * that wrote the tasks, then every agent that has worked a column of one of
 * them, named by the column's title — the same as {@link stepUsageRows}. No
 * names beyond that: past the orchestrator, a column is as many agents as the
 * goal has tasks on it, and the task panels are where those are.
 */
export function goalUsageRows(usage: GoalUsage, title: (step: string) => string): UsageRow[] {
  return [
    { key: "orchestrator", label: "Orchestrator", usage: usage.orchestrator },
    ...usage.agents.map((agent) => ({
      key: agent.agent_id,
      label: agent.step ? title(agent.step) : shortId(agent.agent_id),
      usage: agent.usage,
    })),
  ]
}

/**
 * The breakdown of a stepped task's total: one line per workflow column, named
 * by the column, for every agent that has spent anything there. `title` turns
 * a column id into the name the goal gives it.
 */
export function stepUsageRows(usage: TaskUsage, title: (step: string) => string): UsageRow[] {
  return usage.agents.map((agent) => ({
    key: agent.agent_id,
    label: agent.step ? title(agent.step) : shortId(agent.agent_id),
    usage: agent.usage,
  }))
}
