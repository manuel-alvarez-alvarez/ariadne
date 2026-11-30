/**
 * The two status rows under the input (008, rule 57), and the subtitle of
 * the console.
 *
 * Row 1 shows the state icon, the state word with the title of the running
 * tool, the clock of the running turn and the count of the subagents that
 * run now (`2 agents running`). Row 2 shows the seat with its step, the host,
 * the model and the mode on its left side, and the context meter, the session
 * tokens and the cost against the right edge. Each fact comes from the
 * session state of the trajectory, and a fact the state does not have does
 * not show.
 *
 * A narrow row cuts the tool first, then drops whole facts in rank order:
 * row 1 drops the cost, the model, the context, then the count of the
 * subagents; row 2 drops the tokens, the mode, the context size, the bar,
 * the seat and step, the host, the cost, the model, and the context share
 * last. Without its bar, the share says `ctx 42%`. Where row 2 has no fact,
 * or the transcript is too short for it (`compact`), row 2 does not show and
 * row 1 also shows the model, the context and the cost.
 *
 * The subtitle is the title the agent gave the session, and nothing else: the
 * session panel already shows its own heading.
 */

import type { SessionStatus, TrajectorySnapshotDto } from "@/api"
import { cachedShare, formatTokens } from "@/lib/format"

import { FactRow, type StateWord, type StatusFact, StatusRow } from "../console/status"

type SessionState = TrajectorySnapshotDto["session"]

/** The context share from which it warns, and from which it is in danger. */
const CONTEXT_WARN = 80
const CONTEXT_DANGER = 95

/** The cells of the context bar. */
const BAR_CELLS = 8

/** The rank at which each fact of row 1 leaves it: the highest first. */
const ROW1 = { agents: 1, context: 2, model: 3, cost: 4 } as const

/** The rank at which each fact of row 2 leaves it: the highest first. */
const ROW2 = {
  share: 1,
  model: 2,
  cost: 3,
  host: 4,
  seat: 5,
  bar: 6,
  size: 7,
  mode: 8,
  tokens: 9,
} as const

export function TrajectoryStatus({
  status,
  turn,
  waiting,
  agents,
  session,
  compact = false,
}: {
  status: SessionStatus
  turn?: { tool?: string; seconds?: number }
  waiting: boolean
  /** How many subagents run now. */
  agents: number
  /** The session's state from the trajectory, once a snapshot said it. */
  session?: SessionState
  /** The transcript is too short for row 2. */
  compact?: boolean
}) {
  const details = session ? detailFacts(session) : { left: [], right: [] }
  const second = !compact && details.left.length + details.right.length > 0
  const facts: StatusFact[] = []
  if (agents > 0)
    facts.push({
      key: "agents",
      text: `${agents} ${agents === 1 ? "agent" : "agents"} running`,
      name: `Subagents running: ${agents}`,
      drop: ROW1.agents,
    })
  if (!second && session) facts.push(...compactFacts(session))
  return (
    <div data-status-rows className="shrink-0 space-y-0.5 border-t px-3 py-1">
      <StatusRow
        state={stateWord(
          session?.status ?? status,
          turn !== undefined,
          turn?.tool !== undefined,
          waiting,
        )}
        turn={turn}
        facts={facts}
      />
      {second ? <FactRow left={details.left} right={details.right} /> : null}
    </div>
  )
}

/** The word of the first row: the session's status, then what a running turn does. */
function stateWord(
  status: SessionStatus,
  turning: boolean,
  tooling: boolean,
  waiting: boolean,
): StateWord {
  if (waiting) return "waiting for you"
  switch (status) {
    case "starting":
      return "starting"
    case "failed":
      return "failed"
    case "exited":
      return "ended"
    default:
      if (!turning) return "idle"
      return tooling ? "running" : "thinking"
  }
}

/** The title the agent gave the session, under the console's stream line. */
export function ConsoleSubtitle({ title }: { title?: string | null }) {
  if (!title) return null
  return (
    <p
      role="note"
      aria-label="Session title"
      title={title}
      className="min-w-0 truncate font-sans text-xs text-foreground"
    >
      {title}
    </p>
  )
}

/** The colour of a context share. */
function contextTone(exact: number): string | undefined {
  if (exact >= CONTEXT_DANGER) return "text-status-danger-fg"
  if (exact >= CONTEXT_WARN) return "text-status-warn"
  return undefined
}

/** The share of the context window, where the agent reports a size. */
function contextShare(session: SessionState) {
  const context = session.context
  if (!context || context.size <= 0) return undefined
  const exact = (context.used / context.size) * 100
  return { exact, share: Math.round(exact), used: context.used, size: context.size }
}

