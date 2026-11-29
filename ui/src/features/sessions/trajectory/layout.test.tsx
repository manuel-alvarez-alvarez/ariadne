// @vitest-environment jsdom

/**
 * The spacing, click targets and frames of the turn console. jsdom lays
 * nothing out, so these tests read the classes the DOM carries; the heights
 * and gaps they give are the browser probe of spec 015, rule 112a.
 */

import { fireEvent, render, screen, waitFor } from "@testing-library/react"
import { expect, it, vi } from "vitest"

import type { StepDto, TurnDto } from "@/api"
import { CodeBlock } from "@/components/code-block"
import { formatClock } from "@/lib/format"
import { daemonFetch } from "@/test/harness"
import { aMessageStep, anId, aSubagentStep, aToolStep, aTurn, text } from "@/test/trajectory"
import { MessageBox, PermissionPicker } from "../console/blocks"
import { Composer } from "../console/composer"
import { FullViewContext } from "./full-view-context"
import { NoticeLine } from "./notices"
import { PlanLine } from "./plan"
import { StepRow } from "./step-row"
import { SubagentStrip } from "./subagent-strip"
import { TurnView } from "./turn-view"

type Run = Extract<TurnDto["segments"][number], { type: "run" }>

function renderTurn(turn: TurnDto, overrides: Partial<React.ComponentProps<typeof TurnView>> = {}) {
  return render(
    <TurnView
      host="local"
      sessionId="session"
      turn={turn}
      load={{ state: "idle" }}
      open={false}
      now={turn.ended_at ?? turn.started_at}
      plans={[]}
      folds={{}}
      onToggle={vi.fn()}
      onEarlier={vi.fn()}
      {...overrides}
    />,
  )
}

function aRun(id: string, overrides: Partial<Run> = {}): Run {
  return {
    type: "run",
    id,
    before: null,
    steps: 1,
    completed: 1,
    failed: 0,
    cancelled: 0,
    interrupted: 0,
    running: 0,
    messages: 0,
    questions: 0,
    started_at: "2026-11-14T10:00:00Z",
    ended_at: "2026-11-14T10:00:17Z",
    ...overrides,
  }
}

const classes = (element: Element | null) => (element?.getAttribute("class") ?? "").split(/\s+/)

/** A head row: 28 CSS pixels by padding, the full width, hover and a focus ring. */
function expectHeadRow(element: Element | null) {
  const own = classes(element)
  expect(own).toContain("min-h-7")
  expect(own).toContain("py-1.5")
  expect(own).toContain("w-full")
  expect(own.some((name) => name.startsWith("hover:bg-"))).toBe(true)
  expect(own).toContain("focus-visible:ring-3")
}

it("gives a step row, a group row, a run handle and a plan row one height, width, hover and focus ring", async () => {
  const turn = aTurn()
  const reads = [
    aToolStep(turn.id, { kind: "read", title: "Read a" }),
    aToolStep(turn.id, { kind: "read", title: "Read b" }),
  ]
  turn.steps = reads
  turn.segments = [aRun(reads[0]?.id ?? "", { steps: 2, completed: 2 })]
  daemonFetch.mockResolvedValue(Response.json({ steps: reads, earlier_steps: 0 }))
  renderTurn(turn, { folds: { [reads[0]?.id ?? ""]: true } })
  expectHeadRow(screen.getByRole("button", { name: /Tools/ }))
  await waitFor(() => expect(document.querySelector("button[data-step-group]")).not.toBeNull())
  expectHeadRow(document.querySelector("button[data-step-group]"))
  const step = aToolStep(turn.id)
  render(<StepRow step={step} now={turn.started_at} onToggle={() => {}} />)
  expectHeadRow(document.querySelector(`button[data-step-id="${step.id}"]`))
  render(
    <PlanLine
      plan={{
        plan_id: anId(),
        variant: "entries",
        entries: [{ content: "Read the code", status: "pending" }],
        turn_id: turn.id,
        removed: false,
        updated_at: turn.started_at,
      }}
      open={false}
      onToggle={() => {}}
    />,
  )
  expectHeadRow(document.querySelector("[data-plan-id] button"))
})

it("draws one chevron on a row that opens a block, and none on a row that opens nothing", () => {
  const step = aToolStep(anId())
  const chevrons = (root: ParentNode) =>
    root.querySelectorAll("svg.lucide-chevron-right, svg.lucide-chevron-down").length
  const open = render(<StepRow step={step} now="2026-11-14T10:01:00Z" onToggle={() => {}} />)
  expect(chevrons(open.container)).toBe(1)
  open.unmount()
  const plain = render(<StepRow step={step} now="2026-11-14T10:01:00Z" />)
  expect(chevrons(plain.container)).toBe(0)
})

