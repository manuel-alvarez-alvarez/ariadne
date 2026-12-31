/**
 * The live request: the one pending permission or open question that takes
 * the answer keys (sessions-terminals-and-logs,
 * "One question for each form step", "Permission picker under its call").
 *
 * The oldest pending permission is live by default, and with none the oldest
 * open question. A click on an open question, or on the call or an option of
 * a pending permission, makes that request live. It stays live while it is
 * open, also while the input box has the keys. When it closes, the default
 * picks the next one.
 *
 * Each request is an item of the transcript, with a stable key in the DOM
 * (`data-item`), so the console can tell whether it is in view and show it.
 */

import { createContext, useContext } from "react"

import type { Host, QuestionDto, StepDto } from "@/api"

import type { FormDraft } from "../console/form-card"

export type PermissionStep = Extract<StepDto, { type: "permission" }>
type QuestionStep = Extract<StepDto, { type: "question" }>

/** A request by its kind and its step id. */
export type RequestKey = { kind: "permission" | "question"; id: string }

/** The live request: the chosen one while it is open, else the default. */
export function liveRequest(
  chosen: RequestKey | undefined,
  permissions: readonly PermissionStep[],
  questions: readonly QuestionStep[],
): RequestKey | undefined {
  const open = (key: RequestKey) =>
    key.kind === "permission"
      ? permissions.some((one) => one.id === key.id)
      : questions.some((one) => one.id === key.id)
  if (chosen && open(chosen)) return chosen
  const permission = permissions[0]
  if (permission) return { kind: "permission", id: permission.id }
  const question = questions[0]
  return question ? { kind: "question", id: question.id } : undefined
}

/**
 * The options of the open requests in the DOM: the controls of a question's
 * form, and the options of a permission's picker. No button of the
 * transcript region lies over one of them.
 */
export const REQUEST_OPTIONS =
  '[data-form-question] :is(button, input), [data-request] [role="option"]'

/** The key of a request's item in the DOM. */
export function requestItem(key: RequestKey): string {
  return `${key.kind}:${key.id}`
}

/** An option whose answer lasts after this call. */
export function lasting(kind?: string | null): boolean {
  return kind === "allow_always" || kind === "reject_always"
}

/**
 * The option a new permission starts on: its first `allow_once`, else its
 * first option that is not `allow_always`. Where every option allows always,
 * none is picked (-1): Enter on a new request never gives a lasting allow.
 */
export function firstPick(options: readonly { kind?: string | null }[]): number {
  const once = options.findIndex((option) => option.kind === "allow_once")
  if (once !== -1) return once
  return options.findIndex((option) => option.kind !== "allow_always")
}

/** What the requests of the transcript ask of the console around them. */
export interface Requests {
  host: Host
  sessionId: string
  /** False where the session takes no answer: it ended. */
  open: boolean
  live?: RequestKey
  /** The pending permissions, oldest first. */
  pending: readonly PermissionStep[]
  /** The option the live permission has picked; -1 for none. */
  pick: number
  /** The answer on its way, by its permission and its option: it holds every other answer back. */
  answering: { permission: string; option: string } | null
  /** Every answered permission the session showed: the mark of a call in any lane. */
  answers: readonly PermissionStep[]
  /** The permission whose Enter was refused: the box cannot show its call with its pick. */
  blocked?: string | null
  /** The open questions the console read, with their forms. */
  questions: readonly QuestionDto[]
  /** The draft of each question's form, by question id: a switch of the live question keeps it. */
  drafts: Map<string, FormDraft>
  /** Make a request live. */
  select: (key: RequestKey) => void
  /**
   * A click on an option of a pending permission (sessions-terminals-and-logs,
   * "Permission picker under its call").
   */
  choose: (step: PermissionStep, index: number) => void
  /** The reader sent an answer to a question: the view follows the end again. */
  answered: () => void
}

export const RequestsContext = createContext<Requests | null>(null)

export function useRequests(): Requests | null {
  return useContext(RequestsContext)
}
