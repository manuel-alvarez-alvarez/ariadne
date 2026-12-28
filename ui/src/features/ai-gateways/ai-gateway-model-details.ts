/**
 * What the fields a gateway gives a model say. The OpenAI API names only
 * `owned_by` and `created`, and each gateway spells the context window its own
 * way, so a field with no meaning here stays under the gateway's name.
 */

import type { AiGatewayModelDto } from "@/api"

/** The names gateways give the context window, in tokens. */
const CONTEXT_FIELDS = ["max_model_len", "context_length", "context_window", "max_context_length"]

interface ModelDetails {
  /** The context window, in tokens. */
  context: number | null
  owner: string | null
  /** When the model was made, as an RFC 3339 stamp. */
  created: string | null
  /** Every other field, under the gateway's own name. */
  others: [name: string, value: unknown][]
}

export function readModelDetails({ details }: AiGatewayModelDto): ModelDetails {
  const contextField = CONTEXT_FIELDS.find((field) => isPositive(details[field]))
  const owner = typeof details.owned_by === "string" && details.owned_by ? details.owned_by : null
  const created = stamp(details.created)
  const read = [contextField, owner && "owned_by", created && "created"]
  return {
    context: contextField ? (details[contextField] as number) : null,
    owner,
    created,
    others: Object.entries(details).filter(([field]) => !read.includes(field)),
  }
}

function isPositive(value: unknown): value is number {
  return typeof value === "number" && value > 0
}

/** The stamp of a Unix time in seconds, or null where `value` is not one. */
function stamp(value: unknown): string | null {
  if (!isPositive(value)) return null
  const date = new Date(value * 1000)
  return Number.isNaN(date.getTime()) ? null : date.toISOString()
}
