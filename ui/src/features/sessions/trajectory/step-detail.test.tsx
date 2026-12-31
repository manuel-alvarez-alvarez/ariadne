// @vitest-environment jsdom

/**
 * A step of the turn console opened in place, and in the full view, driven
 * from the daemon's side: the trajectory stream on an `EventSource`
 * stand-in, and the detail, steps and cancel routes on the fetch stub.
 */

import { act, fireEvent, screen, waitFor, within } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { beforeEach, expect, it } from "vitest"

import type { ContentBlockDto, StepDto, TurnDto } from "@/api"
import { latestSource, stubEventSource } from "@/test/event-source"
import { daemonFetch, renderScreen } from "@/test/harness"
import {
  anErrorStep,
  anUpdate,
  aPermissionStep,
  aQuestionStep,
  aSnapshot,
  aSubagentStep,
  aToolStep,
  aTurn,
  text,
} from "@/test/trajectory"

import { consoleViewKey, updateViewState } from "../console/console-view-state"
import { TrajectoryConsole } from "./trajectory-console"

const SESSION_ID = "01JSESSDETAIL0000000000001"
const DAEMON = "http://127.0.0.1:7676"

type ToolStep = Extract<StepDto, { type: "tool_call" }>

/** Each request the console made, with its path, query and body. */
const requests: { method: string; path: string; query: URLSearchParams; body: string }[] = []
/** The typed detail of each tool call step, by step id. */
let details: Record<
  string,
  { detail: unknown; terminal?: unknown; raw?: { input: unknown; output: unknown } }
> = {}
/** The steps of each subagent, by subagent id. */
let subagentSteps: Record<string, StepDto[]> = {}
/** How many steps of a subagent one page of the steps route holds. */
let pageSize = 200
/** The turns of a subagent's lane, by subagent id, where a test gives them whole. */
let laneTurns: Record<string, TurnDto[]> = {}
/** The steps of the main lane of a turn, by turn id, and a read the test holds back. */
let mainSteps: Record<string, StepDto[]> = {}
let mainHeld: Promise<void> | undefined

beforeEach(() => {
  stubEventSource()
  requests.length = 0
  details = {}
  subagentSteps = {}
  pageSize = 200
  laneTurns = {}
  mainSteps = {}
  mainHeld = undefined
  // The console keeps an answer on its way and the permissions it saw per session.
  updateViewState(consoleViewKey("local", "http://127.0.0.1:7676", SESSION_ID), {
    answering: null,
    permissions: {},
    rowFolds: {},
    blockFolds: {},
  })
  daemonFetch.mockImplementation(async (input: Request | string | URL, init?: RequestInit) => {
    const request = input instanceof Request ? input : new Request(input, init)
    const url = new URL(request.url)
    requests.push({
      method: request.method,
      path: url.pathname,
      query: url.searchParams,
      body: await request.text(),
    })
    const item = url.pathname.match(/\/trajectory\/items\/([^/]+)$/)
    if (item?.[1]) {
      const held = details[item[1]]
      if (!held) return new Response(null, { status: 404 })
      return Response.json({
        id: item[1],
        tool_call_id: "call",
        title: "call",
        status: "completed",
        detail_rev: 1,
        detail: held.detail,
        terminal: held.terminal,
        ...(url.searchParams.get("raw") === "true" ? { raw: held.raw } : {}),
      })
    }
    const subagent = url.searchParams.get("subagent")
    const given = subagent ? laneTurns[subagent] : undefined
    if (url.pathname.endsWith("/trajectory") && given) return Response.json(aSnapshot(given))
    if (url.pathname.endsWith("/trajectory") && subagent) {
      // The route's envelope (trajectory): the header of the main turn, its lane,
      // prompt, answer and attention, around the steps and segments of the lane.
      const steps = subagentSteps[subagent] ?? []
      const turn = aTurn({
        id: steps[0]?.turn_id,
        lane: "main",
        attention: [anErrorStep(steps[0]?.turn_id ?? "", { text: "A main error" })],
        steps,
        state: "running",
        ended_at: null,
        answer: [],
        segments: steps.length
          ? [
              {
                type: "run",
                id: steps[0]?.id ?? "",
                before: null,
                steps: steps.length,
                completed: 0,
                failed: 0,
                cancelled: 0,
                interrupted: 0,
                running: steps.length,
                messages: 0,
                questions: 0,
                started_at: "2026-11-14T10:00:00Z",
                ended_at: null,
              },
            ]
          : [],
      })
      const questions = steps.filter((step) => step.type === "question")
      if (questions.length) {
        turn.shown = questions
        turn.segments.push(...questions.map((step) => ({ type: "question" as const, id: step.id })))
      }
      return Response.json(aSnapshot([turn]))
    }
    const mainTurn = url.pathname.match(/\/turns\/([^/]+)\/steps$/)?.[1]
    if (mainTurn && !subagent && mainSteps[mainTurn]) {
      await mainHeld
      return Response.json({ steps: mainSteps[mainTurn], earlier_steps: 0 })
    }
    if (url.pathname.endsWith("/steps")) {
      // The newest page before `before`, as the daemon pages a lane.
      const before = url.searchParams.get("before")
      const all = (subagent ? (subagentSteps[subagent] ?? []) : []).filter(
        (step) => before === null || step.id < before,
      )
      const page = all.slice(-pageSize)
      return Response.json({ steps: page, earlier_steps: all.length - page.length })
    }
    if (url.pathname.endsWith("/questions")) return Response.json([])
    return new Response(null, { status: 204 })
  })
})

/** A turn whose steps show as the rows of its open run. */
function renderTurn(
  steps: (turnId: string) => StepDto[],
  options: { status?: "running" | "idle"; answer?: ContentBlockDto[] } = {},
) {
  const base = aTurn({ state: "running", ended_at: null })
  const turn: TurnDto = {
    ...base,
    steps: steps(base.id),
    ...(options.answer ? { state: "completed", answer: options.answer } : {}),
  }
  renderScreen(
    <TrajectoryConsole host="local" sessionId={SESSION_ID} status={options.status ?? "idle"} />,
  )
  const source = latestSource()
  act(() => {
    source.succeed()
    source.emit("snapshot", aSnapshot([turn]))
  })
  openRuns()
  return { source, turn }
}

/** Open each closed run of the transcript, so its finished steps show as rows. */
function openRuns() {
  for (const handle of document.querySelectorAll<HTMLElement>(
    '[data-run-handle][aria-expanded="false"]',
  ))
    fireEvent.click(handle)
}

