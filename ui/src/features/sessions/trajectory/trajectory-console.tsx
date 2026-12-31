/**
 * The turn console: a session drawn from the daemon's trajectory (trajectory), in
 * the layout and the blocks of the terminal console (sessions-terminals-and-logs,
 * from "Start time on a turn divider" to "Two status rows").
 * From top to bottom, at every width: the header, the transcript, the strip
 * of subagent links, the plan line, the input and two status rows. Only the
 * transcript scrolls.
 *
 * The daemon folds the events: this pane applies its snapshot and its
 * updates (`store.ts`) and folds nothing. A snapshot, the one a reconnect
 * brings included, replaces the state, so no item shows two times.
 *
 * The transcript region holds tabs: the main transcript, and each subagent
 * that a link of the strip or its summary row opened. Each tab is a scroll
 * box with its own scroll (`transcript-box.tsx`), so each keeps its own
 * place. The input always sends to the session. Escape in a subagent tab
 * shows main again.
 *
 * While the agent waits for a login, its methods show above the input
 * (`console/login-card.tsx`).
 *
 * A pending permission draws its picker under its call, and an open question
 * holds its form in its message. One request is live (`live-request.ts`): the
 * oldest pending permission, else the oldest open question, unless a click
 * made another one live. Up, Down, 1 to 9 and Enter answer the live
 * permission from an empty input. While the live request is out of view, a
 * waiting row in status row 1 shows it on a click, and the first answer key
 * only shows it. A click on an option answers through the guards of
 * sessions-terminals-and-logs, "Permission picker under its call": with two or more pending it only
 * picks, and with its call out of view it only shows the call.
 *
 * A scroll near the top loads the older whole turns. The transcript moves
 * only when the reader moves it, or while the view follows the newest
 * output at the end (`transcript-scroll.ts`). A send of a prompt follows the
 * end again, and a stream update of the agent's output marks `New output`
 * under a view that does not follow.
 *
 * Expand opens the console in a modal, and Collapse brings it back. Each
 * mounts a new pane, as a change of tab does, so the pane keeps its view in
 * `console-view-state.ts`: the draft, the refused prompts, the open folds,
 * runs, groups and step details, the reader's place and whether it follows.
 * A pane mounted again loads the older turns back to the oldest one it had
 * loaded, then puts the place back.
 */

import { keepPreviousData, skipToken, useQuery } from "@tanstack/react-query"
import {
  ChevronDownIcon,
  ChevronUpIcon,
  Maximize2Icon,
  Minimize2Icon,
  RotateCcwIcon,
} from "lucide-react"
import {
  type KeyboardEvent,
  useCallback,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
} from "react"
import { toast } from "sonner"

import {
  api,
  type Host,
  hostBaseUrl,
  hostUnreachable,
  LOCAL_HOST,
  type QuestionDto,
  qk,
  type SessionDto,
  type SessionStatus,
  type StepDto,
  type TrajectorySnapshotDto,
  type TrajectoryUpdateDto,
  type TurnDto,
  unwrap,
} from "@/api"
import { IconButton } from "@/components/icon-button"
import { Dialog, DialogContent } from "@/components/ui/dialog"
import { OverlayHeader } from "@/components/ui/overlay-header"
import { copyText } from "@/lib/clipboard"
import { cn, describeError } from "@/lib/format"
import { matchesShortcut } from "@/lib/shortcuts"
import { useBaseUrl } from "@/stores/settings"

import {
  attachmentName,
  type DraftAttachment,
  imagesOf,
  mentionAt,
  NO_IMAGES,
  readImage,
  wireAttachment,
} from "../console/attachments"
import { PromptBox } from "../console/blocks"
import { Composer, type Suggestions, suggest } from "../console/composer"
import { ComposerMenu } from "../console/composer-menu"
import {
  consoleViewKey,
  type FailedSend,
  readViewState,
  updateViewState,
  watchViewState,
} from "../console/console-view-state"
import type { FormDraft } from "../console/form-card"
import { listQuestions } from "../console/form-questions"
import { LoginCard } from "../console/login-card"
import { type QueueActions, QueuedMessages } from "../console/queued-messages"
import {
  elapsedSeconds,
  FailedMessage,
  type History,
  HistoryLine,
  StreamStatusLine,
} from "../console/status"
import { SwitchSessionDialog, useResumeAction } from "../session-actions"
import { isLiveStatus } from "../session-display"
import { TrajectoryFind } from "./find-slot"
import { itemSourceText } from "./item-text"
import { KeysOverlay } from "./keys-overlay"
import { LaneContext, type Lanes } from "./lane-context"
import { LaneTab, laneViewKey } from "./lane-transcript"
import {
  firstPick,
  liveRequest,
  type PermissionStep,
  type RequestKey,
  type Requests,
  RequestsContext,
  requestItem,
} from "./live-request"
import { finishedPlans, openPlan, type Plan, PlanLine, planFoldId } from "./plan"
import { caretRows, typedPrompts } from "./prompt-history"
import { runSteps } from "./run-order"
import { segmentsOf } from "./run-summary"
import { settingsOf } from "./session-settings"
import { ConsoleSubtitle, TrajectoryStatus } from "./status-slot"
import { groupSteps } from "./step-groups"
import {
  addStepPage,
  applySnapshot,
  applyUpdate,
  contentText,
  dequeuePrompt,
  emptyTrajectory,
  foldSteps,
  openQuestions,
  pendingPermissions,
  prependTurns,
  queuePrompt,
  type StepPage,
  setQueued,
  shownTurns,
  type TrajectoryState,
} from "./store"
import { runningSubagents, SubagentStrip, stripSubagents } from "./subagent-strip"
import {
  type ConsoleStreamStatus,
  TrajectoryStream,
  trajectoryStreamUrl,
} from "./trajectory-stream"
import { TranscriptBox } from "./transcript-box"
import { TranscriptScroll } from "./transcript-scroll"
import { type PageLoad, TurnView } from "./turn-view"
import { useTranscriptCursor } from "./use-transcript-cursor"

/** Numbers the sends of every console, so a refused send never shares an id with a new one. */
let sendCount = 0

/** How far a prompt can sit from where a jump puts it and still be the prompt the view is on. */
const JUMP_SLACK_PX = 2

/** Whether a target is in the transcript zone: its box, or the head of one of its items. */
function inTranscript(target: Element): boolean {
  if (target.getAttribute("role") === "log") return true
  return target.matches("[aria-expanded]") && target.closest('[role="log"]') !== null
}

/** The options of a question: the rows of its form and its field, or its numbered choices. */
const QUESTION_OPTIONS = '[data-choice], input, ol[aria-label="Choices"] > li'

/** From the first option of a question to its last, or the whole of `item` with none. */
function optionsRect(item: Element): DOMRect {
  const options = item.querySelectorAll(QUESTION_OPTIONS)
  const first = (options[0] ?? item).getBoundingClientRect()
  const last = (options[options.length - 1] ?? item).getBoundingClientRect()
  return new DOMRect(first.left, first.top, first.width, last.bottom - first.top)
}

/** True where `shown` pixels of options `height` tall put a question in a box `view` tall in view. */
function optionsShow(shown: number, height: number, view: number): boolean {
  return shown >= Math.min(height, view) / 2 - 1
}

/**
 * Where a reveal of a question starts, under the top of its message: at the
 * top, or at its first option where the top would leave the options out of view.
 */
function intoOptions(item: Element, view: number): number {
  const options = optionsRect(item)
  const start = options.top - item.getBoundingClientRect().top
  const shown = Math.min(options.height, view - start)
  return optionsShow(shown, options.height, view) ? 0 : start
}

const IDLE: PageLoad = { state: "idle" }

/** ⌘Enter or Ctrl+Enter sends the draft now. */
const SEND_NOW_SHORTCUT = { key: "Enter" }

const NO_PLANS: readonly Plan[] = []

const NO_STEPS: Readonly<Record<string, StepDto>> = {}

type SubagentStep = Extract<StepDto, { type: "subagent" }>

type ConsoleProps = {
  /** The host the session runs on: its stream and every post go there. */
  host: Host
  sessionId: string
  status: SessionStatus
  /** Hand the input the keyboard as soon as it is on screen. */
  autoFocus?: boolean
  /** Told each time the trajectory's session state changes: the panel's facts read it. */
  onSessionState?: (session: TrajectorySnapshotDto["session"]) => void
  className?: string
  /** The session, for the menu's Switch; without it the menu offers none. */
  session?: SessionDto
  /** False where the session's goal is cancelled and a switch has nowhere to go. */
  canSwitch?: boolean
  onResumed?: (session: SessionDto) => void
  onSwitched?: (session: SessionDto) => void
}

/** The turn console in its panel, or expanded into a modal; each is a pane of its own. */
export function TrajectoryConsole({ autoFocus, className, ...props }: ConsoleProps) {
  const [expanded, setExpanded] = useState(false)
  if (expanded)
    return (
      <Dialog open onOpenChange={(open) => open || setExpanded(false)}>
        <DialogContent className="h-[calc(100dvh-2rem)] w-[calc(100vw-2rem)] max-w-[calc(100vw-2rem)] p-0 sm:max-w-[calc(100vw-2rem)]">
          <OverlayHeader hidden title="Session console" />
          <TrajectoryPane
            {...props}
            autoFocus
            className="h-full"
            onCollapse={() => setExpanded(false)}
          />
        </DialogContent>
      </Dialog>
    )
  return (
    <TrajectoryPane
      {...props}
      autoFocus={autoFocus}
      className={className}
      onExpand={() => setExpanded(true)}
    />
  )
}

