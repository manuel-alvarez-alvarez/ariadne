import { useQueries } from "@tanstack/react-query"
import { useMemo } from "react"
import {
  api,
  type Host,
  type HostRow,
  qk,
  resolveRunHost,
  type TaskRowDto,
  unwrap,
  useHosts,
} from "@/api"

/** Discover identities for configured connections and retain them through outages. */
export function useDaemonIdentities(enabled: boolean): Map<Host, string | undefined> & {
  isPending: boolean
  /** The hosts that have neither said who they are nor failed to. */
  pending: ReadonlySet<Host>
} {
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
  const pending = new Set(
    hosts.flatMap(({ name, url }, index) =>
      enabled && url !== null && identities[index]?.isPending ? [name] : [],
    ),
  )
  return Object.assign(
    new Map(
      hosts.map((host, index) => [
        host.name,
        identities[index]?.data?.protocol === "remote-tasks-v1"
          ? identities[index]?.data?.daemon_id
          : undefined,
      ]),
    ),
    { pending, isPending: enabled && (isPending || pending.size > 0) },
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
export function withoutWorkerCopies<T extends HostRow<TaskRowDto>>(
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
 * Where a task or session runs, as one of the app's hosts, from its
 * `host_daemon_id`: the configured host whose daemon id it is, else the
 * unknown host. A row waits as unknown until its host answers with its id, so
 * a named pick shows it once it is known, and All shows it at once.
 */
export function useRunHosts(): {
  runHostOf: (daemonId: string | null | undefined) => Host
  /** The hosts whose rows are still unknown, because their id is on its way. */
  pending: ReadonlySet<Host>
} {
  const identities = useDaemonIdentities(true)
  const entries = [...identities].flatMap(([host, id]) => (id === undefined ? [] : [[id, host]]))
  const key = entries.map(([id, host]) => `${id}\t${host}`).join("\n")
  // biome-ignore lint/correctness/useExhaustiveDependencies: `key` is `entries`, spelled stably
  const runHostOf = useMemo(() => {
    const owners = new Map(entries as [string, Host][])
    return (daemonId: string | null | undefined) => resolveRunHost(owners, daemonId)
  }, [key])
  return { runHostOf, pending: identities.pending }
}

/** {@link useRunHosts}, for a view that shows a row at once or not yet. */
export function useRunHostResolver() {
  return useRunHosts().runHostOf
}
