import { api, unwrap } from "@/api"
import { Collapsible, CollapsibleContent, CollapsibleTrigger } from "@/components/ui/collapsible"
import { readViewState, updateViewState } from "../console/console-view-state"
import { LegacyTurnView } from "./legacy-turn-view"
/** Ordered whole messages and questions, separated by collapsible tool runs. */

import { ChevronDownIcon, ChevronRightIcon, CircleHelpIcon } from "lucide-react"
import { memo, type ReactNode, useEffect, useRef, useState } from "react"

import type { Host, QuestionDto, StepDto, TurnDto } from "@/api"
import { Markdown } from "@/components/markdown"
import { Button } from "@/components/ui/button"
import { describeError, formatClock } from "@/lib/format"

import { MessageBox } from "../console/blocks"
import { elapsed } from "../console/elapsed"
import { FormCard } from "../console/form-card"
import { formQuestions } from "../console/form-questions"
import { MediaBlocks } from "./content-blocks"
import {
  answeredPermissions,
  isNotice,
  NoticeLine,
  type PermissionStep,
  permissionOf,
} from "./notices"
import { type Plan, PlanLine, planFoldId } from "./plan"
import {
  detailFoldId,
  groupFoldId,
  heldFoldId,
  useOpenRows,
  useRowFold,
  useViewKey,
} from "./row-folds"
import { mergeInOrder, placeShown, runSteps } from "./run-order"
import { StepDetail } from "./step-detail"
import { groupSteps, type ToolStep } from "./step-groups"
import { StateIcon } from "./step-icons"
import { GroupRow } from "./step-row"
import { contentText, promptText, type StepPage } from "./store"

type QuestionStep = Extract<StepDto, { type: "question" }>

/** Recolours the marker of the shared question card with the app's token, in both themes. */
const QUESTION_MARKER = "[&_.text-purple-500]:text-question-fg"

/** Where the load of a turn's steps stands. */
export type PageLoad =
  | { state: "idle" | "loading" }
  | { state: "error"; message: string; retry: () => void }

interface TurnViewProps {
  host: Host
  sessionId: string
  turn: TurnDto
  /** The steps the steps route gave for the open fold. */
  page?: StepPage
  load: PageLoad
  open: boolean
  /** Now, as an ISO instant, for the clock of what still runs. */
  now: string
  /** The finished plans that this turn last changed. */
  plans: readonly Plan[]
  /** The open folds of the console, by id: a plan's checklist among them. */
  folds: Readonly<Record<string, boolean>>
  /** Open or close the fold of a turn, or of a plan's checklist, by its id. */
  onToggle: (id: string) => void
  onEarlier: (turnId: string, before?: string) => void
}

export const TurnView = memo(function TurnView(props: TurnViewProps) {
  return props.turn.segments.length ? (
    <SegmentedTurnView {...props} />
  ) : (
    <LegacyTurnView {...props} />
  )
})

