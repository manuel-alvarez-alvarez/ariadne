/**
 * Everything the session views read from and write to the daemon.
 *
 * Nothing here subscribes to domain events: `session_created` and
 * `session_updated` already patch `sessions.detail` and every entry of
 * `sessions.lists` in `src/events/dispatch.ts`, so these queries go live for
 * free. The mutations still write their response into the cache, because the
 * action's result should be on screen before the event that confirms it
 * arrives — and because the event never arrives at all when the stream is
 * down.
 *
 * Only the session calls are here. A session view also reads the goal and the
 * task behind the ids it carries, and those are asked for where they are
 * owned (`goals/queries.ts`, `tasks/queries.ts`) rather than declared a second
 * time here: the key is the same either way, so a second declaration bought
 * nothing and was one `select` or one `staleTime` away from disagreeing with
 * the original.
 */

import {
  infiniteQueryOptions,
  queryOptions,
  useMutation,
  useQueryClient,
} from "@tanstack/react-query"
import { useEffect, useMemo, useRef, useState } from "react"

import {
  api,
  type CacheSnapshot,
  compareSessions,
  type Host,
  hostStates,
  type MorePages,
  optimisticStatus,
  qk,
  restoreCache,
  type Seat,
  type SessionDto,
  type SessionEntryDto,
  type SessionPageFilters,
  type SessionRowDto,
  type SessionRowPage,
  type SessionStatus,
  type SwitchSessionRequest,
  sessionOrder,
  sessionTotal,
  unwrap,
  useHostPages,
} from "@/api"
import { cacheSession } from "@/events/dispatch"

import { isLiveStatus, sessionAttention } from "./session-display"

/** What the sessions list can be narrowed by. */
export interface SessionListFilters {
  goal?: string
  task?: string
  /** The review sessions of one pull request (reviewing-a-request). */
  pull_request?: string
  status?: SessionStatus
  /**
   * Applied here rather than by the daemon, even though `GET /v1/sessions`
   * takes a seat: the request — and so the cache entry — stays the same one
   * an unfiltered list makes, and the seat is a per-observer `select` over it.
   */
  seat?: Seat
  /**
   * Only the sessions with an agent that may still produce output. Client-side
   * for the same reason the seat is, and for one more: the daemon's filter
   * takes *one* status, and being live is three of them (see
   * {@link isLiveStatus}). Set alongside `status` it would only narrow it
   * further, so the two are never used together.
   */
  live?: boolean
  /**
   * Only the sessions the daemon has raised a reason on. Client-side again,
   * and by {@link sessionAttention} rather than by a rule of its own: the
   * sessions screen and the attention strip have to agree on which agents are
   * asking for a person. The request is the same one an unfiltered list makes,
   * so this costs no round trip of its own.
   */
  attention?: boolean
}

export function sessionsQueryOptions(
  host: Host,
  { seat, live, attention, ...query }: SessionListFilters = {},
) {
  const narrowed = (session: SessionDto) =>
    (!seat || session.seat === seat) &&
    (!live || isLiveStatus(session.status)) &&
    (!attention || sessionAttention(session) !== null)
  return queryOptions({
    queryKey: qk.sessions.list(host, query),
    queryFn: ({ signal }) => everyAriadneSession(host, query, signal),
    select:
      seat || live || attention
        ? (sessions: SessionRowDto[]) => sessions.filter(narrowed)
        : undefined,
  })
}

/** The most `GET /v1/sessions` hands back in one page. */
const PAGE_LIMIT = 200

/**
 * Every session Ariadne runs under these filters, ended ones too, as
 * `SessionRowDto` rows: the whole list, followed page by page.
 *
 * `GET /v1/sessions` leaves out what ended or went quiet over a week ago
 * unless `all` is set. Every view reading this list wants the lot — a task's
 * sessions, a goal's orchestrators, every stuck agent — so it sets `all` and
 * reads on until the last page.
 */
async function everyAriadneSession(
  host: Host,
  query: Omit<SessionListFilters, "seat" | "live" | "attention">,
  signal: AbortSignal,
) {
  const sessions: SessionRowDto[] = []
  let cursor: string | undefined
  do {
    const page = await unwrap(
      api(host).GET("/v1/sessions", {
        params: { query: { ...query, all: true, limit: PAGE_LIMIT, cursor } },
        signal,
      }),
    )
    sessions.push(...page.sessions.map(ariadneSession))
    cursor = page.next_cursor ?? undefined
  } while (cursor)
  return sessions
}

/** How many sessions the screen reads and draws at a time. */
const SCREEN_PAGE = 50

/**
 * How many pages in a row the screen reads on its own when they add no row. The
 * daemon counts sessions that the screen hides, and there can be thousands.
 */
const READ_ON = 3

/** A lower bound that every session is after. */
const EPOCH = "1970-01-01T00:00:00Z"