/**
 * Open folds from the kept fold preferences: a fold is open where it is kept
 * unfolded, and closed where it is kept folded. A fold with no preference is
 * not in the record, so its block decides.
 */
function openFolds(blockFolds: Record<string, boolean>): Record<string, boolean> {
  return Object.fromEntries(Object.entries(blockFolds).map(([id, folded]) => [id, !folded]))
}

function TrajectoryPane({
  host,
  sessionId,
  status,
  autoFocus,
  onSessionState,
  className,
  session,
  canSwitch = true,
  onResumed,
  onSwitched,
  onExpand,
  onCollapse,
}: ConsoleProps & { onExpand?: () => void; onCollapse?: () => void }) {
  // Read again when either address moves: the settings base URL for `local`,
  // the hosts list for a named host.
  useBaseUrl()
  useQuery({ queryKey: qk.hosts.list(), queryFn: skipToken })
  const baseUrl = hostBaseUrl(host)
  const unreachable = hostUnreachable(host)

  const [state, setState] = useState<TrajectoryState>(emptyTrajectory)
  const latest = useRef(state)
  latest.current = state
  const [streamStatus, setStreamStatus] = useState<ConsoleStreamStatus>("connecting")
  const [streamError, setStreamError] = useState<string | null>(null)
  const [questions, setQuestions] = useState<QuestionDto[]>([])
  /** Every question any read listed, by id: its form stays in the transcript once it closes. */
  const [forms, setForms] = useState<Readonly<Record<string, QuestionDto>>>({})
  const [open, setOpen] = useState<Record<string, boolean>>({})
  const [loads, setLoads] = useState<Record<string, PageLoad>>({})
  const [history, setHistory] = useState<History>({ state: "idle" })
  const key = consoleViewKey(host, baseUrl ?? "", sessionId)
  const keyRef = useRef(key)
  keyRef.current = key
  const [draft, setDraft] = useState(() => readViewState(key).draft)
  const [cursor, setCursor] = useState(0)
  const [suggested, setSuggested] = useState(0)
  const [dismissed, setDismissed] = useState(false)
  const [failed, setFailed] = useState<FailedSend[]>(() => readViewState(key).failed)
  const [attachments, setAttachments] = useState(() => readViewState(key).attachments)
  const [refusal, setRefusal] = useState(() => readViewState(key).refusal)
  // Another daemon or session in the same pane brings its own retained composer.
  const [loadedKey, setLoadedKey] = useState(key)
  if (loadedKey !== key) {
    setLoadedKey(key)
    const kept = readViewState(key)
    setDraft(kept.draft)
    setFailed(kept.failed)
    setAttachments(kept.attachments)
    setRefusal(kept.refusal)
  }
  // A send that fails after this pane replaced another lands in the retained
  // state, and this pane follows it.
  // So does an answer on its way, and each permission the session showed.
  useEffect(() => {
    const read = () => {
      const kept = readViewState(key)
      setFailed(kept.failed)
      // A refused input comes back to the draft, maybe from a pane now gone.
      setDraft(kept.draft)
      setAttachments(kept.attachments)
      setRefusal(kept.refusal)
      setAnswering(kept.answering ?? null)
      setSeen(kept.permissions ?? NO_STEPS)
    }
    read()
    return watchViewState(key, read)
  }, [key])
  /** The draft of each question's form, by question id. */
  const drafts = useRef(new Map<string, FormDraft>())
  /** The permission whose Enter was refused, because the box cannot show its call with its pick. */
  const [blocked, setBlocked] = useState<string | null>(null)
  /** The pick of each pending permission, by step id; a new one starts on `firstPick`. */
  const [picks, setPicks] = useState<Readonly<Record<string, number>>>({})
  /**
   * The answer on its way: the permission it answers and the option. It holds
   * every other answer back until that permission closes or the post fails:
   * the daemon has one receiver, so a second post would answer something else.
   */
  const [answering, setAnswering] = useState<{ permission: string; option: string } | null>(
    () => readViewState(key).answering ?? null,
  )
  /** Each permission step the session showed, by id: a subagent's call finds its answer here. */
  const [seen, setSeen] = useState<Readonly<Record<string, StepDto>>>(
    () => readViewState(key).permissions ?? NO_STEPS,
  )
  /** The request a click made live, while it is open. */
  const [chosen, setChosen] = useState<RequestKey>()
  /** The subagents opened as tabs, and the one that shows: none for main. */
  const [lanes, setLanes] = useState<SubagentStep[]>([])
  const [tab, setTab] = useState<string | null>(null)
  const tabRef = useRef(tab)
  tabRef.current = tab
  /** The live request is out of view of the tab that shows. */
  const [away, setAway] = useState(false)
  /** The plus menu: closed, open, or open on the mode and the options. */
  const [menuOpen, setMenuOpen] = useState<boolean | "settings">(false)
  const [keysOpen, setKeysOpen] = useState(false)
  /** Where the box stands in the prompt history, and the draft that Down brings back. */
  const historyAt = useRef<number | null>(null)
  const stash = useRef("")
  const [switchOpen, setSwitchOpen] = useState(false)
  const [now, setNow] = useState(Date.now)
  const root = useRef<HTMLDivElement>(null)
  const field = useRef<HTMLTextAreaElement>(null)
  const caret = useRef<number | null>(null)
  /** The oldest turn a pane mounted again loads back to, so its kept place is drawn. */
  const loadBack = useRef<string | null>(null)
  const scrollRef = useRef<TranscriptScroll | null>(null)
  if (!scrollRef.current) {
    // Read before the first drawing, which would else follow and keep that.
    scrollRef.current = new TranscriptScroll(key)
    loadBack.current = keptOldest(readViewState(key))
  }
  const scroll = scrollRef.current
  const collapseButton = useRef<HTMLButtonElement>(null)
  /** Bumped by each snapshot, so a page asked for before it is dropped. */
  const generation = useRef(0)
  const loadingOlder = useRef(false)
  const questionReads = useRef(0)
  /** Why the last read of the open questions failed; none once one succeeds. */
  const [questionsError, setQuestionsError] = useState<string | null>(null)
  /** The questions a read was asked for, so each new one is read once. */
  const asked = useRef(new Set<string>())

  // A failed read says so with a Retry, and the next new question reads again.
  const readQuestions = useCallback(() => {
    const read = ++questionReads.current
    listQuestions(host, sessionId).then(
      (listed) => {
        if (read !== questionReads.current) return
        setQuestions(listed)
        if (listed.length > 0)
          setForms((kept) => ({
            ...kept,
            ...Object.fromEntries(listed.map((one) => [one.id, one])),
          }))
        setQuestionsError(null)
      },
      (error) => {
        if (read !== questionReads.current) return
        asked.current.clear()
        setQuestionsError(describeError(error))
      },
    )
  }, [host, sessionId])

  useEffect(() => {
    setState(emptyTrajectory())
    // The view this session's console kept: its folds and the reader's place.
    const kept = readViewState(consoleViewKey(host, baseUrl ?? "", sessionId))
    setOpen(openFolds(kept.blockFolds))
    scroll.setKey(consoleViewKey(host, baseUrl ?? "", sessionId))
    loadBack.current = keptOldest(kept)
    setLoads({})
    setQuestions([])
    setForms({})
    setQuestionsError(null)
    asked.current.clear()
    setHistory({ state: "idle" })
    setLanes([])
    setTab(null)
    setChosen(undefined)
    setPicks({})
    drafts.current.clear()
    generation.current += 1
    if (baseUrl === null) {
      setStreamStatus("reconnecting")
      setStreamError(unreachable)
      return
    }
    const stream = new TrajectoryStream(trajectoryStreamUrl(baseUrl, sessionId), {
      onSnapshot: (snapshot) => {
        generation.current += 1
        loadingOlder.current = false
        setHistory({ state: "idle" })
        setLoads({})
        setState((current) => applySnapshot(current, snapshot))
        readQuestions()
      },
      onUpdate: (update) => {
        // The agent's output marks `New output` in the tab of its lane.
        for (const lane of outputLanes(update, latest.current.children))
          (lane === "main" ? scroll : laneScrolls.current.get(lane))?.noteOutput()
        setState((current) => applyUpdate(current, update))
      },
      onStatus: (next, error) => {
        setStreamStatus(next)
        setStreamError(error ?? null)
      },
    })
    stream.start()
    return () => {
      questionReads.current += 1
      stream.stop()
    }
  }, [host, baseUrl, unreachable, sessionId, readQuestions, scroll])

  // A question the stream brings that the last read did not list is read again.
  const unlisted = state.turns.some((turn) =>
    turn.attention.some(
      (step) =>
        step.type === "question" &&
        step.state === "open" &&
        !questions.some((one) => one.id === step.request_id),
    ),
  )
  useEffect(() => {
    if (!unlisted) return
    const ids = state.turns.flatMap((turn) =>
      turn.attention.flatMap((step) =>
        step.type === "question" && step.state === "open" ? [step.request_id] : [],
      ),
    )
    const fresh = ids.filter((id) => !asked.current.has(id))
    if (fresh.length === 0) return
    for (const id of fresh) asked.current.add(id)
    readQuestions()
  }, [unlisted, state.turns, readQuestions])

  // biome-ignore lint/correctness/useExhaustiveDependencies: the focus request is read once, on arrival
  useEffect(() => {
    if (autoFocus) field.current?.focus()
  }, [])

  const live = isLiveStatus(status)
  const sessionState = state.session
  const settings = live && sessionState ? settingsOf(sessionState) : []
  const queued = sessionState?.queued ?? []
  useEffect(() => {
    if (sessionState) onSessionState?.(sessionState)
  }, [sessionState, onSessionState])
  // Once a snapshot came, a turn runs only where the trajectory names it.
  const running = sessionState
    ? (sessionState.running_turn_id ?? null) !== null
    : status === "running"
  const runningTurn = state.turns.find((turn) => turn.state === "running")
  const startedAt = running ? runningTurn?.started_at : undefined
  // What a send now does to the running turn; between turns there is no send now.
  const sendNow = live && running ? sessionState?.send_now : undefined

  // The clock of the running turn counts on, once a second.
  useEffect(() => {
    if (startedAt === undefined) return
    setNow(Date.now())
    const timer = setInterval(() => setNow(Date.now()), 1000)
    return () => clearInterval(timer)
  }, [startedAt])

  const permissions = live ? pendingPermissions(state) : []
  const questionSteps = openQuestions(state)
  const liveKey = liveRequest(chosen, permissions, questionSteps)
  const livePermission =
    liveKey?.kind === "permission" ? permissions.find((one) => one.id === liveKey.id) : undefined
  const pickOf = (step: PermissionStep) => picks[step.id] ?? firstPick(step.options)
  const pick = livePermission ? pickOf(livePermission) : -1
  // An answer on its way holds until its permission closes, whatever is live.
  // It ends once a snapshot came and no longer lists its permission as pending.
  const answered =
    answering !== null &&
    sessionState !== undefined &&
    !permissions.some((one) => one.id === answering.permission)
  useEffect(() => {
    if (answered) updateViewState(keyRef.current, { answering: null })
  }, [answered])

  // Each permission the session shows is kept, at its newest version: the
  // stream's over a page read, and one with its answer over one without, as a
  // page that answers late can hold a permission from before its answer.
  useEffect(() => {
    const kept = readViewState(keyRef.current).permissions ?? NO_STEPS
    const next: Record<string, StepDto> = { ...kept }
    let changed = false
    const take = (step: StepDto) => {
      if (step.type !== "permission") return
      const held = next[step.id]
      if (held === step) return
      if (held?.type === "permission" && held.answer && !step.answer) return
      next[step.id] = step
      changed = true
    }
    for (const turn of state.turns) for (const step of state.pages[turn.id]?.steps ?? []) take(step)
    for (const turn of state.turns)
      for (const step of [...turn.steps, ...turn.attention]) take(step)
    if (changed) updateViewState(keyRef.current, { permissions: next })
  }, [state.turns, state.pages])

  const commands = (sessionState?.commands ?? []).map((command) => ({
    name: command.name,
    description: command.description,
    hint: command.hint ?? undefined,
  }))
  const offers = live && !livePermission && !dismissed
  const matching = offers ? suggest(commands, draft, cursor) : undefined
  const mention = offers && !matching ? mentionAt(draft, cursor) : undefined
  const files = useQuery({
    queryKey: qk.sessions.files(host, sessionId, mention?.query ?? ""),
    queryFn: ({ signal }) =>
      unwrap(
        api(host).GET("/v1/sessions/{id}/console/files", {
          params: { path: { id: sessionId }, query: { query: mention?.query ?? "" } },
          signal,
        }),
      ),
    enabled: mention !== undefined,
    placeholderData: keepPreviousData,
    retry: false,
  })
  // Until the paths of this query arrive, the ones shown are of an older one.
  const reading = files.isPending || files.isPlaceholderData
  const suggestions: Suggestions | undefined = matching
    ? {
        label: "Slash commands",
        empty: "no matching command",
        items: matching.map((command) => ({
          key: command.name,
          title: `/${command.name}`,
          description: command.description,
          hint: command.hint,
          pick: () => complete(command.name),
        })),
      }
    : mention
      ? {
          label: "Files",
          empty: files.isError
            ? `could not list the files: ${describeError(files.error)}`
            : reading
              ? "searching…"
              : "no matching file",
          waiting: reading,
          items: (files.data?.paths ?? []).map((path) => ({
            key: path,
            title: path,
            pick: () => pickPath(path),
          })),
        }
      : undefined
  const pickedSuggestion = Math.min(suggested, Math.max((suggestions?.items.length ?? 1) - 1, 0))

  const loadOlder = useCallback(async () => {
    // The page starts at the history read whole, not at an older turn the
    // stream brought: the turns between them are still to read.
    const oldest = latest.current.cursor
    if (loadingOlder.current || !latest.current.hasOlder || oldest === undefined) return
    const mine = generation.current
    loadingOlder.current = true
    setHistory({ state: "loading" })
    try {
      const page = await unwrap(
        api(host).GET("/v1/sessions/{id}/trajectory", {
          params: { path: { id: sessionId }, query: { before: oldest } },
        }),
      )
      if (generation.current !== mine) return
      loadingOlder.current = false
      setState((current) => prependTurns(current, page))
      const reached = page.turns[0]?.id
      const kept = readViewState(keyRef.current).oldest
      if (reached !== undefined && (kept === undefined || reached < kept))
        updateViewState(keyRef.current, { oldest: reached })
      setHistory(page.has_older ? { state: "idle" } : { state: "start" })
    } catch (error) {
      if (generation.current !== mine) return
      loadingOlder.current = false
      setHistory({ state: "error", message: describeError(error) })
    }
  }, [host, sessionId])

  // A page of older turns loads when the reader's scroll comes within one
  // view height of the top, and while the turns do not fill the view (desktop-app,
  // "Pages of older turns"). A box with no height is not on screen, and tells nothing.
  const historyState = useRef(history.state)
  historyState.current = history.state
  useEffect(() => {
    scroll.onTop = () => {
      const now = latest.current
      if (historyState.current === "idle" && now.hasOlder && now.cursor !== undefined)
        void loadOlder()
    }
    return () => {
      scroll.onTop = null
    }
  }, [scroll, loadOlder])

  // A pane mounted again loads back to the oldest turn it had loaded, so the
  // block that held the reader's place is drawn again (desktop-app,
  // "Older turns in a pane mounted again").
  useEffect(() => {
    const oldest = loadBack.current
    if (oldest === null || !state.session) return
    const loadedBack = !state.hasOlder || (state.cursor !== undefined && state.cursor <= oldest)
    if (loadedBack || history.state === "error") loadBack.current = null
    else if (history.state === "idle") void loadOlder()
  })

  /** Load a page of a turn's steps: its last ones, or with `before` the ones older than that step. */
  const readSteps = useCallback(
    async (turnId: string, query: { before?: string; limit?: number }) => {
      const page = await unwrap(
        api(host).GET("/v1/sessions/{id}/trajectory/turns/{turn_id}/steps", {
          params: { path: { id: sessionId, turn_id: turnId }, query },
        }),
      )
      if (!Array.isArray(page?.steps)) throw new Error("the daemon sent no steps")
      return page
    },
    [host, sessionId],
  )

  // Restore the fold pages the reader had loaded: down to the earliest one it kept.
  const loadSteps = useCallback(
    async function load(turnId: string, kind: "restore" | "earlier" = "restore", before?: string) {
      const mine = generation.current
      const key = keyRef.current
      const target = readViewState(key).turnEarlier?.[turnId]
      setLoads((current) => ({ ...current, [turnId]: { state: "loading" } }))
      try {
        while (true) {
          const page = await readSteps(turnId, { before })
          if (generation.current !== mine) return
          const cursor = before
          setState((current) => addStepPage(current, turnId, page, cursor))
          if (kind === "earlier") {
            const kept = readViewState(key).turnEarlier
            updateViewState(key, { turnEarlier: { ...kept, [turnId]: page.earlier_steps } })
            break
          }
          const first = page.steps[0]?.id
          if (!page.earlier_steps || !first || first === cursor) break
          if (target === undefined || page.earlier_steps <= target) break
          before = first
        }
        setLoads((current) => ({ ...current, [turnId]: IDLE }))
      } catch (error) {
        if (generation.current !== mine) return
        setLoads((current) => ({
          ...current,
          [turnId]: {
            state: "error",
            message: describeError(error),
            retry: () => void load(turnId, kind, before),
          },
        }))
      }
    },
    [readSteps],
  )

  // An open fold reads its steps, and reads them again when a snapshot dropped its page.
  useEffect(() => {
    for (const turn of state.turns) {
      if (state.pages[turn.id] || (loads[turn.id] ?? IDLE).state !== "idle") continue
      if (open[turn.id]) void loadSteps(turn.id)
    }
  }, [state, open, loads, loadSteps])

  /**
   * Open or close a fold, a turn's, a run's or a plan's, and keep it for this
   * session. `shown` is whether the block shows it open now, where its block
   * opens it by default.
   */
  const toggleFold = useCallback((id: string, shown?: boolean) => {
    setOpen((current) => {
      const opened = !(shown ?? current[id] === true)
      const kept = readViewState(keyRef.current).blockFolds
      updateViewState(keyRef.current, { blockFolds: { ...kept, [id]: !opened } })
      return { ...current, [id]: opened }
    })
  }, [])

  /**
   * Show a tab, main (`null`) or a subagent's, then do `then` once its box is
   * shown and its place is back.
   */
  const showTab = useCallback((tab: string | null, then: () => void) => {
    if (tabRef.current === tab) {
      then()
      return
    }
    setTab(tab)
    if (typeof requestAnimationFrame === "function") requestAnimationFrame(() => then())
    else setTimeout(then)
  }, [])
  const showMain = useCallback((then: () => void) => showTab(null, then), [showTab])

  /** The scroll of each subagent tab, by subagent id. */
  const laneScrolls = useRef(new Map<string, TranscriptScroll>())
  const laneScroll = useCallback((subagentId: string) => {
    let found = laneScrolls.current.get(subagentId)
    if (!found) {
      found = new TranscriptScroll(laneViewKey(keyRef.current, subagentId))
      laneScrolls.current.set(subagentId, found)
    }
    return found
  }, [])

  const [laneData, setLaneData] = useState<{
    turns: TurnDto[]
    pages: Record<string, StepPage>
  } | null>(null)
  const onLaneLoaded = useCallback(
    (turns: TurnDto[], pages: Record<string, StepPage>) => setLaneData({ turns, pages }),
    [],
  )
  const laneReveal = useRef<((id: string, detail?: boolean) => void) | null>(null)
  /** The permission whose call, in a lane, is to show once the lane has loaded: its run opens then. */
  const laneOpen = useRef<PermissionStep | null>(null)
  // biome-ignore lint/correctness/useExhaustiveDependencies: the lane's data is the trigger
  useEffect(() => {
    const asked = laneOpen.current
    const call = asked && callOfPermission(asked)
    if (!call || !laneReveal.current) return
    laneReveal.current(call.id, false)
    laneOpen.current = null
  }, [laneData])
  useEffect(() => {
    if (tab === null) setLaneData(null)
  }, [tab])

  const laneDataRef = useRef(laneData)
  laneDataRef.current = laneData
  /** The scroll of the tab that shows. */
  const shownScroll = useCallback(
    () => (tabRef.current === null ? scroll : laneScroll(tabRef.current)),
    [scroll, laneScroll],
  )
  const textOf = useCallback((itemKey: string) => {
    const lane = tabRef.current === null ? null : laneDataRef.current
    return itemSourceText(
      itemKey,
      lane?.turns ?? latest.current.turns,
      lane?.pages ?? latest.current.pages,
    )
  }, [])
  // The cursor of the transcript zone: a request it lands on becomes live
  // (sessions-terminals-and-logs, "Permission picker under its call").
  const items = useTranscriptCursor({
    root,
    tab,
    scroll: shownScroll,
    textOf,
    onCursor: (itemKey) => {
      const at = itemKey.indexOf(":")
      const kind = itemKey.slice(0, at)
      if (kind === "permission" || kind === "question")
        setChosen({ kind, id: itemKey.slice(at + 1) })
    },
  })

  /** Show the previous or the next prompt of the tab that shows, from where the view is. */
  const jumpPrompt = useCallback(
    (next: boolean) => {
      const log = root.current?.querySelector<HTMLElement>('[role="log"][data-active]')
      if (!log) return
      const top = log.getBoundingClientRect().top
      const landing = shownScroll().landing()
      let target: string | undefined
      for (const prompt of log.querySelectorAll<HTMLElement>('[data-item^="prompt:"]')) {
        const at = prompt.getBoundingClientRect().top - top
        if (next) {
          if (at > landing + JUMP_SLACK_PX) {
            target = prompt.dataset.item
            break
          }
        } else if (at < landing - JUMP_SLACK_PX) target = prompt.dataset.item
      }
      if (target) shownScroll().reveal(`data-item=${target}`)
    },
    [shownScroll],
  )

  /**
   * Open the turn and the run that hold a step of main, so the step is drawn:
   * the reader asked to see it. `detail` opens its detail too. Returns the turn.
   */
  const openFoldsOf = useCallback((id: string, detail: boolean) => {
    const state = latest.current
    const turn = state.turns.find(
      (turn) =>
        id.startsWith(`${turn.id}:`) ||
        [
          ...foldSteps(turn, state.pages[turn.id]).steps,
          ...turn.shown,
          ...turn.attention,
          ...turn.notices,
        ].some((step) => step.id === id),
    )
    if (!turn) return undefined
    const key = keyRef.current
    const kept = readViewState(key)
    const blocks = { ...kept.blockFolds, [turn.id]: false }
    const rows = { ...kept.rowFolds }
    const steps = foldSteps(turn, state.pages[turn.id]).steps
    // A turn with no segments splits its steps as the transcript draws it.
    const segments = turn.segments.length
      ? turn.segments
      : segmentsOf(
          steps.filter((step) => step.type !== "permission" || step.state !== "pending"),
          turn.state === "running",
        )
    for (const segment of segments) {
      if (
        segment.type === "run" &&
        runSteps(steps, segment, segments).some((step) => step.id === id)
      )
        blocks[segment.id] = false
    }
    for (const entry of groupSteps(steps)) {
      if (entry.type === "group" && entry.steps.some((step) => step.id === id))
        rows[`group:${entry.steps[0]?.id}`] = true
    }
    if (detail) rows[`step:${id}`] = true
    updateViewState(key, { blockFolds: blocks, rowFolds: rows })
    setOpen(openFolds(blocks))
    return turn
  }, [])

  const revealMatch = useCallback(
    (id: string) => {
      const laneId = tabRef.current
      if (laneId !== null) {
        laneReveal.current?.(id)
        requestAnimationFrame(() =>
          laneScroll(laneId).reveal(
            laneData?.turns.some((turn) => id.startsWith(`${turn.id}:`))
              ? `data-turn-id=${id.slice(0, id.indexOf(":"))}`
              : `data-step-id=${id}`,
          ),
        )
        return
      }
      const turn = openFoldsOf(id, true)
      if (!turn) return
      // The match shows once its folds open and their rows load.
      showMain(() =>
        scroll.reveal(
          id.startsWith(`${turn.id}:`) ? `data-turn-id=${turn.id}` : `data-step-id=${id}`,
          {
            shown: (node) => {
              for (const old of root.current?.querySelectorAll("[data-find-match]") ?? []) {
                old.removeAttribute("data-find-match")
                old.classList.remove("ring-2", "ring-ring")
              }
              node.setAttribute("data-find-match", "true")
              node.classList.add("ring-2", "ring-ring")
            },
          },
        ),
      )
    },
    [scroll, showMain, laneScroll, laneData, openFoldsOf],
  )

  const earlierSteps = useCallback(
    (turnId: string, before?: string) => {
      // The page before the first row shown, which may be a live step older
      // than the page loaded.
      const page = latest.current.pages[turnId]
      const first = page?.steps[0]
      void loadSteps(turnId, "earlier", first?.id ?? before)
    },
    [loadSteps],
  )

  const post = useCallback(
    (text: string, now = false, attached: readonly DraftAttachment[] = []) =>
      unwrap(
        api(host).POST("/v1/sessions/{id}/console/input", {
          params: { path: { id: sessionId } },
          body: {
            text,
            ...(now ? { delivery: "now" as const } : {}),
            ...(attached.length > 0 ? { attachments: attached.map(wireAttachment) } : {}),
          },
        }),
      ),
    [host, sessionId],
  )

  function edit(text: string, at: number) {
    setDraft(text)
    updateViewState(keyRef.current, { draft: text })
    setCursor(at)
    setSuggested(0)
    setDismissed(false)
  }

  /** Put `text` in the composer with the caret at `at`, and hand it the keyboard. */
  function fill(text: string, at: number) {
    edit(text, at)
    caret.current = at
    field.current?.focus()
  }

  // The caret goes where the last insertion put it, once the new text is drawn.
  // biome-ignore lint/correctness/useExhaustiveDependencies: the draft is what moves the caret
  useLayoutEffect(() => {
    const el = field.current
    if (el && caret.current !== null) {
      el.setSelectionRange(caret.current, caret.current)
      caret.current = null
    }
  }, [draft])

  /** Add to the draft of the console `owner`, shown or not. A path goes in once. */
  function attach(owner: string, added: DraftAttachment[]) {
    const held = readViewState(owner).attachments
    const fresh = added.filter((one) => !held.some((other) => other.id === one.id))
    updateViewState(owner, { attachments: [...held, ...fresh] })
  }

  function refuse(reason: string) {
    updateViewState(keyRef.current, { refusal: reason })
  }

  /** Attach the images of dropped or chosen files, and say why no other file attaches. */
  function addFiles(files: File[]) {
    if (!live) return
    // Where no image attaches, the reason says that, and not what attaches here.
    if (!sessionState?.prompt_capabilities.image) return refuse(NO_IMAGES)
    const images = imagesOf(files)
    addImages(images)
    if (images.length < files.length) refuse("Only images attach here. Type @ to attach a file.")
  }

  /** Attach images, where the agent takes them. */
  function addImages(images: File[]) {
    if (!live || images.length === 0) return
    if (!sessionState?.prompt_capabilities.image) return refuse(NO_IMAGES)
    const owner = keyRef.current
    updateViewState(owner, { refusal: null })
    Promise.all(images.map(readImage)).then(
      (read) => attach(owner, read),
      (error) => updateViewState(owner, { refusal: describeError(error) }),
    )
  }

  function removeAttachment(id: string) {
    const owner = keyRef.current
    const kept = readViewState(owner).attachments.filter((one) => one.id !== id)
    updateViewState(owner, { attachments: kept, refusal: null })
    field.current?.focus()
  }

  /** Complete the `@word` at the cursor to `path`, and attach that path. */
  function pickPath(path: string) {
    if (!mention) return
    const after = draft.slice(cursor)
    const end = after.search(/\s/)
    const rest = end === -1 ? "" : after.slice(end)
    const head = `${draft.slice(0, mention.start)}@${path}`
    const gap = /^\s/.test(rest) ? "" : " "
    fill(`${head}${gap}${rest}`, head.length + (gap === " " || rest.startsWith(" ") ? 1 : 0))
    updateViewState(keyRef.current, { refusal: null })
    attach(keyRef.current, [{ id: `file:${path}`, type: "file", path }])
  }

  /**
   * Send one prompt: it shows queued until a turn holds it. A refusal keeps it:
   * with attachments it goes back to the composer, else it stays in the console.
   */
  function dispatch(text: string, now = false, attached: DraftAttachment[] = []) {
    sendCount += 1
    const id = `queued:${sendCount}`
    setState((current) => queuePrompt(current, text, id, now, attached.map(attachmentName)))
    // The prompt shows at the end of main, and the tab that shows goes to its end too.
    scroll.follow("send")
    if (tabRef.current !== null) laneScroll(tabRef.current).follow("send")
    // A failure can land after the pane is gone: it goes to the retained state.
    const owner = keyRef.current
    post(text, now, attached).catch((error) => {
      setState((current) => dequeuePrompt(current, id, text))
      const message = `Could not send the prompt: ${describeError(error)}`
      if (attached.length === 0) {
        changeFailed(owner, (now) => [...now, { id, text, message }])
        return
      }
      // In front of any newer draft, as Edit of a refused message puts it.
      const newer = readViewState(owner)
      updateViewState(owner, {
        draft: [text, newer.draft].filter((one) => one.length > 0).join("\n"),
        attachments: [
          ...attached,
          ...newer.attachments.filter((one) => !attached.some((other) => other.id === one.id)),
        ],
        refusal: message,
      })
    })
  }

  /** Change the refused sends of the console `owner`, shown or not. */
  function changeFailed(owner: string, change: (now: FailedSend[]) => FailedSend[]) {
    updateViewState(owner, { failed: change(readViewState(owner).failed) })
  }

  /**
   * True where a permission waits: the daemon takes any text sent then as the
   * answer of the permission (text that names no option cancels it), so no
   * text is sent past the guards of sessions-terminals-and-logs,
   * "Permission picker under its call". It says so, and the text stays.
   */
  function heldForPermission(): boolean {
    if (permissions.length === 0) return false
    toast.error("A permission waits for an answer", {
      description: "Answer it in the transcript first: text sent now would answer it.",
    })
    return true
  }

  /** Send the draft; `asked` asks for it now, where a turn runs. */
  function send(asked = false) {
    const text = draft
    if (!live) return
    const blank = text.trim().length === 0
    if (blank && attachments.length === 0) {
      // Sent now from an empty box, the first queued message goes. A request
      // that waits keeps its answer.
      const first = queued[0]
      if (asked && first && !livePermission && questionSteps.length === 0) {
        queueActions.send(first.id)
      }
      return
    }
    if (heldForPermission()) return
    historyAt.current = null
    edit("", 0)
    updateViewState(keyRef.current, { attachments: [], refusal: null })
    dispatch(blank ? "" : text, asked && sendNow !== undefined, attachments)
    field.current?.focus()
  }

  /** Say why a change to the queue was refused, and read the queue again. */
  function refusedChange(error: unknown) {
    toast.error("Could not change the queue", { description: describeError(error) })
    unwrap(
      api(host).GET("/v1/sessions/{id}/trajectory", {
        params: { path: { id: sessionId }, query: { limit: 1 } },
      }),
    )
      .then((page) => setState((current) => setQueued(current, page.session.queued)))
      .catch(() => undefined)
  }

  function removeQueued(id: string) {
    return unwrap(
      api(host).DELETE("/v1/sessions/{id}/console/queue/{message_id}", {
        params: { path: { id: sessionId, message_id: id } },
      }),
    )
  }

  const queueActions: QueueActions = {
    send: (id) => {
      unwrap(
        api(host).POST("/v1/sessions/{id}/console/queue/{message_id}/send", {
          params: { path: { id: sessionId, message_id: id } },
        }),
      ).catch(refusedChange)
      field.current?.focus()
    },
    // The message leaves the queue before its text comes back to the box.
    edit: (id) => {
      removeQueued(id).then((message) => {
        const newer = field.current?.value ?? ""
        fill(newer.length === 0 ? message.text : `${message.text}\n${newer}`, message.text.length)
      }, refusedChange)
    },
    remove: (id) => {
      removeQueued(id).catch(refusedChange)
      field.current?.focus()
    },
    move: (id, position) => {
      unwrap(
        api(host).POST("/v1/sessions/{id}/console/queue/{message_id}/move", {
          params: { path: { id: sessionId, message_id: id } },
          body: { position },
        }),
      ).catch(refusedChange)
    },
  }

  function retry(one: FailedSend) {
    if (heldForPermission()) return
    changeFailed(keyRef.current, (now) => now.filter((other) => other.id !== one.id))
    dispatch(one.text)
  }

  /** Take a refused prompt back into the composer, in front of any newer draft. */
  function editFailed(one: FailedSend) {
    changeFailed(keyRef.current, (now) => now.filter((other) => other.id !== one.id))
    fill(draft.length === 0 ? one.text : `${one.text}\n${draft}`, one.text.length)
  }

  /** The text with the command's first word completed to `name`, the rest kept. */
  function complete(name: string) {
    const end = draft.search(/\s/)
    const rest = end === -1 ? "" : draft.slice(end)
    const head = `/${name}`
    if (rest === "") fill(`${head} `, head.length + 1)
    else fill(`${head}${rest}`, head.length + (rest.startsWith(" ") ? 1 : 0))
  }

  function insertCommand(name: string) {
    const head = `/${name} `
    fill(`${head}${draft}`, head.length)
  }

  const cancel = useCallback(() => {
    unwrap(
      api(host).POST("/v1/sessions/{id}/console/cancel", { params: { path: { id: sessionId } } }),
    ).catch((error) =>
      toast.error("Could not cancel the turn", { description: describeError(error) }),
    )
  }, [host, sessionId])

  /** Choose the mode (`optionId` null) or a config option; the session state says how it ends. */
  function chooseSetting(optionId: string | null, value: string) {
    unwrap(
      api(host).POST("/v1/sessions/{id}/config", {
        params: { path: { id: sessionId } },
        body: { option_id: optionId, value },
      }),
    ).catch((error) =>
      toast.error("Could not change the session", { description: describeError(error) }),
    )
  }

  function answer(permission: string, optionId: string) {
    // Kept with the session, so a pane mounted again holds it too.
    const owner = keyRef.current
    updateViewState(owner, { answering: { permission, option: optionId } })
    // An answer goes back to the end, also after a reveal stopped the follow.
    shownScroll().follow("answer")
    post(optionId).catch((error) => {
      if (readViewState(owner).answering?.permission === permission)
        updateViewState(owner, { answering: null })
      toast.error("Could not answer the permission", { description: describeError(error) })
    })
  }

  /** The box of the tab that shows. */
  function shownBox(): HTMLElement | null {
    return root.current?.querySelector<HTMLElement>('[role="log"][data-active]') ?? null
  }

  /**
   * Where a request is drawn in the tab that shows: the box, and the call of
   * a permission, or the options of a question from the first to the last.
   */
  function placeOf(request: RequestKey) {
    const box = shownBox()
    const item = box?.querySelector(`[data-item="${CSS.escape(requestItem(request))}"]`)
    if (!box || !item) return undefined
    if (request.kind === "permission") {
      const call = item.querySelector("[data-request-call]") ?? item
      return { item, at: call.getBoundingClientRect(), view: box.getBoundingClientRect() }
    }
    return { item, at: optionsRect(item), view: box.getBoundingClientRect() }
  }

  /**
   * Whether the live permission's call and its picked option fit the box
   * together (`tall` where they cannot), and whether both are in view now.
   */
  function pickFit(request: RequestKey, picked: number): "in" | "away" | "tall" {
    const place = placeOf(request)
    if (!place) return "away"
    const { item, at, view } = place
    const option = picked >= 0 ? item.querySelectorAll('[role="option"]')[picked] : undefined
    const bottom = Math.max(at.bottom, option?.getBoundingClientRect().bottom ?? at.bottom)
    if (bottom - at.top > view.height + 1) return "tall"
    return at.top >= view.top - 1 && bottom <= view.bottom + 1 ? "in" : "away"
  }

  /** The tab a request draws in: the lane of its call, else main. */
  function laneOfRequest(request: RequestKey): string | null {
    const step =
      request.kind === "permission"
        ? permissions.find((one) => one.id === request.id)
        : questionSteps.find((one) => one.id === request.id)
    if (!step) return null
    const lane =
      step.lane !== "main"
        ? step.lane
        : step.type === "permission"
          ? (step.subagent?.id ?? "main")
          : "main"
    return lane === "main" ? null : lane
  }

  /** True where the call of a permission is taller than the box, so it can never be whole in it. */
  function tallCall(request: RequestKey): boolean {
    const place = placeOf(request)
    return place !== undefined && place.at.height > place.view.height + 1
  }

  /**
   * Whether a request is in view of the tab that shows: for a permission, its
   * call, whole, or a part of it where the call is taller than the box; for a
   * question, at least half of its options, or half of the box where they
   * are taller than it.
   */
  function inView(request: RequestKey): boolean {
    const place = placeOf(request)
    if (!place) return false
    const { at, view } = place
    if (request.kind === "question") {
      const shown = Math.min(at.bottom, view.bottom) - Math.max(at.top, view.top)
      return optionsShow(shown, at.height, view.height)
    }
    if (tallCall(request)) return at.bottom > view.top && at.top < view.bottom
    return at.top >= view.top - 1 && at.bottom <= view.bottom + 1
  }

  /**
   * Show a request in the tab of its call, near the top of the box: the call
   * of a permission, so its picked option shows under it, else the message
   * of a question, or its options where the message would leave them out of
   * view.
   */
  function reveal(request: RequestKey) {
    // The call of a permission is in the fold of its closed run: showing it opens the run.
    const asked =
      request.kind === "permission" ? permissions.find((one) => one.id === request.id) : undefined
    const call = callOfPermission(asked)
    const target =
      request.kind === "permission"
        ? `data-request-call=${request.id}`
        : `data-item=${requestItem(request)}`
    const how = request.kind === "question" ? { into: intoOptions } : {}
    const lane = laneOfRequest(request)
    if (lane === null) {
      if (call) openFoldsOf(call.id, false)
      showMain(() => scroll.reveal(target, how))
      return
    }
    const subagent =
      lanes.find((one) => one.subagent_id === lane) ??
      state.subagents.find((one) => one.subagent_id === lane)
    if (!subagent) {
      showMain(() => scroll.reveal(target, how))
      return
    }
    setLanes((now) =>
      now.some((one) => one.subagent_id === lane)
        ? now
        : [...now, { ...subagent, type: "subagent" } as SubagentStep],
    )
    laneOpen.current = asked ?? null
    showTab(lane, () => {
      if (call && laneReveal.current) {
        laneReveal.current(call.id, false)
        laneOpen.current = null
      }
      laneScroll(lane).reveal(target, how)
    })
  }

  /**
   * The tool call a permission asks about: the call linked to it, else the
   * call of its tool call id in its own turn and lane. Main and a subagent
   * can share a tool call id.
   */
  function callOfPermission(step: PermissionStep | undefined) {
    if (!step) return undefined
    const lane = step.lane !== "main" ? step.lane : (step.subagent?.id ?? "main")
    // The turn of the request, as the transcript draws it: its own turn, or
    // the turn that holds it in its attention.
    const asking = new Set([step.turn_id])
    for (const turn of state.turns)
      if (turn.attention.some((one) => one.id === step.id)) asking.add(turn.id)
    const calls = state.turns
      .flatMap((turn) => [
        ...turn.steps,
        ...(state.pages[turn.id]?.steps ?? []),
        ...(laneData?.turns.find((one) => one.id === turn.id)?.steps ?? []),
        ...(laneData?.pages[turn.id]?.steps ?? []),
      ])
      .filter((one) => one.type === "tool_call")
    return (
      calls.find((one) => one.permission === step.id) ??
      calls.findLast(
        (one) =>
          one.tool_call_id === step.tool_call_id && asking.has(one.turn_id) && one.lane === lane,
      )
    )
  }

  /**
   * A click on an option of a pending permission (sessions-terminals-and-logs,
   * "Permission picker under its call"): it makes the
   * permission live and picks the option. With two or more pending it sends
   * nothing, and with its call out of view it shows the call and sends
   * nothing. Else it answers with the option.
   */
  function choose(step: PermissionStep, index: number) {
    const key = { kind: "permission", id: step.id } as const
    setChosen(key)
    setPicks((now) => ({ ...now, [step.id]: index }))
    if (permissions.length >= 2) return
    // A call taller than the box is never whole in it: a click on an option in view answers.
    if (!tallCall(key) && !inView(key)) {
      reveal(key)
      return
    }
    const option = step.options[index]
    if (option && answering === null) answer(step.id, option.id)
  }

  /**
   * The live permission's keys from an empty input: Up, Down and 1 to 9 pick,
   * Enter answers. While the permission is out of view, the first of them only
   * shows it. With two or more pending, Enter sends nothing. True when taken.
   */
  function pickKey(event: KeyboardEvent): boolean {
    const step = livePermission
    if (!step || answering !== null || step.options.length === 0) return false
    const count = step.options.length
    const digit = /^[1-9]$/.test(event.key) && Number(event.key) <= count
    if (event.key !== "ArrowUp" && event.key !== "ArrowDown" && event.key !== "Enter" && !digit)
      return false
    event.preventDefault()
    const key = { kind: "permission", id: step.id } as const
    const fit = pickFit(key, pick)
    if (fit === "away") {
      reveal(key)
      return true
    }
    const set = (index: number) => {
      setBlocked(null)
      setPicks((now) => ({ ...now, [step.id]: index }))
    }
    if (event.key === "ArrowUp") set(pick <= 0 ? count - 1 : pick - 1)
    else if (event.key === "ArrowDown") set(pick < 0 ? 0 : (pick + 1) % count)
    else if (digit) set(Number(event.key) - 1)
    // Enter never answers a call that the box cannot show with its pick.
    else if (fit === "tall") setBlocked(step.id)
    else if (permissions.length < 2) {
      const option = step.options[pick]
      if (option) answer(step.id, option.id)
    }
    return true
  }

  /** The suggestion list's keys: Up and Down move, Enter completes. True when taken. */
  function suggestKey(event: KeyboardEvent): boolean {
    if (!suggestions) return false
    const { items, waiting } = suggestions
    const count = items.length
    if (event.key === "ArrowUp" && count > 0) setSuggested(Math.max(pickedSuggestion - 1, 0))
    else if (event.key === "ArrowDown" && count > 0)
      setSuggested(Math.min(pickedSuggestion + 1, count - 1))
    else if (event.key === "Enter" && !event.shiftKey && (waiting || count > 0)) {
      if (!waiting) items[pickedSuggestion]?.pick()
    } else return false
    event.preventDefault()
    return true
  }

  /**
   * Up and Down in the box: its rows first, then the prompt history; the draft comes back
   * (sessions-terminals-and-logs, "Enter in the input zone").
   */
  function historyKey(event: KeyboardEvent<HTMLTextAreaElement>): boolean {
    if (event.key !== "ArrowUp" && event.key !== "ArrowDown") return false
    if (event.shiftKey || event.altKey || event.ctrlKey || event.metaKey) return false
    const rows = caretRows(event.currentTarget)
    const recall = (text: string) => fill(text, text.length)
    if (event.key === "ArrowUp") {
      if (!rows.first || prompts.length === 0) return false
      if (historyAt.current === null) stash.current = draft
      const at =
        historyAt.current === null ? prompts.length - 1 : Math.max(historyAt.current - 1, 0)
      historyAt.current = at
      recall(prompts[at] ?? "")
    } else {
      const at = historyAt.current
      if (!rows.last || at === null) return false
      if (at + 1 < prompts.length) {
        historyAt.current = at + 1
        recall(prompts[at + 1] ?? "")
      } else {
        historyAt.current = null
        recall(stash.current)
      }
    }
    event.preventDefault()
    return true
  }

  /** PgUp and PgDn move the transcript by one view height; with Alt they jump to a prompt. True when taken. */
  function scrollKey(event: {
    key: string
    altKey: boolean
    ctrlKey: boolean
    metaKey: boolean
    shiftKey: boolean
    preventDefault: () => void
  }): boolean {
    if (event.key !== "PageUp" && event.key !== "PageDown") return false
    if (event.ctrlKey || event.metaKey || event.shiftKey) return false
    event.preventDefault()
    if (event.altKey) jumpPrompt(event.key === "PageDown")
    else shownScroll().page(event.key === "PageDown")
    return true
  }

  function onFieldKey(event: KeyboardEvent<HTMLTextAreaElement>) {
    // Text composition owns its keys: none of the keys below acts on one.
    if (event.nativeEvent.isComposing || event.keyCode === 229) return
    if (event.key === "Enter" && event.shiftKey) return
    if (scrollKey(event)) return
    if (draft.length === 0 && attachments.length === 0) {
      // An empty composer hands the permission card its keys.
      if (pickKey(event)) return
      const plain = !event.shiftKey && !event.altKey && !event.ctrlKey && !event.metaKey
      if (event.key === "?" && !event.altKey && !event.ctrlKey && !event.metaKey) {
        event.preventDefault()
        setKeysOpen(true)
        return
      }
      if (event.key === "End" && plain) {
        event.preventDefault()
        shownScroll().follow("end key")
        return
      }
    }
    if (suggestKey(event)) return
    if (historyKey(event)) return
    if (event.key === "Enter") {
      event.preventDefault()
      send(matchesShortcut(event, SEND_NOW_SHORTCUT))
    }
  }

  // The keys of the console are claimed on its own element, before the pane
  // around it hears of them.
  const escapeKeys = useRef({
    running,
    cancel,
    suggesting: false,
    dismiss: () => {},
    lane: false,
    closeLane: () => {},
    empty: false,
  })
  escapeKeys.current = {
    running,
    cancel,
    suggesting: suggestions !== undefined,
    dismiss: () => setDismissed(true),
    lane: tab !== null,
    closeLane: () => setTab(null),
    empty: draft.length === 0 && attachments.length === 0,
  }
  /**
   * The keys of the transcript zone (sessions-terminals-and-logs, "Two zones of the screen",
   * "Enter in the input zone", "Cursor keys of the transcript", "Wheel scroll of the transcript",
   * "Raw view of a call").
   */
  function onTranscriptKey(event: globalThis.KeyboardEvent) {
    if (event.isComposing || event.keyCode === 229 || event.key === "Escape") return
    const target = event.target
    if (!(target instanceof Element) || !inTranscript(target)) return
    // A chord with ⌘ or Ctrl is the browser's, as ⌘F is the find control's.
    if (event.metaKey || event.ctrlKey) return
    const head = target.getAttribute("role") !== "log"
    // A head has the browser's own Enter and Space: they click the head.
    if (head && (event.key === "Enter" || event.key === " ")) return
    const claim = (act: () => void) => {
      event.preventDefault()
      act()
    }
    if (scrollKey(event)) return
    switch (event.key) {
      case "?":
        return claim(() => setKeysOpen(true))
      case "ArrowUp":
      case "k":
        return claim(() => items.move("up"))
      case "ArrowDown":
      case "j":
        return claim(() => items.move("down"))
      case "Home":
        return claim(() => items.move("first"))
      case "End":
        return claim(() => items.move("last"))
      case "ArrowRight":
        return claim(items.open)
      case "Enter":
        return claim(items.open)
      case "ArrowLeft":
        return claim(items.close)
      case "r":
        return claim(items.raw)
      case "y":
        return claim(() => {
          const copied = items.text()
          if (copied === undefined) return
          void copyText(copied).then((ok) =>
            ok ? toast.success("Copied") : toast.error("Could not copy"),
          )
        })
    }
    // A typed character gives the keys back to the input and goes into it.
    if (event.key.length === 1 && !event.altKey && field.current) {
      const box = field.current
      claim(() => {
        const start = box.selectionStart ?? draft.length
        const end = box.selectionEnd ?? draft.length
        box.focus()
        fill(`${draft.slice(0, start)}${event.key}${draft.slice(end)}`, start + 1)
      })
    }
  }
  /**
   * Files dropped anywhere on the console: the images attach (desktop-app,
   * "Attachments of a message").
   */
  function onDrop(event: DragEvent) {
    const dropped = Array.from(event.dataTransfer?.files ?? [])
    if (dropped.length === 0) return
    event.preventDefault()
    addFiles(dropped)
  }

  const rootKeys = useRef({ onTranscriptKey, onDrop, hasSettings: settings.length > 0 })
  rootKeys.current = { onTranscriptKey, onDrop, hasSettings: settings.length > 0 }
  useEffect(() => {
    const el = root.current
    if (!el) return
    const onKey = (event: globalThis.KeyboardEvent) => {
      if (event.key !== "Escape") return
      // A composition's own Escape ends the composition, and nothing else.
      if (event.isComposing || event.keyCode === 229) return
      // A dialog or a menu open over the console takes Escape. Focus can stay in the
      // console for a frame after it opens; stopping the event then would keep
      // it open. The dialog of the expanded console holds the console, and is
      // not one of them.
      const over = el.ownerDocument.querySelectorAll(
        '[role="dialog"][data-open], [role="menu"][data-open]',
      )
      if (Array.from(over).some((popup) => !popup.contains(el))) return
      event.preventDefault()
      event.stopPropagation()
      // ⌘Escape leaves the console for the pane's Close button, and closes nothing.
      if (event.metaKey) {
        if (collapseButton.current) {
          collapseButton.current.focus()
          return
        }
        el.closest<HTMLElement>('[data-slot="docked-pane"]')
          ?.querySelector<HTMLElement>('[data-pane-control="close"]')
          ?.focus()
        return
      }
      const keys = escapeKeys.current
      const target = event.target
      const here = target instanceof Element ? target : null
      // Escape in a subagent tab shows main, and cancels nothing. In the
      // transcript zone it gives the keys back to the input; from an idle,
      // empty input it gives them to the transcript.
      if (keys.suggesting) keys.dismiss()
      else if (keys.lane) keys.closeLane()
      else if (here && inTranscript(here)) field.current?.focus()
      else if (keys.running) keys.cancel()
      else if (here === field.current && keys.empty) {
        const log = el.querySelector<HTMLElement>('[role="log"][data-active]')
        log?.focus()
      }
    }
    const onKeys = (event: globalThis.KeyboardEvent) => rootKeys.current.onTranscriptKey(event)
    // Ctrl+G opens the mode and the options, from every zone.
    const onSettings = (event: globalThis.KeyboardEvent) => {
      if (event.key !== "g" || !event.ctrlKey) return
      if (event.metaKey || event.altKey || event.shiftKey) return
      event.preventDefault()
      if (rootKeys.current.hasSettings) setMenuOpen("settings")
    }
    // The cursor starts on the newest item, as the terminal's Tab gives it.
    const onFocus = (event: FocusEvent) => {
      if (event.target instanceof Element && event.target.getAttribute("role") === "log")
        items.ensure()
    }
    // A click on an item moves the cursor to it.
    const onClick = (event: MouseEvent) => {
      if (event.target instanceof Element) items.select(event.target)
    }
    const onDragOver = (event: DragEvent) => {
      if (event.dataTransfer?.types.includes("Files")) event.preventDefault()
    }
    const onDrop = (event: DragEvent) => rootKeys.current.onDrop(event)
    el.addEventListener("dragover", onDragOver)
    el.addEventListener("drop", onDrop)
    el.addEventListener("keydown", onKey)
    el.addEventListener("keydown", onKeys)
    el.addEventListener("keydown", onSettings)
    el.addEventListener("focusin", onFocus)
    el.addEventListener("click", onClick)
    return () => {
      el.removeEventListener("dragover", onDragOver)
      el.removeEventListener("drop", onDrop)
      el.removeEventListener("keydown", onKey)
      el.removeEventListener("keydown", onKeys)
      el.removeEventListener("keydown", onSettings)
      el.removeEventListener("focusin", onFocus)
      el.removeEventListener("click", onClick)
    }
  }, [items.ensure, items.select])

  const resume = useResumeAction(host, onResumed)
  const menu = (
    <ComposerMenu
      open={menuOpen}
      onOpenChange={setMenuOpen}
      commands={commands}
      onCommand={insertCommand}
      settings={settings}
      onSetting={chooseSetting}
      onFiles={live ? addFiles : undefined}
      noFiles={sessionState?.prompt_capabilities.image === true ? undefined : NO_IMAGES}
      onSwitch={session && canSwitch ? () => setSwitchOpen(true) : undefined}
      onResume={live ? undefined : () => resume.resume(sessionId)}
      resumePending={resume.pending}
      copyLabel="Copy loaded transcript (main)"
      onCopy={() => {
        void copyText(turnsText(state)).then((copied) =>
          copied
            ? toast.success("Transcript copied", { description: "the loaded turns" })
            : toast.error("Could not copy the transcript"),
        )
      }}
      returnFocus={() => field.current}
    />
  )

  const nowIso = new Date(now).toISOString()
  const waiting = permissions.length > 0 || questionSteps.length > 0
  const shown = shownTurns(state)
  // What Up in the box walks, oldest first: the prompts the turns hold, then
  // the refused ones, the daemon's queue, and the ones sent here that neither
  // holds yet.
  const daemonQueued = state.session?.queued
  const prompts = useMemo(
    () => [
      ...typedPrompts(shown),
      ...[...failed, ...(daemonQueued ?? []), ...state.queued]
        .map((one) => one.text)
        .filter((text) => text.length > 0),
    ],
    [shown, failed, daemonQueued, state.queued],
  )
  const finished = useMemo(() => finishedPlans(state.plans), [state.plans])
  const docked = openPlan(state.plans)
  const strip = stripSubagents(state)
  const calls = (runningTurn?.steps ?? []).filter((step) => step.type === "tool_call")
  const working = calls.filter((step) => step.status === "running" || step.status === "pending")
  // The runs count the calls before the window of the steps too.
  const runsOf = (count: (run: Extract<TurnDto["segments"][number], { type: "run" }>) => number) =>
    (runningTurn?.segments ?? []).reduce(
      (sum, segment) => (segment.type === "run" ? sum + count(segment) : sum),
      0,
    )
  const failedCalls = Math.max(
    calls.filter((step) => step.status === "failed").length,
    runsOf((run) => run.failed),
  )
  const workingCalls = Math.max(
    working.length,
    runsOf((run) => run.running),
  )

  const lane = lanes.find((one) => one.subagent_id === tab)
  const lanesValue = useMemo<Lanes>(
    () => ({
      lane,
      showLane: (step) => {
        setLanes((now) =>
          now.some((one) => one.subagent_id === step.subagent_id) ? now : [...now, step],
        )
        setTab(step.subagent_id)
      },
      closeLane: () => setTab(null),
    }),
    [lane],
  )

  const answers = useMemo(
    () =>
      Object.values(seen).filter(
        (step): step is PermissionStep => step.type === "permission" && step.state === "answered",
      ),
    [seen],
  )
  const requests: Requests = {
    host,
    sessionId,
    open: live,
    live: liveKey,
    pending: permissions,
    pick,
    answering,
    answers: answers,
    blocked,
    drafts: drafts.current,
    questions,
    select: setChosen,
    choose,
    answered: () => shownScroll().follow("answer"),
  }

  // The live request out of view of the tab that shows has a waiting row: on
  // each drawing, on each scroll of a tab and on each change of its rows.
  const liveItem = liveKey ? requestItem(liveKey) : undefined
  const checkAway = useRef(() => {})
  checkAway.current = () => setAway(liveKey !== undefined && !inView(liveKey))
  // Each drawing can move the request.
  useLayoutEffect(() => checkAway.current())
  useEffect(() => {
    const element = root.current
    if (!element || liveItem === undefined) return
    // A scroll checks once a frame; with no frames to wait for, at once.
    const frames = typeof requestAnimationFrame === "function"
    let frame = 0
    const onScroll = () => {
      if (!frames) return checkAway.current()
      cancelAnimationFrame(frame)
      frame = requestAnimationFrame(() => checkAway.current())
    }
    element.addEventListener("scroll", onScroll, true)
    // A tab can draw the request after the pane did, as a subagent's lane
    // that loads: a change of the rows checks again.
    const rows = typeof MutationObserver === "undefined" ? null : new MutationObserver(onScroll)
    rows?.observe(element, { childList: true, subtree: true })
    return () => {
      if (frames) cancelAnimationFrame(frame)
      element.removeEventListener("scroll", onScroll, true)
      rows?.disconnect()
    }
  }, [liveItem])

  return (
    <div
      ref={root}
      data-console="turns"
      className={cn(
        "flex min-h-0 flex-col overflow-hidden rounded-lg border bg-background text-sm text-foreground shadow-xs",
        className,
      )}
    >
      <div
        data-slot="console-bar"
        className="relative flex h-9 shrink-0 items-center gap-1 border-b pr-1.5 pl-3 font-mono text-xs text-muted-foreground"
      >
        <div className="flex min-w-0 flex-1 items-center gap-2">
          <span role="status" className="flex min-w-0 items-center">
            <StreamStatusLine status={streamStatus} error={streamError} />
          </span>
          <ConsoleSubtitle title={sessionState?.title} />
        </div>
        <TrajectoryFind
          turns={tab !== null && laneData ? laneData.turns : shown}
          pages={tab !== null && laneData ? laneData.pages : state.pages}
          forms={forms}
          older={state.hasOlder}
          loading={history.state === "loading"}
          onReveal={revealMatch}
          loadOlder={() => void loadOlder()}
        />
        <IconButton
          variant="ghost"
          icon={<ChevronUpIcon />}
          label="Previous prompt"
          onClick={() => jumpPrompt(false)}
        />
        <IconButton
          variant="ghost"
          icon={<ChevronDownIcon />}
          label="Next prompt"
          onClick={() => jumpPrompt(true)}
        />
        {onExpand ? (
          <IconButton
            variant="ghost"
            icon={<Maximize2Icon />}
            label="Expand the console"
            onClick={onExpand}
          />
        ) : null}
        {onCollapse ? (
          <IconButton
            ref={collapseButton}
            variant="ghost"
            icon={<Minimize2Icon />}
            label="Collapse the console back into the panel"
            onClick={onCollapse}
          />
        ) : null}
      </div>
      <LaneContext.Provider value={lanesValue}>
        <RequestsContext.Provider value={requests}>
          {/* The transcript, the strip and the plan share the height the input leaves. */}
          <div className="flex min-h-0 flex-1 flex-col">
            <div className="relative flex min-h-0 flex-1 flex-col">
              <TranscriptBox
                scroll={scroll}
                viewKey={key}
                active={tab === null}
                label="Console transcript"
              >
                <HistoryLine history={history} onRetry={() => void loadOlder()} />
                {shown.map((turn) => (
                  <TurnView
                    key={turn.id}
                    host={host}
                    sessionId={sessionId}
                    turn={turn}
                    page={state.pages[turn.id]}
                    load={loads[turn.id] ?? IDLE}
                    open={open[turn.id] === true}
                    now={turn.state === "running" ? nowIso : (turn.ended_at ?? turn.started_at)}
                    plans={finished.get(turn.id) ?? NO_PLANS}
                    folds={open}
                    onToggle={toggleFold}
                    onEarlier={earlierSteps}
                    forms={forms}
                  />
                ))}
                {/* The daemon's queue has its own list, over the composer. */}
                {state.queued.map((prompt) => (
                  <div key={prompt.id} data-block="prompt">
                    <PromptBox text={prompt.text} queued>
                      {prompt.attachments.length > 0 ? (
                        <p className="font-mono text-xs break-words text-muted-foreground">
                          {prompt.attachments.join(" · ")}
                        </p>
                      ) : null}
                    </PromptBox>
                  </div>
                ))}
                {questionsError ? (
                  <div
                    role="alert"
                    className="flex items-center gap-2 rounded-md border border-status-danger/40 px-3 py-1 font-mono text-xs text-status-danger-fg"
                  >
                    Could not read the open questions: {questionsError}
                    <IconButton
                      size="icon-xs"
                      icon={<RotateCcwIcon />}
                      label="Retry"
                      onClick={readQuestions}
                    />
                  </div>
                ) : null}
                {failed.map((one) => (
                  <FailedMessage
                    key={one.id}
                    one={one}
                    onRetry={() => retry(one)}
                    onEdit={() => editFailed(one)}
                  />
                ))}
              </TranscriptBox>
              {lanes.map((one) => (
                <LaneTab
                  key={one.subagent_id}
                  scroll={laneScroll(one.subagent_id)}
                  host={host}
                  sessionId={sessionId}
                  viewKey={key}
                  subagent={currentSubagent(one, state.subagents)}
                  live={state.children}
                  active={tab === one.subagent_id}
                  onLoaded={tab === one.subagent_id ? onLaneLoaded : undefined}
                  revealRef={tab === one.subagent_id ? laneReveal : undefined}
                />
              ))}
            </div>
            <SubagentStrip subagents={strip} />
            {docked ? (
              <PlanLine
                plan={docked}
                open={open[planFoldId(docked)] === true}
                onToggle={() => toggleFold(planFoldId(docked))}
                className="max-h-[50%] shrink-0 overflow-hidden border-t px-3 py-0.5"
                windowed
              />
            ) : null}
          </div>
        </RequestsContext.Provider>
      </LaneContext.Provider>
      {live && sessionState?.login ? (
        <LoginCard
          key={key}
          host={host}
          sessionId={sessionId}
          // A daemon calls its own host `local`: the session then runs on the
          // host this console reads.
          sessionHost={sessionState.host === LOCAL_HOST ? host : sessionState.host}
          login={sessionState.login}
        />
      ) : null}
      {live ? <QueuedMessages queued={queued} actions={queueActions} /> : null}
      <Composer
        fieldRef={field}
        menu={menu}
        draft={draft}
        live={live}
        running={running}
        child={undefined}
        suggestions={suggestions}
        picked={pickedSuggestion}
        attachments={attachments}
        refusal={refusal}
        onImages={addImages}
        onRemoveAttachment={removeAttachment}
        onChange={edit}
        onSelect={setCursor}
        onKeyDown={onFieldKey}
        onSend={() => send()}
        sendNow={sendNow}
        onSendNow={() => send(true)}
        onStop={cancel}
      />
      <TrajectoryStatus
        status={status}
        turn={
          running
            ? {
                tools: workingCalls,
                tool: runningTurn?.newest_running_tool_title ?? working.at(-1)?.title,
                seconds: elapsedSeconds(startedAt, now),
              }
            : undefined
        }
        failed={failedCalls}
        waiting={waiting}
        agents={runningSubagents(state).length}
        request={
          away && liveKey ? { kind: liveKey.kind, onShow: () => reveal(liveKey) } : undefined
        }
        session={sessionState}
        onKeys={() => setKeysOpen(true)}
        live={live}
      />
      <KeysOverlay open={keysOpen} onOpenChange={setKeysOpen} />
      {session ? (
        <SwitchSessionDialog
          host={host}
          session={session}
          open={switchOpen}
          onOpenChange={setSwitchOpen}
          onSwitched={onSwitched}
        />
      ) : null}
    </div>
  )
}

