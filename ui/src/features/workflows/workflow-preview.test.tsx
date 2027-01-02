// @vitest-environment jsdom

import { screen, waitFor, within } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { describe, expect, it } from "vitest"

import type { WorkflowDto, WorkflowEntryDto } from "@/api"
import { aStep, aWorkflow } from "@/test/fixtures"
import { daemonFetch, jsonResponse, renderScreen } from "@/test/harness"
import { useWorkflowParse } from "./use-workflow-parse"
import { WorkflowPreview } from "./workflow-preview"

function Preview({ document }: { document: string }) {
  return <WorkflowPreview parsed={useWorkflowParse(document)} />
}

function twoSteps() {
  const workflow = aWorkflow()
  const review = aStep({
    id: "review",
    title: "Review",
    skills: ["code-review"],
    ranks: ["frontier"],
  })
  return { workflow, steps: [workflow.steps[0], review] }
}

/** Draw the preview of `steps`, on a daemon whose catalog is `workflows`. */
function draw(
  steps: WorkflowEntryDto[],
  parsed: { description?: string } = {},
  workflows: WorkflowDto[] = [],
) {
  daemonFetch.mockImplementation(async (input: Request | string | URL) => {
    const url = input instanceof Request ? input.url : String(input)
    return jsonResponse(url.endsWith("/parse") ? { name: "demo", ...parsed, steps } : workflows)
  })
  renderScreen(<Preview document="name: demo" />)
}