it("labels a run of thoughts only Thinking, and any other run Tools", () => {
  const turn = aTurn()
  const thought: StepDto = {
    type: "thought",
    id: anId(),
    turn_id: turn.id,
    lane: "main",
    created_at: turn.started_at,
    streaming: false,
    content: text("Considering"),
  }
  const tool = aToolStep(turn.id)
  turn.steps = [thought]
  turn.segments = [
    aRun(thought.id, { completed: 0, before: tool.id }),
    aRun(tool.id, { id: tool.id }),
  ]
  daemonFetch.mockResolvedValue(Response.json({ steps: [thought, tool], earlier_steps: 0 }))
  renderTurn({ ...turn, steps: [thought, tool] })
  const handles = screen.getAllByRole("button", { expanded: false })
  expect(handles[0]?.textContent).toMatch(/^Thinking/)
  expect(handles[1]?.textContent).toMatch(/^Tools/)
})

it("labels a closed run Tools while its steps are not read", () => {
  const turn = aTurn()
  const id = anId()
  turn.steps = []
  turn.segments = [aRun(id, { completed: 0 })]
  daemonFetch.mockResolvedValue(Response.json({ steps: [], earlier_steps: 0 }))
  renderTurn(turn)
  const handle = screen.getByRole("button", { expanded: false })
  expect(handle.textContent).toMatch(/^Tools/)
})

it("separates the blocks of a turn by one gap, at one left edge, with no divider on the first turn", () => {
  const turn = aTurn()
  const message = aMessageStep(turn.id, { content: text("Hello") })
  const tool = aToolStep(turn.id)
  turn.shown = [message]
  turn.segments = [aRun(tool.id), { type: "message", id: message.id }]
  const { container } = renderTurn(turn)
  const article = screen.getByRole("article")
  expect(classes(article)).toContain("space-y-2")
  expect(classes(container.querySelector("[data-run-id]"))).toContain("space-y-2")
  const divider = article.querySelector("time")?.parentElement ?? null
  expect(classes(divider)).toContain("border-t")
  expect(classes(divider)).toContain("group-first/turn:border-t-0")
  expect(classes(article)).toContain("group/turn")
  const notice = render(
    <NoticeLine
      step={{
        type: "compaction",
        id: anId(),
        turn_id: turn.id,
        lane: "main",
        created_at: turn.started_at,
        status: "completed",
        compaction_id: "c",
        summary: text("x"),
      }}
    />,
  )
  expect(classes(notice.container.firstElementChild)).not.toContain("ml-4")
})

it("frames the System message and the Assistant message differently", () => {
  render(
    <>
      <MessageBox actor="System" text="brief" />
      <MessageBox actor="Assistant" text="answer" />
    </>,
  )
  const system = classes(document.querySelector('[data-actor="System"]'))
  const assistant = classes(document.querySelector('[data-actor="Assistant"]'))
  expect(system.find((name) => name.startsWith("bg-"))).toBeTruthy()
  expect(assistant.find((name) => name.startsWith("bg-"))).toBeUndefined()
  expect(system).toContain("border-l-2")
  expect(assistant).not.toContain("border-l-2")
})

it("draws option numbers and code line numbers at the full muted colour", () => {
  const picker = render(
    <PermissionPicker
      options={[
        { id: "a", name: "Allow", kind: "allow_once" },
        { id: "b", name: "Deny", kind: "reject_once" },
      ]}
      selected={0}
      answering={null}
      onSelect={() => {}}
      onAnswer={() => {}}
      onKeyDown={() => false}
    />,
  )
  expect(picker.container.innerHTML).not.toMatch(/opacity-\d|text-muted-foreground\/\d/)
  const second = picker.container.querySelectorAll('[role="option"]')[1]?.firstElementChild
  expect(classes(second ?? null)).toContain("text-muted-foreground")
  picker.unmount()
  const code = render(<CodeBlock code={"a\nb"} language="text" firstLine={1} />)
  expect(code.container.innerHTML).toContain("before:text-muted-foreground ")
  expect(code.container.innerHTML).not.toContain("text-muted-foreground/")
})

it("fires a click on a run handle once to open it", () => {
  const turn = aTurn()
  const tool = aToolStep(turn.id)
  turn.segments = [aRun(tool.id)]
  const onToggle = vi.fn()
  renderTurn(turn, { onToggle })
  fireEvent.click(screen.getByRole("button", { name: /Tools/ }))
  expect(onToggle).toHaveBeenCalledWith(tool.id)
})

