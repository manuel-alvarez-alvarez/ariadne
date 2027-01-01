/**
 * The pieces every entity's queries and mutations are built from.
 *
 * Six feature directories talk to the daemon and each of them was spelling the
 * same three things out for itself: the client that answers a read, the cache
 * work a write does, and the optimistic flip a confirmed action does. They
 * live here once, keyed by the `qk` entry the entity already owns, so a
 * feature's `queries.ts` is left with what is actually its own: which
 * endpoint, which body, and what else a write invalidates.
 *
 * Everything below writes the same keys the SSE dispatcher does. That is not
 * redundant with the stream: a write's own result has to be on screen before
 * the event confirming it arrives, and an action that only showed up once a
 * reconnecting stream came back would look broken.
 *
 * What is *not* here is anything that refetches on a clock. The stream is the
 * only source of freshness this client has, and every gap in it already ends in
 * `invalidateEverything` — see {@link createQueryClient}.
 */

import type {
  InfiniteData,
  InfiniteQueryObserverOptions,
  QueryKey,
  UseQueryOptions,
} from "@tanstack/react-query"
import {
  InfiniteQueryObserver,
  notifyManager,
  QueryClient,
  useMutation,
  useQueries,
  useQueryClient,
} from "@tanstack/react-query"
import { useCallback, useMemo, useRef, useSyncExternalStore } from "react"

import type { Host } from "./client"
import { ApiError } from "./errors"
import { qk } from "./query-keys"
import type { ExplanationDto, PlanDocumentDto } from "./types"

// ── The cache, per entity ─────────────────────────────────────────────────

/**
 * What the daemon pushed into the entry that a read fills. A read under way is
 * started again instead: it would land after this write and put the older
 * answer back.
 */
function cachePushed(queryClient: QueryClient, queryKey: QueryKey, data: unknown): void {
  if (queryClient.getQueryState(queryKey)?.fetchStatus === "fetching") {
    void queryClient
      .cancelQueries({ queryKey, exact: true })
      .then(() => queryClient.invalidateQueries({ queryKey, exact: true }))
    return
  }
  queryClient.setQueryData(queryKey, data)
}

/**
 * An explanation into the one entry that holds its subject's newest, under the
 * subject's detail key.
 */
export function cacheExplanation(
  queryClient: QueryClient,
  host: Host,
  explanation: ExplanationDto,
): void {
  const { subject_kind, subject_id } = explanation
  const queryKey =
    subject_kind === "task"
      ? qk.tasks.explanation(host, subject_id)
      : qk.pullRequests.explanation(host, subject_id)
  cachePushed(queryClient, queryKey, explanation)
}

/**
 * A saved plan document into the entry of its goal. The answer of a save and
 * its event arrive in any order, so an older revision never replaces a newer,
 * and the answer of a save never replaces the approval of that revision.
 */
export function cachePlanDocument(
  queryClient: QueryClient,
  host: Host,
  document: PlanDocumentDto,
): void {
  const queryKey = qk.goals.plan(host, document.goal_id)
  const held = queryClient.getQueryData<PlanDocumentDto>(queryKey)
  if (held && held.revision > document.revision) return
  if (held?.approved_revision && !document.approved_revision) return
  cachePushed(queryClient, queryKey, document)
}

/** The `qk` entry of anything the daemon lists and identifies by id. */
interface EntityKeys {
  lists: (host: Host) => QueryKey
  detail: (host: Host, id: string) => QueryKey
}

/**
 * A row the daemon just answered with, into its detail entry, and a refetch of
 * the lists that hold it. What the dispatcher does for that entity's
 * `*_created` / `*_updated` event, and what every create and edit does itself
 * so the result is on screen before the event confirming it arrives.
 */
export function cacheRow<T extends { id: string } | { name: string }>(
  queryClient: QueryClient,
  keys: EntityKeys,
  host: Host,
  row: T,
): void {
  // Whatever addresses the row is what its detail key is written under: an id
  // for everything the daemon mints one for, and a name for a skill, which is
  // named rather than numbered because that is how an agent loads it.
  const id = "id" in row ? row.id : row.name
  queryClient.setQueryData(keys.detail(host, id), row)
  void queryClient.invalidateQueries({ queryKey: keys.lists(host) })
}

