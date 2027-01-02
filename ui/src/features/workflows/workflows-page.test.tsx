// @vitest-environment jsdom

/**
 * The workflows screen as a combobox beside an editor, against a stubbed
 * daemon. The catalog sits behind the trigger rather than down the side, so
 * what is checked here is the picker's own behaviour: it groups by where a
 * workflow came from, it is filtered by name and by its step titles, and a
 * pick lands in the URL as `?workflow=`.
 */

import { act, screen, waitFor, within } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { createBrowserRouter, RouterProvider, useLocation, useNavigate } from "react-router-dom"
import { afterAll, beforeAll, beforeEach, describe, expect, it } from "vitest"

import type { WorkflowDto } from "@/api"
import { paths, WORKFLOW_PARAM } from "@/routes/paths"
import { aStep, aWorkflow } from "@/test/fixtures"
import { daemonFetch, jsonResponse, renderScreen, startAt } from "@/test/harness"
import { TestPageHeader } from "@/test/page-header"
import { WorkflowsPage } from "./workflows-page"

const SHIPPED: WorkflowDto = aWorkflow()

/**
 * A step title deliberately shares no word with the workflow's own name, so
 * a search that only the title answers to proves the detail line is read,
 * not only the name — and the two steps prove the join reads in full.
 */
const MINE: WorkflowDto = aWorkflow({
  name: "release",
  builtin: false,
  steps: [
    aStep({
      id: "ship",
      title: "Ship it",
      description: "Release the work.",
      skills: [],
      ranks: [],
      gates: [],
    }),
    aStep({
      id: "notify",
      title: "Notify team",
      description: "Tell everyone it shipped.",
      skills: [],
      ranks: [],
      gates: [],
    }),
  ],
})

const UNREADABLE: WorkflowDto = aWorkflow({
  name: "old-flow",
  builtin: false,
  document: "workflow old-flow\n  a[A]\n  a[B]",
  steps: [],
  invalid: { line: 3, message: "a workflow document is YAML" },
})

let requests: { method: string; path: string }[] = []

const rect = () => new DOMRect(0, 0, 0, 0)
const rects = () =>
  Object.assign([rect()], { item: (index: number) => (index === 0 ? rect() : null) })
const range = Range.prototype as Range & {
  getClientRects: () => DOMRectList
  getBoundingClientRect: () => DOMRect
}
const clientRects = range.getClientRects
const boundingRect = range.getBoundingClientRect

beforeAll(() => {
  range.getClientRects = rects as () => DOMRectList
  range.getBoundingClientRect = rect
})
afterAll(() => {
  range.getClientRects = clientRects
  range.getBoundingClientRect = boundingRect
})

function stubDaemon(
  initial: WorkflowDto[],
  parse: (body: { document: string }) => Response = () =>
    new Response("not stubbed", { status: 404 }),
) {
  const workflows = [...initial]
  daemonFetch.mockImplementation(async (input: Request | string | URL, init?: RequestInit) => {
    const request = input instanceof Request ? input : new Request(String(input), init)
    const { pathname } = new URL(request.url)
    requests.push({ method: request.method, path: pathname })
    if (pathname === "/v1/workflows" && request.method === "GET") return jsonResponse(workflows)
    if (pathname === "/v1/workflows/parse") return parse(await request.json())
    return new Response("not stubbed", { status: 404 })
  })
}

function renderPage(entry: string = paths.workflows()) {
  function Harness() {
    const navigate = useNavigate()
    const location = useLocation()
    return (
      <>
        {/* Stands in for a link elsewhere in the app, such as the command
            palette's own entry for a workflow (`entries.ts`): a mention,
            not a combobox pick. */}
        <button type="button" onClick={() => void navigate(paths.workflow(MINE.name))}>
          link to release
        </button>
        <button type="button" onClick={() => void navigate(-1)}>
          go back
        </button>
        <button type="button" onClick={() => void navigate(paths.agents())}>
          go to agents
        </button>
        <output data-testid="search">{location.search}</output>
      </>
    )
  }
  startAt(entry)
  const router = createBrowserRouter([
    {
      path: paths.workflows(),
      element: (
        <>
          <Harness />
          <WorkflowsPage />
        </>
      ),
    },
    { path: paths.agents(), element: <p>Agents screen</p> },
  ])
  return renderScreen(<RouterProvider router={router} />, { route: null })
}

