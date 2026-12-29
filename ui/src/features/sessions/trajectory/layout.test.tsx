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
import {
  aMessageStep,
  anId,
  aPermissionStep,
  aSubagentStep,
  aToolStep,
  aTurn,
  text,
} from "@/test/trajectory"
import { MessageBox } from "../console/blocks"
import { Composer } from "../console/composer"
import { LaneContext } from "./lane-context"
import { NoticeLine } from "./notices"
import { PermissionBlock } from "./permission-block"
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
  expectHeadRow(document.querySelector("button[data-run-handle]"))
  expect(classes(document.querySelector("button[data-run-handle]"))).toContain(
    "text-muted-foreground",
  )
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

it("labels a run with no call Thinking, and a run whose steps are not read by its count of calls", () => {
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
    aRun(tool.id, { id: tool.id, steps: 4, completed: 3, failed: 1 }),
  ]
  daemonFetch.mockResolvedValue(Response.json({ steps: [thought], earlier_steps: 0 }))
  renderTurn(turn)
  const handles = [...document.querySelectorAll("button[data-run-handle]")]
  expect(handles[0]?.textContent).toMatch(/^Thinking/)
  // The console holds no step of the second run: the handle counts its calls.
  expect(handles[1]?.querySelector("[data-run-label]")?.textContent).toBe("4 tools")
  expect(handles[1]?.textContent).toContain("· 1 failed")
})

it("puts the lines an edit changed and the time of a run in one column at the right edge", () => {
  const turn = aTurn({ state: "running", ended_at: null })
  const edit = aToolStep(turn.id, {
    kind: "edit",
    title: "Edit src/a.rs",
    status: "running",
    ended_at: null,
    diff_stat: { added: 24, removed: 6, files: 1 },
  })
  turn.steps = [edit]
  turn.segments = [aRun(edit.id, { completed: 0, running: 1, ended_at: null })]
  renderTurn(turn, { now: "2026-11-14T10:00:18Z" })
  const handle = document.querySelector("button[data-run-handle]")
  expect(handle?.querySelector("[data-run-label]")?.textContent).toBe("Edited 1 file")
  expect(handle?.textContent).toContain("· 1 running")
  const tail = handle?.querySelector("[data-run-tail]")
  expect(classes(tail ?? null)).toContain("ml-auto")
  expect(tail?.textContent).toBe("+24 -618s")
})

