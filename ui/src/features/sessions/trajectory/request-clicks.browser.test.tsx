/**
 * The first click on an option of an open request, and the waiting row
 * (desktop-app, "Live request of the turn console", "Lane of a request", "Jump to
 * latest", "Status rows under the input"): every open question draws its
 * form, a click on a choice of any of them picks it, makes that question
 * live and moves no row, `Jump to latest` takes no click aimed at an option,
 * and the waiting row shows in the status row, not over the transcript.
 * Proven with real layout and real pointer input in Chromium and WebKit
 * (`@/test/browser-console`).
 */

import { screen, within } from "@testing-library/react"
import { expect, it } from "vitest"
import { userEvent } from "vitest/browser"

import type { QuestionDto, StepDto } from "@/api"
import {
  clickAt,
  clickOn,
  dragScrollBar,
  expectNear,
  filler,
  frames,
  holdBack,
  jump,
  mountConsole,
  offset,
  posted,
  stubDaemon,
  transcript,
} from "@/test/browser-console"
import { aQuestionStep, aSnapshot, aTurn } from "@/test/trajectory"

type QuestionStep = Extract<StepDto, { type: "question" }>

const CHOICES = ["Postgres", "SQLite", "MySQL", "DuckDB"]

/** The open question the daemon lists for `step`: one field of four choices. */
function listedQuestion(step: QuestionStep): QuestionDto {
  return {
    id: step.request_id,
    session_id: "01JSESSBROWSER000000000001",
    created_at: step.created_at,
    message: step.question,
    schema: {
      type: "object",
      properties: {
        db: {
          type: "string",
          title: "Database",
          oneOf: CHOICES.map((name) => ({
            const: name.toLowerCase(),
            title: name,
            description: `Use ${name} for the store of the service.`,
          })),
        },
      },
    } as never,
  }
}

/**
 * A session with a turn that asks a question with a form, after two turns
 * that fill the box, and two turns under it.
 */
async function questionBetween() {
  const replies = stubDaemon()
  const earlier = filler(2)
  const base = aTurn({ state: "running", ended_at: null, answer: [] })
  const question = aQuestionStep(base.id, {
    options: CHOICES.map((name) => ({ id: name.toLowerCase(), label: name })),
  })
  const later = filler(2, 10)
  replies.questions = [listedQuestion(question)]
  mountConsole(aSnapshot([...earlier, { ...base, attention: [question] }, ...later]), "running")
  await expect.poll(() => form()).not.toBeNull()
  await frames()
  return { replies, question }
}

function form(): HTMLElement | null {
  return transcript().querySelector<HTMLElement>('[aria-label="Question form"]')
}

function choices(): HTMLElement[] {
  return Array.from(form()?.querySelectorAll<HTMLElement>("[data-choice]") ?? [])
}

function waiting() {
  return screen.queryByRole("button", { name: /waiting/ })
}

/** True where `button` lies over a part of `target`. */
function covers(button: HTMLElement | null, target: Element): boolean {
  if (!button) return false
  const over = button.getBoundingClientRect()
  const at = target.getBoundingClientRect()
  return (
    over.top < at.bottom && over.bottom > at.top && over.left < at.right && over.right > at.left
  )
}

/** The message of a question in the transcript. */
function messageOf(step: QuestionStep): HTMLElement {
  return transcript().querySelector<HTMLElement>(`[data-item="question:${step.id}"]`) as HTMLElement
}

/** The form card in the message of a question, where it draws one. */
function formOf(step: QuestionStep): HTMLElement | null {
  return messageOf(step).querySelector<HTMLElement>('[aria-label="Question form"]')
}

/** The choice of a question as it shows, by its label: a row of its form, or a numbered choice. */
function choiceOf(step: QuestionStep, label: string): HTMLElement {
  return within(messageOf(step)).getByText(label)
}

/**
 * A session of two turns that each ask a question with a form. The first is
 * live, as the oldest; the second, at the end, is in view.
 */
async function twoQuestions() {
  const replies = stubDaemon()
  const options = CHOICES.map((name) => ({ id: name.toLowerCase(), label: name }))
  const asked = aTurn({ answer: [] })
  const first = aQuestionStep(asked.id, {
    options,
    question: "Which database holds the store?",
    request_id: "01QUESTION0000000000000001",
  })
  const running = aTurn({ state: "running", ended_at: null, answer: [] })
  const second = aQuestionStep(running.id, {
    options,
    question: "Which database holds the cache?",
    request_id: "01QUESTION0000000000000002",
    created_at: "2026-11-14T10:00:41Z",
  })
  replies.questions = [listedQuestion(first), listedQuestion(second)]
  mountConsole(
    aSnapshot([
      { ...asked, attention: [first] },
      { ...running, attention: [second] },
    ]),
    "running",
  )
  await expect.poll(() => formOf(first)).not.toBeNull()
  await frames()
  return { replies, first, second }
}

/** The choice of `step` the tests click: its last, which shows at the end. */
function lastChoice(step: QuestionStep): HTMLElement {
  const choice = choiceOf(step, "DuckDB")
  const box = transcript()
  expect(offset(choice)).toBeGreaterThanOrEqual(0)
  expect(offset(choice) + choice.offsetHeight).toBeLessThanOrEqual(box.clientHeight)
  return choice
}

