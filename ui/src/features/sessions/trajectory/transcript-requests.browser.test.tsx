/**
 * The scroll of the transcript around a question and a permission (spec
 * 015, rules 89d, 96c to 96e and 96h): keys and focus inside a question
 * form, an answer, a card that changes on its answer, when a question is in
 * view, the overlay buttons over the end, the waiting row in the status
 * row, and the first click on an option of an open request. Proven with real layout in Chromium and WebKit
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
  fromEnd,
  holdBack,
  jump,
  mountConsole,
  offset,
  posted,
  type Replies,
  scrollToShow,
  stream,
  streamStep,
  stubDaemon,
  transcript,
  turnWheel,
} from "@/test/browser-console"
import { aPermissionStep, aQuestionStep, aSnapshot, aToolStep, aTurn } from "@/test/trajectory"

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

/** The stream tells that `question` got an answer elsewhere, as the terminal gives it. */
function answeredElsewhere(turn: TurnDto, question: QuestionStep) {
  return stream([
    {
      op: "turn_upsert",
      turn: { ...turn, attention: [{ ...question, state: "answered", answer: "postgres" }] },
    },
  ])
}

it("keeps the follow on an arrow key inside a question form", async () => {
  const { turn } = await questionLast()
  expect(fromEnd()).toBeLessThan(1)
  choices()[0]?.focus({ preventScroll: true })

  for (const key of ["{ArrowUp}", "{ArrowUp}", "{ArrowDown}"]) {
    await userEvent.keyboard(key)
    await frames()
    expect(jump()).toBeNull()
  }
  await streamStep(turn)
  expect(fromEnd()).toBeLessThan(1)
  expect(jump()).toBeNull()
})

it("does not scroll the transcript on a focus change inside a question form", async () => {
  await questionLast()
  // The reader holds the view with the first choice at the bottom edge: the rest are under it.
  const first = choices()[0] as HTMLElement
  const box = transcript()
  await dragScrollBar(box, box.scrollTop + offset(first) - box.clientHeight + 4)
  await frames()
  expect(jump()).not.toBeNull()
  const top = box.scrollTop
  first.focus({ preventScroll: true })

  for (const key of ["{ArrowDown}", "{ArrowDown}", "{ArrowUp}", "{Backspace}"]) {
    await userEvent.keyboard(key)
    await frames()
    expectNear(box.scrollTop, top)
    expect(jump()).not.toBeNull()
  }
})

it("keeps the follow on a focus change inside a question form", async () => {
  const { turn } = await questionLast()
  choices()[3]?.focus({ preventScroll: true })

  for (const key of ["{ArrowDown}", "{Backspace}", "{ArrowUp}"]) {
    await userEvent.keyboard(key)
    await frames()
    expect(jump()).toBeNull()
  }
  await streamStep(turn)
  expect(fromEnd()).toBeLessThan(1)
})

it("follows the end again on an answer to a question", async () => {
  const { replies, turn, question } = await questionLast()
  await turnWheel(-40, 1)
  expect(jump()).not.toBeNull()

  await userEvent.click(within(form() as HTMLElement).getByRole("button", { name: /SQLite/ }))
  await expect
    .poll(() => posted(replies, `/questions/${question.request_id}/answer`))
    .toHaveLength(1)
  await expect.poll(jump).toBeNull()
  expect(fromEnd()).toBeLessThan(1)
  // The card folds to one row as the answer lands: the view stays at the end.
  await answeredElsewhere(turn, question)
  await streamStep(turn)
  expect(fromEnd()).toBeLessThan(1)
})

/** A session whose first turn waits on a permission, with turns after it that fill the box. */
async function permissionFirst() {
  const replies = stubDaemon()
  const turn = aTurn({ state: "running", ended_at: null, answer: [] })
  const permission = aPermissionStep(turn.id)
  const call = aToolStep(turn.id, {
    title: "Bash",
    subject: "rm -rf build",
    status: "pending",
    ended_at: null,
    tool_call_id: permission.tool_call_id,
  })
  const later = filler(5)
  mountConsole(
    aSnapshot([{ ...turn, steps: [call], attention: [permission] }, ...later]),
    "running",
  )
  await frames(2)
  ;(transcript().querySelector("[data-run-handle]") as HTMLElement).click()
  await expect
    .poll(() => transcript().querySelector(`[data-request="${permission.id}"]`))
    .not.toBeNull()
  await frames(2)
  const block = () =>
    transcript().querySelector<HTMLElement>(`[data-request="${permission.id}"]`) as HTMLElement
  return { replies, turn, permission, call, later, block }
}

