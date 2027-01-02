// @vitest-environment jsdom

/**
 * One skill's document, and the one thing that can be done to it besides
 * saving.
 *
 * The rule this file holds is the asymmetry: a skill Ariadne ships is *reset*
 * and cannot be deleted, and a skill of the user's own is *deleted* and cannot
 * be reset, because nothing ships under its name to go back to. The daemon
 * refuses the wrong one either way; what is checked here is that the screen
 * never offers it.
 */

import { screen, waitFor, within } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { beforeEach, describe, expect, it, vi } from "vitest"

import type { SkillDto } from "@/api"
import { aSkill } from "@/test/fixtures"
import { daemonFetch, errorResponse, jsonResponse, renderScreen } from "@/test/harness"
import { headerMenuItem } from "@/test/header-menu"
import { TestPageHeader } from "@/test/page-header"
import { SkillEditor } from "./skill-editor"

const SHIPPED: SkillDto = aSkill({ name: "coding" })

/** A shipped skill somebody has written over: the one that can be reset. */
const REWRITTEN: SkillDto = aSkill({
  name: "coding",
  document: "---\nname: coding\n---\nMine now.",
  document_is_default: false,
})

/** The orchestrator's own playbook, not a task staffing choice. */
const ORCHESTRATION: SkillDto = aSkill({
  name: "orchestration",
  seat: "orchestrator",
  summary: "Plan a goal.",
})

const MINE: SkillDto = aSkill({
  name: "api-design",
  summary: "Design an HTTP interface.",
  document: "---\nname: api-design\n---\nDesign it.",
  builtin: false,
  document_is_default: false,
})

const MENU = "More skill actions"

interface Recorded {
  method: string
  path: string
  body: Record<string, unknown> | null
}

let requests: Recorded[] = []

function stubDaemon(answer: (path: string, method: string) => Response) {
  daemonFetch.mockImplementation(async (input: Request | string | URL, init?: RequestInit) => {
    const request = input instanceof Request ? input : new Request(String(input), init)
    const { pathname } = new URL(request.url)
    const raw = await request.text()
    requests.push({
      method: request.method,
      path: pathname,
      body: raw.length > 0 ? JSON.parse(raw) : null,
    })
    return answer(pathname, request.method)
  })
}

function renderEditor(skill: SkillDto, onDeleted = vi.fn()) {
  renderScreen(<SkillEditor skill={skill} onDeleted={onDeleted} />)
  return { onDeleted }
}

function box(): HTMLTextAreaElement {
  return screen.getByRole("textbox", { name: "Document" }) as HTMLTextAreaElement
}

beforeEach(() => {
  requests = []
  stubDaemon(() => jsonResponse(SHIPPED))
})

