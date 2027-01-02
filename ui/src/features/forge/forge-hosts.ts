/**
 * What the Forge tabs read across hosts.
 *
 * A repository's id is its daemon's own, so the same forge repository has one
 * id per host that registered it. The forge name — kind, owner and name — is
 * what the hosts share: a filter on one repository, and the hosts a request can
 * be reviewed on, both go through it.
 */

import { type Host, type HostRow, type RepositoryDto, useHostLists, useHosts } from "@/api"
import { repositoriesQueryOptions } from "@/features/repositories/queries"

/** What names one repository on every host, or null for one with no forge. */
export function forgeKey(repository: RepositoryDto): string | null {
  const { forge } = repository
  return forge ? `${forge.kind}:${forge.host}:${forge.owner}/${forge.name}` : null
}

/**
 * The registered repositories of every host in `hosts`, each tagged with its
 * host, and `known`: those of every reachable host. A repository filter names
 * a repository of whichever host it was picked on, so what it stands for is
 * read from `known`, and stays the same when the selected hosts change.
 * `knownPending` and `knownErrors` name the hosts that `known` lacks.
 */
export function useHostRepositories(hosts: readonly Host[]) {
  const { hosts: listed } = useHosts()
  const reachable = listed.filter((host) => host.url !== null).map((host) => host.name)
  const known = useHostLists(reachable, repositoriesQueryOptions)
  const selected = useHostLists(hosts, repositoriesQueryOptions)
  return { ...selected, known: known.rows, knownPending: known.pending, knownErrors: known.errors }
}

/**
 * The option that stands for the filtered repository among `options`: the one
 * of the same forge repository, whatever host the filter's id came from.
 */
export function filterOption(
  options: readonly HostRow<RepositoryDto>[],
  known: readonly HostRow<RepositoryDto>[],
  repository: string | null,
): string | null {
  if (repository === null) return null
  const key = known.find((row) => row.id === repository)
  const wanted = key ? forgeKey(key) : null
  return (
    options.find((row) => row.id === repository || (wanted !== null && forgeKey(row) === wanted))
      ?.id ?? repository
  )
}

/** One repository id per host: the checkout of the forge repository `repository` names. */
export function repositoryOn(
  rows: readonly HostRow<RepositoryDto>[],
  repository: string,
  host: Host,
): string | undefined {
  const known = rows.find((row) => row.id === repository)
  // Before the lists have answered, the id is taken as the host's own.
  if (!known) return repository
  const key = forgeKey(known)
  if (known.host === host) return known.id
  if (key === null) return undefined
  return rows.find((row) => row.host === host && forgeKey(row) === key)?.id
}

/** The enabled repositories, one per forge repository: the filter's choices. */
export function distinctEnabled(rows: readonly HostRow<RepositoryDto>[]): HostRow<RepositoryDto>[] {
  const seen = new Set<string>()
  return rows.filter((row) => {
    if (!row.forge?.enabled) return false
    const key = forgeKey(row) ?? row.id
    if (seen.has(key)) return false
    seen.add(key)
    return true
  })
}

/**
 * What names one request or one issue on every host: its forge repository and
 * its number. Until `host`'s repositories have answered, its own repository
 * id stands in for the forge repository.
 */
export function forgeItemKey(
  rows: readonly HostRow<RepositoryDto>[],
  host: Host,
  repository: string,
  number: number,
): string {
  const known = rows.find((row) => row.host === host && row.id === repository)
  const key = known ? forgeKey(known) : null
  return `${key ?? `${host}:${repository}`}#${number}`
}

/**
 * `rows` with the rows of one forge item in one group, by `keyOf`, each group
 * where its first row was and its rows in their order: the newest first, for
 * rows sorted most recently updated first.
 */
export function groupForgeItems<T>(rows: readonly T[], keyOf: (row: T) => string): T[][] {
  const groups = new Map<string, T[]>()
  for (const row of rows) {
    const key = keyOf(row)
    const group = groups.get(key)
    if (group) group.push(row)
    else groups.set(key, [row])
  }
  return [...groups.values()]
}
