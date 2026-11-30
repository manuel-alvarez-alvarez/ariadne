/**
 * The tab of a subagent in the transcript region (008, rule 53): its task,
 * then its turns with the blocks of the main transcript. The tab keeps its
 * own place under a transcript key of its own (`transcript-box.tsx`), and
 * tells its engine when the stream grows the lane, so a held view marks
 * `New output`. A turn of the lane with no segments reads its steps when the
 * reader opens it, and its earlier steps on `Show N earlier`.
 */

import { keepPreviousData, useQuery } from "@tanstack/react-query"
import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react"
import { api, type Host, qk, type StepDto, type TurnDto, unwrap } from "@/api"
import { Skeleton } from "@/components/ui/skeleton"
import { describeError } from "@/lib/format"
import { MessageBox } from "../console/blocks"
import { isNotice } from "./notices"
import { ScrollEngine } from "./scroll-engine"
import { childSteps, type StepPage } from "./store"
import { StreamGrowthContext } from "./stream-growth"
import { TranscriptBox } from "./transcript-box"
import { type PageLoad, TurnView } from "./turn-view"

type SubagentStep = Extract<StepDto, { type: "subagent" }>

/** The transcript key of a subagent's tab, under the key of its session's console. */
export function laneViewKey(viewKey: string, subagentId: string): string {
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
  engine: given,
}: {
  host: Host
  sessionId: string
  /** The transcript key of the session's console. */
  viewKey: string
  subagent: SubagentStep
  live: Record<string, StepDto>
  active: boolean
  /** The engine of the tab, where the console keeps one to show a request in it. */
  engine?: ScrollEngine
}) {
  const key = laneViewKey(viewKey, subagent.subagent_id)
  const own = useRef<ScrollEngine | null>(null)
  own.current ??= given ?? new ScrollEngine(key)
  const engine = given ?? own.current
  const noteStream = useCallback(() => engine.noteStream(), [engine])
  const [ready, setReady] = useState(false)
  return (
    <TranscriptBox
      engine={engine}
      viewKey={key}
      active={active}
      label="Subagent transcript"
      restoreFirst
      ready={ready}
    >
      <StreamGrowthContext.Provider value={noteStream}>
        {subagent.task ? <MessageBox actor="Developer" text={subagent.task} /> : null}
        <LaneTranscript
          host={host}
          sessionId={sessionId}
          lane={subagent.subagent_id}
          live={live}
          now={new Date().toISOString()}
          onGrow={noteStream}
          onReady={() => setReady(true)}
        />
      </StreamGrowthContext.Provider>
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
  onGrow,
  onReady,
}: {
  host: Host
  sessionId: string
  lane: string
  live: Record<string, StepDto>
  now: string
  /** Told when the stream changed the lane, once the change is drawn. */
  onGrow: () => void
  /** Told once the turns of the lane are drawn. */
  onReady: () => void
}) {
  const laneLive = useMemo(
    () => Object.values(live).filter((step) => step.lane === lane),
    [live, lane],
  )
  const snapshot = useQuery({
    queryKey: qk.sessions.trajectoryLane(host, sessionId, lane, laneLive),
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
  // A live step of the lane, and the lane read again after it, are the
  // stream's: what they grow under a held view is new output.
  const shownData = snapshot.data
  // biome-ignore lint/correctness/useExhaustiveDependencies: each change of the lane is a drawing
  useLayoutEffect(() => {
    if (shownData) onGrow()
  }, [laneLive, shownData])
  // biome-ignore lint/correctness/useExhaustiveDependencies: the lane is ready once, when it is drawn
  useLayoutEffect(() => {
    if (shownData) onReady()
  }, [shownData])
  // An open turn with no page reads its newest steps.
  useEffect(() => {
    for (const turn of shownData?.turns ?? []) {
      if (folds[turn.id] !== true || pages[turn.id] || loads[turn.id]) continue
      void earlier(turn.id)
    }
  }, [shownData, folds, pages, loads, earlier])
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
          turn={laneTurn(turn, lane, childSteps(live, turn.id, lane))}
          page={pages[turn.id]}
          load={loads[turn.id] ?? { state: "idle" }}
          open={folds[turn.id] === true}
          now={now}
          plans={[]}
          folds={folds}
          onToggle={(id, shown) =>
            setFolds((current) => ({ ...current, [id]: !(shown ?? current[id] === true) }))
          }
          onEarlier={earlier}
        />
      ))}
    </section>
  )
}

/**
 * A turn of a subagent's lane, as the tab draws it. The route answers
 * `?subagent=<id>` with the header of the main turn, its lane, prompt, answer,
 * attention, notices and activity, around the steps, the segments and the
 * shown steps of the lane (040). The tab draws the lane: the header takes the
 * lane, and keeps nothing of main but the time and the state of the turn.
 */
function laneTurn(turn: TurnDto, lane: string, live: StepDto[]): TurnDto {
  // The live version of a step wins over the one the route read.
  const steps = [
    ...turn.steps.map((step) => live.find((one) => one.id === step.id) ?? step),
    ...live.filter((one) => !turn.steps.some((step) => step.id === one.id)),
  ]
  return {
    ...turn,
    lane,
    prompt: null,
    answer: [],
    answer_step_id: null,
    steps,
    attention: steps.filter((step) => step.type === "error"),
    attention_more: 0,
    notices: steps.filter(isNotice),
    notices_more: 0,
    activity: { ...turn.activity, steps: turn.earlier_steps + steps.length },
  }
}
