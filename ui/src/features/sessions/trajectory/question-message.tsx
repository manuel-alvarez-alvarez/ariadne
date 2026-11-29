/**
 * A question the agent asks, as a message of the transcript: the frame and
 * the header of the other messages under the label `Question`, the question
 * as Markdown, and each choice with its description. The recommended choice
 * has a `Recommended` mark and the agent's reason. The answer is a User
 * message after it, and a declined or cancelled question has one status
 * line. The answer bar above the composer answers an open one.
 */

import type { Host, QuestionDto, StepDto } from "@/api"
import { Badge } from "@/components/ui/badge"

import { MessageBox } from "../console/blocks"
import { FormCard } from "../console/form-card"
import { formQuestions } from "../console/form-questions"

type QuestionStep = Extract<StepDto, { type: "question" }>

/** Recolours the marker of the shared answer bar with the app's token, in both themes. */
const QUESTION_MARKER = "[&_.text-purple-500]:text-question-fg"

const CLOSED: Partial<Record<QuestionStep["state"], string>> = {
  declined: "Dismissed",
  cancelled: "Cancelled",
}

export function QuestionMessage({ step }: { step: QuestionStep }) {
  const closed = CLOSED[step.state]
  return (
    <div data-step-id={step.id} className="space-y-2">
      <MessageBox actor="Question" text={step.question}>
        {step.options.length > 0 ? (
          <ul aria-label="Choices" className="mt-1 space-y-1">
            {step.options.map((option) => (
              <li key={option.id} className="rounded px-2 py-1 ring-1 ring-inset ring-border/60">
                <span className="font-medium">{option.label}</span>
                {option.id === step.recommended ? (
                  <Badge variant="secondary" className="ml-2">
                    Recommended
                  </Badge>
                ) : null}
                {option.description ? (
                  <span className="block text-muted-foreground">{option.description}</span>
                ) : null}
                {option.id === step.recommended && step.recommendation_reason ? (
                  <span className="block text-muted-foreground italic">
                    {step.recommendation_reason}
                  </span>
                ) : null}
              </li>
            ))}
          </ul>
        ) : null}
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
