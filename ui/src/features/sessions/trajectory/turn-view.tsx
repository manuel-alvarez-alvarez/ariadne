/**
 * One turn of the transcript, in the blocks of the terminal console (sessions-terminals-and-logs,
 * "Start time on a turn divider", "Content of a run handle", "Notice rows of a
 * turn", "Permission mark on a call row", "Tool step row"):
 *
 * - a divider with the start of the turn as `HH:MM`, its duration once it
 *   ended, and how it ended where it did not end well, a refusal or a limit
 *   included;
 * - the seat brief as one folded row, `System instructions · N lines`;
 * - the prompt, with its actor;
 * - the messages and the questions of the turn, whole, in turn order, with
 *   each run of steps between them as one handle that says what the run did;
 * - the running calls, the failed calls and the calls that wait on a
 *   permission under the handle of their run, outside its fold, and the
 *   picker of a pending permission under the row of its call;
 * - the warnings and the compactions, whatever the fold, where they came in
 *   the turn: under the handle of their closed run, or between its steps once
 *   it is open;
 * - the errors of the turn, whatever the fold, and a finished plan that the
 *   turn last changed.
 *
 * A turn that the daemon sent with no segments splits its steps at each
 * message and question (`run-summary.ts`), so it still shows.
 *
 * Each block that the transcript cursor of the terminal console selects has
 * a stable key in the DOM, `data-item`: the prompt, the brief, each message,
 * question, run, open step and notice.
 */

import { ChevronDownIcon, ChevronRightIcon } from "lucide-react"
import { memo, type ReactNode, type RefObject, useEffect, useRef, useState } from "react"

import { api, type Host, type QuestionDto, type StepDto, type TurnDto, unwrap } from "@/api"
import { Markdown } from "@/components/markdown"
import { Button } from "@/components/ui/button"
import { Collapsible, CollapsibleContent, CollapsibleTrigger } from "@/components/ui/collapsible"
import { cn, describeError } from "@/lib/format"

import { MessageBox } from "../console/blocks"
import { readViewState, updateViewState } from "../console/console-view-state"
import { elapsed } from "../console/elapsed"
import { MediaBlocks } from "./content-blocks"
import { type PermissionStep, useRequests } from "./live-request"
import {
  type PermissionStep as AnsweredStep,
  answeredPermissions,
  hasSummary,
  isNotice,
  type Notice,
  NoticeLine,
  permissionOf,
} from "./notices"
import { PermissionBlock } from "./permission-block"
import { type Plan, PlanLine, planFoldId } from "./plan"
import { QuestionMessage } from "./question-message"
import {
  detailFoldId,
  groupFoldId,
  heldFoldId,
  useOpenRows,
  useRowFold,
  useViewKey,
} from "./row-folds"
import { inTime, mergeInOrder, placeShown, runOfNotice, runSteps } from "./run-order"
import { runDiff, runLabel, segmentsOf } from "./run-summary"
import { StepDetail, SummaryLine } from "./step-detail"
import { groupSteps, type ToolStep } from "./step-groups"
import { GroupRow } from "./step-row"
import { contentText, nextCursor, promptText, type StepPage } from "./store"

/** Where the load of a turn's steps stands. */
export type PageLoad =
  | { state: "idle" | "loading" }
  | { state: "error"; message: string; retry: () => void }

interface TurnViewProps {
  host: Host
  sessionId: string
  turn: TurnDto
  /** The steps the steps route gave for the turn. */
  page?: StepPage
  load: PageLoad
  /** Whether the turn's own fold is open: it reads every step of a turn with no segments. */
  open: boolean
  /** Now, as an ISO instant, for the clock of what still runs. */
  now: string
  /** The finished plans that this turn last changed. */
  plans: readonly Plan[]
  /** The open folds of the console, by id: runs, briefs, long prompts and plans among them. */
  folds: Readonly<Record<string, boolean>>
  /** Open or close a fold by its id; `shown` is whether it shows open now. */
  onToggle: (id: string, shown?: boolean) => void
  onEarlier: (turnId: string, before?: string) => void
  /** Every form of a question the console has read, by question id. */
  forms?: Readonly<Record<string, QuestionDto>>
}

const NO_FORMS: Readonly<Record<string, QuestionDto>> = {}

