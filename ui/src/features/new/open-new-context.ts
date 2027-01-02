/**
 * How a screen opens the New dialog, which the shell mounts once
 * (`new-dialog-provider.tsx`). It is a module of its own so a screen, and its
 * test, does not import the dialog for it.
 */

import { createContext, type RefObject, useContext } from "react"

import type { Host } from "@/api"

/** What the dialog is filled from when it opens from an issue. */
export interface IssueStart {
  title: string
  description: string
  /** The repository's id on `local`, where every task is created. */
  repository_id: string
  issue_url: string
  /** The host the task runs on. */
  host: Host
}

export interface NewRequest {
  issue?: IssueStart
  /** What takes the keyboard back when the dialog closes. */
  finalFocus?: RefObject<HTMLButtonElement | null>
}

/** Opens nothing where no provider is mounted. */
export const OpenNewContext = createContext<(request: NewRequest) => void>(() => {})

export function useOpenNew(): (request: NewRequest) => void {
  return useContext(OpenNewContext)
}
