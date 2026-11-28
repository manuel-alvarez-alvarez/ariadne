/**
 * The two status rows under the composer, and the subtitle of the console.
 *
 * The first row shows the state icon, the state word and the clock of the
 * running turn. The second shows the session's facts, from the session state
 * of the trajectory and not from the URL: the seat, the step, the host, the
 * agent, the model, the effort, the mode, the context, the tokens and the
 * cost, in that order. The row is one line at every width: the facts that do
 * not fit are dropped whole, never cut, and they drop in the rank of `DROP`,
 * measured against the width of each fact.
 *
 * The subtitle is the title the agent gave the session, else the heading the
 * session panel shows.
 */

import type { SessionDto, SessionStatus, TrajectorySnapshotDto } from "@/api"
import { HostLabel } from "@/components/host-label"
import { formatTokens, SEAT_LABELS } from "@/lib/format"

import { type StateWord, type StatusFact, StatusRow } from "../console/status"
import type { TokenTotals } from "../console/transcript"
import { sessionHeading } from "../session-display"

type SessionState = TrajectorySnapshotDto["session"]

/** The context share from which it warns, and from which it is in danger. */
const CONTEXT_WARN = 80
const CONTEXT_DANGER = 95

/**
 * The rank at which each fact leaves a row that is too narrow: the highest
 * first. The context, the model and the seat rank lowest, so they drop last,
 * and each still drops whole when it alone does not fit.
 */
const DROP = {
  context: 1,
  model: 2,
  seat: 3,
  step: 4,
  host: 5,
  agent: 6,
  effort: 7,
  mode: 8,
  tokens: 9,
  cost: 10,
} as const

export function TrajectoryStatus({
  status,
  turn,
  waiting,
  tokens,
  session,
}: {
  status: SessionStatus
  turn?: { tool?: string; seconds?: number }
  waiting: boolean
  tokens: TokenTotals
  /** The session's state from the trajectory, once a snapshot said it. */
  session?: SessionState
}) {
  return (
    <StatusRow
      state={stateWord(
        session?.status ?? status,
        turn !== undefined,
        turn?.tool !== undefined,
        waiting,
      )}
      turn={turn}
      facts={session ? stateFacts(session, tokens) : []}
    />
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

/**
 * The title the agent gave the session, under the console's stream line. With
 * none, the heading the session panel shows.
 */
export function ConsoleSubtitle({
  title,
  session,
}: {
  title?: string | null
  session?: Pick<SessionDto, "seat">
}) {
  title ||= session ? sessionHeading(session) : null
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

/**
 * The facts of the second row, in their order. A fact the session state does
 * not have is left out.
 */
function stateFacts(session: SessionState, tokens: TokenTotals): StatusFact[] {
  const facts: StatusFact[] = []
  if (session.seat) {
    facts.push({
      key: "seat",
      text: session.seat,
      name: `Seat: ${SEAT_LABELS[session.seat]}`,
      drop: DROP.seat,
    })
  }
  if (session.step) {
    facts.push({ key: "step", text: session.step, name: `Step: ${session.step}`, drop: DROP.step })
  }
  // A daemon that predates the session facts sends no host.
  if (session.host) {
    facts.push({
      key: "host",
      text: <HostLabel host={session.host} className="h-4 px-1.5 py-0 text-xs" />,
      name: `Host: ${session.host}`,
      drop: DROP.host,
    })
  }
  facts.push({
    key: "agent",
    text: session.agent,
    name: `Agent: ${session.agent}`,
    drop: DROP.agent,
  })
  const model = optionName(session, "model", session.model)
  if (model) facts.push({ key: "model", text: model, name: `Model: ${model}`, drop: DROP.model })
  if (session.effort) {
    facts.push({
      key: "effort",
      text: session.effort,
      name: `Effort: ${session.effort}`,
      drop: DROP.effort,
    })
  }
  const mode = session.mode?.current_id
    ? (session.mode.available.find((one) => one.id === session.mode?.current_id)?.name ??
      session.mode.current_id)
    : optionName(session, "mode", null)
  if (mode)
    facts.push({ key: "mode", text: `mode ${mode}`, name: `Mode: ${mode}`, drop: DROP.mode })
  const context = session.context
  if (context && context.size > 0) {
    const exact = (context.used / context.size) * 100
    const share = Math.round(exact)
    facts.push({
      key: "context",
      text: `context ${share}%`,
      name: `Context used: ${share}%`,
      hint: `${formatTokens(context.used)} of ${formatTokens(context.size)} tokens`,
      drop: DROP.context,
      tone:
        exact >= CONTEXT_DANGER
          ? "text-status-danger-fg"
          : exact >= CONTEXT_WARN
            ? "text-status-warn"
            : undefined,
    })
  }
  if (tokens.input > 0 || tokens.output > 0) {
    facts.push({
      key: "tokens",
      text: `↑${formatTokens(tokens.input)} ↓${formatTokens(tokens.output)}`,
      name: `Tokens: ${formatTokens(tokens.input)} in, ${formatTokens(tokens.output)} out`,
      drop: DROP.tokens,
    })
  }
  if (session.cost) {
    const cost = money(session.cost)
    facts.push({ key: "cost", text: cost, name: `Cost: ${cost}`, drop: DROP.cost })
  }
  return facts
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
