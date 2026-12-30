/**
 * The plan documents that are open for editing. They live outside the Plan
 * tab, so an unsaved draft is still there after a look at the console or at
 * another goal. They are gone when the app closes.
 */

import { create } from "zustand"

import type { Host, PlanDocumentDto } from "@/api"
import type { LineProblem } from "@/components/document-editor"

export interface PlanDraft {
  /** The revision the edit is on: what a save names, and what a change is counted from. */
  base: PlanDocumentDto
  text: string
}

interface PlanDrafts {
  /** By {@link draftKey}. An entry is a document in edit mode, changed or not. */
  drafts: Record<string, PlanDraft>
  setDraft: (key: string, draft: PlanDraft) => void
  dropDraft: (key: string) => void
}

export const draftKey = (host: Host, goalId: string) => `${host}/${goalId}`

export const usePlanDrafts = create<PlanDrafts>()((set) => ({
  drafts: {},
  setDraft: (key, draft) => set(({ drafts }) => ({ drafts: { ...drafts, [key]: draft } })),
  dropDraft: (key) =>
    set(({ drafts }) => {
      const { [key]: _dropped, ...rest } = drafts
      return { drafts: rest }
    }),
}))

/**
 * The problems of `from`, each on the line of `to` that its own line became.
 * The two texts differ in one run of lines between those they share at the
 * start and at the end; a problem inside that run keeps its place in it.
 */
export function moveProblems(
  problems: readonly LineProblem[],
  from: string,
  to: string,
): LineProblem[] {
  const before = from.split("\n")
  const after = to.split("\n")
  const shorter = Math.min(before.length, after.length)
  let head = 0
  while (head < shorter && before[head] === after[head]) head += 1
  let tail = 0
  while (tail < shorter - head && before.at(-1 - tail) === after.at(-1 - tail)) tail += 1
  const added = after.length - before.length
  return problems.map(({ line, message }) => {
    if (line <= head) return { line, message }
    if (line > before.length - tail) return { line: line + added, message }
    return { line: Math.max(1, Math.min(line, after.length - tail)), message }
  })
}
