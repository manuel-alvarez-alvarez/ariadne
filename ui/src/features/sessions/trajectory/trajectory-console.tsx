/**
 * The turn console: a session drawn from the daemon's trajectory (040) as
 * turns, each a prompt, one activity line and an answer. The session view
 * opens it in place of the console of today behind a hidden URL parameter.
 *
 * The daemon folds the events: this pane applies its snapshot and its
 * updates (`store.ts`) and folds nothing. A snapshot, the one a reconnect
 * brings included, replaces the state, so no item shows two times.
 *
 * The composer is the one of today: it sends, queues, cancels, retries and
 * edits a prompt, and lists the agent's slash commands. A pending
 * permission is a card above it, in the dock; Up, Down, 1 to 9 and Enter
 * answer it from the card and from an empty composer. Escape inside the
 * console closes the slash-command list, else cancels a running turn.
 *
 * A scroll to the top loads the older whole turns. The transcript moves
 * only when the reader moves it, or while the reader follows the newest
 * output at the end (`reader-place.ts`): content that loads above, a step
 * that ends and a block that opens or closes keep the rows in view where they
 * were. `Jump to latest` shows once the reader scrolls away, marked `New
 * output` once new content arrives under the view.
 *
 * Expand opens the console in a modal, and Collapse brings it back. Each
 * mounts a new pane, as a change of tab does, so the pane keeps its view in
 * `console-view-state.ts`: the draft, the refused prompts, the open folds,
 * runs, groups and step details, the reader's place and whether it follows.
 * A pane mounted again loads the older turns back to the oldest one it had
 * loaded, then puts the place back.
 */

import { skipToken, useQuery } from "@tanstack/react-query"
import { ArrowDownIcon, Maximize2Icon, Minimize2Icon, RotateCcwIcon } from "lucide-react"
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
  type QuestionDto,
  qk,
  type SessionDto,
  type SessionStatus,
  type TrajectorySnapshotDto,
  unwrap,
} from "@/api"
import { IconButton } from "@/components/icon-button"
import { Button } from "@/components/ui/button"
import { Dialog, DialogContent, DialogTitle } from "@/components/ui/dialog"
import { copyText } from "@/lib/clipboard"
import { cn, describeError } from "@/lib/format"
import { useBaseUrl } from "@/stores/settings"

import { PromptBox } from "../console/blocks"
import { Composer, suggest } from "../console/composer"
import { ComposerMenu } from "../console/composer-menu"
import {
  consoleViewKey,
  type FailedSend,
  readViewState,
  updateViewState,
  watchViewState,
} from "../console/console-view-state"
import { listQuestions } from "../console/form-questions"
import {
  elapsedSeconds,
  FailedMessage,
  type History,
  HistoryLine,
  StreamStatusLine,
} from "../console/status"
import type { PermissionOption } from "../console/transcript"
import { SwitchSessionDialog, useResumeAction } from "../session-actions"
import { isLiveStatus } from "../session-display"
import { TrajectoryDock } from "./dock-slot"
import { TrajectoryFind } from "./find-slot"
import { StepWorkspace } from "./full-view"
import { PermissionCard } from "./permission-card"
import { finishedPlans, openPlan, type Plan, PlanLine, planFoldId } from "./plan"
import { AnswerBar } from "./question-message"
import { type KeptPlace, ReaderPlace } from "./reader-place"
import { ViewKeyContext } from "./row-folds"
import { runSteps } from "./run-order"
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
  shownTurns,
  type TrajectoryState,
} from "./store"
import { StreamGrowthContext } from "./stream-growth"
import { stripSubagents } from "./subagent-strip"
import {
  type ConsoleStreamStatus,
  TrajectoryStream,
  trajectoryStreamUrl,
} from "./trajectory-stream"
import { type PageLoad, TurnView } from "./turn-view"

/** Numbers the sends of every console, so a refused send never shares an id with a new one. */
let sendCount = 0

/** How near the top, in pixels, still counts as reaching the oldest turn shown. */
const TOP_SLACK_PX = 8

const IDLE: PageLoad = { state: "idle" }