it("draws the description and the hint of a command at the full muted colour", () => {
  render(
    <Composer
      fieldRef={{ current: null }}
      menu={null}
      draft="/"
      live
      running={false}
      child={undefined}
      suggestions={[
        { name: "first", description: "Does the first", hint: "<path>" },
        { name: "second", description: "Does the second", hint: "<name>" },
      ]}
      picked={0}
      onChange={() => {}}
      onSelect={() => {}}
      onKeyDown={() => {}}
      onPick={() => {}}
      onSend={() => {}}
      onStop={() => {}}
    />,
  )
  const [picked, other] = screen.getAllByRole("option")
  for (const text of ["Does the second", "<name>"])
    expect(classes(screen.getByText(text))).toContain("text-muted-foreground")
  for (const option of [picked, other])
    expect(option?.innerHTML).not.toMatch(/opacity-\d|text-muted-foreground\/\d/)
})

it("spaces the step rows of a run by the one gap of a turn", () => {
  const turn = aTurn()
  const tool = aToolStep(turn.id, { status: "running", ended_at: null })
  turn.steps = [tool]
  turn.segments = [aRun(tool.id, { running: 1, completed: 0 })]
  const { container } = renderTurn(turn)
  expect(classes(container.querySelector('ul[aria-label="Running steps of the run"]'))).toContain(
    "space-y-2",
  )
})

it("puts the one gap between an open run handle and its steps", async () => {
  const turn = aTurn()
  const tool = aToolStep(turn.id)
  turn.steps = [tool]
  turn.segments = [aRun(tool.id)]
  daemonFetch.mockResolvedValue(Response.json({ steps: [tool], earlier_steps: 0 }))
  renderTurn(turn, { folds: { [tool.id]: true } })
  const rows = await screen.findByRole("list", { name: "Steps of the run" })
  const content = rows.closest("[data-slot=collapsible-content]")
  expect(classes(content)).toContain("pt-2")
  expect(classes(content)).toContain("empty:pt-0")
})

it("draws no empty list, so an open run with nothing folded and a closed run add no gap", async () => {
  const turn = aTurn({ state: "running", ended_at: null })
  const tool = aToolStep(turn.id, { status: "running", ended_at: null })
  turn.steps = [tool]
  turn.segments = [aRun(tool.id, { running: 1, completed: 0, ended_at: null })]
  daemonFetch.mockResolvedValue(Response.json({ steps: [tool], earlier_steps: 0 }))
  const closed = renderTurn(turn)
  // Closed: only the running step's own list, and no list inside the handle's content.
  expect(screen.queryByRole("list", { name: "Steps of the run" })).toBeNull()
  expect(closed.container.querySelectorAll("ul")).toHaveLength(1)
  closed.unmount()
  const done = aTurn()
  const finished = aToolStep(done.id)
  done.steps = [finished]
  done.segments = [aRun(finished.id)]
  const closedDone = renderTurn(done)
  expect(closedDone.container.querySelectorAll("ul")).toHaveLength(0)
  closedDone.unmount()
  // Open, every step still running: the content holds no list, so it has no padding.
  const open = renderTurn(turn, { folds: { [tool.id]: true } })
  await waitFor(() =>
    expect(open.container.querySelector("[data-slot=collapsible-content]")).not.toBeNull(),
  )
  const content = open.container.querySelector("[data-slot=collapsible-content]")
  expect(content?.querySelectorAll("ul")).toHaveLength(0)
  expect(content?.children).toHaveLength(0)
})

it("shows the whole step title on hover and keeps its clock time", () => {
  const step = aToolStep(anId(), { title: "Read a very long file name" })
  render(<StepRow step={step} now="2026-11-14T10:01:00Z" />)
  expect(screen.getByText(step.title).getAttribute("title")).toBe(step.title)
  expect(document.querySelector("[data-step-id]")?.getAttribute("title")).toBe(
    formatClock(step.created_at),
  )
})

it("shows the whole current plan entry on hover", () => {
  render(
    <PlanLine
      plan={{
        plan_id: anId(),
        variant: "entries",
        entries: [{ content: "Read every source file", status: "pending" }],
        turn_id: anId(),
        removed: false,
        updated_at: "2026-11-14T10:00:00Z",
      }}
      open={false}
      onToggle={() => {}}
    />,
  )
  expect(screen.getByText("Read every source file").getAttribute("title")).toBe(
    "Read every source file",
  )
})

it("shows the whole subagent link on hover and in its accessible name", () => {
  const agent = aSubagentStep(anId(), { title: "Inspect every source file" })
  render(
    <FullViewContext.Provider value={{ show: () => {}, close: () => {}, showLane: () => {} }}>
      <SubagentStrip subagents={[agent]} />
    </FullViewContext.Provider>,
  )
  expect(
    screen.getByRole("button", { name: "Open subagent Inspect every source file" }),
  ).toBeTruthy()
  expect(screen.getByText(agent.title).getAttribute("title")).toBe(agent.title)
})