function transcript() {
  return screen.getByRole("log", { name: "Console transcript" })
}

function row(step: StepDto): HTMLElement {
  const found = transcript().querySelector<HTMLElement>(`button[data-step-id="${step.id}"]`)
  if (!found) throw new Error(`step ${step.id} has no row`)
  return found
}

function detailOf(step: StepDto): HTMLElement | null {
  return transcript().querySelector<HTMLElement>(`[data-step-detail="${step.id}"]`)
}

function section(root: HTMLElement, name: string): HTMLElement {
  const found = root.querySelector<HTMLElement>(`[data-section="${name}"]`)
  if (!found) throw new Error(`no section ${name}`)
  return found
}

function itemReads(step: StepDto) {
  return requests.filter((one) => one.path.endsWith(`/trajectory/items/${step.id}`))
}

it("opens a step under its row on a click, Enter or Space, with no scroll of its own, and closes it the same way", async () => {
  const user = userEvent.setup({ delay: null })
  let tool = {} as ToolStep
  renderTurn((turnId) => {
    tool = aToolStep(turnId)
    return [tool]
  })
  details[tool.id] = { detail: { type: "command", command: "npm test", truncated: false } }

  expect(row(tool).getAttribute("aria-expanded")).toBe("false")
  expect(detailOf(tool)).toBeNull()

  await user.click(row(tool))
  expect(row(tool).getAttribute("aria-expanded")).toBe("true")
  expect(detailOf(tool)?.className).not.toContain("max-h-")
  expect(detailOf(tool)?.className).not.toContain("overflow")
  await user.click(row(tool))
  expect(detailOf(tool)).toBeNull()

  row(tool).focus()
  await user.keyboard("{Enter}")
  expect(detailOf(tool)).not.toBeNull()
  await user.keyboard("{Enter}")
  expect(detailOf(tool)).toBeNull()
  await user.keyboard(" ")
  expect(detailOf(tool)).not.toBeNull()
  await user.keyboard(" ")
  expect(detailOf(tool)).toBeNull()
})

it("draws a command as its command and its output", async () => {
  let tool = {} as ToolStep
  renderTurn((turnId) => {
    tool = aToolStep(turnId)
    return [tool]
  })
  details[tool.id] = {
    detail: {
      type: "command",
      command: "npm test -- --run",
      cwd: "/work/ui",
      output: "Tests 12 passed",
      exit_code: 0,
      truncated: false,
    },
  }

  fireEvent.click(row(tool))
  const detail = detailOf(tool) as HTMLElement
  await waitFor(() =>
    expect(section(detail, "command").querySelector("code")?.textContent).toBe("npm test -- --run"),
  )
  within(section(detail, "output")).getByText("Tests 12 passed")
  within(detail).getByText("in /work/ui")
  within(detail).getByText("exit code 0")
})

it("names the signal that ended a command and says that its output was cut", async () => {
  let tool = {} as ToolStep
  renderTurn((turnId) => {
    tool = aToolStep(turnId)
    return [tool]
  })
  details[tool.id] = {
    detail: {
      type: "command",
      command: "npm test",
      output: "the end",
      signal: "SIGKILL",
      truncated: true,
    },
  }

  fireEvent.click(row(tool))
  const detail = detailOf(tool) as HTMLElement
  await waitFor(() => within(detail).getByText("signal SIGKILL"))
  within(section(detail, "output (its end)")).getByText("the end")
})

it("draws the terminal of a call under its own detail", async () => {
  let tool = {} as ToolStep
  renderTurn((turnId) => {
    tool = aToolStep(turnId, { kind: "read" })
    return [tool]
  })
  details[tool.id] = {
    detail: { type: "file", text: "the file" },
    terminal: { command: "cat a.txt", output: "printed", exit_code: 2, truncated: false },
  }

  fireEvent.click(row(tool))
  const detail = detailOf(tool) as HTMLElement
  await waitFor(() => within(detail).getByText("exit code 2"))
  within(section(detail, "file")).getByText("the file")
  within(section(detail, "output")).getByText("printed")
})

it("draws an edit as a diff with line numbers and language colours", async () => {
  let tool = {} as ToolStep
  renderTurn((turnId) => {
    tool = aToolStep(turnId, { kind: "edit", title: "Edit src/app.ts" })
    return [tool]
  })
  details[tool.id] = {
    detail: {
      type: "diff",
      files: [
        {
          path: "src/app.ts",
          language: "typescript",
          old_text: null,
          new_text: null,
          unified:
            "--- src/app.ts\n+++ src/app.ts\n@@ -10,2 +10,2 @@\n const keep = 1\n-const gone = 2\n+const added = 3\n",
        },
      ],
    },
  }

  fireEvent.click(row(tool))
  const file = await waitFor(() => section(detailOf(tool) as HTMLElement, "src/app.ts"))
  const numbers = await waitFor(() => {
    const gutter = file.querySelector(".cm-newLineNumbers")
    if (!gutter) throw new Error("no line numbers yet")
    return gutter
  })
  expect(
    [...numbers.querySelectorAll<HTMLElement>(".cm-gutterElement")]
      .filter((element) => element.style.visibility !== "hidden")
      .map((element) => element.textContent),
  ).toEqual(["10", "11"])
  // The language's grammar colours the code: a keyword is a classed run of its own.
  const keyword = [...file.querySelectorAll<HTMLElement>(".cm-line span[class]")].find(
    (span) => span.textContent === "const",
  )
  expect(keyword).toBeDefined()
  within(file).getByText("TypeScript")
})

it("offers both sides of an edit on a wide pane", async () => {
  let tool = {} as ToolStep
  renderTurn((turnId) => {
    tool = aToolStep(turnId, { kind: "edit", title: "Edit file" })
    return [tool]
  })
  details[tool.id] = {
    detail: {
      type: "diff",
      files: [
        {
          path: "file.txt",
          language: null,
          old_text: null,
          new_text: null,
          unified: "--- file.txt\n+++ file.txt\n@@ -1 +1 @@\n-before\n+after\n",
        },
      ],
    },
  }
  fireEvent.click(row(tool))
  const file = await waitFor(() => section(detailOf(tool) as HTMLElement, "file.txt"))
  expect(file.querySelector('[data-diff-side="old"]')?.textContent).toContain("before")
  expect(file.querySelector('[data-diff-side="new"]')?.textContent).toContain("after")
})