/**
 * The sessions of one host that the daemon filters, newest activity first, a
 * page at a time. {@link sessionsQueryOptions} reads every row; this reads the
 * pages that the reader gets to.
 *
 * `pages` bounds a new read of the whole list, after a gap in the stream, to its
 * first page. The default reads each page again that the reader ever got to.
 * The rows on screen stay until that page is there.
 */
function sessionPagesQueryOptions(host: Host, filters: SessionPageFilters) {
  const { live, since, until, ...query } = filters
  const options = infiniteQueryOptions({
    queryKey: qk.sessions.pages(host, filters),
    queryFn: async ({ pageParam, signal }): Promise<SessionRowPage> => {
      const page = await unwrap(
        api(host).GET("/v1/sessions", {
          params: {
            query: {
              ...query,
              // Without `all`, the daemon lists the live sessions alone, of the
              // last week only unless the request has a bound of its own.
              all: live ? undefined : true,
              since: since ?? (live && !until ? EPOCH : undefined),
              until,
              limit: SCREEN_PAGE,
              cursor: pageParam ?? undefined,
            },
          },
          signal,
        }),
      )
      const sessions = page.sessions.map(ariadneSession)
      const last = sessions.at(-1)
      const next_cursor = page.next_cursor ?? null
      return {
        sessions,
        next_cursor,
        total: page.total,
        end: next_cursor !== null && last ? sessionOrder(last) : null,
      }
    },
    initialPageParam: null as string | null,
    getNextPageParam: (page) => page.next_cursor,
  })
  return { ...options, pages: 1 }
}

/** A session and the host that lists it. */
export interface ListedSession {
  session: SessionRowDto
  host: Host
}

/**
 * The loaded sessions of several hosts in one order, newest activity first,
 * and the way to the pages that are not read.
 *
 * A host with pages left has said nothing of what is older than its last page.
 * So the rows stop at the newest of those ends: an older row of another host
 * waits until the pages between are read, and no page adds rows above others.
 *
 * `pageErrors` holds the hosts whose next page failed. They are read again by
 * `retryPages` alone, and hold back no row of the other hosts.
 */
export function useSessionPages(hosts: readonly Host[], filters: SessionPageFilters) {
  const { names, results, pages } = useHostPages(hosts, JSON.stringify(filters), (host) =>
    sessionPagesQueryOptions(host, filters),
  )
  const { status, live, attention } = filters
  const rows = useMemo(() => {
    const ends = results.flatMap((result) => {
      const end = result.isFetchNextPageError ? null : result.data?.pages.at(-1)?.end
      return end ? [end] : []
    })
    return results
      .flatMap((result, index) =>
        (result.data?.pages ?? []).flatMap((page) =>
          page.sessions.map((session): ListedSession => ({ session, host: names[index] as Host })),
        ),
      )
      .filter(
        ({ session }) =>
          // A kill shows its status before the list is patched.
          (!status || session.status === status) &&
          (!live || isLiveStatus(session.status)) &&
          (!attention || sessionAttention(session) !== null) &&
          ends.every((end) => compareSessions(sessionOrder(session), end) <= 0),
      )
      .sort((a, b) => compareSessions(sessionOrder(a.session), sessionOrder(b.session)))
  }, [results, names, status, live, attention])

  const states = hostStates(names, results)
  const failed = (index: number) => {
    const result = results[index]
    return !!result?.isFetchNextPageError && !result.isFetching
  }
  const next = results.filter((result, index) => result.hasNextPage && !failed(index))
  const fetchNextPage = () => {
    for (const result of next) if (!result.isFetching) void result.fetchNextPage()
  }
  const isFetching = next.some((result) => result.isFetching)

  // A page can hold only `waiting_user` rows, which are hidden, and events can
  // take every loaded row out of the filter. That must not look like the end of
  // the list, so the next page is read until one adds a row, READ_ON times at
  // most. Then the reader says whether to read on.
  const key = JSON.stringify([names, filters])
  const [readOn, setReadOn] = useState({ key, count: 0 })
  const count = readOn.key === key ? readOn.count : 0
  const read = useRef({ key: "", pages: 0, rows: 0 })
  const settled = states.isSettled && !isFetching
  // biome-ignore lint/correctness/useExhaustiveDependencies: it runs for each page that lands
  useEffect(() => {
    if (!settled) return
    const before = read.current.key === key ? read.current : { pages: 0, rows: 0 }
    read.current = { key, pages, rows: rows.length }
    const hidden = attention && pages > before.pages && rows.length <= before.rows
    if (next.length === 0 || count >= READ_ON || !(rows.length === 0 || hidden)) return
    setReadOn({ key, count: count + 1 })
    fetchNextPage()
  }, [attention, settled, key, pages, rows.length])

  return {
    rows,
    ...states,
    errors: states.errors.filter(({ host }) => !results[names.indexOf(host)]?.isFetchNextPageError),
    refetch: () => {
      for (const result of results) {
        if (result.error && !result.isFetchNextPageError) void result.refetch()
      }
    },
    /** How many sessions the filters leave, by the daemons. */
    total: results.reduce((sum, result) => sum + sessionTotal(result.data), 0),
    pageErrors: states.errors.filter(({ host }) => failed(names.indexOf(host))),
    retryPages: () => {
      for (const [index, result] of results.entries())
        if (failed(index)) void result.fetchNextPage()
    },
    pages,
    hasNextPage: next.length > 0,
    /** No row to show yet, and the app reads on by itself. */
    isReadingOn: rows.length === 0 && next.length > 0 && (isFetching || count < READ_ON),
    isFetching,
    isFetchingNextPage: next.some((result) => result.isFetchingNextPage),
    fetchNextPage: () => {
      setReadOn({ key, count: 0 })
      fetchNextPage()
    },
  } satisfies MorePages & Record<string, unknown>
}