const SegmentedTurnView = memo(function SegmentedTurnView({
  host,
  sessionId,
  turn,
  page,
  load,
  now,
  plans,
  folds,
  onToggle,
  onEarlier,
}: TurnViewProps) {
  const root = useRef<HTMLElement>(null)
  const [visible, setVisible] = useState(false)
  useEffect(() => {
    const element = root.current
    if (!element) return
    if (typeof IntersectionObserver === "undefined") {
      setVisible(true)
      return
    }
    const observer = new IntersectionObserver(([entry]) => {
      if (entry?.isIntersecting) setVisible(true)
    })
    observer.observe(element)
    return () => observer.disconnect()
  }, [])
  const steps = placeShown(
    mergeInOrder(page?.steps ?? [], turn.steps, turn.attention),
    turn.shown ?? [],
    turn.segments,
  ).filter((step) => step.lane === turn.lane)
  const byId = new Map(steps.map((step) => [step.id, step]))
  const { segments, loaded, history } = expandHistory(turn.segments, steps)
  const missing =
    Boolean(history) ||
    turn.segments.some((segment) => segment.type !== "run" && !byId.has(segment.id))
  const before = history?.before ?? undefined
  useEffect(() => {
    if (visible && missing && load.state === "idle") {
      if (before === undefined) onEarlier(turn.id)
      else onEarlier(turn.id, before)
    }
  }, [visible, missing, load.state, onEarlier, turn.id, before])
  return (
    <article
      ref={root}
      data-turn-id={turn.id}
      data-block-id={turn.id}
      aria-label={`Turn ${formatClock(turn.started_at)}`}
      className="space-y-2"
    >
      <div className="flex items-center gap-2 border-t pt-2 font-mono text-xs text-muted-foreground">
        <StateIcon state={turn.state} />
        <time dateTime={turn.started_at}>{formatClock(turn.started_at)}</time>
        {turn.ended_at ? <span>{elapsed(turn.started_at, turn.ended_at)}</span> : null}
      </div>
      {turn.prompt?.brief ? <MessageBox actor="System" text={turn.prompt.brief} /> : null}
      {turn.prompt ? (
        <MessageBox
          actor={turn.prompt.source === "daemon" ? "Developer" : "User"}
          text={
            turn.prompt.source === "daemon"
              ? (turn.prompt.text ?? contentText(turn.prompt.content))
              : promptText(turn.prompt)
          }
        />
      ) : null}
      {segments.map((segment) => {
        if (segment.type === "run")
          return (
            <RunView
              key={segment.id}
              host={host}
              sessionId={sessionId}
              turn={turn}
              run={segment}
              steps={steps}
              complete={loaded.has(segment.id) || segment.messages + segment.questions > 0}
              now={now}
              open={folds[segment.id] === true}
              onToggle={() => onToggle(segment.id)}
            />
          )
        const step = byId.get(segment.id)
        return step ? (
          <TranscriptStep key={segment.id} host={host} sessionId={sessionId} step={step} />
        ) : null
      })}
      {missing ? <LoadLine load={load.state === "idle" ? { state: "loading" } : load} /> : null}
      {turn.attention
        .filter((step) => step.type === "error")
        .map((step) => (
          <StepDetail key={step.id} host={host} sessionId={sessionId} step={step} now={now} />
        ))}
      {turn.notices.filter(isNotice).map((step) => (
        <NoticeLine key={step.id} step={step} />
      ))}
      {turn.attention_more > 0 ? (
        <Button size="xs" variant="ghost" onClick={() => onEarlier(turn.id)}>
          {turn.attention_more} more need attention
        </Button>
      ) : null}
      {turn.notices_more > 0 ? (
        <Button size="xs" variant="ghost" onClick={() => onEarlier(turn.id)}>
          {turn.notices_more} more notices
        </Button>
      ) : null}
      {plans.map((plan) => (
        <PlanLine
          key={plan.plan_id}
          plan={plan}
          open={folds[planFoldId(plan)] === true}
          onToggle={() => onToggle(planFoldId(plan))}
        />
      ))}
    </article>
  )
})

function TranscriptStep({
  host,
  sessionId,
  step,
}: {
  host: Host
  sessionId: string
  step: StepDto
}) {
  if (step.type === "message")
    return (
      <div data-step-id={step.id}>
        <MessageBox actor="Assistant" text={contentText(step.content)}>
          <MediaBlocks host={host} blocks={step.content} />
        </MessageBox>
      </div>
    )
  if (step.type === "question")
    return (
      <QuestionCard host={host} sessionId={sessionId} step={step} live={false} questions={[]} />
    )
  return null
}

