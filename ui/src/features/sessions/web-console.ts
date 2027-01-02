/**
 * "Open web console": the session panel on its Console tab, with focus — for
 * the session itself and for the session of a task's current column. Every menu with that entry and the command palette read it from here, so
 * they agree on which session a task means.
 */

import { useQuery } from "@tanstack/react-query"
import { useLocation, useNavigate, useSearchParams } from "react-router-dom"

import type { Host, SessionDto, TaskDto, WorkflowStepDto } from "@/api"
import { taskQueryOptions } from "@/features/tasks/queries"
import { findStep, stepAgent, taskSteps } from "@/features/tasks/steps"
import type { WebConsole } from "@/lib/clipboard"
import { sessionTerminalFrom } from "@/routes/paths"

import { sessionsQueryOptions } from "./queries"

export type ConsoleSubject = {
  kind: "task" | "session"
  id: string | null
  /** The task itself, where the caller already holds it. Left out, the hook reads it. */
  task?: TaskDto
}

const newest = (sessions: SessionDto[]): SessionDto | undefined =>
  sessions.reduce<SessionDto | undefined>(
    (latest, next) => (latest && latest.created_at >= next.created_at ? latest : next),
    undefined,
  )

/**
 * The session of the column a task is in: the one its staffed agent runs,
 * where a column that shares a session means the agent of the column it names,
 * and a parallel step the member that asks, else the first one that runs.
 * The list rows carry no step of their own, only the agent's id, so the column
 * is read off the task's agents. Of several, a live one first.
 */
function currentColumnSession(
  sessions: SessionDto[],
  task: TaskDto | undefined,
  steps: readonly WorkflowStepDto[] | undefined,
): SessionDto | undefined {
  if (!task?.step) return undefined
  const column = findStep(steps, task.step)
  const agent = column
    ? stepAgent(task, column)
    : task.agents.find((candidate) => candidate.step === task.step)
  const ofAgent = (id: string | undefined) => {
    const own = sessions.filter((session) => id !== undefined && session.task_agent_id === id)
    return newest(own.filter((session) => session.ended_at == null)) ?? newest(own)
  }
  if (!column?.members) return ofAgent(agent?.id)
  const running = task.members
    .filter(({ status }) => status === "running")
    .flatMap(({ id }) => ofAgent(task.agents.find(({ step }) => step === id)?.id) ?? [])
  return (
    running.find(
      ({ attention_reason }) =>
        attention_reason === "waiting_permission" || attention_reason === "waiting_input",
    ) ?? running[0]
  )
}

/** The session id "Open web console" opens, or null while there is none. */
function useConsoleSessionId({ kind, id, task: held }: ConsoleSubject, host: Host): string | null {
  const isTask = kind === "task" && id !== null
  const read = useQuery({
    ...taskQueryOptions(host, id ?? ""),
    enabled: isTask && held === undefined,
  })
  const task = held ?? read.data
  const taskSessions = useQuery({
    ...sessionsQueryOptions(host, { task: id ?? "" }),
    enabled: isTask,
  })
  if (id === null) return null
  if (kind === "session") return id
  return currentColumnSession(taskSessions.data ?? [], task, taskSteps(task))?.id ?? null
}

/** The web console of a task or a session, or null where it has no session. */
export function useWebConsole(subject: ConsoleSubject, host: Host): WebConsole {
  const navigate = useNavigate()
  const { pathname } = useLocation()
  const [search] = useSearchParams()
  const sessionId = useConsoleSessionId(subject, host)
  if (sessionId === null) return null
  return { open: () => void navigate(sessionTerminalFrom(pathname, search, sessionId, host)) }
}
