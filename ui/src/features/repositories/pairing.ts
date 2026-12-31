/**
 * The same repository on another host.
 *
 * A repository's id is its daemon's own, so a pick made on one host names
 * nothing on the next. What the hosts share is the forge repository, and this
 * is the daemon's own rule over it (hosts, "Forge repository match"): one on the same base
 * branch first, else the first one left, each checkout once. A repository with
 * no forge has no match on another host.
 */

import type { Host, HostRow, RepositoryDto } from "@/api"
import { forgeKey } from "@/features/forge/forge-hosts"

/** The checkout of `there` for each repository of `here` that has one, by id. */
function pairRepositories(
  here: readonly RepositoryDto[],
  there: readonly RepositoryDto[],
): Map<string, string> {
  const pairs = new Map<string, string>()
  const taken = new Set<string>()
  // Same base branch first, so a looser match cannot take a closer one's checkout.
  for (const exact of [true, false]) {
    for (const repository of here) {
      const key = forgeKey(repository)
      if (key === null || pairs.has(repository.id)) continue
      const match = there.find(
        (one) =>
          !taken.has(one.id) &&
          forgeKey(one) === key &&
          (!exact || one.base_branch === repository.base_branch),
      )
      if (!match) continue
      pairs.set(repository.id, match.id)
      taken.add(match.id)
    }
  }
  return pairs
}

/** One picked repository: its id, and the host that id belongs to. */
interface RepositoryPick {
  host: Host
  id: string
}

/** A pick, and its id on the host asked about: null where that host has no checkout of it. */
interface ResolvedPick {
  pick: RepositoryPick
  id: string | null
}

/**
 * What each pick is on `host`, whose repositories are `there`. `known` holds
 * the repositories of the hosts the other picks were made on. A checkout
 * answers for one pick, whatever hosts the picks were made on, and a pick takes
 * none that pairs with another repository of its own host.
 */
export function resolvePicks(
  picks: readonly RepositoryPick[],
  host: Host,
  there: readonly RepositoryDto[],
  known: readonly HostRow<RepositoryDto>[],
): ResolvedPick[] {
  const resolved: ResolvedPick[] = picks.map((pick) => ({
    pick,
    id: pick.host === host ? pick.id : null,
  }))
  const taken = new Set(resolved.flatMap((one) => one.id ?? []))
  const pairs = new Map(
    [...new Set(picks.map((pick) => pick.host))].map((from) => [
      from,
      pairRepositories(
        known.filter((row) => row.host === from),
        there,
      ),
    ]),
  )
  for (const exact of [true, false]) {
    for (const one of resolved) {
      if (one.id !== null) continue
      const { pick } = one
      const row = known.find((each) => each.host === pick.host && each.id === pick.id)
      const key = row ? forgeKey(row) : null
      if (!row || key === null) continue
      const siblings = new Set(
        [...(pairs.get(pick.host) ?? [])].filter(([id]) => id !== pick.id).map(([, id]) => id),
      )
      const match = there.find(
        (each) =>
          !taken.has(each.id) &&
          !siblings.has(each.id) &&
          forgeKey(each) === key &&
          (!exact || each.base_branch === row.base_branch),
      )
      if (!match) continue
      one.id = match.id
      taken.add(match.id)
    }
  }
  return resolved
}
