/**
 * The sessions that the palette lists: one page of the newest from each
 * reachable host and, with text, one page that the daemon matches by title.
 * The palette reads no next page, so no text reads every session.
 */

import { useEffect, useMemo, useState } from "react"

import {
  compareSessions,
  type Host,
  type HostRow,
  type SessionRowDto,
  sessionOrder,
  useHostPages,
} from "@/api"
import { SESSION_PAGE, sessionPagesQueryOptions } from "@/features/sessions/queries"
import { useReachableHosts } from "@/hooks/use-host-filter"

/** How long the text has to rest before the daemons are asked for it. */
const TYPING_SETTLES_MS = 250

const NO_HOSTS: Host[] = []

/** The text after a pause in the typing. No text needs no pause. */
function useSettled(text: string): string {
  const [settled, setSettled] = useState("")
  useEffect(() => {
    if (!text) {
      setSettled("")
      return
    }
    const timer = setTimeout(() => setSettled(text), TYPING_SETTLES_MS)
    return () => clearTimeout(timer)
  }, [text])
  return text ? settled : ""
}

export function usePaletteSessions(query: string): {
  sessions: HostRow<SessionRowDto>[]
  /** The hosts have not all answered for the text in the input. */
  isSearching: boolean
} {
  const hosts = useReachableHosts()
  const q = useSettled(query)
  // The cache entries of the Sessions screen, so its event patches apply here.
  const { names, results: newest } = useHostPages(hosts, "", (host) =>
    sessionPagesQueryOptions(host, {}),
  )
  const { names: asked, results: matches } = useHostPages(q ? hosts : NO_HOSTS, q, (host) =>
    sessionPagesQueryOptions(host, { q }),
  )

  const isCurrent = q === query

  const sessions = useMemo(
    () =>
      names.flatMap((host) => {
        const rows = new Map<string, SessionRowDto>()
        // The matches of an earlier text are not matches of this one.
        const match = isCurrent ? matches[asked.indexOf(host)] : undefined
        for (const answer of [match, newest[names.indexOf(host)]]) {
          // The Sessions screen shares these lists, and may have read further.
          const page = answer?.data?.pages[0]?.sessions.slice(0, SESSION_PAGE) ?? []
          for (const session of page) rows.set(session.id, session)
        }
        return [...rows.values()]
          .sort((a, b) => compareSessions(sessionOrder(a), sessionOrder(b)))
          .map((session) => ({ ...session, host }))
      }),
    [names, newest, asked, matches, isCurrent],
  )

  const isPending = [...newest, ...matches].some((result) => result.isPending)
  return { sessions, isSearching: !isCurrent || isPending }
}
