import { type Host, LOCAL_HOST, normalizeBaseUrl } from "./client"

/** What names a host of the app, besides its own name. */
export interface RunHostContext {
  /** The app host of each daemon id. */
  owners: ReadonlyMap<string, Host>
  /** The app host at each address the app calls. */
  addresses: ReadonlyMap<string, Host>
  /** For each named daemon, the endpoint it lists for each of its hosts. */
  listings: ReadonlyMap<Host, ReadonlyMap<string, string | null | undefined>>
}

/** The address of a host, spelled one way. */
export function addressKey(url: string): string {
  return normalizeBaseUrl(url).toLowerCase()
}

/**
 * The host a task or session runs on, as the app names it.
 *
 * A daemon names the run host of a row it lists in `host`: `local` is the
 * daemon itself, any other name is one of its own hosts. Read from `local`,
 * that name is the app's. Read from a named host, `local` is that host, and
 * any other name is that daemon's: it is the app's host that holds the
 * daemon id of the row's execution owner, else the one the daemon lists at
 * the address the app calls. A name that neither finds is taken as this
 * machine: the app reaches each named host at the address a daemon lists for
 * it, and the daemon reaches this machine at an address the app does not call.
 */
export function resolveRunHost(
  context: RunHostContext,
  readHost: Host,
  name: string | null | undefined,
  owner?: string | null,
): Host {
  if (!name || name === LOCAL_HOST) return readHost
  if (readHost === LOCAL_HOST) return name
  const byOwner = owner ? context.owners.get(owner) : undefined
  if (byOwner) return byOwner
  const endpoint = context.listings.get(readHost)?.get(name)
  return (endpoint ? context.addresses.get(addressKey(endpoint)) : undefined) ?? LOCAL_HOST
}

/** A row and the name its daemon gives the host it runs on. */
export type RunNamedRow<T> = T & { executionHost: string }