function selectedInUrl(): string | null {
  return new URLSearchParams(screen.getByTestId("search").textContent ?? "").get(WORKFLOW_PARAM)
}

/** The combobox trigger, which also reads back as the whole choice. */
function trigger(): HTMLElement {
  return screen.getByRole("button", { name: "Workflow" })
}

async function openCombobox(user: ReturnType<typeof userEvent.setup>) {
  await user.click(await screen.findByRole("button", { name: "Workflow" }))
  await screen.findByRole("listbox", { name: "Workflow" })
}

/** Opens the trigger by focusing it and pressing Enter, never a click. */
async function openComboboxWithKeyboard(user: ReturnType<typeof userEvent.setup>) {
  ;(await screen.findByRole("button", { name: "Workflow" })).focus()
  await user.keyboard("{Enter}")
  await screen.findByRole("listbox", { name: "Workflow" })
  ;(await screen.findByRole("combobox", { name: "Workflow" })).focus()
  await screen.findByRole("option", { selected: true })
}

/** The group of one title, found by its own accessible name. */
function group(title: string): HTMLElement {
  return screen.getByRole("group", { name: title })
}

async function editorFor(name: string): Promise<HTMLElement> {
  const picker = await screen.findByRole("button", { name: "Workflow" })
  await waitFor(() => expect(picker.textContent).toContain(name))
  return await screen.findByRole("textbox", { name: "Document" })
}

function selectedOptionName(): string {
  return screen.getByRole("option", { selected: true }).getAttribute("data-value") ?? ""
}

beforeEach(() => {
  requests = []
  stubDaemon([SHIPPED, MINE])
})

describe("the combobox", () => {
  it("shows no left list panel", async () => {
    renderPage()
    await screen.findByRole("button", { name: "Workflow" })

    expect(screen.queryByRole("navigation")).toBeNull()
  })

  it("groups shipped workflows apart from user workflows and shows their columns", async () => {
    const user = userEvent.setup({ delay: null })
    renderPage()
    await openCombobox(user)

    expect(
      within(group("Shipped with Ariadne")).getByRole("option", { name: /develop-review-merge/ })
        .textContent,
    ).toContain("Develop")
    // The full join, not a substring: both steps, in order, joined by " · ".
    expect(within(group("Yours")).getByRole("option", { name: /^release/ }).textContent).toContain(
      "Ship it · Notify team",
    )
  })

  it("shows the description of a workflow under its name, where it has one", async () => {
    const user = userEvent.setup({ delay: null })
    stubDaemon([{ ...SHIPPED, description: "Build, review and land." }, MINE])
    renderPage()
    await openCombobox(user)

    const row = screen.getByRole("option", { name: /^develop-review-merge/ })
    expect(row.textContent).toContain("Build, review and land.")
  })

  it("narrows by a step's title even where the name shares none of its words", async () => {
    const user = userEvent.setup({ delay: null })
    renderPage()
    await openCombobox(user)

    const filter = screen.getByRole("combobox", { name: "Workflow" })
    // "Ship" names no word of "release" or "develop-review-merge": only the
    // detail line can be what answers to it.
    await user.type(filter, "Ship")

    expect(screen.getByRole("option", { name: /^release/ })).toBeDefined()
    expect(screen.queryByRole("option", { name: /^develop-review-merge/ })).toBeNull()
    expect(screen.queryByRole("group", { name: "Shipped with Ariadne" })).toBeNull()
  })

  it("narrows by name, and says so when nothing is left", async () => {
    const user = userEvent.setup({ delay: null })
    renderPage()
    await openCombobox(user)

    const filter = screen.getByRole("combobox", { name: "Workflow" })
    await user.type(filter, "develop-review-merge")

    expect(screen.getByRole("option", { name: /^develop-review-merge/ })).toBeDefined()
    expect(screen.queryByRole("option", { name: /^release/ })).toBeNull()

    await user.clear(filter)
    await user.type(filter, "nothing matches this")
    expect(screen.getByText(/No workflow matches/)).toBeDefined()
  })

  it("reads as a placeholder until a workflow is picked", async () => {
    renderPage()

    expect((await screen.findByRole("button", { name: "Workflow" })).textContent).toContain(
      "Select a workflow",
    )
  })
})

