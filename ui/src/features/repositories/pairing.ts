/**
 * The same repository on another host.
 *
 * A repository's id is its daemon's own, so a pick made on one host names
 * nothing on the next. What the hosts share is the forge repository, and this
 * is the daemon's own rule over it (spec 037, rule 26): one on the same base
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
 * the repositories of the hosts the other picks were made on.
 */
export function resolvePicks(
  picks: readonly RepositoryPick[],
  host: Host,
  there: readonly RepositoryDto[],
  known: readonly HostRow<RepositoryDto>[],
): ResolvedPick[] {
  const pairs = new Map<Host, Map<string, string>>()
  return picks.map((pick) => {
    if (pick.host === host) return { pick, id: pick.id }
    let paired = pairs.get(pick.host)
    if (!paired) {
      paired = pairRepositories(
        known.filter((row) => row.host === pick.host),
        there,
      )
      pairs.set(pick.host, paired)
    }
    return { pick, id: paired.get(pick.id) ?? null }
  })
}