it("separates the blocks of a turn by one gap, at one left edge, under a divider on each turn", () => {
  const turn = aTurn({ started_at: "2026-11-14T10:00:00Z", ended_at: "2026-11-14T10:01:04Z" })
  const message = aMessageStep(turn.id, { content: text("Hello") })
  const tool = aToolStep(turn.id)
  turn.shown = [message]
  turn.segments = [aRun(tool.id), { type: "message", id: message.id }]
  const { container } = renderTurn(turn)
  const article = screen.getByRole("article")
  expect(classes(article)).toContain("space-y-2")
  expect(classes(container.querySelector("[data-run-id]"))).toContain("space-y-2")
  // The divider says the local time of day of the start, and the duration.
  const divider = article.querySelector("[data-turn-divider]")
  const start = new Date(turn.started_at)
  const clock = [start.getHours(), start.getMinutes()]
    .map((part) => String(part).padStart(2, "0"))
    .join(":")
  expect(divider?.textContent).toBe(`${clock}· 1m 04s`)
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

it("says on the divider how a turn ended where it did not end well", () => {
  for (const [state, said] of [
    ["failed", "✗ failed"],
    ["cancelled", "⊘ cancelled"],
    ["interrupted", "⊘ interrupted"],
  ] as const) {
    const view = renderTurn(aTurn({ state }))
    expect(view.container.querySelector("[data-turn-divider]")?.textContent).toContain(said)
    view.unmount()
  }
  const done = renderTurn(aTurn())
  expect(done.container.querySelector("[data-turn-divider]")?.textContent).not.toMatch(/[✗⊘]/)
})

it("says on the divider why a completed turn stopped for a reason other than end_turn", () => {
  for (const reason of ["refusal", "max_tokens", "max_turn_requests"]) {
    const view = renderTurn(aTurn({ stop_reason: reason }))
    expect(view.container.querySelector("[data-turn-divider]")?.textContent).toContain(
      `⚠ ${reason}`,
    )
    view.unmount()
  }
  const ended = renderTurn(aTurn({ stop_reason: "end_turn" }))
  expect(ended.container.querySelector("[data-turn-divider]")?.textContent).not.toContain("⚠")
})

it("marks each actor by its edge, and gives only a Developer and a Question a head row", () => {
  render(
    <>
      <MessageBox actor="User" text="typed" />
      <MessageBox actor="Developer" text="sent by the daemon" />
      <MessageBox actor="Assistant" text="answer" />
      <MessageBox actor="Question" text="which?" />
    </>,
  )
  const look = (actor: string) => document.querySelector(`[data-actor="${actor}"]`)
  expect(classes(look("User"))).toContain("border-primary")
  expect(classes(look("Developer"))).toContain("border-status-active")
  expect(classes(look("Assistant"))).toContain("border-transparent")
  // Every body starts at the same column.
  for (const actor of ["User", "Developer", "Assistant", "Question"])
    expect(classes(look(actor))).toContain("pl-2.5")
  expect(look("User")?.textContent).toBe("typed")
  expect(look("Assistant")?.textContent).toBe("answer")
  expect(look("Developer")?.textContent).toBe("Developersent by the daemon")
  expect(look("Question")?.textContent).toBe("◇ Questionwhich?")
})

it("wraps the prose of a message at 100 characters at most", () => {
  render(<MessageBox actor="Assistant" text="A long answer" />)
  const body = screen.getByText("A long answer").closest(".max-w-\\[100ch\\]")
  expect(body).not.toBeNull()
})

it("shows a long prompt's first 8 lines and a row that shows it whole", () => {
  const lines = Array.from({ length: 20 }, (_, at) => `line ${at + 1}`).join("\n")
  const toggle = vi.fn()
  const view = render(
    <MessageBox actor="User" text={lines} fold={{ open: false, onToggle: toggle }} />,
  )
  const more = screen.getByRole("button", { name: "… 12 more lines" })
  expect(view.container.textContent).toContain("line 8")
  expect(view.container.textContent).not.toContain("line 9")
  fireEvent.click(more)
  expect(toggle).toHaveBeenCalledOnce()
  view.rerender(<MessageBox actor="User" text={lines} fold={{ open: true, onToggle: toggle }} />)
  expect(view.container.textContent).toContain("line 20")
})

it("draws option numbers and code line numbers at the full muted colour", () => {
  const picker = render(<PermissionBlock step={aPermissionStep(anId())} />)
  expect(picker.container.innerHTML).not.toMatch(/opacity-\d|text-muted-foreground\/\d/)
  const second = picker.container.querySelectorAll('[role="option"]')[1]?.children[1]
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
  fireEvent.click(screen.getByRole("button", { name: /1 tool/ }))
  expect(onToggle).toHaveBeenCalledWith(tool.id, false)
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
      suggestions={{
        label: "Slash commands",
        empty: "no matching command",
        items: [
          {
            key: "first",
            title: "/first",
            description: "Does the first",
            hint: "<path>",
            pick() {},
          },
          {
            key: "second",
            title: "/second",
            description: "Does the second",
            hint: "<name>",
            pick() {},
          },
        ],
      }}
      picked={0}
      attachments={[]}
      refusal={null}
      takesImages
      onImages={() => {}}
      onFiles={() => {}}
      onRemoveAttachment={() => {}}
      onChange={() => {}}
      onSelect={() => {}}
      onKeyDown={() => {}}
      onSend={() => {}}
      sendNow={undefined}
      onSendNow={() => {}}
      onStop={() => {}}
    />,
  )
  const [picked, other] = screen.getAllByRole("option")
  for (const text of ["Does the second", "<name>"])
    expect(classes(screen.getByText(text))).toContain("text-muted-foreground")
  for (const option of [picked, other])
    expect(option?.innerHTML).not.toMatch(/opacity-\d|text-muted-foreground\/\d/)
})

it("spaces the step rows of a run by the one gap of a turn", async () => {
  const turn = aTurn()
  const tool = aToolStep(turn.id)
  turn.steps = [tool]
  turn.segments = [aRun(tool.id)]
  daemonFetch.mockResolvedValue(Response.json({ steps: [tool], earlier_steps: 0 }))
  renderTurn(turn, { folds: { [tool.id]: true } })
  expect(classes(await screen.findByRole("list", { name: "Steps of the run" }))).toContain(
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

it("draws no list under a closed run, whatever its calls do, so it adds no gap", async () => {
  const turn = aTurn({ state: "running", ended_at: null })
  const tool = aToolStep(turn.id, { status: "running", ended_at: null })
  turn.steps = [tool]
  turn.segments = [aRun(tool.id, { running: 1, completed: 0, ended_at: null })]
  daemonFetch.mockResolvedValue(Response.json({ steps: [tool], earlier_steps: 0 }))
  const closed = renderTurn(turn)
  expect(closed.container.querySelectorAll("ul")).toHaveLength(0)
  closed.unmount()
  const done = aTurn()
  const finished = aToolStep(done.id)
  done.steps = [finished]
  done.segments = [aRun(finished.id)]
  const closedDone = renderTurn(done)
  expect(closedDone.container.querySelectorAll("ul")).toHaveLength(0)
  closedDone.unmount()
  // Open: every step shows in the fold, in its order.
  const open = renderTurn(turn, { folds: { [tool.id]: true } })
  await waitFor(() =>
    expect(open.container.querySelector("[data-slot=collapsible-content]")).not.toBeNull(),
  )
  const content = open.container.querySelector("[data-slot=collapsible-content]")
  expect(content?.querySelectorAll("ul")).toHaveLength(1)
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
    <LaneContext.Provider value={{ showLane: () => {}, closeLane: () => {} }}>
      <SubagentStrip subagents={[agent]} />
    </LaneContext.Provider>,
  )
  expect(
    screen.getByRole("button", { name: "Open subagent Inspect every source file" }),
  ).toBeTruthy()
  expect(screen.getByText(agent.title).getAttribute("title")).toBe(agent.title)
})