/** The same for a delete: the row's own entries go, the lists are refetched. */
export function dropRow(queryClient: QueryClient, keys: EntityKeys, host: Host, id: string): void {
  queryClient.removeQueries({ queryKey: keys.detail(host, id) })
  void queryClient.invalidateQueries({ queryKey: keys.lists(host) })
}

/**
 * A deleted task: its own entries go, and the lists that held it or its
 * sessions are read again, with the attention list and the goals that count it.
 */
export function dropTask(queryClient: QueryClient, host: Host, id: string): void {
  dropRow(queryClient, qk.tasks, host, id)
  void queryClient.invalidateQueries({ queryKey: qk.goals.lists(host) })
  void queryClient.invalidateQueries({ queryKey: qk.sessions.all(host) })
  void queryClient.invalidateQueries({ queryKey: qk.attention.lists(host) })
}

// ── One list over several hosts ───────────────────────────────────────────

/** A row and the host it was read from. */
export type HostRow<T> = T & { host: Host }

/** One host's list read that failed, and why. */
interface HostError {
  host: Host
  error: Error
  /** The host answered before, so its last good read, possibly empty, is on screen. */
  cached: boolean
}

interface HostStates {
  /** One entry per host whose list failed; its rows, if any, are its last good read. */
  errors: HostError[]
  /** The hosts that have neither answered nor failed yet, in the order given. */
  pending: Host[]
  /** No host has answered yet. */
  isPending: boolean
  /** Every host has answered or failed. */
  isSettled: boolean
  /** The hosts that have neither answered nor failed yet. */
  loading: Host[]
  /** Ask every host whose read failed again. */
  refetch: () => void
}

interface HostLists<T> extends HostStates {
  /** Every host's rows, tagged with their host, in the order the hosts were given. */
  rows: HostRow<T>[]
}

/** What each host's list read came to, whether the list has pages or not. */
export function hostStates(
  hosts: readonly Host[],
  results: readonly {
    data: unknown
    error: Error | null
    isPending: boolean
    refetch: () => unknown
  }[],
): HostStates {
  return {
    errors: results.flatMap((result, index) =>
      result.error
        ? [{ host: hosts[index] as Host, error: result.error, cached: result.data !== undefined }]
        : [],
    ),
    pending: results.flatMap((result, index) => (result.isPending ? [hosts[index] as Host] : [])),
    isPending: results.length === 0 || results.every((result) => result.isPending),
    isSettled: results.every((result) => !result.isPending),
    loading: results.flatMap((result, index) =>
      result.isPending && !result.error ? [hosts[index] as Host] : [],
    ),
    refetch: () => {
      for (const result of results) if (result.error) void result.refetch()
    },
  }
}

/**
 * One list query per host, merged: what a screen that reads "the selected
 * hosts" is built on. Each host's query is its own cache entry under its own
 * keys, so one host's stream keeps its rows live and one host that fails
 * leaves the others on screen with an error of its own.
 */
export function useHostLists<TQueryFnData, TRow, TKey extends QueryKey>(
  hosts: readonly Host[],
  options: (host: Host) => UseQueryOptions<TQueryFnData, Error, TRow[], TKey>,
): HostLists<TRow> {
  return useQueries({
    queries: hosts.map((host) => options(host)),
    combine: (results) => ({
      rows: results.flatMap((result, index) =>
        (result.data ?? []).map((row) => ({ ...row, host: hosts[index] as Host })),
      ),
      ...hostStates(hosts, results),
    }),
  })
}

// ── One paged list over several hosts ─────────────────────────────────────

/** The options of one host's infinite query, whose pages hold `TPage`. */
type HostPageOptions<TPage, TKey extends QueryKey> = InfiniteQueryObserverOptions<
  TPage,
  Error,
  InfiniteData<TPage>,
  TKey,
  string | null
>

/**
 * One infinite query per host, each its own cache entry. `key` names what is
 * read, so the observers are made again only when a host or a filter changes.
 * The next page asks every host that has one, and a host that fails keeps its
 * error apart from the others.
 */
