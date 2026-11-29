import { keepPreviousData, useQuery } from "@tanstack/react-query"
import { useCallback, useState } from "react"
import { api, type Host, qk, type StepDto, unwrap } from "@/api"
import { Skeleton } from "@/components/ui/skeleton"
import { describeError } from "@/lib/format"
import type { StepPage } from "./store"
import { type PageLoad, TurnView } from "./turn-view"

/** The full transcript of a subagent, with the same ordered turns as main. */
export function LaneTranscript({
  host,
  sessionId,
  lane,
  live,
  now,
}: {
  host: Host
  sessionId: string
  lane: string
  live: Record<string, StepDto>
  now: string
}) {
  const snapshot = useQuery({
    queryKey: qk.sessions.trajectoryLane(
      host,
      sessionId,
      lane,
      Object.values(live).filter((step) => step.lane === lane),
    ),
    placeholderData: keepPreviousData,
    queryFn: () =>
      unwrap(
        api(host).GET("/v1/sessions/{id}/trajectory", {
          params: { path: { id: sessionId }, query: { subagent: lane } },
        }),
      ),
  })
  const [pages, setPages] = useState<Record<string, StepPage>>({})
  const [loads, setLoads] = useState<Record<string, PageLoad>>({})
  const [folds, setFolds] = useState<Record<string, boolean>>({})
  const earlier = useCallback(
    async (turnId: string, before?: string) => {
      setLoads((current) => ({ ...current, [turnId]: { state: "loading" } }))
      try {
        const page = await unwrap(
          api(host).GET("/v1/sessions/{id}/trajectory/turns/{turn_id}/steps", {
            params: {
              path: { id: sessionId, turn_id: turnId },
              query: { subagent: lane, before: pages[turnId]?.steps[0]?.id ?? before },
            },
          }),
        )
        setPages((current) => ({
          ...current,
          [turnId]: {
            steps: [...page.steps, ...(current[turnId]?.steps ?? [])],
            earlier: page.earlier_steps,
          },
        }))
        setLoads((current) => ({ ...current, [turnId]: { state: "idle" } }))
      } catch (error) {
        setLoads((current) => ({
          ...current,
          [turnId]: {
            state: "error",
            message: describeError(error),
            retry: () => void earlier(turnId),
          },
        }))
      }
    },
    [host, sessionId, lane, pages],
  )
  if (snapshot.isPending) return <Skeleton className="h-12 w-full" />
  if (snapshot.isError && !snapshot.data)
    return (
      <p role="alert" className="text-sm text-destructive">
        Could not read the lane: {describeError(snapshot.error)}
      </p>
    )
  return (
    <section className="space-y-3" aria-label="Subagent transcript">
      {snapshot.data.turns.map((turn) => (
        <TurnView
          key={turn.id}
          host={host}
          sessionId={sessionId}
          turn={{
            ...turn,
            steps: [
              ...turn.steps,
              ...Object.values(live).filter(
                (step) => step.turn_id === turn.id && step.lane === lane,
              ),
            ],
          }}
          page={pages[turn.id]}
          load={loads[turn.id] ?? { state: "idle" }}
          open={false}
          now={now}
          plans={[]}
          folds={folds}
          onToggle={(id) => setFolds((current) => ({ ...current, [id]: !current[id] }))}
          onEarlier={earlier}
        />
      ))}
    </section>
  )
}