it("draws a read as the file with its language and its line numbers", async () => {
  let tool = {} as ToolStep
  renderTurn((turnId) => {
    tool = aToolStep(turnId, { kind: "read", title: "Read src/main.rs" })
    return [tool]
  })
  details[tool.id] = {
    detail: {
      type: "file",
      path: "src/main.rs",
      line: 12,
      language: "rust",
      text: "fn main() {\n}\n",
    },
  }

  fireEvent.click(row(tool))
  const file = await waitFor(() => section(detailOf(tool) as HTMLElement, "src/main.rs"))
  expect(
    [...file.querySelectorAll<HTMLElement>("[data-line]")].map((line) => line.dataset.line),
  ).toEqual(["12", "13"])
  expect(file.querySelector("[data-code-language]")?.textContent).toBe("Rust")
})

it("draws a search and a fetch as the query or the URL, and the result", async () => {
  let search = {} as ToolStep
  let fetchStep = {} as ToolStep
  renderTurn((turnId) => {
    search = aToolStep(turnId, { kind: "search", title: "Grep flaky" })
    fetchStep = aToolStep(turnId, { kind: "fetch", title: "Fetch the docs" })
    return [search, fetchStep]
  })
  details[search.id] = {
    detail: { type: "search", query: "flaky", text: "src/a.test.ts:3" },
  }
  details[fetchStep.id] = {
    detail: { type: "fetch", url: "https://example.com/docs", text: "The docs" },
  }

  fireEvent.click(row(search))
  fireEvent.click(row(fetchStep))
  const found = detailOf(search) as HTMLElement
  await waitFor(() => within(section(found, "query")).getByText("flaky"))
  within(section(found, "result")).getByText("src/a.test.ts:3")
  const fetched = detailOf(fetchStep) as HTMLElement
  await waitFor(() => within(section(fetched, "url")).getByText("https://example.com/docs"))
  within(section(fetched, "result")).getByText("The docs")
})

it("shows the raw input and the raw output only behind Raw", async () => {
  const user = userEvent.setup({ delay: null })
  let tool = {} as ToolStep
  renderTurn((turnId) => {
    tool = aToolStep(turnId)
    return [tool]
  })
  details[tool.id] = {
    detail: { type: "command", command: "npm test", output: "ok", truncated: false },
    raw: { input: { command: "secret-input" }, output: { stdout: "secret-output" } },
  }

  await user.click(row(tool))
  const detail = detailOf(tool) as HTMLElement
  await within(detail).findByText("npm test")
  expect(itemReads(tool).map((one) => one.query.get("raw"))).toEqual([null])
  expect(within(detail).queryByText(/secret-/)).toBeNull()

  const raw = within(detail).getByRole("button", { name: "Raw" })
  expect(raw.textContent).toBe("")
  await user.click(raw)
  expect(raw.getAttribute("aria-pressed")).toBe("true")
  await waitFor(() => within(section(detail, "raw input")).getByText(/secret-input/))
  within(section(detail, "raw output")).getByText(/secret-output/)
  expect(itemReads(tool).at(-1)?.query.get("raw")).toBe("true")

  await user.click(raw)
  expect(within(detail).queryByText(/secret-/)).toBeNull()
})

it("copies the content of a section", async () => {
  const user = userEvent.setup({ delay: null })
  let tool = {} as ToolStep
  renderTurn((turnId) => {
    tool = aToolStep(turnId)
    return [tool]
  })
  details[tool.id] = {
    detail: { type: "command", command: "npm test", output: "Tests 12 passed", truncated: false },
  }

  await user.click(row(tool))
  const output = await waitFor(() => section(detailOf(tool) as HTMLElement, "output"))
  await user.click(within(output).getByRole("button", { name: "Copy output" }))
  expect(await navigator.clipboard.readText()).toBe("Tests 12 passed")
})

it("shows an image inline in a message and in a detail, and audio and resources as labelled rows with a link", async () => {
  const blob = `/v1/sessions/${SESSION_ID}/trajectory/blobs/01EVENT/1`
  let tool = {} as ToolStep
  renderTurn(
    (turnId) => {
      tool = aToolStep(turnId, { kind: "other", title: "Take a screenshot" })
      return [tool]
    },
    {
      answer: [
        { type: "text", text: "Here it is" },
        { type: "image", blob, mime_type: "image/png" },
      ],
    },
  )
  details[tool.id] = {
    detail: {
      type: "generic",
      content: [
        { type: "image", blob: `${blob}0`, mime_type: "image/png" },
        { type: "audio", blob: `${blob}1`, mime_type: "audio/wav" },
        { type: "resource", uri: "file:///notes.md", blob: `${blob}2` },
        { type: "resource_link", uri: "https://example.com/spec", name: "spec" },
      ],
    },
  }

  const images = () =>
    within(transcript())
      .getAllByRole("img")
      .filter((image) => image.tagName === "IMG")
      .map((image) => image.getAttribute("src"))
  expect(images()).toEqual([`${DAEMON}${blob}`])

  fireEvent.click(row(tool))
  const detail = detailOf(tool) as HTMLElement
  // The step's detail comes before the answer of its turn.
  await waitFor(() => expect(images()).toEqual([`${DAEMON}${blob}0`, `${DAEMON}${blob}`]))
  const link = (label: string) =>
    within(detail.querySelector<HTMLElement>(`[data-content-row="${label}"]`) as HTMLElement)
      .getByRole("link")
      .getAttribute("href")
  expect(link("Audio")).toBe(`${DAEMON}${blob}1`)
  expect(link("Resource")).toBe(`${DAEMON}${blob}2`)
  expect(link("Resource link")).toBe("https://example.com/spec")
})

it("reads the detail of an open running call again at each new detail_rev", async () => {
  let tool = {} as ToolStep
  const { source } = renderTurn((turnId) => {
    tool = aToolStep(turnId, { status: "running", ended_at: null })
    return [tool]
  })
  details[tool.id] = {
    detail: { type: "command", command: "npm test", output: "first line", truncated: false },
  }
  fireEvent.click(row(tool))
  const detail = detailOf(tool) as HTMLElement
  await within(detail).findByText("first line")

  details[tool.id] = {
    detail: {
      type: "command",
      command: "npm test",
      output: "first line\nsecond line",
      truncated: false,
    },
  }
  act(() =>
    source.emit("update", anUpdate(2, [{ op: "item_upsert", step: { ...tool, detail_rev: 2 } }])),
  )
  await within(section(detail, "output")).findByText(/second line/)
  expect(itemReads(tool)).toHaveLength(2)
})

