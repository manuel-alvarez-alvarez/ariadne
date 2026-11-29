/**
 * The one status row under the composer, and the subtitle of the console.
 *
 * The row shows the state icon, the state word with the title of the running
 * tool and the clock of the running turn, then the model, the context and the
 * cost, from the session state of the trajectory and not from the URL. The
 * row is one line at every width: the tool is cut first, then the facts drop
 * whole, never cut, in the rank of `DROP`, measured against the width of each
 * fact. The seat, the step, the host, the agent, the effort, the mode and the
 * tokens show in the facts of the session panel.
 *
 * The subtitle is the title the agent gave the session, and nothing else: the
 * session panel already shows its own heading.
 */

import type { SessionStatus, TrajectorySnapshotDto } from "@/api"
import { formatTokens } from "@/lib/format"

import { type StateWord, type StatusFact, StatusRow } from "../console/status"

type SessionState = TrajectorySnapshotDto["session"]

/** The context share from which it warns, and from which it is in danger. */
const CONTEXT_WARN = 80
const CONTEXT_DANGER = 95

/**
 * The rank at which each fact leaves a row that is too narrow: the highest
 * first. The cost drops first, then the model, then the context.
 */
const DROP = { context: 1, model: 2, cost: 3 } as const

export function TrajectoryStatus({
  status,
  turn,
  waiting,
  session,
}: {
  status: SessionStatus
  turn?: { tool?: string; seconds?: number }
  waiting: boolean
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
      facts={session ? stateFacts(session) : []}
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

/**
 * The facts of the row, in their order: the model, the context and the cost.
 * A fact the session state does not have is left out.
 */
function stateFacts(session: SessionState): StatusFact[] {
  const facts: StatusFact[] = []
  const model = optionName(session, "model", session.model)
  if (model) facts.push({ key: "model", text: model, name: `Model: ${model}`, drop: DROP.model })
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
  if (session.cost) {
    const cost = money(session.cost)
    facts.push({ key: "cost", text: cost, name: `Cost: ${cost}`, drop: DROP.cost })
  }
  return facts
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