const NO_PLANS: readonly Plan[] = []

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
        <DialogContent
          showCloseButton={false}
          className="h-[calc(100dvh-2rem)] w-[calc(100vw-2rem)] max-w-[calc(100vw-2rem)] p-0 sm:max-w-[calc(100vw-2rem)]"
        >
          <DialogTitle className="sr-only">Session console</DialogTitle>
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

/** Open folds from the kept fold preferences: a fold is open where it is kept unfolded. */
function openFolds(blockFolds: Record<string, boolean>): Record<string, boolean> {
  return Object.fromEntries(
    Object.entries(blockFolds).flatMap(([id, folded]) => (folded ? [] : [[id, true]])),
  )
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
  // Another daemon or session in the same pane brings its own retained composer.
  const [loadedKey, setLoadedKey] = useState(key)
  if (loadedKey !== key) {
    setLoadedKey(key)
    const kept = readViewState(key)
    setDraft(kept.draft)
    setFailed(kept.failed)
  }
  // A send that fails after this pane replaced another lands in the retained
  // state, and this pane follows it.
  useEffect(() => {
    const read = () => setFailed(readViewState(key).failed)
    read()
    return watchViewState(key, read)
  }, [key])
  const [selected, setSelected] = useState(0)
  const [answering, setAnswering] = useState<string | null>(null)
  const [menuOpen, setMenuOpen] = useState(false)
  const [switchOpen, setSwitchOpen] = useState(false)
  const [now, setNow] = useState(Date.now)
  const [away, setAway] = useState(false)
  const [unread, setUnread] = useState(false)
  const root = useRef<HTMLDivElement>(null)
  const log = useRef<HTMLDivElement>(null)
  const field = useRef<HTMLTextAreaElement>(null)
  const caret = useRef<number | null>(null)
  /** The place a pane mounted again puts back, once it loaded back to the oldest turn kept. */
  const restore = useRef<(KeptPlace & { oldest?: string }) | null>(null)
  const place = useRef<ReaderPlace | null>(null)
  if (!place.current) {
    // Read before the first drawing, which would else follow and keep that.
    place.current = new ReaderPlace()
    restore.current = keptRestore(place.current, readViewState(key))
  }
  /** True from a stream update until the transcript is drawn with it. */
  const streamed = useRef(false)
  /** A block that grows from the stream after its update, such as a step detail read again. */
  const noteStreamed = useCallback(() => {
    streamed.current = true
  }, [])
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
    if (place.current) restore.current = keptRestore(place.current, kept)
    setAway(!kept.following)
    setUnread(false)
    setLoads({})
    setQuestions([])
    setForms({})
    setQuestionsError(null)
    asked.current.clear()
    setHistory({ state: "idle" })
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
        streamed.current = true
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
  }, [host, baseUrl, unreachable, sessionId, readQuestions])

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
  useEffect(() => {
    if (sessionState) onSessionState?.(sessionState)
  }, [sessionState, onSessionState])
  // Once a snapshot came, a turn runs only where the trajectory names it.
  const running = sessionState
    ? (sessionState.running_turn_id ?? null) !== null
    : status === "running"
  const runningTurn = state.turns.find((turn) => turn.state === "running")
  const startedAt = running ? runningTurn?.started_at : undefined

  // The clock of the running turn counts on, once a second.
  useEffect(() => {
    if (startedAt === undefined) return
    setNow(Date.now())
    const timer = setInterval(() => setNow(Date.now()), 1000)
    return () => clearInterval(timer)
  }, [startedAt])

  const permissions = live ? pendingPermissions(state) : []
  const pending = permissions.at(-1)
  const dockQuestions = openQuestions(state)
  const pendingId = pending?.id
  // A new permission starts on its first option, with nobody answering it.
  // biome-ignore lint/correctness/useExhaustiveDependencies: only a new permission resets the pick
  useEffect(() => {
    setSelected(0)
    setAnswering(null)
  }, [pendingId])

  const commands = (sessionState?.commands ?? []).map((command) => ({
    name: command.name,
    description: command.description,
    hint: command.hint ?? undefined,
  }))
  const suggestions = live && !pending && !dismissed ? suggest(commands, draft, cursor) : undefined
  const pickedSuggestion = Math.min(suggested, Math.max((suggestions?.length ?? 1) - 1, 0))

  /** Keep the reader's place for a pane mounted again, where it moved. */
  const keepPlace = useCallback(() => {
    const reader = place.current
    if (!reader || restore.current) return
    const now = readViewState(keyRef.current)
    const kept = reader.kept()
    if (
      now.following !== reader.following ||
      now.scrollTop !== kept.scrollTop ||
      now.anchor?.key !== kept.anchor?.key ||
      now.anchor?.offset !== kept.anchor?.offset
    )
      updateViewState(keyRef.current, { ...kept, following: reader.following })
  }, [])

  /** Put the reader's place back after a change, and say whether new output came under the view. */
  const settle = useCallback(
    (fromStream: boolean) => {
      const reader = place.current
      if (!reader || log.current?.closest("[hidden]")) return
      reader.attach(log.current)
      const grew = reader.settle(fromStream)
      setAway(!reader.following)
      if (reader.following) setUnread(false)
      else if (fromStream && grew > 0.5 && !restore.current) setUnread(true)
      keepPlace()
    },
    [keepPlace],
  )

  // Each drawing of the transcript puts the place back: the newest output
  // while the reader follows, else the row the reader reads.
  useLayoutEffect(() => {
    const fromStream = streamed.current
    streamed.current = false
    settle(fromStream)
  })

  // A panel that is resized, or a block that grows or shrinks after it is
  // drawn, keeps the place too.
  const resizes = useRef<ResizeObserver | null>(null)
  useEffect(() => {
    if (typeof ResizeObserver === "undefined") return
    const observer = new ResizeObserver(() => {
      // A block that grew from the stream told so before the box laid it out.
      const fromStream = streamed.current
      streamed.current = false
      settle(fromStream)
    })
    resizes.current = observer
    return () => {
      observer.disconnect()
      resizes.current = null
    }
  }, [settle])
  useLayoutEffect(() => {
    const el = log.current
    const observer = resizes.current
    if (!el || !observer) return
    observer.observe(el)
    for (const inner of Array.from(el.children)) observer.observe(inner)
  })

  function jumpToLatest() {
    const reader = place.current
    if (!reader) return
    reader.attach(log.current)
    reader.follow()
    setAway(false)
    setUnread(false)
    updateViewState(keyRef.current, { following: true })
  }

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
      place.current?.keepAbove()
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

  // Turns that fit the box leave no scroll to reach the top with: while older
  // turns exist, they load until the box scrolls or the session starts. A
  // box with no height yet is not on screen, and waits.
  useLayoutEffect(() => {
    const el = log.current
    if (!el || history.state !== "idle" || !state.hasOlder || state.cursor === undefined) return
    if (el.clientHeight > 0 && el.scrollHeight <= el.clientHeight) void loadOlder()
  })

  // A pane mounted again loads back to the oldest turn it had loaded, then
  // puts the reader's place back, so the place holds the same turns.
  useLayoutEffect(() => {
    const back = restore.current
    const el = log.current
    if (!back || !el || !state.session) return
    // Wait for the open folds to take up their space.
    const read = shownTurns(state).every(
      (turn) => !open[turn.id] || (state.pages[turn.id] && loads[turn.id]?.state === "idle"),
    )
    if (!read) return
    const loadedBack =
      !state.hasOlder ||
      back.oldest === undefined ||
      (state.cursor !== undefined && state.cursor <= back.oldest)
    if (!loadedBack) {
      if (history.state === "idle") void loadOlder()
      if (history.state !== "error") return
    }
    restore.current = null
    place.current?.attach(el)
    place.current?.restore(back)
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

  /** Open or close a fold, a turn's or a plan's, and keep it for this session. */
  const toggleFold = useCallback((id: string) => {
    setOpen((current) => {
      const opened = !current[id]
      const kept = readViewState(keyRef.current).blockFolds
      updateViewState(keyRef.current, { blockFolds: { ...kept, [id]: !opened } })
      return { ...current, [id]: opened }
    })
  }, [])

  const findTarget = useRef<string | null>(null)
  const revealMatch = useCallback((id: string) => {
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
    if (!turn) return
    const key = keyRef.current
    const kept = readViewState(key)
    const blocks = { ...kept.blockFolds, [turn.id]: false }
    const rows = { ...kept.rowFolds }
    const steps = foldSteps(turn, state.pages[turn.id]).steps
    for (const segment of turn.segments) {
      if (
        segment.type === "run" &&
        runSteps(steps, segment, turn.segments).some((step) => step.id === id)
      )
        blocks[segment.id] = false
    }
    // RunView groups its running steps apart from the others, so a group
    // starts at a different step than in the whole list: open each.
    const running = (step: (typeof steps)[number]) =>
      (step.type === "tool_call" && step.status === "running") ||
      (step.type === "subagent" && (!step.state || step.state === "running"))
    for (const list of [steps, steps.filter((step) => !running(step)), steps.filter(running)]) {
      for (const entry of groupSteps(list)) {
        if (entry.type === "group" && entry.steps.some((step) => step.id === id))
          rows[`group:${entry.steps[0]?.id}`] = true
      }
    }
    rows[`step:${id}`] = true
    findTarget.current = id.startsWith(`${turn.id}:`)
      ? `data-turn-id=${turn.id}`
      : `data-step-id=${id}`
    updateViewState(key, { blockFolds: blocks, rowFolds: rows, following: false })
    setOpen(openFolds(blocks))
  }, [])
  useLayoutEffect(() => {
    const target = findTarget.current
    if (!target || !log.current) return
    const at = target.indexOf("=")
    const node = log.current.querySelector<HTMLElement>(
      `[${target.slice(0, at)}="${CSS.escape(target.slice(at + 1))}"]`,
    )
    if (!node) {
      findTarget.current = null
      return
    }
    for (const old of log.current.querySelectorAll("[data-find-match]")) {
      old.removeAttribute("data-find-match")
      old.classList.remove("ring-2", "ring-ring")
    }
    node.setAttribute("data-find-match", "true")
    node.classList.add("ring-2", "ring-ring")
    const reader = place.current
    if (reader) {
      reader.attach(log.current)
      reader.restore({ scrollTop: log.current.scrollTop, anchor: { key: target, offset: 0 } })
      keepPlace()
      setAway(true)
    }
    findTarget.current = null
  })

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
    (text: string) =>
      unwrap(
        api(host).POST("/v1/sessions/{id}/console/input", {
          params: { path: { id: sessionId } },
          body: { text },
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

  /** Send one prompt: it shows queued until a turn holds it, and a refusal keeps it. */
  function dispatch(text: string) {
    sendCount += 1
    const id = `queued:${sendCount}`
    setState((current) => queuePrompt(current, text, id))
    // A failure can land after the pane is gone: it goes to the retained state.
    const owner = keyRef.current
    post(text).catch((error) => {
      setState((current) => dequeuePrompt(current, id, text))
      changeFailed(owner, (now) => [
        ...now,
        { id, text, message: `Could not send the prompt: ${describeError(error)}` },
      ])
    })
  }

  /** Change the refused sends of the console `owner`, shown or not. */
  function changeFailed(owner: string, change: (now: FailedSend[]) => FailedSend[]) {
    updateViewState(owner, { failed: change(readViewState(owner).failed) })
  }

  function send() {
    const text = draft
    if (!live || text.trim().length === 0) return
    edit("", 0)
    dispatch(text)
    field.current?.focus()
  }

  function retry(one: FailedSend) {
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

  function answer(option: PermissionOption) {
    setAnswering(option.id)
    post(option.id).catch((error) => {
      setAnswering(null)
      toast.error("Could not answer the permission", { description: describeError(error) })
    })
  }

  /** The permission's keys: Up, Down and 1 to 9 select, Enter answers. True when taken. */
  function pickKey(event: KeyboardEvent): boolean {
    if (!pending || answering !== null || pending.options.length === 0) return false
    const count = pending.options.length
    if (event.key === "ArrowUp") setSelected((index) => (index + count - 1) % count)
    else if (event.key === "ArrowDown") setSelected((index) => (index + 1) % count)
    else if (/^[1-9]$/.test(event.key) && Number(event.key) <= count)
      setSelected(Number(event.key) - 1)
    else if (event.key === "Enter") {
      const option = pending.options[selected]
      if (option) answer({ id: option.id, name: option.name })
    } else return false
    event.preventDefault()
    return true
  }

  /** The suggestion list's keys: Up and Down move, Enter completes. True when taken. */
  function suggestKey(event: KeyboardEvent): boolean {
    if (!suggestions) return false
    const count = suggestions.length
    if (event.key === "ArrowUp" && count > 0) setSuggested(Math.max(pickedSuggestion - 1, 0))
    else if (event.key === "ArrowDown" && count > 0)
      setSuggested(Math.min(pickedSuggestion + 1, count - 1))
    else if (event.key === "Enter" && !event.shiftKey && count > 0) {
      const command = suggestions[pickedSuggestion]
      if (command) complete(command.name)
    } else return false
    event.preventDefault()
    return true
  }

  function onFieldKey(event: KeyboardEvent<HTMLTextAreaElement>) {
    if (
      event.key === "Enter" &&
      (event.shiftKey || event.nativeEvent.isComposing || event.keyCode === 229)
    )
      return
    // An empty composer hands the permission card its keys.
    if (draft.length === 0 && pickKey(event)) return
    if (suggestKey(event)) return
    if (event.key === "Enter") {
      event.preventDefault()
      send()
    }
  }

  // Escape is claimed on the console's own element, before the pane around it hears of it.
  const escapeKeys = useRef({ running, cancel, suggesting: false, dismiss: () => {} })
  escapeKeys.current = {
    running,
    cancel,
    suggesting: suggestions !== undefined,
    dismiss: () => setDismissed(true),
  }
  useEffect(() => {
    const el = root.current
    if (!el) return
    const onKey = (event: globalThis.KeyboardEvent) => {
      if (event.key !== "Escape") return
      event.preventDefault()
      event.stopPropagation()
      // ⌘Escape leaves the console for the pane's Close button, and closes nothing.
      if (event.metaKey) {
        if (collapseButton.current) {
          collapseButton.current.focus()
          return
        }
        el.closest<HTMLElement>('[data-slot="docked-pane"]')
          ?.querySelector<HTMLElement>('[data-slot="pane-close"]')
          ?.focus()
        return
      }
      if (escapeKeys.current.suggesting) escapeKeys.current.dismiss()
      else if (escapeKeys.current.running) escapeKeys.current.cancel()
    }
    el.addEventListener("keydown", onKey)
    return () => el.removeEventListener("keydown", onKey)
  }, [])

  const resume = useResumeAction(host, onResumed)
  const menu = (
    <ComposerMenu
      open={menuOpen}
      onOpenChange={setMenuOpen}
      commands={commands}
      onCommand={insertCommand}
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
  const waiting =
    pending !== undefined ||
    state.turns.some((turn) =>
      turn.attention.some((step) => step.type === "question" && step.state === "open"),
    )
  const shown = shownTurns(state)
  const finished = useMemo(() => finishedPlans(state.plans), [state.plans])
  const docked = openPlan(state.plans)
  const strip = stripSubagents(state)
  const runningTool = runningTurn?.steps.findLast(
    (step) => step.type === "tool_call" && (step.status === "running" || step.status === "pending"),
  )

  return (
    <div
      ref={root}
      data-console="turns"
      className={cn(
        "flex min-h-0 flex-col overflow-hidden rounded-lg border bg-background text-sm text-foreground shadow-xs",
        className,
      )}
    >
      <div className="relative flex items-center gap-3 border-b px-3 py-1.5 font-mono text-xs text-muted-foreground">
        <div className="flex min-w-0 flex-1 flex-col">
          <span role="status" className="flex min-w-0 items-center gap-3">
            <StreamStatusLine status={streamStatus} error={streamError} />
          </span>
          <ConsoleSubtitle title={sessionState?.title} />
        </div>
        <TrajectoryFind
          turns={shown}
          pages={state.pages}
          forms={forms}
          older={state.hasOlder}
          loading={history.state === "loading"}
          onReveal={revealMatch}
          loadOlder={() => void loadOlder()}
        />
        {onExpand ? (
          <Button size="icon-xs" variant="ghost" onClick={onExpand} aria-label="Expand the console">
            <Maximize2Icon />
          </Button>
        ) : null}
        {onCollapse ? (
          <Button
            ref={collapseButton}
            size="icon-xs"
            variant="ghost"
            onClick={onCollapse}
            aria-label="Collapse the console back into the panel"
          >
            <Minimize2Icon />
          </Button>
        ) : null}
      </div>
      <HistoryLine history={history} onRetry={() => void loadOlder()} />
      <StepWorkspace
        key={key}
        host={host}
        sessionId={sessionId}
        trajectory={state}
        className="relative flex min-h-0 flex-1 flex-col"
        footer={
          <TrajectoryDock subagents={strip}>
            {docked ? (
              <PlanLine
                plan={docked}
                open={open[planFoldId(docked)] === true}
                onToggle={() => toggleFold(planFoldId(docked))}
              />
            ) : null}
            {pending ? (
              <PermissionCard
                step={pending}
                selected={selected}
                answering={answering}
                onSelect={setSelected}
                onAnswer={answer}
                onKeyDown={pickKey}
              />
            ) : null}
            {dockQuestions.map((step) => (
              <AnswerBar
                key={step.id}
                host={host}
                sessionId={sessionId}
                step={step}
                live={live}
                questions={questions}
              />
            ))}
          </TrajectoryDock>
        }
      >
        <div
          ref={log}
          role="log"
          aria-label="Console transcript"
          className="min-h-0 flex-1 space-y-3 overflow-y-auto px-3 py-2 [overflow-anchor:none]"
          onScroll={(event) => {
            const el = event.currentTarget
            const reader = place.current
            // The place's own scroll is not the reader leaving.
            if (reader?.scrolled()) {
              setAway(!reader.following)
              if (reader.following) setUnread(false)
              keepPlace()
            }
            if (el.scrollTop <= TOP_SLACK_PX) void loadOlder()
          }}
          onWheel={(event) => {
            place.current?.wheeled(event.deltaY)
            if (place.current && !place.current.following) setAway(true)
          }}
          onClickCapture={(event) => {
            // A block the reader opens or closes keeps its head row in place.
            const head = (event.target as Element).closest("[aria-expanded]")
            if (head && event.currentTarget.contains(head)) place.current?.hold(head)
          }}
        >
          <ViewKeyContext.Provider value={key}>
            <StreamGrowthContext.Provider value={noteStreamed}>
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
              {state.queued.map((prompt) => (
                <div key={prompt.id} data-block="prompt">
                  <PromptBox text={prompt.text} queued />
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
            </StreamGrowthContext.Provider>
          </ViewKeyContext.Provider>
        </div>
        {away ? (
          <IconButton
            variant="secondary"
            icon={<ArrowDownIcon />}
            label="Jump to latest"
            mark={unread ? "New output" : undefined}
            onClick={jumpToLatest}
            className="absolute right-3 bottom-2 shadow-md"
          />
        ) : null}
      </StepWorkspace>
      <Composer
        fieldRef={field}
        menu={menu}
        draft={draft}
        live={live}
        running={running}
        child={undefined}
        suggestions={suggestions}
        picked={pickedSuggestion}
        onChange={edit}
        onSelect={setCursor}
        onKeyDown={onFieldKey}
        onPick={(command) => complete(command.name)}
        onSend={send}
        onStop={cancel}
      />
      <TrajectoryStatus
        status={status}
        turn={
          running
            ? {
                tool:
                  runningTool?.type === "tool_call"
                    ? (runningTool.subject ?? runningTool.title)
                    : undefined,
                seconds: elapsedSeconds(startedAt, now),
              }
            : undefined
        }
        waiting={waiting}
        session={sessionState}
      />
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

/** The place a pane puts back from the kept view, and whether it follows. */
function keptRestore(
  place: ReaderPlace,
  kept: ReturnType<typeof readViewState>,
): (KeptPlace & { oldest?: string }) | null {
  place.following = kept.following
  return kept.following
    ? null
    : { scrollTop: kept.scrollTop, anchor: kept.anchor, oldest: kept.oldest }
}