it("follows the end again on an answer to a permission, also after a click on its option out of view stopped the follow", async () => {
  const { replies, block } = await permissionFirst()
  const box = transcript()
  // The call is just above the top edge, its options in view.
  const callRow = block().querySelector("[data-request-call]") as HTMLElement
  await dragScrollBar(box, box.scrollTop + offset(callRow) + callRow.offsetHeight + 2)
  await frames()

  await userEvent.click(within(block()).getByRole("option", { name: /Reject/ }))
  await frames()
  expect(posted(replies, "/console/input")).toEqual([])
  expect(jump()).not.toBeNull()

  await userEvent.click(within(block()).getByRole("option", { name: /Reject/ }))
  await expect.poll(() => posted(replies, "/console/input")).toEqual([{ text: "reject" }])
  await expect.poll(jump).toBeNull()
  expect(fromEnd()).toBeLessThan(1)
})

it("holds the view when a question card above folds as it gets an answer", async () => {
  const { turn, question, later } = await questionLast(2)
  // The reader holds the view with the form crossing the top edge.
  const box = transcript()
  const card = form() as HTMLElement
  await dragScrollBar(box, box.scrollTop + offset(card) + card.offsetHeight / 2)
  await frames()
  expect(jump()).not.toBeNull()
  const next = box.querySelector(`[data-turn-id="${(later[0] as TurnDto).id}"]`) as HTMLElement
  const before = offset(next)

  await answeredElsewhere(turn, question)
  // The card is now one row: the turn under it, which the reader read on, holds its place.
  expect(form()).toBeNull()
  expectNear(offset(next), before)
})

it("holds the block at the top when a card under it folds or goes as it gets an answer", async () => {
  const { turn, question, earlier } = await questionLast()
  const box = transcript()
  const last = earlier.at(-1) as TurnDto
  const article = box.querySelector(`[data-turn-id="${last.id}"]`) as HTMLElement
  await dragScrollBar(box, box.scrollTop + offset(article) + 10)
  await frames()
  const before = offset(article)

  await answeredElsewhere(turn, question)
  expect(form()).toBeNull()
  expectNear(offset(article), before)
})

it("holds the view when a permission card at the top edge goes as it gets an answer", async () => {
  const { turn, permission, call, later, block } = await permissionFirst()
  const box = transcript()
  const options = within(block()).getByRole("listbox")
  // The reader holds the view with the options crossing the top edge.
  await dragScrollBar(box, box.scrollTop + offset(options) + 10)
  await frames()
  expect(jump()).not.toBeNull()
  const next = box.querySelector(`[data-turn-id="${(later[0] as TurnDto).id}"]`) as HTMLElement
  const before = offset(next)

  await stream([
    {
      op: "item_upsert",
      step: {
        ...permission,
        state: "answered",
        answer: { label: "Allow once", option_id: "allow" },
      },
    },
    { op: "turn_upsert", turn: { ...turn, steps: [call], attention: [] } },
  ])
  expect(box.querySelector(`[data-request="${permission.id}"]`)).toBeNull()
  // The block under the card is the one the reader read on: it holds its place.
  expectNear(offset(next), before)
})

/** True where `button` lies over a part of `target`. */
function covers(button: HTMLElement | null, target: Element): boolean {
  if (!button) return false
  const over = button.getBoundingClientRect()
  const at = target.getBoundingClientRect()
  return (
    over.top < at.bottom && over.bottom > at.top && over.left < at.right && over.right > at.left
  )
}

/** The options of the permission card of `step`. */
function optionsOf(step: StepDto): HTMLElement[] {
  return Array.from(
    transcript().querySelectorAll<HTMLElement>(`[data-request="${step.id}"] [role="option"]`),
  )
}