type Run = Extract<TurnDto["segments"][number], { type: "run" }>

/** The start of a turn as the local time of day, `HH:MM`. */
function clockTime(iso: string): string {
  const date = new Date(iso)
  if (Number.isNaN(date.getTime())) return iso
  return [date.getHours(), date.getMinutes()].map((part) => String(part).padStart(2, "0")).join(":")
}

type Ending = { mark: string; word: string; tone: string }

const ENDINGS: Partial<Record<TurnDto["state"], Ending>> = {
  failed: { mark: "✗", word: "failed", tone: "text-status-danger-fg" },
  cancelled: { mark: "⊘", word: "cancelled", tone: "text-muted-foreground" },
  interrupted: { mark: "⊘", word: "interrupted", tone: "text-muted-foreground" },
}

/** How a turn ended where it did not end well: its state, or a completed
 * turn that stopped for a reason other than `end_turn`, such as a refusal. */
function endingOf(turn: TurnDto): Ending | undefined {
  if (turn.state === "completed" && turn.stop_reason && turn.stop_reason !== "end_turn") {
    return { mark: "⚠", word: turn.stop_reason, tone: "text-status-warn-fg" }
  }
  return ENDINGS[turn.state]
}

/** True while a block is in view, once: a block out of view reads nothing. */
function useSeen<T extends Element>(): [RefObject<T | null>, boolean] {
  const root = useRef<T>(null)
  const [seen, setSeen] = useState(false)
  useEffect(() => {
    const element = root.current
    if (!element || seen) return
    if (typeof IntersectionObserver === "undefined") {
      setSeen(true)
      return
    }
    const observer = new IntersectionObserver(([entry]) => {
      if (entry?.isIntersecting) setSeen(true)
    })
    observer.observe(element)
    return () => observer.disconnect()
  }, [seen])
  return [root, seen]
}

/** The lane of a permission's call: its own lane, else the subagent that asked, else main. */
function permissionLane(step: PermissionStep): string {
  return step.lane !== "main" ? step.lane : (step.subagent?.id ?? "main")
}

function isPendingPermission(step: StepDto): step is PermissionStep {
  return step.type === "permission" && step.state === "pending"
}

