/**
 * The tab of a subagent in the transcript region (008, rule 53): its task,
 * then its turns with the blocks of the main transcript. The tab keeps its
 * own place under a transcript key of its own (`transcript-box.tsx`).
 */

import { keepPreviousData, useQuery } from "@tanstack/react-query"
import { useCallback, useRef, useState } from "react"
import { api, type Host, qk, type StepDto, unwrap } from "@/api"
import { Skeleton } from "@/components/ui/skeleton"
import { describeError } from "@/lib/format"
import { MessageBox } from "../console/blocks"
import { ScrollEngine } from "./scroll-engine"
import { childSteps, type StepPage } from "./store"
import { TranscriptBox } from "./transcript-box"
import { type PageLoad, TurnView } from "./turn-view"

type SubagentStep = Extract<StepDto, { type: "subagent" }>

/** The transcript key of a subagent's tab, under the key of its session's console. */
function laneViewKey(viewKey: string, subagentId: string): string {
  return `${viewKey}\nlane:${subagentId}`
}

/** A subagent's tab: its own scroll box and engine, shown while `active`. */
export function LaneTab({
  host,
  sessionId,
  viewKey,
  subagent,
  live,
  active,
}: {
  host: Host
  sessionId: string
  /** The transcript key of the session's console. */
  viewKey: string
  subagent: SubagentStep
  live: Record<string, StepDto>
  active: boolean
}) {
  const key = laneViewKey(viewKey, subagent.subagent_id)
  const engine = useRef<ScrollEngine | null>(null)
  engine.current ??= new ScrollEngine(key)
  return (
    <TranscriptBox
      engine={engine.current}
      viewKey={key}
      active={active}
      label="Subagent transcript"
    >
      {subagent.task ? <MessageBox actor="Developer" text={subagent.task} /> : null}
      <LaneTranscript
        host={host}
        sessionId={sessionId}
        lane={subagent.subagent_id}
        live={live}
        now={new Date().toISOString()}
      />
    </TranscriptBox>
  )
}

/** The turns of a subagent, with the same ordered blocks as main. */
function LaneTranscript({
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
    <section className="space-y-3" aria-label="Subagent turns">
      {snapshot.data.turns.map((turn) => (
        <TurnView
          key={turn.id}
          host={host}
          sessionId={sessionId}
          turn={{
            ...turn,
            steps: [...turn.steps, ...childSteps(live, turn.id, lane)],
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