type Run = Extract<TurnDto["segments"][number], { type: "run" }>
/** Expand a fully read leading history into its messages, questions and intervening runs. */
function expandHistory(segments: TurnDto["segments"], ordered: readonly StepDto[]) {
  const loaded = new Set<string>()
  let history: Run | undefined
  const expanded = segments.flatMap((segment): TurnDto["segments"] => {
    if (segment.type !== "run" || segment.messages + segment.questions === 0) return [segment]
    const steps = runSteps(ordered, segment)
    if (steps.length < segment.steps) {
      history = segment
      return [segment]
    }
    const entries: TurnDto["segments"] = []
    let group: StepDto[] = []
    const flush = (before: string | null | undefined) => {
      const first = group[0]
      const last = group.at(-1)
      if (!first || !last) return
      const tools = group.filter((step) => step.type === "tool_call")
      const count = (status: string) => tools.filter((step) => step.status === status).length
      entries.push({
        type: "run",
        id: first.id,
        before,
        steps: group.length,
        messages: 0,
        questions: 0,
        completed: count("completed"),
        failed: count("failed"),
        cancelled: count("cancelled"),
        interrupted: count("interrupted"),
        running: count("running") + count("pending"),
        started_at: "started_at" in first ? first.started_at : first.created_at,
        ended_at: "ended_at" in last ? last.ended_at : last.created_at,
      })
      loaded.add(first.id)
      group = []
    }
    for (const step of steps) {
      if (step.type === "message" || step.type === "question") {
        flush(step.id)
        entries.push({ type: step.type, id: step.id })
      } else group.push(step)
    }
    flush(segment.before)
    return entries
  })
  return { segments: expanded, loaded, history }
}