describe("an unreadable workflow", () => {
  it("shows the refusal of an unreadable workflow", async () => {
    const user = userEvent.setup({ delay: null })
    stubDaemon([SHIPPED, UNREADABLE], ({ document }) =>
      document === UNREADABLE.document
        ? new Response(
            JSON.stringify({
              error: {
                code: "workflow_invalid",
                message: UNREADABLE.invalid?.message,
                details: { line: 3 },
              },
            }),
            { status: 400, headers: { "content-type": "application/json" } },
          )
        : jsonResponse({ name: "develop-review-merge", steps: SHIPPED.steps }),
    )
    renderPage(paths.workflow(SHIPPED.name))
    await screen.findByRole("heading", { name: "Develop" })

    await openCombobox(user)
    const row = screen.getByRole("option", { name: /^old-flow/ })
    expect(row.textContent).toContain("no new task can run")
    expect(row.textContent).toContain("Line 3: a workflow document is YAML")
    expect(screen.getByRole("option", { name: /^develop-review-merge/ }).textContent).not.toContain(
      "no new task can run",
    )
    await user.click(row)

    const editor = await editorFor("old-flow")
    await waitFor(() => expect(editor.textContent).toContain("workflow old-flow"))
    expect((await screen.findByRole("alert")).textContent).toContain(
      "Line 3: a workflow document is YAML",
    )
    expect(document.querySelector(".cm-lintRange-error")?.textContent?.trim()).toBe("a[B]")
    // No preview of it, and none of the workflow before it.
    expect(screen.queryByRole("heading", { name: "Develop" })).toBeNull()
    expect(screen.queryByText("End of task")).toBeNull()
  })
})

describe("the selection", () => {
  it("is nothing until a workflow is picked, and says so", async () => {
    renderPage()
    await screen.findByRole("button", { name: "Workflow" })

    expect(screen.getByText("Select a workflow, or write one.")).toBeDefined()
    expect(selectedInUrl()).toBeNull()
  })

  it("puts a picked workflow in the URL and opens its editor below the combobox", async () => {
    const user = userEvent.setup({ delay: null })
    renderPage()
    await openCombobox(user)

    await user.click(screen.getByRole("option", { name: /^develop-review-merge/ }))

    expect(await editorFor("develop-review-merge")).toBeDefined()
    expect(selectedInUrl()).toBe("develop-review-merge")
    expect(trigger().textContent).toContain("develop-review-merge")
  })

  it("picks with the keyboard: open, filter, enter", async () => {
    const user = userEvent.setup({ delay: null })
    renderPage()
    await openComboboxWithKeyboard(user)

    await user.keyboard("release")
    await user.keyboard("{Enter}")

    expect(await editorFor("release")).toBeDefined()
    expect(selectedInUrl()).toBe("release")
  })

  it("picks with the keyboard: open, arrow, enter", async () => {
    const user = userEvent.setup({ delay: null })
    renderPage()
    await openComboboxWithKeyboard(user)

    const first = selectedOptionName()
    await user.keyboard("{ArrowDown}")
    await waitFor(() => {
      expect(selectedOptionName()).not.toBe(first)
    })
    const picked = selectedOptionName()
    await user.keyboard("{Enter}")

    expect(await editorFor(picked)).toBeDefined()
    expect(selectedInUrl()).toBe(picked)
  })

  it("closes on Escape, leaving the selection as it was", async () => {
    const user = userEvent.setup({ delay: null })
    renderPage()
    await openComboboxWithKeyboard(user)

    await user.keyboard("{Escape}")

    await waitFor(() => {
      expect(screen.queryByRole("listbox", { name: "Workflow" })).toBeNull()
    })
    expect(selectedInUrl()).toBeNull()
  })

  it("opens on the workflow a link named, so a mention of one leads here", async () => {
    const user = userEvent.setup({ delay: null })
    renderPage()
    await screen.findByRole("button", { name: "Workflow" })

    await user.click(screen.getByRole("button", { name: "link to release" }))

    expect(await editorFor("release")).toBeDefined()
    expect(trigger().textContent).toContain("release")
  })

  it("comes back up on the workflow the URL names, on a reload", async () => {
    renderPage(paths.workflow(MINE.name))

    expect(await editorFor("release")).toBeDefined()
  })

  it("says so when the URL names a workflow the daemon does not have", async () => {
    const user = userEvent.setup({ delay: null })
    renderPage(paths.workflow("gone-since"))
    await screen.findByRole("button", { name: "Workflow" })

    expect(screen.getByText("No workflow by that name.")).toBeDefined()
    expect(screen.queryByRole("textbox", { name: "Document" })).toBeNull()

    await user.click(screen.getByRole("button", { name: "Clear selection" }))
    expect(await screen.findByText("Select a workflow, or write one.")).toBeDefined()
    expect(selectedInUrl()).toBeNull()
  })
})