/**
 * The subagent of an open tab as the stream holds it now: a tab keeps the
 * subagent it opened on, and its state, end and activity change after that.
 */
function currentSubagent(
  opened: SubagentStep,
  subagents: TrajectoryState["subagents"],
): SubagentStep {
  const now = subagents.find((one) => one.subagent_id === opened.subagent_id)
  return now ? ({ ...now, type: "subagent" } as SubagentStep) : opened
}

/** The loaded turns as text: each prompt and answer, oldest first. */
function turnsText(state: TrajectoryState): string {
  return shownTurns(state)
    .flatMap((turn) => {
      const lines: string[] = []
      if (turn.prompt) lines.push(`> ${contentText(turn.prompt.content)}`)
      const answer = contentText(turn.answer)
      if (answer) lines.push(answer)
      return lines
    })
    .join("\n\n")
}

/** The oldest turn a new pane loads back to; none where the view follows the end. */
function keptOldest(kept: ReturnType<typeof readViewState>): string | null {
  return kept.following ? null : (kept.oldest ?? null)
}

/**
 * The lanes whose output an update writes: `main`, or the id of a subagent.
 * A plan, a subagent's state, a removed item and the session are no output.
 */
function outputLanes(
  update: TrajectoryUpdateDto,
  children: TrajectoryState["children"],
): Set<string> {
  const lanes = new Set<string>()
  for (const op of update.ops) {
    if (op.op === "turn_upsert") lanes.add("main")
    else if (op.op === "item_upsert") lanes.add(op.step.lane)
    else if (op.op === "text_append") lanes.add(children[op.item_id]?.lane ?? "main")
  }
  return lanes
}