it("draws the form card of every open question, and only the live one is live", async () => {
  const { first, second } = await twoQuestions()
  await expect.poll(() => formOf(second)).not.toBeNull()
  for (const step of [first, second])
    expect(formOf(step)?.querySelectorAll("[data-choice]")).toHaveLength(CHOICES.length)
  expect(messageOf(first).hasAttribute("data-live")).toBe(true)
  expect(messageOf(second).hasAttribute("data-live")).toBe(false)
})

it("shows the waiting row in the status row under the transcript, over no transcript row, and moves no row as it shows and goes on a click", async () => {
  const { first, second } = await twoQuestions()
  const box = transcript()
  const region = box.getBoundingClientRect()
  // The live question is the first, above the view: the row shows.
  const waits = screen.getByRole("button", { name: "question waiting" })
  expect(waits.closest("[data-status-rows]")).not.toBeNull()
  expect(waits.getBoundingClientRect().top).toBeGreaterThanOrEqual(region.bottom)
  const rows = () => [offset(messageOf(first)), offset(messageOf(second)), box.scrollTop]
  const before = rows()
  const still = () => {
    for (const [index, at] of rows().entries()) expectNear(at, before[index] as number)
    expect(box.getBoundingClientRect()).toEqual(region)
  }

  // The question in view takes the keys: the row goes, and no row moves.
  ;(formOf(second) as HTMLElement).focus({ preventScroll: true })
  await frames()
  expect(waiting()).toBeNull()
  still()
  // The first takes them back: the row shows, and no row moves.
  ;(formOf(first) as HTMLElement).focus({ preventScroll: true })
  await frames()
  expect(waiting()).not.toBeNull()
  still()

  // A click on the row shows the first question, and the row goes.
  await clickOn(waiting() as HTMLElement)
  await frames()
  expect(waiting()).toBeNull()
  expect(offset(choiceOf(first, "Postgres"))).toBeGreaterThanOrEqual(0)
  expect(box.getBoundingClientRect()).toEqual(region)
})

it("makes the question whose form takes the keys live, and its key answers it alone", async () => {
  const { replies, first, second } = await twoQuestions()
  await expect.poll(() => formOf(second)).not.toBeNull()
  ;(formOf(second) as HTMLElement).focus({ preventScroll: true })
  await expect.poll(() => messageOf(second).hasAttribute("data-live")).toBe(true)
  expect(messageOf(first).hasAttribute("data-live")).toBe(false)

  await userEvent.keyboard("2")
  await expect
    .poll(() => posted(replies, `/questions/${second.request_id}/answer`))
    .toEqual([{ action: "accept", content: { db: "sqlite" } }])
  expect(posted(replies, `/questions/${first.request_id}/answer`)).toEqual([])
})

it("picks a choice of an open question that is not live on the first click, and makes it live", async () => {
  const { replies, first, second } = await twoQuestions()
  expect(messageOf(second).hasAttribute("data-live")).toBe(false)

  await clickOn(lastChoice(second))
  await expect
    .poll(() => posted(replies, `/questions/${second.request_id}/answer`))
    .toEqual([{ action: "accept", content: { db: "duckdb" } }])
  expect(posted(replies, `/questions/${first.request_id}/answer`)).toEqual([])
  expect(messageOf(second).hasAttribute("data-live")).toBe(true)
})

it("moves no transcript row on a click on a choice in view of an open question that is not live", async () => {
  const { replies, first, second } = await twoQuestions()
  const box = transcript()
  const choice = lastChoice(second)
  const before = {
    message: offset(messageOf(second)),
    choice: offset(choice),
    above: offset(messageOf(first)),
    top: box.scrollTop,
  }
  // The answer stays on its way: what the click alone does shows.
  const sent = holdBack()
  replies.held[`/questions/${second.request_id}/answer`] = sent.wait

  await clickOn(choice)
  await frames()
  expectNear(offset(messageOf(second)), before.message)
  expectNear(offset(choiceOf(second, "DuckDB")), before.choice)
  expectNear(offset(messageOf(first)), before.above)
  expectNear(box.scrollTop, before.top)
  expect(posted(replies, `/questions/${second.request_id}/answer`)).toHaveLength(1)
  sent.release()
})

it("gives a click aimed at a choice in the corner of Jump to latest to the choice", async () => {
  const { replies, question } = await questionBetween()
  const box = transcript()
  // The corner of Jump to latest: `right-3 bottom-2`, an icon button of 28 px.
  const corner = () => {
    const at = box.getBoundingClientRect()
    return { x: at.right - 12 - 14, y: at.bottom - 8 - 14 }
  }
  // The reader holds the view with the first choice across the corner.
  const choice = choices()[0] as HTMLElement
  const middle = offset(choice) + choice.offsetHeight / 2
  await dragScrollBar(box, box.scrollTop + middle - (corner().y - box.getBoundingClientRect().top))
  await frames()
  const { x, y } = corner()
  const at = choice.getBoundingClientRect()
  expect(at.top < y && at.bottom > y && at.left < x && at.right > x).toBe(true)
  expect(covers(jump(), choice)).toBe(false)

  await clickAt(x, y)
  await expect
    .poll(() => posted(replies, `/questions/${question.request_id}/answer`))
    .toEqual([{ action: "accept", content: { db: "postgres" } }])
})