export const TurnView = memo(function TurnView({
  host,
  sessionId,
  turn,
  page,
  load,
  open,
  now,
  plans,
  folds,
  onToggle,
  onEarlier,
  forms = NO_FORMS,
}: TurnViewProps) {
  const [root, visible] = useSeen<HTMLElement>()
  const running = turn.state === "running"
  const steps = placeShown(
    mergeInOrder(page?.steps ?? [], turn.steps, turn.attention),
    turn.shown ?? [],
    turn.segments,
  ).filter((step) => step.lane === turn.lane)
  const byId = new Map(steps.map((step) => [step.id, step]))
  // A turn with no segments splits the steps it holds, as the terminal console does.
  const derived = turn.segments.length === 0
  const base = derived
    ? segmentsOf(
        steps.filter((step) => !isPendingPermission(step)),
        running,
      )
    : turn.segments
  const { segments, loaded, history } = expandHistory(base, steps)
  const missing =
    !derived &&
    (Boolean(history) ||
      turn.segments.some((segment) => segment.type !== "run" && !byId.has(segment.id)))
  // Null where every step before the missing ones is read: another read gives nothing.
  const cursor = nextCursor(page, history?.before ?? undefined)
  const reading = missing && cursor !== null
  useEffect(() => {
    if (visible && reading && load.state === "idle") {
      if (cursor === undefined) onEarlier(turn.id)
      else onEarlier(turn.id, cursor)
    }
  }, [visible, reading, load.state, onEarlier, turn.id, cursor])

  // A pending permission draws in the lane of its call: under the row of its
  // call where a run of this turn holds the call, else as a block of its own
  // at the end of the turn. A subagent's permission draws in its tab.
  const requests = useRequests()
  const pending = [...turn.attention, ...(requests?.pending ?? [])]
    .filter(isPendingPermission)
    .filter(
      (step, at, all) =>
        (step.turn_id === turn.id || turn.attention.includes(step)) &&
        permissionLane(step) === turn.lane &&
        all.findIndex((one) => one.id === step.id) === at,
    )
  const byCall = new Map(pending.map((step) => [step.tool_call_id, step]))
  const drawn = new Set<string>()
  for (const segment of segments)
    if (segment.type === "run")
      for (const step of runSteps(steps, segment, segments))
        if (step.type === "tool_call" && byCall.has(step.tool_call_id)) drawn.add(step.tool_call_id)
  const apart = pending.filter((step) => !drawn.has(step.tool_call_id))

  // Each notice draws with the run it came in; a turn with no run draws them last.
  const notices = inTime(turn.notices.filter(isNotice)).map((step) => ({
    step,
    run: runOfNotice(step, segments, steps),
  }))

  // A run of a turn with no segments opens with the turn: the reader asked to read its steps.
  const runOpen = (id: string) => folds[id] ?? (derived && open)

  const prompt = turn.prompt
  // A turn of no segments and no message shows its answer as the agent's message.
  const answer =
    derived &&
    !steps.some((step) => step.type === "message" && step.source !== "console") &&
    turn.answer.length > 0
      ? turn.answer
      : []
  // Steps the console does not hold yet: one row reads them.
  const unread =
    derived && !page && turn.activity.steps > steps.filter((step) => step.type !== "message").length
  // The count of attention and notices reads the steps of the turn: a turn
  // with no segments opens to them.
  const read = open || page !== undefined
  const readAll = () => (derived ? onToggle(turn.id, open) : onEarlier(turn.id))
  const ending = endingOf(turn)
  const took = turn.ended_at ? elapsed(turn.started_at, turn.ended_at) : undefined
  return (
    <article
      ref={root}
      data-turn-id={turn.id}
      data-block-id={turn.id}
      aria-label={`Turn ${clockTime(turn.started_at)}`}
      className="space-y-2"
    >
      <div
        data-turn-divider
        className="flex items-center gap-2 font-mono text-xs text-foreground before:h-px before:w-3 before:bg-border after:h-px after:flex-1 after:bg-border"
      >
        <time dateTime={turn.started_at}>{clockTime(turn.started_at)}</time>
        {took ? <span>· {took}</span> : null}
        {ending ? (
          <span className={ending.tone}>
            · {ending.mark} {ending.word}
          </span>
        ) : null}
      </div>
      {prompt?.brief ? (
        <BriefRow
          id={turn.id}
          text={prompt.brief}
          open={folds[`brief:${turn.id}`] === true}
          onToggle={() => onToggle(`brief:${turn.id}`)}
        />
      ) : null}
      {prompt ? (
        <div data-item={`prompt:${turn.id}`}>
          <MessageBox
            actor={prompt.source === "daemon" ? "Developer" : "User"}
            text={
              prompt.source === "daemon"
                ? (prompt.text ?? contentText(prompt.content))
                : promptText(prompt)
            }
            fold={{
              open: folds[`prompt:${turn.id}`] === true,
              onToggle: () => onToggle(`prompt:${turn.id}`),
            }}
          >
            <MediaBlocks host={host} blocks={prompt.content} />
          </MessageBox>
        </div>
      ) : null}
      {unread || (derived && (open || page !== undefined)) ? (
        // Reads the steps of the turn, and opens or closes the runs they split into.
        <button
          type="button"
          data-turn-steps
          aria-expanded={open}
          onClick={() => onToggle(turn.id, open)}
          className={cn(HANDLE, "text-muted-foreground")}
        >
          {open ? (
            <ChevronDownIcon aria-hidden className="size-3.5 shrink-0" />
          ) : (
            <ChevronRightIcon aria-hidden className="size-3.5 shrink-0" />
          )}
          <span>
            {turn.activity.steps} {turn.activity.steps === 1 ? "step" : "steps"}
          </span>
        </button>
      ) : null}
      {derived && page && page.earlier > 0 ? (
        <Button
          size="xs"
          variant="ghost"
          disabled={load.state !== "idle"}
          onClick={() => onEarlier(turn.id)}
          className="font-mono text-muted-foreground"
        >
          Show {page.earlier} earlier
        </Button>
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
              segments={segments}
              steps={steps}
              complete={
                derived || loaded.has(segment.id) || segment.messages + segment.questions > 0
              }
              now={now}
              open={runOpen(segment.id)}
              onToggle={() => onToggle(segment.id, runOpen(segment.id))}
              pending={byCall}
              notices={notices.flatMap((one) => (one.run === segment.id ? [one.step] : []))}
            />
          )
        const step = byId.get(segment.id)
        return step ? (
          <TranscriptStep key={segment.id} host={host} step={step} forms={forms} />
        ) : null
      })}
      {answer.length > 0 ? (
        <div data-item={`answer:${turn.id}`}>
          <MessageBox actor="Assistant" text={contentText(answer)}>
            <MediaBlocks host={host} blocks={answer} />
          </MessageBox>
        </div>
      ) : null}
      {reading ? <LoadLine load={load.state === "idle" ? { state: "loading" } : load} /> : null}
      {!reading && (derived || open) ? <LoadLine load={load} /> : null}
      {apart.map((step) => (
        <PermissionBlock key={step.id} step={step} />
      ))}
      {turn.attention
        .filter((step) => step.type === "error")
        .map((step) => (
          <div key={step.id} data-item={`step:${step.id}`}>
            <StepDetail host={host} sessionId={sessionId} step={step} now={now} />
          </div>
        ))}
      {notices.map(({ step, run }) =>
        run === undefined ? <NoticeRow key={step.id} host={host} step={step} /> : null,
      )}
      {turn.attention_more > 0 ? (
        <Button size="xs" variant="ghost" aria-expanded={read} onClick={readAll}>
          {turn.attention_more} more need attention
        </Button>
      ) : null}
      {turn.notices_more > 0 ? (
        <Button size="xs" variant="ghost" aria-expanded={read} onClick={readAll}>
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

/** The look of a row that opens a block: a run handle, the brief, a folded question. */
const HANDLE =
  "flex min-h-7 w-full min-w-0 cursor-pointer items-center gap-1.5 rounded-md px-2 py-1.5 text-left font-mono text-xs text-foreground outline-none hover:bg-muted/60 focus-visible:ring-3 focus-visible:ring-ring/50"

/** The seat brief: one folded row that opens to its whole text. */
function BriefRow({
  id,
  text,
  open,
  onToggle,
}: {
  id: string
  text: string
  open: boolean
  onToggle: () => void
}) {
  const lines = text.split("\n").length
  const Chevron = open ? ChevronDownIcon : ChevronRightIcon
  return (
    <section aria-label="System instructions" data-item={`brief:${id}`}>
      <button
        type="button"
        aria-expanded={open}
        onClick={onToggle}
        className={cn(HANDLE, "text-muted-foreground")}
      >
        <Chevron aria-hidden className="size-3.5 shrink-0" />
        <span>System instructions · {lines === 1 ? "1 line" : `${lines} lines`}</span>
      </button>
      {open ? (
        <div className="mt-1 max-w-[100ch] pl-6">
          <Markdown>{text}</Markdown>
        </div>
      ) : null}
    </section>
  )
}

/** A warning or a compaction, as a line of its turn. */
function NoticeRow({ host, step }: { host: Host; step: Notice }) {
  return (
    <div data-item={`notice:${step.id}`}>
      {step.type === "compaction" && hasSummary(step) ? (
        <SummaryLine host={host} step={step} />
      ) : (
        <NoticeLine step={step} />
      )}
    </div>
  )
}

function TranscriptStep({
  host,
  step,
  forms,
}: {
  host: Host
  step: StepDto
  forms: Readonly<Record<string, QuestionDto>>
}) {
  if (step.type === "message")
    return (
      <div data-step-id={step.id} data-item={`message:${step.id}`}>
        <MessageBox
          actor={step.source === "console" ? "User" : "Assistant"}
          text={contentText(step.content)}
        >
          <MediaBlocks host={host} blocks={step.content} />
        </MessageBox>
      </div>
    )
  if (step.type === "question") return <QuestionMessage step={step} form={forms[step.request_id]} />
  return null
}

/** Expand a fully read leading history into its messages, questions and intervening runs. */
function expandHistory(segments: TurnDto["segments"], ordered: readonly StepDto[]) {
  const loaded = new Set<string>()
  let history: Run | undefined
  const expanded = segments.flatMap((segment): TurnDto["segments"] => {
    if (segment.type !== "run" || segment.messages + segment.questions === 0) return [segment]
    const steps = runSteps(ordered, segment, segments)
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
  segments,
  steps,
  complete = false,
  now,
  open,
  onToggle,
  pending,
  notices,
}: {
  host: Host
  sessionId: string
  turn: TurnDto
  run: Run
  segments: TurnDto["segments"]
  complete?: boolean
  steps: StepDto[]
  now: string
  open: boolean
  onToggle: () => void
  /** The pending permissions of the turn, by the tool call each asks about. */
  pending: ReadonlyMap<string, PermissionStep>
  /** The notices of the turn that came in this run, oldest first. */
  notices: readonly Notice[]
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
  const root = useRef<HTMLDivElement>(null)
  const openRows = useOpenRows()
  const requests = useRequests()
  // A closed run shows only its handle, so it reads its steps once it opens.
  const wanted = open
  // biome-ignore lint/correctness/useExhaustiveDependencies: a retry repeats the read
  useEffect(() => {
    if (!wanted || complete) return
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
  }, [wanted, host, sessionId, turn.id, turn.lane, run.id, run.before, attempt, complete])
  const merged = mergeInOrder(
    read,
    runSteps(
      steps.filter((step) => step.lane === turn.lane),
      run,
      segments,
    ),
  )
  // An answered permission is a mark on the row of its call, and no row of its own
  // (sessions-terminals-and-logs, "Permission mark on a call row").
  const calls = new Set(
    merged.flatMap((step) => (step.type === "tool_call" ? [step.tool_call_id] : [])),
  )
  // The turn's own copy of a notice is the newest one.
  const own = new Map(turn.notices.filter(isNotice).map((step) => [step.id, step]))
  const rows = merged.filter(
    (step) =>
      step.type !== "message" &&
      step.type !== "question" &&
      step.type !== "error" &&
      !(step.type === "permission" && (step.state === "pending" || calls.has(step.tool_call_id))),
  )
  // A step that ends while the reader has its detail open below the closed
  // run stays there, open, until the run opens or the reader closes it.
  const heldKey = heldFoldId(run.id)
  const heldIds = openRows[heldKey]
  const held = typeof heldIds === "string" ? heldIds.split(" ") : []
  // A closed run shows only its handle: every call, running, failed or
  // waiting on a person, is in its fold. The one exception is a step whose
  // detail the reader opened.
  const live = open
    ? []
    : rows.filter((step) => held.includes(step.id) && openRows[detailFoldId(step.id)] === true)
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
  // An open run has each notice between the steps it came between. A closed
  // one, or one whose steps are not read, has them under its handle.
  const inPlace = open && (loaded || complete)
  const blocks = inPlace ? splitAtNotices(folded) : []
  const inRows = new Set(inPlace ? folded.filter(isNotice).map((step) => step.id) : [])
  const below = inTime([
    ...notices,
    ...merged.filter(isNotice).filter((step) => !own.has(step.id)),
  ]).filter((step) => !inRows.has(step.id))
  // The console holds every step of the run: the handle says what it did.
  const all = merged.length > 0 && merged.length >= run.steps ? merged : undefined
  const label = runLabel(run, all)
  const counts = [
    [run.failed, "failed", "text-status-danger-fg"],
    [run.cancelled + run.interrupted, "cancelled", "text-muted-foreground"],
    [run.running, "running", "text-status-active-fg"],
  ] as const
  const diff = runDiff(merged)
  // A call finds the answer of its permission by its exact permission id,
  // from any source; by its tool call id only where the permission is of its
  // own turn and lane. The daemon keeps a subagent's permission in main, so
  // a tool call id that main and a subagent share, or that a later turn takes
  // again, finds no other call's answer.
  const permissions = [...(requests?.answers ?? []), ...read, ...steps].filter(
    (step): step is PermissionStep => step.type === "permission",
  )
  const answered = answeredPermissions(
    permissions.filter((one) => one.turn_id === turn.id && permissionLane(one) === turn.lane),
  )
  for (const [key, one] of answeredPermissions(permissions))
    if (key.startsWith("permission:") && !answered.has(key)) answered.set(key, one)
  return (
    <div ref={root} data-run-id={run.id} data-item={`run:${run.id}`} className="space-y-2">
      <Collapsible open={open} onOpenChange={onToggle}>
        <CollapsibleTrigger data-run-handle className={cn(HANDLE, "text-muted-foreground")}>
          {open ? (
            <ChevronDownIcon aria-hidden className="size-3.5 shrink-0" />
          ) : (
            <ChevronRightIcon aria-hidden className="size-3.5 shrink-0" />
          )}
          <span data-run-label title={label} className="min-w-0 truncate">
            {label}
          </span>
          {counts
            .filter(([count]) => count > 0)
            .map(([count, word, tone]) => (
              <span key={word} className={cn("shrink-0", tone)}>
                · {count} {word}
              </span>
            ))}
          <span
            data-run-tail
            className="ml-auto flex shrink-0 gap-1.5 pl-2 tabular-nums text-muted-foreground"
          >
            {diff.added + diff.removed > 0 ? (
              <span>
                <span className="text-diff-add-fg">+{diff.added}</span>{" "}
                <span className="text-diff-remove-fg">-{diff.removed}</span>
              </span>
            ) : null}
            <span>{elapsed(run.started_at, run.ended_at ?? now) ?? "0s"}</span>
          </span>
        </CollapsibleTrigger>
        <CollapsibleContent className="space-y-2 pt-2 empty:pt-0">
          {blocks.map((block) =>
            Array.isArray(block) ? (
              <StepRows
                key={block[0]?.id}
                label="Steps of the run"
                host={host}
                sessionId={sessionId}
                steps={block}
                now={now}
                answered={answered}
                pending={pending}
              />
            ) : (
              <NoticeRow key={block.id} host={host} step={own.get(block.id) ?? block} />
            ),
          )}
          <LoadLine load={load} />
        </CollapsibleContent>
      </Collapsible>
      {!open && load.state === "error" ? <LoadLine load={load} /> : null}
      {merged
        .filter(
          (step) => step.type === "error" && !turn.attention.some((one) => one.id === step.id),
        )
        .map((step) => (
          <div key={step.id} data-item={`notice:${step.id}`}>
            <StepDetail host={host} sessionId={sessionId} step={step} now={now} />
          </div>
        ))}
      {below.map((step) => (
        <NoticeRow key={step.id} host={host} step={step} />
      ))}
      <StepRows
        label="Held steps of the run"
        host={host}
        sessionId={sessionId}
        steps={live}
        now={now}
        answered={answered}
        pending={pending}
      />
    </div>
  )
}

/** The rows of an open run: each notice alone, and the steps between two notices. */
function splitAtNotices(steps: readonly StepDto[]): (Notice | StepDto[])[] {
  const blocks: (Notice | StepDto[])[] = []
  let between: StepDto[] | undefined
  for (const step of steps) {
    if (isNotice(step)) {
      blocks.push(step)
      between = undefined
    } else if (between) between.push(step)
    else {
      between = [step]
      blocks.push(between)
    }
  }
  return blocks
}

/**
 * The rows of the steps shown, with each run of read and search calls folded
 * into one group row (`step-groups.ts`). A call that waits on a permission
 * has its picker under its row.
 */
function StepRows({
  label,
  host,
  sessionId,
  steps,
  now,
  answered,
  pending,
}: {
  label: string
  host: Host
  sessionId: string
  steps: readonly StepDto[]
  now: string
  answered: ReadonlyMap<string, AnsweredStep>
  pending: ReadonlyMap<string, PermissionStep>
}) {
  if (steps.length === 0) return null
  const row = (step: StepDto) => {
    const asks = step.type === "tool_call" ? pending.get(step.tool_call_id) : undefined
    return (
      <li key={step.id} className="space-y-2">
        <StepDetail
          host={host}
          sessionId={sessionId}
          step={step}
          now={now}
          permission={markOf(step, answered)}
        />
        {asks ? <PermissionBlock step={asks} /> : null}
      </li>
    )
  }
  return (
    <ul aria-label={label} className="space-y-2 pl-4">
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
    <div data-item={`group:${steps[0]?.id ?? ""}`}>
      <GroupRow steps={steps} open={open} onToggle={toggle} />
      {open ? (
        <ul aria-label="Steps of the group" className="mt-2 space-y-2 pl-4">
          {children}
        </ul>
      ) : null}
    </div>
  )
}

/** The answered permission of a call's row, for its mark. */
function markOf(
  step: StepDto,
  answered: ReadonlyMap<string, AnsweredStep>,
): AnsweredStep | undefined {
  return step.type === "tool_call" ? permissionOf(step, answered) : undefined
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