describe("the document", () => {
  it("opens on the skill's own text, and says where that text came from", () => {
    renderEditor(SHIPPED)

    expect(box().value).toBe(SHIPPED.document)
    expect(screen.getByText("shipped")).toBeDefined()
    expect(screen.getByText(SHIPPED.summary)).toBeDefined()
  })

  it("says a shipped skill has been written over, rather than calling it shipped", () => {
    renderEditor(REWRITTEN)
    expect(screen.getByText("shipped · edited")).toBeDefined()
  })

  it("marks the orchestrator's own playbook as a choice of a fan-out step alone", () => {
    renderEditor(ORCHESTRATION)
    expect(screen.getByText("fan-out step only")).toBeDefined()
  })

  it("marks the skill of the explanations as not a task staffing choice", () => {
    renderEditor(aSkill({ name: "explainer", seat: "explainer", summary: "Explain a change." }))
    expect(screen.getByText("explanations only")).toBeDefined()
  })

  it("says nothing extra beside a skill that staffs task agents", () => {
    renderEditor(SHIPPED)
    expect(screen.queryByText("explanations only")).toBeNull()
    expect(screen.queryByText("fan-out step only")).toBeNull()
  })

  it("saves nothing until the text differs, and sends the whole document", async () => {
    const user = userEvent.setup({ delay: null })
    renderEditor(SHIPPED)

    expect(screen.queryByRole("button", { name: "Save" })).toBeNull()

    await user.type(box(), "One more line.")
    await user.click(screen.getByRole("button", { name: "Save" }))

    await waitFor(() => {
      expect(requests.find((one) => one.method === "PUT")?.body).toEqual({
        document: `${SHIPPED.document}One more line.`,
      })
    })
  })

  it("puts the edits back on Discard, without asking the daemon anything", async () => {
    const user = userEvent.setup({ delay: null })
    renderEditor(SHIPPED)

    await user.type(box(), "One more line.")
    await user.click(screen.getByRole("button", { name: "Discard" }))

    expect(box().value).toBe(SHIPPED.document)
    expect(requests).toEqual([])
  })

  it("shows what the daemon refused a save for", async () => {
    const user = userEvent.setup({ delay: null })
    stubDaemon(() => errorResponse(400, "invalid", "The frontmatter names no skill."))
    renderEditor(SHIPPED)

    await user.type(box(), "broken")
    await user.click(screen.getByRole("button", { name: "Save" }))

    expect((await screen.findByRole("alert")).textContent).toContain(
      "The frontmatter names no skill.",
    )
  })

  it("follows the row when the document changes under it", () => {
    const { rerender } = renderScreen(<SkillEditor skill={SHIPPED} onDeleted={vi.fn()} />)
    expect(box().value).toBe(SHIPPED.document)

    // A reset, or an edit that arrived on the event stream: the box must not
    // be left showing a text the daemon no longer holds.
    rerender(<SkillEditor skill={REWRITTEN} onDeleted={vi.fn()} />)
    expect(box().value).toBe(REWRITTEN.document)
  })

  it("keeps a dirty draft when the row changes underneath it, and says so", async () => {
    const user = userEvent.setup({ delay: null })
    const { rerender } = renderScreen(<SkillEditor skill={SHIPPED} onDeleted={vi.fn()} />)

    await user.type(box(), "mine")
    // The same skill, updated from elsewhere — the CLI, or another window —
    // while a draft is still sitting in the box.
    const changed: SkillDto = { ...SHIPPED, document: `${SHIPPED.document}from elsewhere` }
    rerender(<SkillEditor skill={changed} onDeleted={vi.fn()} />)

    expect(box().value).toBe(`${SHIPPED.document}mine`)
    expect(screen.getByText("This skill changed elsewhere")).toBeDefined()
  })

  it("loads the new version on request, replacing the draft", async () => {
    const user = userEvent.setup({ delay: null })
    const { rerender } = renderScreen(<SkillEditor skill={SHIPPED} onDeleted={vi.fn()} />)

    await user.type(box(), "mine")
    const changed: SkillDto = { ...SHIPPED, document: `${SHIPPED.document}from elsewhere` }
    rerender(<SkillEditor skill={changed} onDeleted={vi.fn()} />)

    await user.click(screen.getByRole("button", { name: "Load new version" }))

    expect(box().value).toBe(changed.document)
    expect(screen.queryByText("This skill changed elsewhere")).toBeNull()
  })

  it("keeps text typed after a click on Save, once the saved document comes back", async () => {
    const user = userEvent.setup({ delay: null })
    const { rerender } = renderScreen(<SkillEditor skill={SHIPPED} onDeleted={vi.fn()} />)

    await user.type(box(), "saved")
    await user.click(screen.getByRole("button", { name: "Save" }))
    // Typed before the daemon's refetch of the save lands.
    await user.type(box(), "more")

    const saved: SkillDto = { ...SHIPPED, document: `${SHIPPED.document}saved` }
    rerender(<SkillEditor skill={saved} onDeleted={vi.fn()} />)

    expect(box().value).toBe(`${saved.document}more`)
    expect(screen.queryByText("This skill changed elsewhere")).toBeNull()
  })

  it("tells its caller when the draft turns dirty, and when it turns clean again", async () => {
    const user = userEvent.setup({ delay: null })
    const onDirtyChange = vi.fn()
    renderScreen(<SkillEditor skill={SHIPPED} onDeleted={vi.fn()} onDirtyChange={onDirtyChange} />)
    expect(onDirtyChange).toHaveBeenLastCalledWith(false)

    await user.type(box(), "x")
    expect(onDirtyChange).toHaveBeenLastCalledWith(true)

    await user.click(screen.getByRole("button", { name: "Discard" }))
    expect(onDirtyChange).toHaveBeenLastCalledWith(false)
  })
})