it("puts no Jump to latest button over the last option of a permission at the end", async () => {
  stubDaemon()
  const earlier = filler(5)
  const turn = aTurn({ state: "running", ended_at: null, answer: [] })
  const permission = aPermissionStep(turn.id)
  mountConsole(aSnapshot([...earlier, { ...turn, attention: [permission] }]), "running")
  await frames()
  // A wheel turn up of one pixel stops the follow with the view at the end.
  await turnWheel(-1, 1)
  expect(jump()).not.toBeNull()
  expect(fromEnd()).toBeLessThanOrEqual(2)
  expect(covers(jump(), optionsOf(permission).at(-1) as HTMLElement)).toBe(false)
})

it("puts no waiting button over the last option of a permission at the end", async () => {
  stubDaemon()
  const first = aTurn({ state: "running", ended_at: null, answer: [] })
  const live = aPermissionStep(first.id)
  const last = aTurn({ answer: [] })
  const other = aPermissionStep(last.id)
  mountConsole(
    aSnapshot([{ ...first, attention: [live] }, ...filler(5), { ...last, attention: [other] }]),
    "running",
  )
  await frames()
  // The oldest permission is live, and out of view: the other one is at the end.
  const waits = await screen.findByRole("button", { name: "permission waiting" })
  expect(fromEnd()).toBeLessThan(1)
  expect(covers(waits, optionsOf(other).at(-1) as HTMLElement)).toBe(false)
})

it("shows the waiting button while most options of a question are out of view, also with the head of its form in view", async () => {
  await questionLast()
  expect(waiting()).toBeNull()
  // The reader scrolls up until only the head of the question shows at the bottom edge.
  const box = transcript()
  const message = box.querySelector('[data-item^="question:"]') as HTMLElement
  await dragScrollBar(box, box.scrollTop + offset(message) - box.clientHeight + 60)
  await frames()
  expect(offset(choices()[0] as HTMLElement)).toBeGreaterThan(box.clientHeight - 30)
  await expect.poll(waiting).not.toBeNull()

  // With every option in view, it goes.
  await dragScrollBar(box, box.scrollHeight)
  await frames()
  await expect.poll(waiting).toBeNull()
})

it("shows the options of a question with a long message on a click on the waiting button", async () => {
  await questionLast(3, "Long question text. ".repeat(300))
  const waits = await screen.findByRole("button", { name: "question waiting" })

  await userEvent.click(waits)
  await frames(2)
  const box = transcript()
  const first = choices()[0] as HTMLElement
  expect(offset(first)).toBeGreaterThanOrEqual(0)
  expect(offset(first)).toBeLessThan(box.clientHeight / 2)
  await expect.poll(waiting).toBeNull()
})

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

it("shows the waiting row in the status row under the transcript, over no transcript row, and moves no row as it shows and goes", async () => {
  await questionLast()
  const box = transcript()
  const region = box.getBoundingClientRect()
  const message = box.querySelector('[data-item^="question:"]') as HTMLElement
  // The reader scrolls up until the options of the live question are out of view.
  const top = box.scrollTop + offset(message) - box.clientHeight + 40
  await dragScrollBar(box, top)
  await frames()
  const waits = await screen.findByRole("button", { name: "question waiting" })
  await frames()

  expect(waits.closest("[data-status-rows]")).not.toBeNull()
  const row = waits.getBoundingClientRect()
  expect(row.top).toBeGreaterThanOrEqual(region.bottom)
  // The transcript keeps its box and its offset: the row took no room of it.
  expect(box.getBoundingClientRect()).toEqual(region)
  expectNear(box.scrollTop, top)

  await dragScrollBar(box, box.scrollHeight)
  await expect.poll(waiting).toBeNull()
  expect(box.getBoundingClientRect()).toEqual(region)
})

it("draws the form card of every open question, and only the live one is live", async () => {
  const { first, second } = await twoQuestions()
  await expect.poll(() => formOf(second)).not.toBeNull()
  for (const step of [first, second])
    expect(formOf(step)?.querySelectorAll("[data-choice]")).toHaveLength(CHOICES.length)
  expect(messageOf(first).hasAttribute("data-live")).toBe(true)
  expect(messageOf(second).hasAttribute("data-live")).toBe(false)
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