function RunView({
  host,
  sessionId,
  turn,
  run,
  steps,
  complete = false,
  now,
  open,
  onToggle,
}: {
  host: Host
  sessionId: string
  turn: TurnDto
  run: Run
  complete?: boolean
  steps: StepDto[]
  now: string
  open: boolean
  onToggle: () => void
}) {
  // A pane mounted again draws the steps the run read before at once, so the
  // reader's place holds the same rows, and reads them again behind them.
  const viewKey = useViewKey()
  const [read, setRead] = useState<StepDto[]>(
    () => (viewKey ? readViewState(viewKey).runReads[run.id] : undefined) ?? [],
  )
  const [load, setLoad] = useState<PageLoad>({ state: "idle" })
  const [loaded, setLoaded] = useState(
    () => viewKey !== null && readViewState(viewKey).runReads[run.id] !== undefined,
  )
  const [attempt, setAttempt] = useState(0)
  const openRows = useOpenRows()
  // biome-ignore lint/correctness/useExhaustiveDependencies: a retry repeats the read
  useEffect(() => {
    if (!open || complete) return
    let active = true
    async function fetchRun() {
      if (!loaded) setLoad({ state: "loading" })
      try {
        let before = run.before ?? undefined
        let held: StepDto[] = []
        while (true) {
          const page = await unwrap(
            api(host).GET("/v1/sessions/{id}/trajectory/turns/{turn_id}/steps", {
              params: {
                path: { id: sessionId, turn_id: turn.id },
                query: { before, ...(turn.lane === "main" ? {} : { subagent: turn.lane }) },
              },
            }),
          )
          if (!active) return
          held = [...page.steps.filter((step) => step.lane === turn.lane), ...held]
          const first = page.steps[0]?.id
          if (
            !page.earlier_steps ||
            !first ||
            held.some((step) => step.id === run.id) ||
            first === before
          )
            break
          before = first
        }
        const steps = runSteps(held, run)
        setRead(steps)
        setLoaded(true)
        if (viewKey) {
          const kept = readViewState(viewKey).runReads
          updateViewState(viewKey, { runReads: { ...kept, [run.id]: steps } })
        }
        setLoad({ state: "idle" })
      } catch (error) {
        if (active)
          setLoad({
            state: "error",
            message: describeError(error),
            retry: () => setAttempt((value) => value + 1),
          })
      }
    }
    void fetchRun()
    return () => {
      active = false
    }
  }, [open, host, sessionId, turn.id, turn.lane, run.id, run.before, attempt, complete])
  const merged = mergeInOrder(
    read,
    runSteps(
      steps.filter((step) => step.lane === turn.lane),
      run,
    ),
  )
  const rows = merged.filter(
    (step) =>
      step.type !== "message" &&
      step.type !== "question" &&
      !isNotice(step) &&
      step.type !== "error" &&
      !isPending(step),
  )
  // A step that ends while the reader has its detail open below the closed
  // run stays there, open, until the run opens or the reader closes it.
  const heldKey = heldFoldId(run.id)
  const heldIds = openRows[heldKey]
  const held = typeof heldIds === "string" ? heldIds.split(" ") : []
  const live = rows.filter(
    (step) =>
      (step.type === "tool_call" && step.status === "running") ||
      (step.type === "subagent" && (!step.state || step.state === "running")) ||
      (!open && held.includes(step.id) && openRows[detailFoldId(step.id)] === true),
  )
  const holding = live
    .flatMap((step) => (openRows[detailFoldId(step.id)] === true ? [step.id] : []))
    .join(" ")
  // Kept in the view state, so a pane mounted again holds the same steps.
  useEffect(() => {
    if (!viewKey) return
    const kept = readViewState(viewKey).rowFolds
    if ((kept[heldKey] ?? "") !== holding)
      updateViewState(viewKey, { rowFolds: { ...kept, [heldKey]: holding } })
  }, [viewKey, heldKey, holding])
  const folded = rows.filter((step) => !live.includes(step))
  const counts = [
    [run.completed, "done"],
    [run.failed, "failed"],
    [run.cancelled, "cancelled"],
    [run.interrupted, "interrupted"],
    [run.running, "running"],
  ] as const
  const answered = answeredPermissions([...read, ...steps])
  return (
    <div data-run-id={run.id}>
      <Collapsible open={open} onOpenChange={onToggle}>
        <CollapsibleTrigger className="flex w-full items-center gap-2 rounded px-2 py-1 text-left font-mono text-xs text-muted-foreground">
          {open ? (
            <ChevronDownIcon aria-hidden className="size-3.5" />
          ) : (
            <ChevronRightIcon aria-hidden className="size-3.5" />
          )}
          <span>Tools</span>
          {counts
            .filter(([count]) => count > 0)
            .map(([count, label]) => (
              <span key={label}>
                {count} {label}
              </span>
            ))}
          <span>{elapsed(run.started_at, run.ended_at ?? now) ?? "0s"}</span>
        </CollapsibleTrigger>
        <CollapsibleContent>
          {loaded || complete ? (
            <StepRows
              label="Steps of the run"
              host={host}
              sessionId={sessionId}
              steps={folded}
              now={now}
              answered={answered}
            />
          ) : null}
          <LoadLine load={load} />
        </CollapsibleContent>
      </Collapsible>
      {merged
        .filter(
          (step) =>
            (isNotice(step) || step.type === "error") &&
            !turn.notices.some((one) => one.id === step.id) &&
            !turn.attention.some((one) => one.id === step.id),
        )
        .map((step) => (
          <div key={step.id}>
            {isNotice(step) ? (
              <NoticeLine step={step} />
            ) : (
              <StepDetail host={host} sessionId={sessionId} step={step} now={now} />
            )}
          </div>
        ))}
      <StepRows
        label="Running steps of the run"
        host={host}
        sessionId={sessionId}
        steps={live}
        now={now}
        answered={answered}
      />
    </div>
  )
}

/**
 * The rows of the steps shown, with each run of read and search calls folded
 * into one group row (`step-groups.ts`).
 */
