/**
 * The wait between a create and its console: the agent of a new session, or
 * the orchestrator of a new goal, has to come up first.
 *
 * It ends in one of three ways, and always ends. The agent runs, and its
 * console opens. The start fails: the task ends, or the daemon gives up on the
 * orchestrator. Or {@link START_LIMIT_MS} passes. The last two open the panel
 * of the task or goal with the reason the daemon has recorded. The user can
 * leave at any time, and then nothing opens by itself.
 */

import { useQuery } from "@tanstack/react-query"
import { useEffect, useRef, useState } from "react"

import { LOCAL_HOST, type SessionDto, useHosts } from "@/api"
import { HostLabel } from "@/components/host-label"
import { Button } from "@/components/ui/button"
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog"
import { Skeleton } from "@/components/ui/skeleton"
import { attentionListQueryOptions } from "@/features/goals/attention"
import { goalQueryOptions } from "@/features/goals/queries"
import { sessionsQueryOptions } from "@/features/sessions/queries"
import { taskQueryOptions } from "@/features/tasks/queries"

import type { Created } from "./new-dialog"

/** How long an agent gets to come up. A held host can keep it waiting for hours. */
const START_LIMIT_MS = 60_000

/** The session to open, or null with the reason there is none, where one is known. */
export type StartOutcome =
  | { session: string; reason: null }
  | { session: null; reason: string | null }

export function Starting({
  created: { kind, host, id },
  onDone,
  onClose,
}: {
  created: Created
  onDone: (outcome: StartOutcome) => void
  onClose: () => void
}) {
  const goal = kind === "goal"
  const [late, setLate] = useState(false)
  useEffect(() => {
    const timer = window.setTimeout(() => setLate(true), START_LIMIT_MS)
    return () => window.clearTimeout(timer)
  }, [])

  // Live through the event stream, as every list is.
  const sessions = useQuery(
    sessionsQueryOptions(host, goal ? { goal: id, seat: "orchestrator" } : { task: id }),
  )
  const task = useQuery({ ...taskQueryOptions(LOCAL_HOST, id), enabled: !goal })
  const goalRow = useQuery({ ...goalQueryOptions(host, id), enabled: goal })
  const attention = useQuery({ ...attentionListQueryOptions(host), enabled: goal })
  const { hosts } = useHosts()

  const newest = newestOf(sessions.data ?? [])
  const recorded = attention.data?.items.find((item) =>
    item.affected.some((subject) => subject.kind === "goal" && subject.id === id),
  )
  const held = hosts.find((row) => row.name === (goal ? host : (task.data?.host ?? LOCAL_HOST)))
  const reason =
    task.data?.reason ??
    recorded?.summary ??
    (held?.held ? `New work waits: ${held.held_reason ?? "the host is over its limits"}.` : null)
  const outcome = outcomeOf()

  function outcomeOf(): StartOutcome | null {
    if (newest?.status === "running" || newest?.status === "idle")
      return { session: newest.id, reason: null }
    const ended = goal ? goalRow.data?.status : task.data?.status
    if (ended === "failed" || ended === "cancelled") return { session: null, reason }
    // The daemon starts an orchestrator again by itself. It flags the session
    // or raises an item once it no longer does. The item has the reason, and its
    // list is read again after the flag, so the flag alone waits for that read.
    const over = newest?.status === "exited" || newest?.status === "failed"
    if (goal && over && (recorded || (newest?.attention_reason && !attention.isFetching)))
      return {
        session: null,
        reason: reason ?? "The orchestrator does not start. Open its session to read why.",
      }
    // A short task can be over before its session is read.
    if (ended === "finished")
      return newest ? { session: newest.id, reason: null } : { session: null, reason }
    if (!late) return null
    return newest?.status === "starting"
      ? { session: newest.id, reason: null }
      : { session: null, reason: reason ?? "No agent came up in one minute. It can still start." }
  }

  const done = useRef(false)
  const latest = useRef(onDone)
  latest.current = onDone
  useEffect(() => {
    if (!outcome || done.current) return
    done.current = true
    latest.current(outcome)
  }, [outcome])

  return (
    <Dialog open onOpenChange={(next) => next || onClose()}>
      <DialogContent>
        <DialogHeader>
          <DialogTitle>Starting the {kind}</DialogTitle>
          <DialogDescription>
            {goal ? "The console of its orchestrator" : "Its console"} opens when the agent is up on{" "}
            <HostLabel host={goal ? host : (task.data?.host ?? LOCAL_HOST)} />.
          </DialogDescription>
        </DialogHeader>
        <div role="status" aria-label={`Starting the ${kind}`} className="flex flex-col gap-2">
          <Skeleton className="h-4 w-2/3" />
          <Skeleton className="h-4 w-1/2" />
          {reason ? <p className="text-sm text-muted-foreground">{reason}</p> : null}
        </div>
        <DialogFooter>
          <Button
            variant="outline"
            onClick={() => {
              done.current = true
              onDone({ session: null, reason: null })
            }}
          >
            Open the {goal ? "goal" : "task"} now
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}

function newestOf(sessions: SessionDto[]): SessionDto | undefined {
  return sessions.reduce<SessionDto | undefined>(
    (latest, next) => (latest && latest.created_at >= next.created_at ? latest : next),
    undefined,
  )
}