describe("the screen header", () => {
  it("shows Save and Discard only while the document has changes", async () => {
    const user = userEvent.setup({ delay: null })
    renderScreen(
      <TestPageHeader>
        <SkillEditor skill={SHIPPED} onDeleted={vi.fn()} />
      </TestPageHeader>,
    )
    const header = within(screen.getAllByRole("banner")[0] as HTMLElement)
    expect(header.queryByRole("button", { name: "Save" })).toBeNull()

    await user.type(box(), "x")
    expect(header.getByRole("button", { name: "Save" })).toBeDefined()

    await user.click(header.getByRole("button", { name: "Discard" }))
    expect(header.queryByRole("button", { name: "Save" })).toBeNull()
  })

  it("gives the keyboard back to the text once Discard leaves the header", async () => {
    const user = userEvent.setup({ delay: null })
    renderEditor(SHIPPED)
    await user.type(box(), "x")
    await user.click(screen.getByRole("button", { name: "Discard" }))
    expect(document.activeElement).toBe(box())
  })

  it("returns the focus to the menu trigger when the reset dialog closes", async () => {
    const user = userEvent.setup({ delay: null })
    renderEditor(REWRITTEN)
    await user.click(await headerMenuItem(MENU, "Reset"))
    const dialog = await screen.findByRole("dialog", { name: "Reset coding?" })
    await user.click(within(dialog).getByRole("button", { name: "Cancel" }))
    await waitFor(() =>
      expect(document.activeElement).toBe(screen.getByRole("button", { name: MENU })),
    )
  })

  it("does not repeat the name the picker shows", () => {
    renderEditor(SHIPPED)
    expect(screen.queryByRole("heading", { name: "coding" })).toBeNull()
  })
})

describe("a skill Ariadne ships", () => {
  it("is reset rather than deleted", async () => {
    renderEditor(REWRITTEN)

    expect(await headerMenuItem(MENU, "Reset")).toBeDefined()
    expect(screen.queryByRole("menuitem", { name: "Delete" })).toBeNull()
  })

  it("has nothing to reset to while it is still on the shipped text", async () => {
    renderEditor(SHIPPED)
    const reset = await headerMenuItem(MENU, "Reset")
    expect(reset.getAttribute("aria-disabled")).toBe("true")
  })

  it("asks before it throws the written text away", async () => {
    const user = userEvent.setup({ delay: null })
    renderEditor(REWRITTEN)

    await user.click(await headerMenuItem(MENU, "Reset"))
    const dialog = await screen.findByRole("dialog", { name: "Reset coding?" })
    await user.click(within(dialog).getByRole("button", { name: "Reset" }))

    await waitFor(() => {
      expect(requests.some((one) => one.path === "/v1/skills/coding/document/reset")).toBe(true)
    })
  })
})

describe("a skill of your own", () => {
  it("is deleted rather than reset", async () => {
    renderEditor(MINE)

    expect(await headerMenuItem(MENU, "Delete")).toBeDefined()
    expect(screen.queryByRole("menuitem", { name: "Reset" })).toBeNull()
  })

  it("asks before it goes, and tells the screen once it has", async () => {
    const user = userEvent.setup({ delay: null })
    stubDaemon(() => new Response(null, { status: 204 }))
    const { onDeleted } = renderEditor(MINE)

    await user.click(await headerMenuItem(MENU, "Delete"))
    const dialog = await screen.findByRole("dialog", { name: "Delete api-design?" })
    await user.click(within(dialog).getByRole("button", { name: "Delete" }))

    await waitFor(() => expect(onDeleted).toHaveBeenCalled())
    expect(requests.some((one) => one.method === "DELETE")).toBe(true)
  })

  it("stays where it is when the daemon refuses, and says why", async () => {
    const user = userEvent.setup({ delay: null })
    stubDaemon(() => errorResponse(409, "conflict", "skill api-design is still loaded by 2 agents"))
    const { onDeleted } = renderEditor(MINE)

    await user.click(await headerMenuItem(MENU, "Delete"))
    const dialog = await screen.findByRole("dialog", { name: "Delete api-design?" })
    await user.click(within(dialog).getByRole("button", { name: "Delete" }))

    expect((await screen.findByText(/still loaded by 2 agents/)).textContent).toBeDefined()
    expect(onDeleted).not.toHaveBeenCalled()
  })
})
