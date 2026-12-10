/**
 * The first click on an option of an open request, and the waiting row
 * (spec 015, rules 89c, 89d, 96h and 99b): every open question draws its
 * form, a click on a choice of any of them picks it, makes that question
 * live and moves no row, `Jump to latest` takes no click aimed at an option,
 * and the waiting row shows in the status row, not over the transcript.
 * Proven with real layout and real pointer input in Chromium and WebKit
 * (`@/test/browser-console`).
 */

import { screen, within } from "@testing-library/react"
import { expect, it } from "vitest"
import { userEvent } from "vitest/browser"

import type { QuestionDto, StepDto, TurnDto } from "@/api"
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
  type Replies,
  scrollToShow,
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
 * A session with a turn that asks a question with a form, after turns that
 * fill the box, and `after` turns under it.
 */
async function questionLast(
  after = 0,
  message?: string,
): Promise<{
  replies: Replies
  turn: TurnDto
  question: QuestionStep
  earlier: TurnDto[]
  later: TurnDto[]
}> {
  const replies = stubDaemon()
  const earlier = filler(5)
  const later = filler(after, 10)
  const base = aTurn({ state: "running", ended_at: null, answer: [] })
  const question = aQuestionStep(base.id, {
    options: CHOICES.map((name) => ({ id: name.toLowerCase(), label: name })),
    ...(message ? { question: message } : {}),
  })
  replies.questions = [listedQuestion(question)]
  const turn = { ...base, attention: [question] }
  mountConsole(aSnapshot([...earlier, turn, ...later]), "running")
  await expect.poll(() => form()).not.toBeNull()
  await frames()
  return { replies, turn, question, earlier, later }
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
 * A session whose running turn asks two questions with forms, after turns
 * that fill the box, and `after` turns under it. The first is live.
 */
async function twoQuestions(after = 0) {
  const replies = stubDaemon()
  const earlier = filler(5)
  const base = aTurn({ state: "running", ended_at: null, answer: [] })
  const options = CHOICES.map((name) => ({ id: name.toLowerCase(), label: name }))
  const first = aQuestionStep(base.id, {
    options,
    question: "Which database holds the store?",
    request_id: "01QUESTION0000000000000001",
  })
  const second = aQuestionStep(base.id, {
    options,
    question: "Which database holds the cache?",
    request_id: "01QUESTION0000000000000002",
    created_at: "2026-11-14T10:00:41Z",
  })
  replies.questions = [listedQuestion(first), listedQuestion(second)]
  // The attention of a turn lists the newest first.
  const turn = { ...base, attention: [second, first] }
  const later = filler(after, 10)
  mountConsole(aSnapshot([...earlier, turn, ...later]), "running")
  await expect.poll(() => formOf(first)).not.toBeNull()
  await frames()
  return { replies, turn, first, second, later }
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
  await questionLast()
  const box = transcript()
  const region = box.getBoundingClientRect()
  const message = box.querySelector('[data-item^="question:"]') as HTMLElement
  // The reader scrolls up until the options of the live question are out of view.
  const top = box.scrollTop + offset(message) - box.clientHeight + 40
  await dragScrollBar(box, top)
  // The check runs once a frame after a scroll: the frames have drawn the row.
  await frames()
  const waits = screen.getByRole("button", { name: "question waiting" })

  expect(waits.closest("[data-status-rows]")).not.toBeNull()
  const row = waits.getBoundingClientRect()
  expect(row.top).toBeGreaterThanOrEqual(region.bottom)
  // The transcript keeps its box and its offset: the row took no room of it.
  expect(box.getBoundingClientRect()).toEqual(region)
  expectNear(box.scrollTop, top)

  // A click on the row shows the question, and the row goes.
  await clickOn(waits)
  await frames()
  expect(waiting()).toBeNull()
  expect(offset(choices()[0] as HTMLElement)).toBeGreaterThanOrEqual(0)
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
  // The reader brings the question that is not live into view.
  await scrollToShow(messageOf(second))

  await clickOn(choiceOf(second, "SQLite"))
  await expect
    .poll(() => posted(replies, `/questions/${second.request_id}/answer`))
    .toEqual([{ action: "accept", content: { db: "sqlite" } }])
  expect(posted(replies, `/questions/${first.request_id}/answer`)).toEqual([])
  expect(messageOf(second).hasAttribute("data-live")).toBe(true)
})

it("moves no transcript row on a click on a choice in view of an open question that is not live", async () => {
  const { replies, second, later } = await twoQuestions(2)
  const box = transcript()
  // The reader holds the view with the second question at the top and the turn under it in view.
  await dragScrollBar(box, box.scrollTop + offset(messageOf(second)) - 20)
  await frames()
  const next = box.querySelector(`[data-turn-id="${(later[0] as TurnDto).id}"]`) as HTMLElement
  const choice = choiceOf(second, "SQLite")
  expect(offset(choice)).toBeLessThan(box.clientHeight - 40)
  const before = { message: offset(messageOf(second)), next: offset(next), top: box.scrollTop }
  // The answer stays on its way: what the click alone does shows.
  const sent = holdBack()
  replies.held[`/questions/${second.request_id}/answer`] = sent.wait

  await clickOn(choice)
  await frames()
  expectNear(offset(messageOf(second)), before.message)
  expectNear(offset(next), before.next)
  expectNear(box.scrollTop, before.top)
  expect(posted(replies, `/questions/${second.request_id}/answer`)).toHaveLength(1)
  sent.release()
})

it("gives a click aimed at a choice in the corner of Jump to latest to the choice", async () => {
  const { replies, question } = await questionLast(2)
  const box = transcript()
  // The corner of Jump to latest: `right-3 bottom-2`, an icon button of 28 px.
  const corner = () => {
    const at = box.getBoundingClientRect()
    return { x: at.right - 12 - 14, y: at.bottom - 8 - 14 }
  }
  // With no option under the corner, the button shows.
  await dragScrollBar(box, 0)
  await frames()
  expect(jump()).not.toBeNull()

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