export function useHostPages<TPage, TKey extends QueryKey>(
  hosts: readonly Host[],
  key: string,
  options: (host: Host, index: number) => HostPageOptions<TPage, TKey>,
) {
  const client = useQueryClient()
  const hostsKey = hosts.join("\n")
  // biome-ignore lint/correctness/useExhaustiveDependencies: the two keys are `hosts` and `options`, spelled stably
  const { observers, names } = useMemo(
    () => ({
      names: [...hosts],
      observers: hosts.map(
        (host, index) => new InfiniteQueryObserver(client, options(host, index)),
      ),
    }),
    [client, hostsKey, key],
  )
  const subscribe = useCallback(
    (notify: () => void) => {
      // Batched, as `useQueries` does. A read that fails at once would else draw
      // its pending state between two errors, and mount and unmount what shows it.
      const changed = notifyManager.batchCalls(notify)
      const stops = observers.map((observer) => observer.subscribe(changed))
      return () => {
        for (const stop of stops) stop()
      }
    },
    [observers],
  )
  const last = useRef<{
    observers: typeof observers
    results: ReturnType<(typeof observers)[number]["getCurrentResult"]>[]
  } | null>(null)
  // The same object until a result changes, as `useSyncExternalStore` needs.
  const snapshot = () => {
    const results = observers.map((observer) => observer.getCurrentResult())
    const before = last.current
    if (
      before &&
      before.observers === observers &&
      before.results.every((result, index) => result === results[index])
    ) {
      return before
    }
    last.current = { observers, results }
    return last.current
  }
  const { results } = useSyncExternalStore(subscribe, snapshot)
  return {
    names,
    results,
    hasNextPage: results.some((result) => result.hasNextPage),
    isFetchingNextPage: results.some((result) => result.isFetchingNextPage),
    pages: results.reduce((count, result) => count + (result.data?.pages.length ?? 0), 0),
    fetchNextPage: () => {
      for (const result of results) {
        if (result.hasNextPage && !result.isFetchingNextPage) void result.fetchNextPage()
      }
    },
    /** Ask every host whose read failed again. */
    refetch: () => {
      for (const result of results) if (result.error) void result.refetch()
    },
  }
}

/** The pages of a list, and the way to read more of them. */
export interface MorePages {
  hasNextPage: boolean
  /** A read of the list is under way: a next page waits for it to end. */
  isFetching: boolean
  isFetchingNextPage: boolean
  /** How many pages are loaded. */
  pages: number
  fetchNextPage: () => void
}

// ── Optimistic status flips ───────────────────────────────────────────────

/**
 * Optimistic status flips, for the mutations that only move a row from one
 * state to another: cancel a task, cancel a goal. A kill of a session is written as
 * an event is (`useKillSession`), because its lists have filters and totals.
 *
 * They are worth doing optimistically because the user already confirmed them
 * and the answer is never interesting on success — the row just has to stop
 * saying "running". Create and edit are not: their result is a row the client
 * cannot invent (ids, timestamps, whatever the daemon normalised), so they wait
 * for the response.
 *
 * Both the detail entry and every list entry holding the row are patched,
 * because the status is on screen in both places (a panel header and a board
 * card can be showing the same task). The snapshot taken on the way in is what
 * {@link restoreCache} puts back when the daemon refuses — a `409` here means
 * the row moved underneath us, so the pre-flip cache is the honest thing to
 * show until the refetch lands.
 */
type CacheSnapshot = [QueryKey, unknown][]

/** Anything the daemon returns in a list and identifies by id. */
interface StatusRow {
  id: string
  status: string
}

/**
 * Flip one row's status in the detail entry and in every cached list, and hand
 * back what those entries held.
 *
 * In-flight refetches are cancelled first: one that resolves after the patch
 * would overwrite it with the pre-cancel row and the status would flicker back.
 */
async function optimisticStatus<S extends string>(
  queryClient: QueryClient,
  keys: EntityKeys,
  host: Host,
  id: string,
  status: S,
): Promise<CacheSnapshot> {
  const detailKey = keys.detail(host, id)
  const listsKey = keys.lists(host)
  await Promise.all([
    queryClient.cancelQueries({ queryKey: detailKey, exact: true }),
    queryClient.cancelQueries({ queryKey: listsKey }),
  ])

  const snapshot: CacheSnapshot = [
    [detailKey, queryClient.getQueryData(detailKey)],
    ...queryClient.getQueriesData({ queryKey: listsKey }),
  ]

  queryClient.setQueryData(detailKey, (row: StatusRow | undefined) =>
    row ? { ...row, status } : row,
  )
  const flip = <T extends StatusRow>(rows: T[]): T[] =>
    rows.map((row) => (row.id === id ? { ...row, status } : row))
  queryClient.setQueriesData({ queryKey: listsKey }, (list: unknown) => {
    if (Array.isArray(list)) return flip(list as StatusRow[])
    // The task lists hold pages of rows.
    const paged = list as InfiniteData<{ tasks?: StatusRow[] }> | undefined
    if (!paged?.pages) return list
    return {
      ...paged,
      pages: paged.pages.map((page) => ({
        ...page,
        ...(page.tasks && { tasks: flip(page.tasks) }),
      })),
    }
  })

  return snapshot
}