describe("the workflow preview", () => {
  it("draws the steps as a numbered pipeline, in order, ending with a marker", async () => {
    const { workflow, steps } = twoSteps()
    daemonFetch.mockImplementation(async () => jsonResponse({ name: workflow.name, steps }))
    renderScreen(<Preview document={workflow.document} />)
    await screen.findByRole("heading", { name: "Develop" })

    const [first, second, end] = screen.getAllByRole("listitem")
    if (!first || !second || !end) throw new Error("expected three pipeline rows")
    expect(within(first).getByText("1")).toBeDefined()
    expect(within(first).getByRole("heading", { name: "Develop" })).toBeDefined()
    expect(within(second).getByText("2")).toBeDefined()
    expect(within(second).getByRole("heading", { name: "Review" })).toBeDefined()
    expect(end.textContent).toContain("End of task")
  })

  it("shows a card's title, id, description, skills and rank, in that order", async () => {
    const { workflow, steps } = twoSteps()
    daemonFetch.mockImplementation(async () => jsonResponse({ name: workflow.name, steps }))
    renderScreen(<Preview document={workflow.document} />)

    const heading = await screen.findByRole("heading", { name: "Develop" })
    const card = heading.closest("article")
    if (!card) throw new Error("expected the step to render as a card")
    expect(card.textContent).toMatch(
      /Develop[\s\S]*develop[\s\S]*Build the task\.[\s\S]*coding[\s\S]*balanced/,
    )
    expect(within(card).queryByText(/Gate:/)).toBeNull()
  })

  it("shows every rank of a step's capability band as its own badge", async () => {
    const { workflow, steps } = twoSteps()
    const review = { ...steps[1], ranks: ["balanced", "frontier"] }
    daemonFetch.mockImplementation(async () =>
      jsonResponse({ name: workflow.name, steps: [steps[0], review] }),
    )
    renderScreen(<Preview document={workflow.document} />)

    const heading = await screen.findByRole("heading", { name: "Review" })
    const card = heading.closest("article")
    if (!card) throw new Error("expected the step to render as a card")
    expect(within(card).getByText("balanced")).toBeDefined()
    expect(within(card).getByText("frontier")).toBeDefined()
  })

  it("shows the session a step runs in as a badge", async () => {
    const { workflow, steps } = twoSteps()
    const review = { ...steps[1], ranks: [], session: "develop" }
    daemonFetch.mockImplementation(async () =>
      jsonResponse({ name: workflow.name, steps: [steps[0], review] }),
    )
    renderScreen(<Preview document={workflow.document} />)

    const heading = await screen.findByRole("heading", { name: "Review" })
    const card = heading.closest("article")
    if (!card) throw new Error("expected the step to render as a card")
    expect(within(card).getByText("Session: develop")).toBeDefined()
  })

  it("shows a step's gate as a chip on its connector, and none where a step has no gate", async () => {
    const { workflow, steps } = twoSteps()
    daemonFetch.mockImplementation(async () => jsonResponse({ name: workflow.name, steps }))
    renderScreen(<Preview document={workflow.document} />)

    await screen.findByRole("heading", { name: "Review" })
    const [first] = screen.getAllByRole("listitem")
    if (!first) throw new Error("expected the first step's row")
    const chip = within(first).getByText("Gate: committed")
    const card = within(first).getByRole("article")
    expect(card.contains(chip)).toBe(false)
    expect(screen.queryAllByText(/^Gate:/)).toHaveLength(1)
  })

  it("shows each gate of a step, in the order of the document", async () => {
    draw([
      aStep({ gates: ["committed", "approved"] }),
      aStep({ id: "b", gates: ["request_merged"] }),
    ])

    await screen.findByText("Gate: committed")
    expect(screen.getAllByText(/^Gate:/).map((chip) => chip.textContent)).toEqual([
      "Gate: committed",
      "Gate: approved",
      "Gate: request-merged",
    ])
  })

  it("shows the description of the workflow above its first step", async () => {
    draw([aStep()], { description: "Build and land." })

    const description = await screen.findByText("Build and land.")
    const step = screen.getByRole("heading", { name: "Develop" })
    expect(description.compareDocumentPosition(step)).toBe(Node.DOCUMENT_POSITION_FOLLOWING)
  })

  it("draws the subflow inside its step", async () => {
    draw([
      aStep({ id: "specify", title: "Specify" }),
      aStep({
        id: "plan",
        title: "Plan",
        subflow: [
          aStep({ gates: ["committed"] }),
          aStep({ id: "land", title: "Land", session: "develop" }),
        ],
      }),
    ])

    const plan = (await screen.findByRole("heading", { name: "Plan" })).closest("article")
    if (!plan) throw new Error("expected the step to render as a card")
    expect(within(plan).getByRole("heading", { name: "Each subtask runs" })).toBeDefined()
    const rows = within(plan).getAllByRole("listitem")
    expect(rows).toHaveLength(2)
    for (const [index, title] of ["Develop", "Land"].entries()) {
      const row = within(rows[index] as HTMLElement)
      expect(row.getByText(String(index + 1))).toBeDefined()
      expect(row.getByRole("heading", { name: title })).toBeDefined()
    }
    expect(within(plan).getByText("Gate: committed")).toBeDefined()
  })

  it("draws the members side by side", async () => {
    draw([
      aStep(),
      aStep({
        form: "parallel",
        id: "checks",
        title: "Checks",
        members: [
          {
            id: "style",
            title: "Style",
            description: "",
            skills: ["code-review"],
            ranks: ["fast"],
          },
          { id: "security", title: "Security", description: "", skills: [], ranks: ["frontier"] },
        ],
      }),
    ])

    const members = await screen.findByRole("list", { name: "Members of Checks" })
    expect(members.className).toContain("flex-wrap")
    const [style, security] = within(members).getAllByRole("listitem") as HTMLElement[]
    expect(style?.textContent).toBe("Stylestylecode-reviewfast")
    expect(security?.textContent).toBe("Securitysecurityfrontier")
  })

  it("opens an include", async () => {
    const user = userEvent.setup({ delay: null })
    draw([{ form: "include", workflow: "finish" }], {}, [
      aWorkflow({
        name: "finish",
        description: "Review and land.",
        steps: [aStep({ id: "review", title: "Review" }), aStep({ id: "land", title: "Land" })],
      }),
    ])

    const card = await screen.findByRole("button", { name: "finish" })
    expect(await screen.findByText("Review and land.")).toBeDefined()
    expect(screen.queryByRole("heading", { name: "Review" })).toBeNull()

    await user.click(card)
    expect(await screen.findByRole("heading", { name: "Review" })).toBeDefined()
    expect(screen.getByRole("heading", { name: "Land" })).toBeDefined()
  })

  it("shows a parser refusal at its line, and dims the last good preview", async () => {
    const workflow = aWorkflow()
    daemonFetch.mockImplementation(async () =>
      jsonResponse({ name: workflow.name, steps: workflow.steps }),
    )
    const { rerender } = renderScreen(<Preview document={workflow.document} />)
    await screen.findByRole("heading", { name: "Develop" })

    daemonFetch.mockImplementation(
      async () =>
        new Response(
          JSON.stringify({
            error: { code: "workflow_invalid", message: "Unknown rank", details: { line: 4 } },
          }),
          { status: 400, headers: { "content-type": "application/json" } },
        ),
    )
    rerender(<Preview document="broken" />)

    await waitFor(() =>
      expect(screen.getByRole("alert").textContent).toContain("Line 4: Unknown rank"),
    )
    expect(screen.getByRole("heading", { name: "Develop" })).toBeDefined()
    expect(screen.getByRole("heading", { name: "Develop" }).closest("ol")?.className).toContain(
      "opacity-50",
    )
  })
})
