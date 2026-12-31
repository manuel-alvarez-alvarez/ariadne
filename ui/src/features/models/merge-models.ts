/**
 * One agent's catalog over several hosts, as one row per model.
 *
 * Every host discovers its own catalog, but the rank and the switch of a model
 * are `local`'s to set and are pushed to the others (hosts). So a row takes
 * `local`'s `rank` and `enabled` where `local` lists the model, else the first
 * host's that does, and says which hosts offer the model and which of them
 * still differ from `local`.
 */

import { type EffortDto, type Host, type HostRow, LOCAL_HOST, type ModelDto } from "@/api"

/** A host whose copy of a model is not `local`'s yet. */
interface HostDifference {
  host: Host
  rank: boolean
  enabled: boolean
}

export interface MergedModel {
  id: string
  agent_id: string
  description: string | null
  /** The efforts of every host that offers the model, the first host's order first. */
  efforts: EffortDto[]
  enabled: boolean
  rank: ModelDto["rank"]
  /** The AI gateway of a gateway row, whose rank is fixed. */
  gateway?: string | null
  /** The selected hosts that offer the model, in the order they were given. */
  hosts: Host[]
  /** The hosts of `hosts` that differ from `local`; empty where `local` lists nothing. */
  differs: HostDifference[]
}

/**
 * One row per model id offered by a host of `hosts`. `rows` also holds the
 * rows of hosts outside `hosts` — `local`'s, read for its values — and those
 * add no row of their own.
 */
export function mergeModels(rows: readonly HostRow<ModelDto>[], hosts: readonly Host[]) {
  const local = new Map<string, ModelDto>()
  for (const row of rows) if (row.host === LOCAL_HOST) local.set(row.id, row)

  const byId = new Map<string, HostRow<ModelDto>[]>()
  for (const host of hosts) {
    for (const row of rows) {
      if (row.host === host) byId.set(row.id, [...(byId.get(row.id) ?? []), row])
    }
  }

  return [...byId.values()].map((offers): MergedModel => {
    const first = offers[0] as HostRow<ModelDto>
    const reference = local.get(first.id) ?? first
    const efforts = new Map<string, EffortDto>()
    for (const offer of offers) {
      for (const effort of offer.efforts) {
        const seen = efforts.get(effort.id)
        efforts.set(effort.id, seen ? { ...seen, default: seen.default || effort.default } : effort)
      }
    }
    return {
      id: first.id,
      agent_id: first.agent_id,
      description: offers.find((offer) => offer.description != null)?.description ?? null,
      efforts: [...efforts.values()],
      enabled: reference.enabled,
      rank: reference.rank ?? null,
      gateway: reference.gateway,
      hosts: offers.map((offer) => offer.host),
      differs: local.has(first.id)
        ? offers.flatMap((offer) => {
            const rank = (offer.rank ?? null) !== (reference.rank ?? null)
            const enabled = offer.enabled !== reference.enabled
            return rank || enabled ? [{ host: offer.host, rank, enabled }] : []
          })
        : [],
    }
  })
}

export interface ModelFilters {
  search: string
  rank: "all" | "unranked" | NonNullable<ModelDto["rank"]>
  available: "all" | "available" | "off"
  host: "all" | Host
}

export const NO_FILTERS: ModelFilters = { search: "", rank: "all", available: "all", host: "all" }

export function filtersActive(filters: ModelFilters): boolean {
  return (
    filters.search.trim() !== "" ||
    filters.rank !== "all" ||
    filters.available !== "all" ||
    filters.host !== "all"
  )
}

/** The rows a bar of filters lets through: every control must agree. */
export function filterModels(models: readonly MergedModel[], filters: ModelFilters) {
  const needle = filters.search.trim().toLowerCase()
  return models.filter(
    (model) =>
      (needle === "" ||
        model.id.toLowerCase().includes(needle) ||
        (model.description ?? "").toLowerCase().includes(needle)) &&
      (filters.rank === "all" || (model.rank ?? "unranked") === filters.rank) &&
      (filters.available === "all" || model.enabled === (filters.available === "available")) &&
      (filters.host === "all" || model.hosts.includes(filters.host)),
  )
}