it("draws a subagent step as one summary row that opens its tab, and cancels it", async () => {
  const user = userEvent.setup({ delay: null })
  let subagent = aSubagentStep("none")
  let inner = {} as ToolStep
  renderTurn((turnId) => {
    subagent = aSubagentStep(turnId)
    return [subagent]
  })
  inner = aToolStep(subagent.turn_id, { lane: subagent.subagent_id, title: "Run one test" })
  subagentSteps[subagent.subagent_id] = [inner]
  details[inner.id] = {
    detail: { type: "command", command: "npm test one", output: "passed", truncated: false },
  }

  const line = row(subagent)
  for (const fact of ["Explore the tests", "Find the flaky test", "4 steps"])
    within(line).getByText(fact)
  for (const word of ["subagent", "running"]) within(line).getByRole("img", { name: word })
  expect(line.textContent).toMatch(/\d+m \d+s|\d+s/)
  // The row does not open in place.
  expect(line.hasAttribute("aria-expanded")).toBe(false)

  await user.click(line)
  const lane = await screen.findByRole("log", { name: "Subagent transcript" })
  // The tab takes the transcript region: main is hidden.
  expect(screen.queryByRole("log", { name: "Console transcript" })).toBeNull()
  const read = requests.find((one) => one.query.get("subagent") === subagent.subagent_id)
  expect(read?.path).toBe(`/v1/sessions/${SESSION_ID}/trajectory`)
  // A step of the subagent opens in place in its tab.
  await user.click(await within(lane).findByRole("button", { name: /Ran 1 command/ }))
  // The tab draws the lane: nothing of the main turn's header, which the route sends around it.
  for (const text of ["Fix the bug", "Fixed it", "A main error"])
    expect(within(lane).queryByText(text)).toBeNull()
  // A run of the lane reads its steps with the lane's own query.
  expect(
    requests.filter((one) => one.path.endsWith("/steps")).every((one) => one.query.get("subagent")),
  ).toBe(true)
  await user.click(within(lane).getByRole("button", { name: /Run one test/ }))
  await within(lane).findByText("passed")

  await user.click(screen.getByRole("button", { name: "main" }))
  await user.click(
    within(transcript()).getByRole("button", { name: "Cancel the subagent Explore the tests" }),
  )
  await waitFor(() =>
    expect(
      requests
        .filter((one) => one.method === "POST" && one.path.endsWith("/console/cancel"))
        .map((one) => JSON.parse(one.body)),
    ).toEqual([{ subagent_id: subagent.subagent_id }]),
  )
})

it("offers no cancel on a subagent the agent does not let cancel", () => {
  let subagent = aSubagentStep("none")
  renderTurn((turnId) => {
    subagent = aSubagentStep(turnId, { can_cancel: false, state: "completed" })
    return [subagent]
  })
  within(row(subagent)).getByRole("img", { name: "completed" })
  expect(within(transcript()).queryByRole("button", { name: /Cancel the subagent/ })).toBeNull()
})

it("shows the new progress of a subagent's running call in its tab", async () => {
  const user = userEvent.setup({ delay: null })
  let subagent = aSubagentStep("none")
  const { source } = renderTurn((turnId) => {
    subagent = aSubagentStep(turnId)
    return [subagent]
  })
  const inner = aToolStep(subagent.turn_id, {
    lane: subagent.subagent_id,
    title: "Run one test",
    status: "running",
    ended_at: null,
  })
  subagentSteps[subagent.subagent_id] = [inner]
  details[inner.id] = {
    detail: { type: "command", command: "npm test one", output: "first line", truncated: false },
  }

  await user.click(row(subagent))
  const lane = await screen.findByRole("log", { name: "Subagent transcript" })
  // The call runs inside its closed run: the reader opens the run to reach it.
  await waitFor(() => {
    openRuns()
    within(lane).getByRole("button", { name: /Run one test/ })
  })
  await user.click(within(lane).getByRole("button", { name: /Run one test/ }))
  await within(lane).findByText("first line")

  details[inner.id] = {
    detail: { type: "command", command: "npm test one", output: "second line", truncated: false },
  }
  act(() =>
    source.emit("update", anUpdate(2, [{ op: "item_upsert", step: { ...inner, detail_rev: 2 } }])),
  )
  await within(lane).findByText("second line")
})

it("draws output that parses whole as JSON indented and coloured, and the rest as Markdown", async () => {
  const user = userEvent.setup({ delay: null })
  let json = {} as ToolStep
  let prose = {} as ToolStep
  let fetched = {} as ToolStep
  renderTurn((turnId) => {
    json = aToolStep(turnId, { kind: "other", title: "Json call" })
    prose = aToolStep(turnId, { kind: "other", title: "Prose call" })
    fetched = aToolStep(turnId, { kind: "fetch", title: "Fetch call" })
    return [json, prose, fetched]
  })
  details[json.id] = { detail: { type: "generic", content: text('{"a":1,"b":[true]}') } }
  details[prose.id] = { detail: { type: "generic", content: text("Some **bold** result") } }
  details[fetched.id] = { detail: { type: "fetch", url: "https://x.test", text: '{"ok":true}' } }

  await user.click(row(json))
  const jsonOut = await waitFor(() => section(detailOf(json) as HTMLElement, "output"))
  expect(jsonOut.querySelector("code")?.textContent).toBe(
    '{\n  "a": 1,\n  "b": [\n    true\n  ]\n}',
  )
  await waitFor(() => expect(jsonOut.querySelector("code span[class]")).not.toBeNull())

  await user.click(row(prose))
  const proseOut = await waitFor(() => section(detailOf(prose) as HTMLElement, "output"))
  expect(proseOut.querySelector("strong")?.textContent).toBe("bold")

  await user.click(row(fetched))
  const result = await waitFor(() => section(detailOf(fetched) as HTMLElement, "result"))
  expect(result.querySelector("code")?.textContent).toBe('{\n  "ok": true\n}')
})

it("keeps command output and search results plain and exact", async () => {
  const user = userEvent.setup({ delay: null })
  let command = {} as ToolStep
  let search = {} as ToolStep
  renderTurn((turnId) => {
    command = aToolStep(turnId)
    search = aToolStep(turnId, { kind: "search", title: "Search call" })
    return [command, search]
  })
  details[command.id] = {
    detail: { type: "command", command: "ls", output: '{"a":1} **x**', truncated: false },
  }
  details[search.id] = { detail: { type: "search", query: "q", text: '{"a":1} **x**' } }

  await user.click(row(command))
  const output = await waitFor(() => section(detailOf(command) as HTMLElement, "output"))
  expect(output.querySelector("code")?.textContent).toBe('{"a":1} **x**')
  expect(output.querySelector("strong")).toBeNull()
  await user.click(row(search))
  const result = await waitFor(() => section(detailOf(search) as HTMLElement, "result"))
  expect(result.querySelector("code")?.textContent).toBe('{"a":1} **x**')
})

