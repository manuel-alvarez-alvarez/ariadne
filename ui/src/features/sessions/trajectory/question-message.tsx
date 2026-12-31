/**
 * A question the agent asks, as a message of the transcript (sessions-terminals-and-logs,
 * "One question for each form step", "Head of an open question", "Folded row of a closed question").
 *
 * An open question is a message with the head `◇ Question`: the question as
 * Markdown, then each choice with its description and the `recommended` tag.
 * Each open question holds its form in its message, read from the session's
 * open questions, and answers on the question's own route. The live question
 * (`live-request.ts`) is the one that takes the answer keys: a click or the
 * focus in another question's message makes that one live, and the first
 * click on a choice also picks it. A question with no form read shows its
 * choices as a plain numbered list.
 *
 * A question that is over is one folded row of what came of it: `✓ Answered
 * · <answer>`, `⊘ Declined` or `⊘ Cancelled`. Opened, it shows the whole
 * question and its choices, then its answer as a User message, or one status
 * line.
 */

import { ChevronDownIcon, ChevronRightIcon } from "lucide-react"

import type { QuestionDto, StepDto } from "@/api"
import { Markdown } from "@/components/markdown"
import { cn } from "@/lib/format"

import { MessageBox } from "../console/blocks"
import { ChoiceKey } from "../console/choice-key"
import { FormCard } from "../console/form-card"
import { choiceLabel, formFields, formQuestions, questionSteps } from "../console/form-questions"
import { requestItem, useRequests } from "./live-request"
import { useRowFold } from "./row-folds"

type QuestionStep = Extract<StepDto, { type: "question" }>

/** Recolours the marker of the shared form with the app's token, in both themes. */
const QUESTION_MARKER = "[&_.text-purple-500]:text-question-fg"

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
 * The fields an ended question draws. An `_other` field draws as part of its
 * choice question; a `_custom` one keeps its own title and description.
 */
function drawnFields(fields: ReturnType<typeof formFields>) {
  const joined = new Set(questionSteps(fields).map(({ custom }) => custom?.key))
  return fields.filter((field) => !(field.key.endsWith("_other") && joined.has(field.key)))
}

/**
 * The questions of the message. A form the console has read gives each of its
 * questions, with its description and its choices: the step lists the first
 * choice field alone. Without it the step's own options are the choices.
 */
