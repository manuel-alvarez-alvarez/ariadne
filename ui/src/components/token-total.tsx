/**
 * The goals board's own form of what was spent: one figure to a column.
 *
 * `TokenFigure` says the two halves, the cached share and the cost in one cell,
 * which is five numbers on each line of a dense table. Here the Tokens column
 * has one figure and the Cost column another, and the halves are in the hint.
 *
 * The figure is the input and the output of one `usage` object of the daemon.
 * No total is added up from other totals: a goal's is the daemon's own.
 */

import type { TokenUsage } from "@/api"
import { UsageHint, type UsageRow } from "@/components/token-figure"
import { Tooltip, TooltipTrigger } from "@/components/ui/tooltip"
import { formatCost, formatTokens } from "@/lib/format"

export function TokenTotal({
  usage,
  rows,
  loading,
  tabIndex,
}: {
  usage: TokenUsage
  /** Who spent it, one line each in the hint. */
  rows?: UsageRow[]
  /** The rows are being read. */
  loading?: boolean
  /** Pass -1 where the figure sits inside a link and must not be a tab stop. */
  tabIndex?: number
}) {
  return (
    <Tooltip>
      <TooltipTrigger tabIndex={tabIndex} render={<span className="tabular-nums" />}>
        {formatTokens(usage.input_tokens + usage.output_tokens)}
        <span className="sr-only"> tokens</span>
      </TooltipTrigger>
      <UsageHint usage={usage} rows={rows} loading={loading} />
    </Tooltip>
  )
}

/** The cost of a `usage` object, or a dash where the daemon has none. */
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