/** The facts row 1 shows where row 2 does not: the model, the context and the cost. */
function compactFacts(session: SessionState): StatusFact[] {
  const facts: StatusFact[] = []
  const model = optionName(session, "model", session.model)
  if (model) facts.push({ key: "model", text: model, name: `Model: ${model}`, drop: ROW1.model })
  const context = contextShare(session)
  if (context)
    facts.push({
      key: "context",
      text: `context ${context.share}%`,
      name: `Context used: ${context.share}%`,
      hint: `${formatTokens(context.used)} of ${formatTokens(context.size)} tokens`,
      drop: ROW1.context,
      tone: contextTone(context.exact),
    })
  if (session.cost) {
    const cost = money(session.cost)
    facts.push({ key: "cost", text: cost, name: `Cost: ${cost}`, drop: ROW1.cost })
  }
  return facts
}

/** The facts of row 2: the seat, the host, the model and the mode; then the context, the tokens and the cost. */
function detailFacts(session: SessionState): { left: StatusFact[]; right: StatusFact[] } {
  const left: StatusFact[] = []
  if (session.seat) {
    const seat = session.step ? `${session.seat} · ${session.step}` : session.seat
    left.push({ key: "seat", text: seat, name: `Seat: ${seat}`, drop: ROW2.seat })
  }
  left.push({
    key: "host",
    text: `on ${session.host || "local"}`,
    name: `Host: ${session.host || "local"}`,
    drop: ROW2.host,
  })
  const model = optionName(session, "model", session.model)
  if (model) left.push({ key: "model", text: model, name: `Model: ${model}`, drop: ROW2.model })
  const mode = modeName(session)
  if (mode) left.push({ key: "mode", text: mode, name: `Mode: ${mode}`, drop: ROW2.mode })

  const right: StatusFact[] = []
  const context = contextShare(session)
  if (context) {
    const tone = contextTone(context.exact)
    const filled = Math.min(BAR_CELLS, Math.round((context.share / 100) * BAR_CELLS))
    right.push({
      key: "bar",
      text: `${"▰".repeat(filled)}${"▱".repeat(BAR_CELLS - filled)}`,
      name: `Context bar: ${context.share}%`,
      drop: ROW2.bar,
      tone,
    })
    right.push({
      key: "share",
      text: `${context.share}%`,
      without: { key: "bar", text: `ctx ${context.share}%` },
      name: `Context used: ${context.share}%`,
      drop: ROW2.share,
      tone,
    })
    right.push({
      key: "size",
      text: `${formatTokens(context.used)}/${formatTokens(context.size)}`,
      name: `Context: ${formatTokens(context.used)} of ${formatTokens(context.size)} tokens`,
      drop: ROW2.size,
    })
  }
  const usage = session.usage
  const tokens = `↑${formatTokens(usage.input_tokens)} ${cachedShare(usage)} ↓${formatTokens(usage.output_tokens)}`
  right.push({
    key: "tokens",
    text: tokens,
    name: `Session tokens: ${tokens}`,
    hint: `Input ${formatTokens(usage.input_tokens)}, cached ${cachedShare(usage)}, output ${formatTokens(usage.output_tokens)}`,
    drop: ROW2.tokens,
  })
  if (session.cost) {
    const cost = money(session.cost)
    right.push({ key: "cost", text: cost, name: `Cost: ${cost}`, drop: ROW2.cost })
  }
  return { left, right }
}

/** The name of the mode of a session: its mode state, else the config option of category `mode`. */
export function modeName(session: SessionState): string | null {
  return session.mode?.current_id
    ? (session.mode.available.find((one) => one.id === session.mode?.current_id)?.name ??
        session.mode.current_id)
    : optionName(session, "mode", null)
}

/** The name of the current value of the config option of a category, else `fallback`. */
function optionName(session: SessionState, category: string, fallback: string | null) {
  const option = session.config_options.find((one) => one.category === category)
  if (!option?.current_value) return fallback
  return (
    option.values.find((one) => one.value === option.current_value)?.name ?? option.current_value
  )
}

/** An amount in its currency, as `$0.42`; a code the browser does not know reads as `0.42 XYZ`. */
function money({ amount, currency }: { amount: number; currency: string }): string {
  try {
    return new Intl.NumberFormat("en", { style: "currency", currency }).format(amount)
  } catch {
    return `${amount.toFixed(2)} ${currency}`
  }
}
