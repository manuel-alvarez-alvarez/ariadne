/**
 * The scroll of the transcript around a question and a permission (desktop-app,
 * "Lane of a request", "Causes that stop the follow", "Causes that resume the
 * follow", "Held block at the top edge", "Jump to latest"): keys and focus inside a question
 * form, an answer, a card that changes on its answer, when a question is in
 * view, and the overlay buttons over the end. Proven with real layout in Chromium and WebKit
 * (`@/test/browser-console`).
 */

import { screen, within } from "@testing-library/react"
import { expect, it } from "vitest"
import { userEvent } from "vitest/browser"

import type { QuestionDto, StepDto, TurnDto } from "@/api"
import {
  dragScrollBar,
  expectNear,
  filler,
  frames,
  fromEnd,
  jump,
  mountConsole,
  offset,
  posted,
  type Replies,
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
