import { useQueries } from "@tanstack/react-query"
import {
  addressKey,
  api,
  type Host,
  type HostRow,
  LOCAL_HOST,
  qk,
  type RunHostContext,
  resolveRunHost,
  type TaskDto,
  unwrap,
  useDaemonHostLists,
  useHosts,
} from "@/api"

/** Discover identities for configured connections and retain them through outages. */
export function useDaemonIdentities(
  enabled: boolean,
): Map<Host, string | undefined> & { isPending: boolean } {
  const { hosts, isPending } = useHosts()
  const identities = useQueries({
    queries: hosts.map((host) => ({
      queryKey: qk.remoteTaskProtocol(host.name, host.endpoint ?? ""),
      queryFn: () => unwrap(api(host.name).GET("/v1/remote-tasks/protocol")),
      enabled: enabled && host.url !== null,
      retry: false,
      staleTime: Number.POSITIVE_INFINITY,
      gcTime: Number.POSITIVE_INFINITY,
    })),
  })
  return Object.assign(
    new Map(
      hosts.map((host, index) => [
        host.name,
        identities[index]?.data?.protocol === "remote-tasks-v1"
          ? identities[index]?.data?.daemon_id
          : undefined,
      ]),
    ),
    {
      isPending:
        enabled &&
        (isPending ||
          identities.some((query, index) => hosts[index]?.url !== null && query.isPending)),
    },
  )
}

/** Find a configured connection by its persistent daemon identity. */
export function useSourceHost(daemonId: string | undefined): {
  host: Host | undefined
  isPending: boolean
} {
  const identities = useDaemonIdentities(!!daemonId)
  return {
    host: [...identities].find(([, id]) => id === daemonId && id !== undefined)?.[0],
    isPending: identities.isPending,
  }
}

/**
 * The task rows with each worker copy of a far task left out where its source
 * copy is also listed. Both daemons list a far task under one id: the source
 * as the task it owns, the worker as the copy it runs. A worker copy stays
 * when its source host is not configured, so the task is still shown.
 */
export function withoutWorkerCopies<T extends HostRow<TaskDto>>(
  rows: readonly T[],
  daemonIds: ReadonlyMap<Host, string | undefined>,
): T[] {
  const sourceDaemonOf = (task: T) =>
    task.execution_context?.source_goal?.daemon_id ?? task.execution_context?.source_daemon_id
  const isSourceCopy = (task: T) =>
    !!task.execution_context && daemonIds.get(task.host) === sourceDaemonOf(task)
  const listedSources = new Set(
    rows
      .filter(isSourceCopy)
      .map((task) => `${task.execution_context?.execution_owner}:${task.id}`),
  )
  return rows.filter(
    (task) =>
      !task.execution_context ||
      isSourceCopy(task) ||
      !listedSources.has(`${task.execution_context.execution_owner}:${task.id}`),
  )
}

/**
 * Where a task or session runs, as one of the app's hosts: `read` is the host
 * that listed it, `name` the host the listing daemon names, and `owner` the
 * daemon id of its execution owner, when it has one. A row whose host the app
 * cannot tell is null, and shows only while every host is selected.
 */
export function useRunHostResolver(): (
  read: Host,
  name: string | null | undefined,
  owner?: string | null,
) => Host | null {
  const { hosts } = useHosts()
  const identities = useDaemonIdentities(true)
  const named = hosts.filter((host) => host.name !== LOCAL_HOST && host.url !== null)
  const listed = useDaemonHostLists(named.map((host) => host.name))
  const context: RunHostContext = {
    owners: new Map(
      [...identities].flatMap(([host, id]) => (id === undefined ? [] : [[id, host] as const])),
    ),
    addresses: new Map(
      hosts.flatMap((host) =>
        host.url === null ? [] : [[addressKey(host.url), host.name] as const],
      ),
    ),
    listings: new Map(
      [...listed].map(([daemon, rows]) => [
        daemon,
        new Map(rows.map((row) => [row.name, row.endpoint] as const)),
      ]),
    ),
  }
  return (read, name, owner) => resolveRunHost(context, read, name, owner)
}
