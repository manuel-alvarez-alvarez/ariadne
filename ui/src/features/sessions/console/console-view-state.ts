/**
 * What a session's console keeps while it is off screen: the draft, the
 * transcript's scroll position, whether it follows the newest block, the view
 * shown, the fold preferences and the opened activity runs.
 *
 * Expanding the console into the modal, collapsing it back and switching the
 * panel's tab each unmount one pane and mount another, so the state cannot
 * live in the pane. It lives here, in memory only: a browser restart starts
 * afresh. Each entry is scoped by the host and the session, and `local`'s also by
 * the daemon's address, so two daemons, or two sessions, never share a draft.
 *
 * `blockFolds` holds one fold preference per turn, run or plan id, and
 * `rowFolds` the open groups and step details. `scrollTop`, `anchor`,
 * `following` and `newOutput` hold the reader's place
 * (`trajectory/transcript-scroll.ts`), and `runReads` the steps each opened
 * run read, so a pane mounted again draws them at once. Write them with
 * `updateViewState`; a fold with no preference starts closed. `answering`
 * holds the answer of a permission on its way, and `permissions` each
 * permission the session showed, so a new pane sends no second answer and a
 * subagent's call finds the mark of its answer.
 */

import type { Host, StepDto } from "@/api"

import type { DraftAttachment } from "./attachments"

/** A message the daemon refused, kept so it can be sent again or edited. */
export type FailedSend = {
  id: string
  text: string
  message: string
}

type ConsoleViewState = {
  draft: string
  /** What goes with the draft. */
  attachments: DraftAttachment[]
  /** Why the last input was refused, where the composer says it. */
  refusal: string | null
  /** The scroll box's offset, held where no block holds the place. */
  scrollTop: number
  /** The oldest turn id the console had loaded; a pane mounted again loads back to it. */
  oldest: string | undefined
  /** The count of steps before the oldest loaded page of each turn. */
  turnEarlier?: Record<string, number>
  /** The block at the top of the reader's view, by its key, and its offset from the top of the box. */
  anchor?: { key: string; offset: number }
  /** True while the view follows the newest output. */
  following: boolean
  /** True where the agent wrote output after the follow stopped: the `New output` mark. */
  newOutput?: boolean
  /** A fold preference per turn, run or plan id; a fold with none starts closed. */
  blockFolds: Record<string, boolean>
  /**
   * The groups and the step details the reader opened, by row id, and, by
   * run id, the ended steps a closed run holds open below its handle.
   */
  rowFolds: Record<string, boolean | string>
  /** The steps each opened run read, by run id. */
  runReads: Record<string, StepDto[]>
  /** The sends the daemon refused, each with its Retry and Edit. */
  failed: FailedSend[]
  /**
   * The answer of a permission on its way, until the permission closes or the
   * post fails: a pane mounted again sends no second answer for it.
   */
  answering?: { permission: string; option: string } | null
  /**
   * Each permission step the console has seen, by id, at its newest version:
   * a call of a subagent's lane, which the lane's route sends without its
   * permission, finds its answer here for its mark.
   */
  permissions?: Record<string, StepDto>
}

const initial: ConsoleViewState = {
  draft: "",
  attachments: [],
  refusal: null,
  scrollTop: 0,
  oldest: undefined,
  following: true,
  blockFolds: {},
  rowFolds: {},
  runReads: {},
  failed: [],
}

const states = new Map<string, ConsoleViewState>()

/**
 * The key of one console: the host and the session. Only `local` adds its
 * daemon address, since the settings can point it at another daemon; a named
 * host keeps its state when its address changes, as an ssh forward picks a new
 * port on each run.
 */
export function consoleViewKey(host: Host, baseUrl: string, sessionId: string): string {
  return `${host}\n${host === "local" ? baseUrl : ""}\n${sessionId}`
}

export function readViewState(key: string): ConsoleViewState {
  return states.get(key) ?? initial
}

const listeners = new Map<string, Set<() => void>>()

/** Merge `patch` into the console's state, and tell the panes showing it. */
export function updateViewState(key: string, patch: Partial<ConsoleViewState>): void {
  states.set(key, { ...readViewState(key), ...patch })
  for (const listener of listeners.get(key) ?? []) listener()
}

/** Call `listener` after every change to the console's state; returns the way to stop. */
export function watchViewState(key: string, listener: () => void): () => void {
  const set = listeners.get(key) ?? new Set()
  set.add(listener)
  listeners.set(key, set)
  return () => {
    set.delete(listener)
    if (set.size === 0) listeners.delete(key)
  }
}