describe("leaving a dirty workflow", () => {
  it("asks before picking a different workflow from the combobox", async () => {
    const user = userEvent.setup({ delay: null })
    renderPage(paths.workflow(SHIPPED.name))
    await editorFor(SHIPPED.name)

    const editor = screen.getByRole("textbox", { name: "Document" })
    await user.type(editor, "x")
    await openCombobox(user)
    await user.click(screen.getByRole("option", { name: /^release/ }))

    expect(await screen.findByRole("dialog", { name: "Discard changes?" })).toBeDefined()
    // Blocked: the selection has not moved, and the box still has what was
    // typed, once the dialog in front of it is answered.
    expect(selectedInUrl()).toBe(SHIPPED.name)
    expect(editor.textContent).toContain("x")
  })

  it("keeps the draft and stays, on Keep editing", async () => {
    const user = userEvent.setup({ delay: null })
    renderPage(paths.workflow(SHIPPED.name))
    await editorFor(SHIPPED.name)

    const editor = screen.getByRole("textbox", { name: "Document" })
    await user.type(editor, "x")
    await openCombobox(user)
    await user.click(screen.getByRole("option", { name: /^release/ }))

    const dialog = await screen.findByRole("dialog", { name: "Discard changes?" })
    await user.click(within(dialog).getByRole("button", { name: "Keep editing" }))

    expect(screen.queryByRole("dialog", { name: "Discard changes?" })).toBeNull()
    expect(await editorFor(SHIPPED.name)).toBeDefined()
    expect(selectedInUrl()).toBe(SHIPPED.name)
    expect(editor.textContent).toContain("x")
  })

  it("discards the draft and switches, on Discard", async () => {
    const user = userEvent.setup({ delay: null })
    renderPage(paths.workflow(SHIPPED.name))
    await editorFor(SHIPPED.name)

    await user.type(screen.getByRole("textbox", { name: "Document" }), "x")
    await openCombobox(user)
    await user.click(screen.getByRole("option", { name: /^release/ }))

    const dialog = await screen.findByRole("dialog", { name: "Discard changes?" })
    await user.click(within(dialog).getByRole("button", { name: "Discard" }))

    expect(await editorFor("release")).toBeDefined()
    expect(selectedInUrl()).toBe("release")
  })

  it("asks before a route to another screen leaves a dirty workflow, too", async () => {
    const user = userEvent.setup({ delay: null })
    renderPage(paths.workflow(SHIPPED.name))
    await editorFor(SHIPPED.name)

    await user.type(screen.getByRole("textbox", { name: "Document" }), "x")
    // The page blocks a route once the editor reports the draft as dirty: an
    // effect that runs after Save shows, so flush it before the click.
    await screen.findByRole("button", { name: "Save" })
    await act(async () => {})
    await user.click(screen.getByRole("button", { name: "go to agents" }))

    const dialog = await screen.findByRole("dialog", { name: "Discard changes?" })
    await user.click(within(dialog).getByRole("button", { name: "Discard" }))

    expect(await screen.findByText("Agents screen")).toBeDefined()
  })
})

it("places the Workflow picker and its loading skeleton in the header", async () => {
  stubDaemon([SHIPPED])
  startAt(paths.workflows())
  const router = createBrowserRouter([
    {
      path: paths.workflows(),
      element: (
        <TestPageHeader>
          <WorkflowsPage />
        </TestPageHeader>
      ),
    },
  ])
  renderScreen(<RouterProvider router={router} />, { route: null })

  const header = within(screen.getByRole("banner"))
  expect(header.getByLabelText("Loading workflows")).toBeTruthy()
  expect(await header.findByRole("button", { name: "Workflow" })).toBeTruthy()
})