/** Undo an {@link optimisticStatus} patch, entry by entry. */
function restoreCache(queryClient: QueryClient, snapshot: CacheSnapshot | undefined): void {
  for (const [key, data] of snapshot ?? []) {
    // `undefined` means the entry was not cached before; setting it back is a
    // no-op in TanStack Query, which is exactly right.
    queryClient.setQueryData(key, data)
  }
}

/**
 * A confirmed action that answers with the updated row: optimistic when the
 * status it lands in is known in advance, and never for one the daemon decides
 * (retrying a task schedules a session, and its next status is the daemon's
 * answer, not ours).
 */
export function useRowAction<T extends { id: string }, V = void>(
  keys: EntityKeys,
  host: Host,
  id: string,
  mutationFn: (variables: V) => Promise<T>,
  options: {
    /** The status the row lands in, when the client can know it in advance. */
    optimistic?: string
    /**
     * Anything else the action moved, invalidated once the daemon has accepted
     * it. Not react-query's `onSettled`: this runs on success alone, because a
     * refused action moved nothing.
     */
    alsoInvalidates?: (queryClient: QueryClient) => void
  } = {},
) {
  const queryClient = useQueryClient()
  return useMutation<T, Error, V, CacheSnapshot | undefined>({
    mutationFn,
    onMutate: options.optimistic
      ? () => optimisticStatus(queryClient, keys, host, id, options.optimistic as string)
      : undefined,
    onError: (_error, _variables, snapshot) => restoreCache(queryClient, snapshot),
    onSuccess: (row) => {
      cacheRow(queryClient, keys, host, row)
      options.alsoInvalidates?.(queryClient)
    },
  })
}

// ── The client itself ─────────────────────────────────────────────────────

/**
 * Whether a failed read is worth asking the daemon about again.
 *
 * Every query client uses this one policy, so screens agree about how long to
 * shimmer before admitting they have nothing. A daemon that went away takes
 * every screen with it; a board that gave up at four seconds next to a table
 * still shimmering at fifteen reads looks broken rather than disconnected.
 *
 * So the three hopeless cases are not retried at all:
 *
 * - a 4xx will not fix itself;
 * - a network failure means the request never reached a daemon, which the
 *   event stream has already noticed and the connection banner is already
 *   saying — retrying it only delays the same answer.
 * - a `502 forge_error` is the forge itself refusing or rate-limiting the
 *   daemon's own call, not a daemon hiccup: a retry hits the same forge
 *   with the same answer, so the daemon's next scheduled fetch is the
 *   useful retry.
 *
 * Everything else — another 5xx, a dropped response mid-flight — is
 * transient and still gets its two retries.
 */
function shouldRetryQuery(failureCount: number, error: unknown): boolean {
  if (
    ApiError.is(error) &&
    (error.isNetworkError ||
      (error.status >= 400 && error.status < 500) ||
      (error.status === 502 && error.code === "forge_error"))
  ) {
    return false
  }
  return failureCount < 2
}

/**
 * Defaults for a client whose freshness comes from the event stream alone.
 *
 * The dispatcher in `src/events/dispatch.ts` patches details and invalidates
 * lists as the daemon changes, and every gap in the stream — a reconnect, a
 * `resync` — ends in its `invalidateEverything`, which refetches what is on
 * screen and marks the rest stale. So a cached answer that nothing invalidated
 * is the daemon's current one, and no amount of elapsed time makes that less
 * true: refetching it because the window regained focus, or because thirty
 * seconds passed, would ask a question the stream has already answered.
 *
 * Hence data that never goes stale by itself and no refetch on focus. A read
 * with no event behind it — a task's diff — says so at its own call site rather
 * than making everything else pay for it.
 */
export function createQueryClient(): QueryClient {
  return new QueryClient({
    defaultOptions: {
      queries: {
        staleTime: Number.POSITIVE_INFINITY,
        refetchOnWindowFocus: false,
        retry: shouldRetryQuery,
      },
      mutations: {
        retry: false,
      },
    },
  })
}
