/**
 * The find control above the turns. It searches what the console has
 * loaded: the prompt and the answer of each turn shown, and every step it
 * holds for them, live, in a loaded page, in the turn's attention or among its notices. Find
 * opens the matching block and moves the reading place. A search on the
 * daemon is not part of it: the line under the results says when older
 * turns are not loaded yet, and loads them on request.
 */

import type { QuestionDto, StepDto, TurnDto } from "@/api"

import { choiceLabel, formFields, questionSteps } from "../console/form-questions"
import { TranscriptFind } from "../console/transcript-find"
import { contentText, foldSteps, promptText, type StepPage } from "./store"

export function TrajectoryFind({
  turns,
  pages,
  forms = {},
  older,
  loading,
  loadOlder,
  onReveal,
}: {
  turns: readonly TurnDto[]
  pages: Readonly<Record<string, StepPage>>
  /** The forms the console has read, by question id: the transcript draws their choices. */
  forms?: Readonly<Record<string, QuestionDto>>
  older: boolean
  loading: boolean
  loadOlder: () => void
  onReveal?: (id: string) => void
}) {
  return (
    <TranscriptFind
      entries={findEntries(turns, pages, forms)}
      older={older}
      loading={loading}
      loadOlder={loadOlder}
      onReveal={onReveal}
    />
  )
}

/** The text of each loaded turn and step, in the turns' order, each step once. */
function findEntries(
  turns: readonly TurnDto[],
  pages: Readonly<Record<string, StepPage>>,
  forms: Readonly<Record<string, QuestionDto>>,
): { id: string; text: string }[] {
  return turns.flatMap((turn) => {
    const entries: { id: string; text: string }[] = []
    if (turn.prompt?.brief) entries.push({ id: `${turn.id}:brief`, text: turn.prompt.brief })
    if (turn.prompt) entries.push({ id: `${turn.id}:prompt`, text: promptText(turn.prompt) })
    const seen = new Set<string>()
    for (const step of [
      ...foldSteps(turn, pages[turn.id]).steps,
      ...turn.shown,
      ...turn.attention,
      ...turn.notices,
    ]) {
      if (seen.has(step.id)) continue
      seen.add(step.id)
      entries.push({ id: step.id, text: stepText(step, forms) })
    }
    const answer = contentText(turn.answer)
    if (answer && (!turn.answer_step_id || !seen.has(turn.answer_step_id)))
      entries.push({ id: `${turn.id}:answer`, text: answer })
    return entries.filter((entry) => entry.text.length > 0)
  })
}

/** What a reader sees of a step, as one text. */
function stepText(step: StepDto, forms: Readonly<Record<string, QuestionDto>>): string {
  switch (step.type) {
    case "message":
    case "thought":
      return contentText(step.content)
    case "tool_call":
      return [step.title, step.subject, step.preview].filter(Boolean).join("\n")
    case "permission":
      return [step.tool.title, step.tool.subject, step.question, step.answer?.label]
        .filter(Boolean)
        .join("\n")
    case "question":
      // The form lists every choice the transcript draws; the step's options are its first field's.
      return [
        step.hint,
        step.question,
        ...(forms[step.request_id]
          ? formText(forms[step.request_id], step.question)
          : step.options.map((option) => option.label)),
        step.answer,
      ]
        .filter(Boolean)
        .join("\n")
    case "note":
      return step.text
    case "error":
      return [step.text, step.diagnosis].filter(Boolean).join("\n")
    case "subagent":
      return [step.title, step.task].filter(Boolean).join("\n")
    case "compaction":
      return [contentText(step.summary), step.error].filter(Boolean).join("\n")
  }
}

/** The titles, descriptions and choices of every question of a form the transcript draws. */
function formText(form: QuestionDto | undefined, question: string): string[] {
  if (!form) return []
  return questionSteps(formFields(form.schema)).flatMap(({ field }) => [
    field.title === field.key || question.includes(field.title) ? "" : field.title,
    field.description ?? "",
    ...(field.kind.type === "single" || field.kind.type === "multi"
      ? field.kind.choices.flatMap((choice) => [
          choiceLabel(choice.title),
          choice.description ?? "",
        ])
      : []),
  ])
}