it("shows the input of an open generic call as JSON above its output, and Raw still shows the source", async () => {
  const user = userEvent.setup({ delay: null })
  let tool = {} as ToolStep
  renderTurn((turnId) => {
    tool = aToolStep(turnId, { kind: "other", title: "Json call" })
    return [tool]
  })
  details[tool.id] = {
    detail: { type: "generic", content: text("done") },
    raw: { input: { query: "cats" }, output: ["done"] },
  }

  await user.click(row(tool))
  const detail = detailOf(tool) as HTMLElement
  const input = await waitFor(() => section(detail, "input"))
  expect(input.querySelector("code")?.textContent).toBe('{\n  "query": "cats"\n}')
  const names = [...detail.querySelectorAll("[data-section]")].map((one) =>
    one.getAttribute("data-section"),
  )
  expect(names).toEqual(["input", "output"])
  expect(within(detail).queryByText(/"done"/)).toBeNull()

  await user.click(within(detail).getByRole("button", { name: "Raw" }))
  await within(section(detail, "raw output")).findByText(/"done"/)
})

it("draws an error as Markdown, and keeps the untrusted highlight", async () => {
  const user = userEvent.setup({ delay: null })
  let failure = {} as StepDto
  renderTurn((turnId) => {
    failure = anErrorStep(turnId, { text: "Take **care** <<<untrusted>>>bad<<<end untrusted>>>" })
    return [failure]
  })
  await user.click(row(failure))
  const body = await waitFor(() => section(detailOf(failure) as HTMLElement, "error"))
  expect(body.querySelector("strong")?.textContent).toBe("care")
  expect(body.querySelector("mark")?.textContent).toBe("bad")
})

it("draws a JSON scalar as JSON, and a call with an input and no content as its input", async () => {
  const user = userEvent.setup({ delay: null })
  let scalar = {} as ToolStep
  let empty = {} as ToolStep
  renderTurn((turnId) => {
    scalar = aToolStep(turnId, { kind: "other", title: "Scalar call" })
    empty = aToolStep(turnId, { kind: "other", title: "Empty call" })
    return [scalar, empty]
  })
  details[scalar.id] = { detail: { type: "generic", content: text("42") } }
  details[empty.id] = {
    detail: { type: "generic", content: [] },
    raw: { input: { query: "cats" }, output: null },
  }

  await user.click(row(scalar))
  const out = await waitFor(() => section(detailOf(scalar) as HTMLElement, "output"))
  expect(out.querySelector("[data-code-language]")?.textContent).toBe("JSON")
  await user.click(row(empty))
  const input = await waitFor(() => section(detailOf(empty) as HTMLElement, "input"))
  expect(input.querySelector("code")?.textContent).toBe('{\n  "query": "cats"\n}')
})

it("keeps the untrusted highlight in the input of a generic call, with the markers hidden", async () => {
  const user = userEvent.setup({ delay: null })
  let tool = {} as ToolStep
  renderTurn((turnId) => {
    tool = aToolStep(turnId, { kind: "other", title: "Json call" })
    return [tool]
  })
  details[tool.id] = {
    detail: { type: "generic", content: text("done") },
    raw: { input: { note: "<<<untrusted>>>unsafe<<<end untrusted>>>" }, output: null },
  }

  await user.click(row(tool))
  const input = await waitFor(() => section(detailOf(tool) as HTMLElement, "input"))
  expect(input.querySelector("mark")?.textContent).toBe("unsafe")
  expect(input.querySelector("code")?.textContent).not.toContain("<<<")
})

const lines = (count: number, word = "line") =>
  Array.from({ length: count }, (_, index) => `${word} ${index + 1}`).join("\n")

it("folds a long output to its last 12 lines and shows the whole of it in place", async () => {
  const user = userEvent.setup({ delay: null })
  let tool = {} as ToolStep
  renderTurn((turnId) => {
    tool = aToolStep(turnId)
    return [tool]
  })
  details[tool.id] = {
    detail: { type: "command", command: "make", output: lines(40, "out"), truncated: false },
  }

  await user.click(row(tool))
  const detail = detailOf(tool) as HTMLElement
  const output = await waitFor(() => section(detail, "output"))
  expect(output.textContent).toContain("out 40")
  expect(output.textContent).toContain("out 29")
  expect(output.textContent).not.toContain("out 28\n")
  await user.click(within(output).getByRole("button", { name: "Show 28 lines before" }))
  expect(section(detail, "output").textContent).toContain("out 1\n")
  expect(within(detail).queryByRole("button", { name: /Show \d+ lines/ })).toBeNull()
})

it("folds a long file to its first 24 lines, shows the rest in place, and keeps Copy whole", async () => {
  const user = userEvent.setup({ delay: null })
  let tool = {} as ToolStep
  renderTurn((turnId) => {
    tool = aToolStep(turnId)
    return [tool]
  })
  details[tool.id] = {
    detail: { type: "file", path: "a.txt", text: lines(30), language: null, line: 1 },
  }

  await user.click(row(tool))
  const detail = detailOf(tool) as HTMLElement
  const file = await waitFor(() => section(detail, "a.txt"))
  expect(file.querySelectorAll("[data-line]")).toHaveLength(24)
  await user.click(within(file).getByRole("button", { name: "Copy a.txt" }))
  expect(await navigator.clipboard.readText()).toBe(lines(30))
  await user.click(within(file).getByRole("button", { name: "Show 6 lines more" }))
  expect(section(detail, "a.txt").querySelectorAll("[data-line]")).toHaveLength(30)
})

it("keeps Copy whole on a fenced block that a folded result cuts", async () => {
  const user = userEvent.setup({ delay: null })
  let tool = {} as ToolStep
  renderTurn((turnId) => {
    tool = aToolStep(turnId, { kind: "fetch", title: "Fetch the docs" })
    return [tool]
  })
  details[tool.id] = {
    detail: {
      type: "fetch",
      url: "https://example.com/docs",
      text: `Steps\n\n\`\`\`sh\n${lines(30)}\n\`\`\``,
    },
  }

  await user.click(row(tool))
  const detail = detailOf(tool) as HTMLElement
  const result = await waitFor(() => section(detail, "result"))
  await user.click(within(result).getByRole("button", { name: "Copy Shell code" }))
  expect(await navigator.clipboard.readText()).toBe(lines(30))
})