function StepRows({
  label,
  host,
  sessionId,
  steps,
  now,
  answered,
}: {
  label: string
  host: Host
  sessionId: string
  steps: readonly StepDto[]
  now: string
  answered: ReadonlyMap<string, PermissionStep>
}) {
  const row = (step: StepDto) => (
    <li key={step.id}>
      <StepDetail
        host={host}
        sessionId={sessionId}
        step={step}
        now={now}
        permission={markOf(step, answered)}
      />
    </li>
  )
  return (
    <ul aria-label={label} className="space-y-0.5">
      {groupSteps(steps).map((entry) =>
        entry.type === "step" ? (
          row(entry.step)
        ) : (
          // A group keeps its first call's id, so it stays open as calls join it.
          <li key={entry.steps[0]?.id}>
            <StepGroup steps={entry.steps}>{entry.steps.map(row)}</StepGroup>
          </li>
        ),
      )}
    </ul>
  )
}

/** A group row, and the rows of its calls while it is open. */
function StepGroup({ steps, children }: { steps: readonly ToolStep[]; children: ReactNode }) {
  const [open, toggle] = useRowFold(groupFoldId(steps[0]?.id ?? ""))
  return (
    <div>
      <GroupRow steps={steps} open={open} onToggle={toggle} />
      {open ? (
        <ul aria-label="Steps of the group" className="mt-0.5 ml-4 space-y-0.5">
          {children}
        </ul>
      ) : null}
    </div>
  )
}

/** The answered permission of a call's row, for its mark. */
function markOf(
  step: StepDto,
  answered: ReadonlyMap<string, PermissionStep>,
): PermissionStep | undefined {
  return step.type === "tool_call" ? permissionOf(step, answered) : undefined
}

function isPending(step: StepDto): boolean {
  return step.type === "permission" && step.state === "pending"
}

function LoadLine({ load }: { load: PageLoad }) {
  if (load.state === "loading")
    return <p className="px-2 py-1 font-mono text-xs text-muted-foreground">Loading the steps…</p>
  if (load.state === "error")
    return (
      <p
        role="alert"
        className="flex items-center gap-2 px-2 py-1 font-mono text-xs text-status-danger-fg"
      >
        Could not load the steps: {load.message}
        <Button size="xs" variant="outline" onClick={load.retry}>
          Retry
        </Button>
      </p>
    )
  return null
}

/**
 * An open question of the turn. With its form from the session's open
 * questions it is the card of today, which answers on the question's own
 * route. Until the form is read it shows the question and its choices.
 */
export function QuestionCard({
  host,
  sessionId,
  step,
  live,
  questions,
}: {
  host: Host
  sessionId: string
  step: QuestionStep
  live: boolean
  questions: readonly QuestionDto[]
}) {
  const listed = questions.find((one) => one.id === step.request_id)
  const form = listed ? formQuestions([], [listed])[0] : undefined
  // The card is the console's of today, which draws its marker in a fixed
  // colour: here the marker takes the app's question token instead.
  if (form)
    return (
      <div className={QUESTION_MARKER}>
        <FormCard host={host} sessionId={sessionId} question={form} live={live} />
      </div>
    )
  return (
    <section
      aria-label="Question"
      data-step-id={step.id}
      className="rounded-md bg-muted/40 px-3 py-2 text-sm ring-1 ring-inset ring-border/60"
    >
      <div className="mb-1 flex items-center gap-1.5 text-xs font-semibold">
        <CircleHelpIcon aria-hidden className="size-3.5 shrink-0" />
        {step.hint || "Question"}
      </div>
      <Markdown>{step.question}</Markdown>
      {step.answer ? (
        <div className="mt-2">
          <span className="font-semibold">Answer</span>
          <Markdown>{step.answer}</Markdown>
        </div>
      ) : null}
      {step.options.length > 0 ? (
        <ul className="mt-1 list-disc pl-5 text-xs text-muted-foreground">
          {step.options.map((option) => (
            <li key={option.id}>{option.label}</li>
          ))}
        </ul>
      ) : null}
    </section>
  )
}
