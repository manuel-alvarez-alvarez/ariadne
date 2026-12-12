/**
 * "Open web console": the session panel on its Console tab, with focus — for
 * the session itself, for a goal's orchestrator and for the session of a task's
 * current column. Every id menu and the command palette read it from here, so
 * they agree on which session a goal or a task means.
 */

import { useQuery } from "@tanstack/react-query"
import { useLocation, useNavigate, useSearchParams } from "react-router-dom"

import type { Host, SessionDto } from "@/api"
import { taskQueryOptions } from "@/features/tasks/queries"
import type { WebConsole } from "@/lib/clipboard"
import { sessionTerminalFrom } from "@/routes/paths"

import { sessionsQueryOptions } from "./queries"

export type ConsoleSubject = {
  kind: "goal" | "task" | "session"
  id: string | null
  /**
   * A task's current column, where the caller already holds the task. Left out,
   * the hook reads the task itself.
   */
  step?: string | null
}

const newest = (sessions: SessionDto[]): SessionDto | undefined =>
  sessions.reduce<SessionDto | undefined>(
    (latest, next) => (latest && latest.created_at >= next.created_at ? latest : next),
    undefined,
  )

/** The session of the column a task is in; of its newest one, a live one first. */
export function currentColumnSession(
  sessions: SessionDto[],
  step: string | null | undefined,
): SessionDto | undefined {
  if (!step) return undefined
  const ofStep = sessions.filter((session) => session.step === step)
  return newest(ofStep.filter((session) => session.ended_at == null)) ?? newest(ofStep)
}

/** The session id "Open web console" opens, or null while there is none. */
export function useConsoleSessionId({ kind, id, step }: ConsoleSubject, host: Host): string | null {
  const orchestrators = useQuery({
    ...sessionsQueryOptions(host, { goal: id ?? "", seat: "orchestrator" }),
    enabled: kind === "goal" && id !== null,
  })
  const task = useQuery({
    ...taskQueryOptions(host, id ?? ""),
    enabled: kind === "task" && id !== null && step === undefined,
  })
  const taskSessions = useQuery({
    ...sessionsQueryOptions(host, { task: id ?? "" }),
    enabled: kind === "task" && id !== null,
  })
  if (id === null) return null
  if (kind === "session") return id
  if (kind === "goal") return newest(orchestrators.data ?? [])?.id ?? null
  return (
    currentColumnSession(taskSessions.data ?? [], step === undefined ? task.data?.step : step)
      ?.id ?? null
  )
}

/** The web console of a goal, task or session, or null where it has no session. */
export function useWebConsole(subject: ConsoleSubject, host: Host): WebConsole {
  const navigate = useNavigate()
  const { pathname } = useLocation()
  const [search] = useSearchParams()
  const sessionId = useConsoleSessionId(subject, host)
  if (sessionId === null) return null
  return { open: () => void navigate(sessionTerminalFrom(pathname, search, sessionId, host)) }
}
