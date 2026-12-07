import type { Host } from "./client"

/**
 * What a task or session runs on when no configured host holds its daemon id:
 * a daemon the app has no connection to, or a row that names no daemon. Only
 * All shows such work.
 */
export const UNKNOWN_HOST: Host = "unknown host"

/**
 * The configured host a task or session runs on, from the `host_daemon_id` the
 * daemon sends with it: the host whose `daemon_id` (`/v1/remote-tasks/protocol`)
 * it matches, else {@link UNKNOWN_HOST}.
 */
export function resolveRunHost(
  owners: ReadonlyMap<string, Host>,
  daemonId: string | null | undefined,
): Host {
  return (daemonId ? owners.get(daemonId) : undefined) ?? UNKNOWN_HOST
}
