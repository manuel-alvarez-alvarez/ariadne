/**
 * The source text of an item of the transcript, for `y` (sessions-terminals-and-logs,
 * "Copy of the item at the cursor", "Copy of a message or a question"): a prompt, a message and an
 * answer copy their own text, not the text as drawn.
 * `undefined` for any other item, which copies what it shows.
 */

import type { TurnDto } from "@/api"

import { contentText, promptText, type StepPage } from "./store"

export function itemSourceText(
  key: string,
  turns: readonly TurnDto[],
  pages: Readonly<Record<string, StepPage>>,
): string | undefined {
  const at = key.indexOf(":")
  const kind = key.slice(0, at)
  const id = key.slice(at + 1)
  if (kind === "prompt") {
    const prompt = turns.find((turn) => turn.id === id)?.prompt
    return prompt ? promptText(prompt) : undefined
  }
  if (kind === "brief") return turns.find((turn) => turn.id === id)?.prompt?.brief ?? undefined
  if (kind === "answer") {
    const answer = turns.find((turn) => turn.id === id)?.answer
    return answer ? contentText(answer) : undefined
  }
  if (kind !== "message") return undefined
  for (const turn of turns) {
    for (const step of [...(pages[turn.id]?.steps ?? []), ...turn.steps, ...turn.shown])
      if (step.id === id && step.type === "message") return contentText(step.content)
  }
  return undefined
}