it("keeps Copy whole on a fenced block in a blockquote that a folded result cuts", async () => {
  const user = userEvent.setup({ delay: null })
  let tool = {} as ToolStep
  renderTurn((turnId) => {
    tool = aToolStep(turnId, { kind: "fetch", title: "Fetch the docs" })
    return [tool]
  })
  const quoted = lines(30)
    .split("\n")
    .map((line) => `> ${line}`)
    .join("\n")
  details[tool.id] = {
    detail: {
      type: "fetch",
      url: "https://example.com/docs",
      text: `> \`\`\`sh\n${quoted}\n> \`\`\``,
    },
  }

  await user.click(row(tool))
  const detail = detailOf(tool) as HTMLElement
  const result = await waitFor(() => section(detail, "result"))
  await user.click(within(result).getByRole("button", { name: "Copy Shell code" }))
  expect(await navigator.clipboard.readText()).toBe(lines(30))
})

it("copies the selected block and preserves redirection in a folded result", async () => {
  const user = userEvent.setup({ delay: null })
  let tool = {} as ToolStep
  renderTurn((turnId) => {
    tool = aToolStep(turnId, { kind: "fetch", title: "Fetch the docs" })
    return [tool]
  })
  details[tool.id] = {
    detail: {
      type: "fetch",
      url: "https://example.com",
      text: `    original\n\n\`\`\`sh\n> output.txt\n${lines(30)}\n\`\`\``,
    },
  }
  await user.click(row(tool))
  const result = await waitFor(() => section(detailOf(tool) as HTMLElement, "result"))
  await user.click(within(result).getByRole("button", { name: "Copy code" }))
  expect(await navigator.clipboard.readText()).toBe("original")
  await user.click(within(result).getByRole("button", { name: "Copy Shell code" }))
  expect(await navigator.clipboard.readText()).toBe(`> output.txt\n${lines(30)}`)
})

it("folds a long permission question to its first 24 lines and shows the rest in place", async () => {
  const user = userEvent.setup({ delay: null })
  let step = {} as StepDto
  renderTurn((turnId) => {
    step = aPermissionStep(turnId, { question: lines(30, "ask"), state: "answered" })
    return [step]
  })

  await user.click(row(step))
  const detail = detailOf(step) as HTMLElement
  expect(detail.textContent).toContain("ask 24")
  expect(detail.textContent).not.toContain("ask 25")
  await user.click(within(detail).getByRole("button", { name: "Show 6 lines more" }))
  expect(detail.textContent).toContain("ask 30")
})

