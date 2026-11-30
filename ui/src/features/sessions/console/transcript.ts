/** The shapes the turn console shares with its composer. */

/** A slash command the agent lists: an ACP `AvailableCommand`. */
export interface AgentCommand {
  /** The name, without its `/`. */
  name: string
  description: string
  /** What its argument is, as the agent says it. */
  hint?: string
}