/**
 * A listing row of an Ariadne session, as the `SessionDto` that
 * `GET /v1/sessions/{id}` answers for it — the shape the detail cache and
 * every session view read, with the title of what it is about. The fields a
 * listing row leaves optional are ones an Ariadne session always has.
 */
function ariadneSession(entry: SessionEntryDto): SessionRowDto {
  return {
    id: entry.id,
    goal_id: entry.goal_id,
    task_id: entry.task_id,
    seat: entry.seat,
    task_agent_id: entry.task_agent_id,
    step: entry.step,
    title: entry.title,
    model: entry.model ?? "",
    effort: entry.effort,
    internal_session_id: entry.internal_session_id,
    worktree_path: entry.working_directory,
    status: entry.status ?? "exited",
    attention_reason: entry.attention_reason,
    attention_since: entry.attention_since,
    last_activity_at: entry.last_activity_at,
    usage: entry.usage ?? {
      input_tokens: 0,
      cached_input_tokens: 0,
      cache_write_input_tokens: 0,
      output_tokens: 0,
      cost_usd: null,
      cost_estimated: false,
    },
    context_used: entry.context_used,
    context_size: entry.context_size,
    created_at: entry.created_at ?? "",
    ended_at: entry.ended_at,
    host: entry.host,
    host_daemon_id: entry.host_daemon_id,
    pull_request_id: entry.pull_request_id,
  }
}

export function sessionQueryOptions(host: Host, id: string) {
  return queryOptions({
    queryKey: qk.sessions.detail(host, id),
    queryFn: () => unwrap(api(host).GET("/v1/sessions/{id}", { params: { path: { id } } })),
  })
}

/**
 * Kill a session's agent process. Only meaningful while the session is live.
 *
 * Optimistic: the daemon stops the agent and marks the session `exited`,
 * which is the one status the client can know in advance, and a row that still
 * says "running" after a confirmed kill is the wrong thing to be looking at.
 * A refusal puts the previous row straight back. The session is the mutation's
 * variable rather than a binding of the hook — the sessions list kills the row
 * that was clicked — which is why this is not `useRowAction`.
 */
export function useKillSession(host: Host) {
  const queryClient = useQueryClient()
  return useMutation<SessionDto, Error, string, CacheSnapshot | undefined>({
    mutationFn: (id: string) =>
      unwrap(api(host).POST("/v1/sessions/{id}/kill", { params: { path: { id } } })),
    onMutate: (id) =>
      optimisticStatus(queryClient, qk.sessions, host, id, "exited" satisfies SessionStatus),
    onError: (_error, _id, snapshot) => restoreCache(queryClient, snapshot),
    onSuccess: (session) => cacheSession(queryClient, host, session, false),
    // The flip stopped the reads under way. A list that waits for one reads again.
    onSettled: () =>
      queryClient.invalidateQueries(
        {
          queryKey: qk.sessions.lists(host),
          predicate: ({ state }) => state.data === undefined || state.isInvalidated,
        },
        { cancelRefetch: false },
      ),
  })
}

/**
 * Revive an ended session. The daemon relaunches the session itself — same id,
 * same agent conversation — and answers with the refreshed
 * row, so the response's status is what says whether anything was revived.
 * `409` is the "not resumable" answer (no internal session id, still running,
 * agent cannot resume) and carries the reason in its envelope.
 */
export function useResumeSession(host: Host) {
  const queryClient = useQueryClient()
  return useMutation({
    mutationFn: (id: string) =>
      unwrap(api(host).POST("/v1/sessions/{id}/resume", { params: { path: { id } } })),
    onSuccess: (session) => cacheSession(queryClient, host, session, false),
  })
}

/** Start the successor of a session on another pin. */
export function useSwitchSession(host: Host) {
  const queryClient = useQueryClient()
  return useMutation({
    mutationFn: ({ id, ...body }: SwitchSessionRequest & { id: string }) =>
      unwrap(api(host).POST("/v1/sessions/{id}/switch", { params: { path: { id } }, body })),
    onSuccess: (session, { id }) => cacheSession(queryClient, host, session, session.id !== id),
  })
}