it("puts Raw before the content", async () => {
  const user = userEvent.setup({ delay: null })
  let tool = {} as ToolStep
  renderTurn((turnId) => {
    tool = aToolStep(turnId)
    return [tool]
  })
  details[tool.id] = {
    detail: { type: "command", command: "make", output: lines(40, "out"), truncated: false },
  }

  await user.click(row(tool))
  const detail = detailOf(tool) as HTMLElement
  await waitFor(() => section(detail, "output"))
  const raw = within(detail).getByRole("button", { name: "Raw" })
  const first = section(detail, "command")
  expect(raw.compareDocumentPosition(first) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy()
  expect(within(detail).queryByRole("button", { name: "Open" })).toBeNull()
})

it("wraps a long line of a Markdown fallback block", async () => {
  const user = userEvent.setup({ delay: null })
  let tool = {} as ToolStep
  renderTurn((turnId) => {
    tool = aToolStep(turnId)
    return [tool]
  })
  details[tool.id] = {
    detail: { type: "fetch", url: "https://x.test", text: "    indented code with no fence" },
  }
  await user.click(row(tool))
  const detail = detailOf(tool) as HTMLElement
  const pre = await waitFor(() => {
    const found = section(detail, "result").querySelector("pre")
    if (!found) throw new Error("no pre")
    return found
  })
  expect(pre.className).toContain("whitespace-pre-wrap")
})

it("closes nothing on a click in an open body, and closes on a click of the head row", async () => {
  const user = userEvent.setup({ delay: null })
  let tool = {} as ToolStep
  renderTurn((turnId) => {
    tool = aToolStep(turnId)
    return [tool]
  })
  details[tool.id] = { detail: { type: "command", command: "npm test", truncated: false } }

  await user.click(row(tool))
  const body = detailOf(tool)
  expect(body).not.toBeNull()
  await user.click(await within(body as HTMLElement).findByText("npm test"))
  await user.click(body as HTMLElement)
  expect(row(tool).getAttribute("aria-expanded")).toBe("true")
  expect(detailOf(tool)).not.toBeNull()
  await user.click(row(tool))
  expect(detailOf(tool)).toBeNull()
})

it("draws the steps and every field of a closed form of a subagent in its tab", async () => {
  const user = userEvent.setup({ delay: null })
  let subagent = aSubagentStep("none")
  renderTurn((turnId) => {
    subagent = aSubagentStep(turnId)
    return [subagent]
  })
  subagentSteps[subagent.subagent_id] = [
    aToolStep(subagent.turn_id, { lane: subagent.subagent_id, title: "Run one test" }),
    aQuestionStep(subagent.turn_id, {
      lane: subagent.subagent_id,
      state: "answered",
      answer: "Lane answer",
      form: {
        properties: {
          pick: { type: "string", title: "Lane pick", enum: ["Lane blue", "Lane red"] },
          count: { type: "number", title: "Lane count" },
        },
      },
    }),
  ]

  await user.click(row(subagent))
  const lane = await screen.findByRole("log", { name: "Subagent transcript" })
  // The subagent's whole work: its steps, then its question, which opens to its form.
  await user.click(await within(lane).findByRole("button", { name: /Ran 1 command/ }))
  await within(lane).findByRole("button", { name: /Run one test/ })
  await user.click(within(lane).getByRole("button", { name: /Answered/ }))
  for (const text of ["Lane pick", "Lane blue", "Lane red", "Lane count", "Lane answer"])
    await within(lane).findByText(text)
  expect(screen.queryByRole("dialog")).toBeNull()
})

it("reads the steps of a subagent's turn with no segments when the reader opens it, and its earlier steps", async () => {
  const user = userEvent.setup({ delay: null })
  pageSize = 2
  let subagent = aSubagentStep("none")
  renderTurn((turnId) => {
    subagent = aSubagentStep(turnId)
    return [subagent]
  })
  const lane = subagent.subagent_id
  const [oldest, middle, newest] = ["Oldest call", "Middle call", "Newest call"].map((title) =>
    aToolStep(subagent.turn_id, { lane, title }),
  ) as [ToolStep, ToolStep, ToolStep]
  subagentSteps[lane] = [oldest, middle, newest]
  // The lane's turn, in the route's envelope, holds no steps and no segments:
  // its steps are read on request.
  laneTurns[lane] = [
    aTurn({ id: subagent.turn_id, earlier_steps: 3, steps: [], segments: [], answer: [] }),
  ]

  await user.click(row(subagent))
  const box = await screen.findByRole("log", { name: "Subagent transcript" })
  await user.click(await within(box).findByRole("button", { name: "3 steps" }))
  await within(box).findByRole("button", { name: /Middle call/ })
  expect(within(box).queryByRole("button", { name: /Oldest call/ })).toBeNull()
  const reads = () =>
    requests.filter((one) => one.path.endsWith("/steps") && one.query.get("subagent") === lane)
  expect(reads().map((one) => one.query.get("before"))).toEqual([null])

  await user.click(within(box).getByRole("button", { name: "Show 1 earlier" }))
  await within(box).findByRole("button", { name: /Oldest call/ })
  expect(reads().map((one) => one.query.get("before"))).toEqual([null, middle.id])
})

it("draws the picker of a subagent's permission under its call in the subagent's tab, and the waiting row opens the tab", async () => {
  const user = userEvent.setup({ delay: null })
  const turn = aTurn({ state: "running", ended_at: null })
  const subagent = aSubagentStep(turn.id)
  const lane = subagent.subagent_id
  const permission = aPermissionStep(turn.id, {
    subagent: { id: lane, title: subagent.title },
    tool: { title: "Bash", subject: "rm -rf lane", kind: "execute" },
  })
  const call = aToolStep(turn.id, {
    lane,
    title: "Bash",
    subject: "rm -rf lane",
    status: "pending",
    ended_at: null,
    tool_call_id: permission.tool_call_id,
  })
  subagentSteps[lane] = [call]
  renderScreen(<TrajectoryConsole host="local" sessionId={SESSION_ID} status="running" />)
  const source = latestSource()
  act(() => {
    source.succeed()
    source.emit(
      "snapshot",
      aSnapshot([{ ...turn, steps: [subagent], attention: [permission] }], {
        subagents: [subagent],
      }),
    )
  })

  // Main does not draw it: the call is in the subagent's lane, out of view.
  expect(transcript().querySelector(`[data-request="${permission.id}"]`)).toBeNull()
  await user.click(await screen.findByRole("button", { name: "permission waiting" }))

  const box = await screen.findByRole("log", { name: "Subagent transcript" })
  const block = await waitFor(() => {
    const found = box.querySelector<HTMLElement>(`[data-request="${permission.id}"]`)
    if (!found) throw new Error("no picker in the lane yet")
    return found
  })
  // The waiting row opened the run of the call: the picker is under its row.
  const callRow = box.querySelector(`button[data-step-id="${call.id}"]`) as HTMLElement
  expect(callRow.compareDocumentPosition(block) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy()
  // In view in its tab, it answers on a click.
  await waitFor(() =>
    expect(screen.queryByRole("button", { name: "permission waiting" })).toBeNull(),
  )
  await user.click(within(block).getByRole("option", { name: /Reject/ }))
  await waitFor(() =>
    expect(
      requests
        .filter((one) => one.method === "POST" && one.path.endsWith("/console/input"))
        .map((one) => JSON.parse(one.body)),
    ).toEqual([{ text: "reject" }]),
  )
})

it("marks the answer of a subagent's permission on its call in the tab, after the update and after a later snapshot", async () => {
  const user = userEvent.setup({ delay: null })
  const turn = aTurn({ state: "running", ended_at: null })
  const subagent = aSubagentStep(turn.id)
  const lane = subagent.subagent_id
  const permission = aPermissionStep(turn.id, {
    subagent: { id: lane, title: subagent.title },
    tool: { title: "Bash", subject: "rm -rf lane", kind: "execute" },
  })
  const call = aToolStep(turn.id, {
    lane,
    title: "Bash",
    subject: "rm -rf lane",
    status: "running",
    ended_at: null,
    tool_call_id: permission.tool_call_id,
    permission: permission.id,
  })
  subagentSteps[lane] = [call]
  renderScreen(<TrajectoryConsole host="local" sessionId={SESSION_ID} status="running" />)
  const source = latestSource()
  const main = (attention: StepDto[], steps: StepDto[] = [subagent]) =>
    aSnapshot([{ ...turn, steps, attention }], { subagents: [subagent] })
  act(() => {
    source.succeed()
    source.emit("snapshot", main([permission]))
  })
  openRuns()
  await user.click(row(subagent))
  const box = await screen.findByRole("log", { name: "Subagent transcript" })
  await waitFor(() => {
    openRuns()
    expect(box.querySelector(`[data-request="${permission.id}"]`)).not.toBeNull()
  })
  const callRow = () => box.querySelector<HTMLElement>(`button[data-step-id="${call.id}"]`)

  // The daemon keeps the permission in main, answered; the lane's route sends no permission.
  const answered = {
    ...permission,
    state: "answered" as const,
    answer: { option_id: "reject", label: "Reject", decided_by: "console" },
  }
  act(() =>
    source.emit(
      "update",
      anUpdate(2, [
        { op: "item_upsert", step: answered },
        { op: "turn_upsert", turn: { ...turn, steps: [subagent, answered], attention: [] } },
      ]),
    ),
  )
  await waitFor(() => expect(box.querySelector(`[data-request="${permission.id}"]`)).toBeNull())
  await waitFor(() => {
    openRuns()
    expect(callRow()?.querySelector("[data-permission-mark]")?.textContent).toBe("✗ Reject · you")
  })

  // A later snapshot, as a reconnect sends, holds no step of the permission any more.
  act(() => {
    source.emit("snapshot", main([], [subagent]))
  })
  await waitFor(() => {
    openRuns()
    expect(callRow()?.querySelector("[data-permission-mark]")?.textContent).toBe("✗ Reject · you")
  })
})

/** A running turn whose subagent asked `permission` for `call` of its lane, in the route's envelope. */
function subagentAsks(turnOverrides: Partial<TurnDto> = {}) {
  const turn = aTurn({ state: "running", ended_at: null, ...turnOverrides })
  const subagent = aSubagentStep(turn.id)
  const lane = subagent.subagent_id
  const permission = aPermissionStep(turn.id, {
    subagent: { id: lane, title: subagent.title },
    tool: { title: "Bash", subject: "rm -rf lane", kind: "execute" },
  })
  const call = aToolStep(turn.id, {
    lane,
    title: "Bash",
    subject: "rm -rf lane",
    status: "running",
    ended_at: null,
    tool_call_id: permission.tool_call_id,
    permission: permission.id,
  })
  const answered = {
    ...permission,
    state: "answered" as const,
    answer: { option_id: "reject", label: "Reject", decided_by: "console" },
  }
  return { turn, subagent, lane, permission, call, answered }
}

it("matches an answer to a call of a later turn only by its permission id, where the tool call id comes again", async () => {
  const user = userEvent.setup({ delay: null })
  const first = subagentAsks({ state: "completed", ended_at: "2026-11-14T10:01:04Z" })
  const second = aTurn({ state: "running", ended_at: null })
  // The later turn's call of the same lane takes the same tool call id, and asked nothing.
  const again = aToolStep(second.id, {
    lane: first.lane,
    title: "Run it again",
    subject: "rm -rf again",
    status: "running",
    ended_at: null,
    tool_call_id: first.call.tool_call_id,
  })
  laneTurns[first.lane] = [
    aTurn({
      id: first.turn.id,
      steps: [first.call],
      segments: [{ ...aRunOf(first.call), completed: 0, running: 1, ended_at: null }],
    }),
    aTurn({
      id: second.id,
      state: "running",
      ended_at: null,
      steps: [again],
      segments: [{ ...aRunOf(again), completed: 0, running: 1, ended_at: null }],
    }),
  ]
  renderScreen(<TrajectoryConsole host="local" sessionId={SESSION_ID} status="running" />)
  act(() => {
    latestSource().succeed()
    latestSource().emit(
      "snapshot",
      aSnapshot(
        [
          { ...first.turn, steps: [first.subagent, first.answered], attention: [] },
          { ...second, steps: [] },
        ],
        { subagents: [first.subagent] },
      ),
    )
  })
  openRuns()
  await user.click(row(first.subagent))
  const box = await screen.findByRole("log", { name: "Subagent transcript" })
  const mark = (step: StepDto) =>
    box.querySelector(`button[data-step-id="${step.id}"]`)?.querySelector("[data-permission-mark]")
      ?.textContent ?? null
  await waitFor(() => {
    openRuns()
    expect(mark(first.call)).toBe("✗ Reject · you")
  })
  expect(box.querySelector(`button[data-step-id="${again.id}"]`)).not.toBeNull()
  expect(mark(again)).toBeNull()
})

it.each(["pending", "answered"] as const)(
  "keeps the answer of a subagent's permission when a page read before the answer, with the step %s, lands after it",
  async (state) => {
    const user = userEvent.setup({ delay: null })
    const asks = subagentAsks({ segments: [], activity: { ...aTurn().activity, steps: 9 } })
    subagentSteps[asks.lane] = [asks.call]
    // The main steps of the turn, read before the reply, answer late. The daemon's
    // own answer reads `answered` with no answer until its reply.
    mainSteps[asks.turn.id] = [asks.subagent, { ...asks.permission, state }]
    let release = () => {}
    mainHeld = new Promise<void>((resolve) => {
      release = resolve
    })
    renderScreen(<TrajectoryConsole host="local" sessionId={SESSION_ID} status="running" />)
    const source = latestSource()
    act(() => {
      source.succeed()
      source.emit(
        "snapshot",
        aSnapshot([{ ...asks.turn, steps: [asks.subagent], attention: [asks.permission] }], {
          subagents: [asks.subagent],
        }),
      )
    })
    await user.click(within(transcript()).getByRole("button", { name: "9 steps" }))
    act(() =>
      source.emit(
        "update",
        anUpdate(2, [
          { op: "item_upsert", step: asks.answered },
          {
            op: "turn_upsert",
            turn: { ...asks.turn, steps: [asks.subagent, asks.answered], attention: [] },
          },
        ]),
      ),
    )
    await act(async () => release())
    await waitFor(() =>
      expect(
        requests.some(
          (one) => one.path.endsWith(`/turns/${asks.turn.id}/steps`) && !one.query.get("subagent"),
        ),
      ).toBe(true),
    )

    await user.click(
      screen.getAllByRole("button", {
        name: `Open subagent ${asks.subagent.title}`,
      })[0] as HTMLElement,
    )
    const box = await screen.findByRole("log", { name: "Subagent transcript" })
    await waitFor(() => {
      openRuns()
      expect(
        box
          .querySelector(`button[data-step-id="${asks.call.id}"]`)
          ?.querySelector("[data-permission-mark]")?.textContent,
      ).toBe("✗ Reject · you")
    })
  },
)

/** A run segment of one step, from that step. */
function aRunOf(step: StepDto): Extract<TurnDto["segments"][number], { type: "run" }> {
  return {
    type: "run",
    id: step.id,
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
  }
}

it("keeps a subagent's answer off a call of main that shares its tool call id in the same turn", async () => {
  const user = userEvent.setup({ delay: null })
  const asks = subagentAsks()
  // Main runs a call of the same tool call id, which asked nothing itself.
  const mainCall = aToolStep(asks.turn.id, {
    title: "Run in main",
    subject: "rm -rf main",
    status: "running",
    ended_at: null,
    tool_call_id: asks.call.tool_call_id,
  })
  subagentSteps[asks.lane] = [asks.call]
  renderScreen(<TrajectoryConsole host="local" sessionId={SESSION_ID} status="running" />)
  act(() => {
    latestSource().succeed()
    latestSource().emit(
      "snapshot",
      aSnapshot(
        [
          {
            ...asks.turn,
            // The daemon keeps the subagent's answered permission in main's steps.
            steps: [mainCall, asks.subagent, asks.answered],
            attention: [],
          },
        ],
        { subagents: [asks.subagent] },
      ),
    )
  })
  const mark = (root: HTMLElement, step: StepDto) => {
    const found = root.querySelector(`button[data-step-id="${step.id}"]`)
    if (!found) throw new Error(`step ${step.id} has no row`)
    return found.querySelector("[data-permission-mark]")?.textContent ?? null
  }

  openRuns()
  expect(mark(transcript(), mainCall)).toBeNull()
  await user.click(row(asks.subagent))
  const box = await screen.findByRole("log", { name: "Subagent transcript" })
  await waitFor(() => {
    openRuns()
    expect(mark(box, asks.call)).toBe("✗ Reject · you")
  })
  await user.click(screen.getByRole("button", { name: "main" }))
  expect(mark(transcript(), mainCall)).toBeNull()
})
