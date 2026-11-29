/**
 * A question the agent asks, as a message of the transcript: the frame and
 * the header of the other messages under the label `Question`, the question
 * as Markdown, and each choice with its description. A form the console has
 * read adds each of its questions: from the session's open questions, else
 * from the `question` event that asked it. The recommended choice has a
 * `Recommended` mark and the agent's reason. The answer is a User
 * message after it, and a declined or cancelled question has one status
 * line. The answer bar above the composer answers an open one.
 */

import { skipToken, useQuery } from "@tanstack/react-query"

import { type Host, type QuestionDto, qk, type StepDto } from "@/api"
import { Markdown } from "@/components/markdown"
import { Badge } from "@/components/ui/badge"

import { MessageBox } from "../console/blocks"
import { FormCard } from "../console/form-card"
import {
  choiceLabel,
  formFields,
  formQuestions,
  questionSteps,
  readQuestionForm,
} from "../console/form-questions"

type QuestionStep = Extract<StepDto, { type: "question" }>

/** Recolours the marker of the shared answer bar with the app's token, in both themes. */
const QUESTION_MARKER = "[&_.text-purple-500]:text-question-fg"

const CLOSED: Partial<Record<QuestionStep["state"], string>> = {
  declined: "Dismissed",
  cancelled: "Cancelled",
}

/** One choice as the transcript draws it, with the `(Recommended)` suffix read off its label. */
interface Choice {
  id: string
  label: string
  description?: string | null
  recommended: boolean
  reason?: string | null
}

/** One question of the message: a field of a form, or the step's own question. */
interface Part {
  key: string
  title?: string
  description?: string
  choices: Choice[]
}

function choiceOf(id: string, title: string, description?: string | null): Choice {
  return {
    id,
    label: choiceLabel(title),
    description,
    recommended: choiceLabel(title) !== title,
  }
}

/**
 * The questions of the message. A form the console has read gives each of its
 * questions, with its description and its choices: the step lists the first
 * choice field alone. Without it the step's own options are the choices.
 */
function partsOf(step: QuestionStep, form: QuestionDto | undefined): Part[] {
  if (form) {
    const steps = questionSteps(formFields(form.schema))
    return steps.map(({ field }) => ({
      key: field.key,
      title: steps.length > 1 && field.title !== field.key ? field.title : undefined,
      description: field.description,
      choices:
        field.kind.type === "single" || field.kind.type === "multi"
          ? field.kind.choices.map((choice) =>
              choiceOf(String(choice.value), choice.title, choice.description),
            )
          : [],
    }))
  }
  return [
    {
      key: step.id,
      choices: step.options.map((option) => {
        const choice = choiceOf(option.id, option.label, option.description)
        return option.id === step.recommended
          ? { ...choice, recommended: true, reason: step.recommendation_reason }
          : choice
      }),
    },
  ]
}

export function QuestionMessage({
  host,
  sessionId,
  step,
  form,
}: {
  host: Host
  sessionId: string
  step: QuestionStep
  /** The form the console read from its open questions, where it did. */
  form?: QuestionDto
}) {
  // Otherwise the question's own event holds its form, read once: it never changes.
  const read = useQuery({
    queryKey: qk.sessions.questionForm(host, sessionId, step.id),
    queryFn: form ? skipToken : () => readQuestionForm(host, sessionId, step.id),
    staleTime: Number.POSITIVE_INFINITY,
  })
  const shown = form ?? read.data ?? undefined
  const closed = CLOSED[step.state]
  return (
    <div data-step-id={step.id} className="space-y-2">
      <MessageBox actor="Question" text={step.question}>
        {partsOf(step, shown).map((part) => (
          <div key={part.key} className="mt-1">
            {part.title ? <strong className="block">{part.title}</strong> : null}
            {part.description ? <Markdown>{part.description}</Markdown> : null}
            {part.choices.length > 0 ? (
              <ul aria-label="Choices" className="mt-1 space-y-1">
                {part.choices.map((choice) => (
                  <li
                    key={choice.id}
                    className="rounded px-2 py-1 ring-1 ring-inset ring-border/60"
                  >
                    <span className="font-medium">{choice.label}</span>
                    {choice.recommended ? (
                      <Badge variant="secondary" className="ml-2">
                        Recommended
                      </Badge>
                    ) : null}
                    {choice.description ? (
                      <span className="block text-muted-foreground">{choice.description}</span>
                    ) : null}
                    {choice.reason ? (
                      <span className="block text-muted-foreground italic">{choice.reason}</span>
                    ) : null}
                  </li>
                ))}
              </ul>
            ) : null}
          </div>
        ))}
        {closed ? (
          <p role="status" className="mt-1 font-mono text-xs text-muted-foreground">
            {closed}
          </p>
        ) : null}
      </MessageBox>
      {step.state === "answered" && step.answer ? (
        <MessageBox actor="User" text={step.answer} />
      ) : null}
    </div>
  )
}

/**
 * The answer bar of an open question, with its form from the session's open
 * questions. It answers on the question's own route. Until the form is read
 * it draws nothing: the transcript shows the question.
 */
export function AnswerBar({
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
  if (!form) return null
  return (
    <div className={QUESTION_MARKER}>
      <FormCard host={host} sessionId={sessionId} question={form} live={live} />
    </div>
  )
}