function partsOf(step: QuestionStep, form: QuestionDto | undefined): Part[] {
  if (step.form || form) {
    const steps = step.form
      ? drawnFields(formFields(step.form)).map((field) => ({ field }))
      : questionSteps(formFields(form?.schema))
    return steps.map(({ field }) => ({
      key: field.key,
      title:
        // A field with no title falls back to its key. With several fields the key
        // tells them apart; a lone field is the question itself.
        steps.length > 1 || (field.title !== field.key && !step.question.includes(field.title))
          ? field.title
          : undefined,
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

/** The questions of a message, each with its numbered choices. */
function Parts({ parts }: { parts: Part[] }) {
  return parts.map((part) => (
    <div key={part.key} className="mt-1">
      {part.title ? <strong className="block">{part.title}</strong> : null}
      {part.description ? <Markdown>{part.description}</Markdown> : null}
      {part.choices.length > 0 ? (
        <ol aria-label="Choices" className="mt-1 space-y-0.5 font-mono text-xs">
          {part.choices.map((choice, index) => (
            <li key={choice.id} className="flex gap-2">
              <ChoiceKey n={index + 1} />
              <span className="min-w-0 pt-0.5">
                <span className="text-foreground">{choice.label}</span>
                {choice.recommended ? <span className="text-primary"> recommended</span> : null}
                {choice.description ? (
                  <span className="block text-muted-foreground">{choice.description}</span>
                ) : null}
                {choice.reason ? (
                  <span className="block text-muted-foreground italic">{choice.reason}</span>
                ) : null}
              </span>
            </li>
          ))}
        </ol>
      ) : null}
    </div>
  ))
}

const ENDED: Record<Exclude<QuestionStep["state"], "open">, { mark: string; word: string }> = {
  answered: { mark: "✓", word: "Answered" },
  declined: { mark: "⊘", word: "Declined" },
  cancelled: { mark: "⊘", word: "Cancelled" },
}

export function QuestionMessage({ step, form }: { step: QuestionStep; form?: QuestionDto }) {
  if (step.state !== "open") return <EndedQuestion step={step} form={form} />
  return <OpenQuestion step={step} form={form} />
}

function OpenQuestion({ step, form }: { step: QuestionStep; form?: QuestionDto }) {
  const requests = useRequests()
  const key = { kind: "question", id: step.id } as const
  const live = requests?.live?.kind === "question" && requests.live.id === step.id
  const listed = requests?.questions.find((one) => one.id === step.request_id)
  // Every open question draws its form: a click on a choice of one that is
  // not live picks the choice, and the card does not change under the click.
  const card = listed ? formQuestions([], [listed])[0] : undefined
  const select = () => {
    if (!live) requests?.select(key)
  }
  return (
    <div
      data-step-id={step.id}
      data-item={requestItem(key)}
      data-live={live || undefined}
      onClickCapture={select}
      // The form that has the focus takes the keys: its question is live.
      onFocusCapture={select}
    >
      <MessageBox actor="Question" text={step.question}>
        {card && requests ? (
          <div className={cn("mt-1", QUESTION_MARKER)}>
            <FormCard
              host={requests.host}
              sessionId={requests.sessionId}
              question={card}
              live={requests.open}
              autoFocus={false}
              onSent={requests.answered}
              draft={requests.drafts.get(card.id)}
              onDraft={(draft) => requests.drafts.set(card.id, draft)}
            />
          </div>
        ) : (
          <Parts parts={partsOf(step, form)} />
        )}
      </MessageBox>
    </div>
  )
}

function EndedQuestion({ step, form }: { step: QuestionStep; form?: QuestionDto }) {
  const [open, toggle] = useRowFold(`question:${step.id}`)
  const ended = ENDED[step.state as keyof typeof ENDED]
  const answer =
    step.state === "answered" && step.answer
      ? step.answer
          .split("\n")
          .map((line) => line.trim())
          .filter(Boolean)
          .join(" · ")
      : ""
  const Chevron = open ? ChevronDownIcon : ChevronRightIcon
  return (
    <div data-step-id={step.id} data-item={`question:${step.id}`} className="space-y-1">
      <button
        type="button"
        aria-expanded={open}
        onClick={toggle}
        className="flex min-h-7 w-full min-w-0 cursor-pointer items-center gap-1.5 rounded-md px-2 py-1.5 text-left font-mono text-xs outline-none hover:bg-muted/60 focus-visible:ring-3 focus-visible:ring-ring/50"
      >
        <Chevron aria-hidden className="size-3.5 shrink-0 text-muted-foreground" />
        <span
          aria-hidden
          className={step.state === "answered" ? "text-status-done-fg" : "text-muted-foreground"}
        >
          {ended.mark}
        </span>
        <span className="shrink-0">{ended.word}</span>
        {answer ? (
          <span title={answer} className="min-w-0 truncate text-muted-foreground">
            · {answer}
          </span>
        ) : null}
      </button>
      {open ? (
        <>
          <MessageBox actor="Question" text={step.question}>
            <Parts parts={partsOf(step, form)} />
            {step.state !== "answered" ? (
              <p role="status" className="mt-1 font-mono text-xs text-muted-foreground">
                {step.state}
              </p>
            ) : null}
          </MessageBox>
          {step.state === "answered" && step.answer ? (
            <MessageBox actor="User" text={step.answer} />
          ) : null}
        </>
      ) : null}
    </div>
  )
}
