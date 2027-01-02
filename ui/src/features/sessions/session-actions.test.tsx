// @vitest-environment jsdom

import { screen, waitFor, within } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { expect, it, vi } from "vitest"

import { type ModelDto, qk } from "@/api"
import { Toaster } from "@/components/ui/sonner"
import { aModel, anEffort, aSession, aSessionPage } from "@/test/fixtures"
import { daemonFetch, errorResponse, jsonResponse, renderScreen } from "@/test/harness"
import { headerMenuItem } from "@/test/header-menu"

import { openRowMenu } from "@/test/row-menu"
import { SessionActions } from "./session-actions"
import { SessionPanelHeader } from "./session-detail-view"
import { SessionsList } from "./sessions-list"

const SESSION = aSession({ id: "01JSESS000000000000000OLD" })
const SUCCESSOR = aSession({
  id: "01JSESS000000000000000NEW",
  model: "codex-acp:gpt-5.3-codex",
  effort: "high",
})
const MODELS: ModelDto[] = [
  aModel({
    id: SUCCESSOR.model,
    agent_id: "codex-acp",
    efforts: [anEffort({ id: "high", default: true })],
  }),
]

const bodies: unknown[] = []

function stubDaemon(reply: () => Response) {
  bodies.length = 0
  daemonFetch.mockImplementation(async (input: Request | string | URL, init?: RequestInit) => {
    const request = input instanceof Request ? input : new Request(input, init)
    const { pathname } = new URL(request.url)
    if (pathname === `/v1/sessions/${SESSION.id}/switch`) {
      bodies.push(await request.json())
      return reply()
    }
    if (pathname === "/v1/sessions") return jsonResponse(aSessionPage([SESSION]))
    if (pathname === "/v1/models") return jsonResponse(MODELS)
    return jsonResponse([])
  })
}

async function switchToSuccessor(user: ReturnType<typeof userEvent.setup>) {
  await user.click(await headerMenuItem("More session actions", "Switch"))
  await pickSuccessor(user)
}

async function pickSuccessor(user: ReturnType<typeof userEvent.setup>) {
  await user.click(await screen.findByRole("button", { name: "Runs on" }))
  const options = await screen.findByRole("listbox", { name: "Models" })
  await user.click(within(options).getByText(SUCCESSOR.model))
  // The effort is the last pick, and it closes the popover itself.
  await user.click(within(screen.getByRole("listbox", { name: "Efforts" })).getByText("high"))
  await user.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Switch" }))
}

it("opens the switch dialog, posts its pin, and follows a successor", async () => {
  stubDaemon(() => jsonResponse(SUCCESSOR))
  const onSwitched = vi.fn()
  const user = userEvent.setup({ delay: null })
  renderScreen(<SessionActions host="local" session={SESSION} onSwitched={onSwitched} />)

  await switchToSuccessor(user)

  await waitFor(() => expect(onSwitched).toHaveBeenCalledWith(SUCCESSOR))
  expect(bodies).toEqual([{ model: SUCCESSOR.model, effort: "high" }])
})

it("switches from a session's row menu and follows the successor", async () => {
  stubDaemon(() => jsonResponse(SUCCESSOR))
  const onSelect = vi.fn()
  const user = userEvent.setup({ delay: null })
  renderScreen(<SessionsList host="local" filters={{}} onSelect={onSelect} />)

  const menu = await openRowMenu(SESSION.id)
  await waitFor(() =>
    expect(menu.getByRole("menuitem", { name: "Switch" }).getAttribute("aria-disabled")).not.toBe(
      "true",
    ),
  )
  await user.click(menu.getByRole("menuitem", { name: "Switch" }))
  await pickSuccessor(user)

  await waitFor(() => expect(onSelect).toHaveBeenCalledWith(SUCCESSOR))
  expect(bodies).toEqual([{ model: SUCCESSOR.model, effort: "high" }])
})

it("shows the daemon refusal in the switch dialog", async () => {
  stubDaemon(() =>
    errorResponse(409, "illegal_transition", "cannot switch a session of a cancelled task"),
  )
  const user = userEvent.setup({ delay: null })
  renderScreen(
    <>
      <SessionActions host="local" session={SESSION} />
      <Toaster />
    </>,
  )

  await switchToSuccessor(user)

  await waitFor(() =>
    expect(screen.getByLabelText(/Notifications/).textContent).toContain(
      "cannot switch a session of a cancelled task",
    ),
  )
})

it("keeps the selected session when the daemon returns its id", async () => {
  stubDaemon(() => jsonResponse({ ...SESSION, model: SUCCESSOR.model, effort: "high" }))
  const onSwitched = vi.fn()
  const user = userEvent.setup({ delay: null })
  renderScreen(<SessionActions host="local" session={SESSION} onSwitched={onSwitched} />)

  await switchToSuccessor(user)

  await waitFor(() => expect(bodies).toHaveLength(1))
  expect(onSwitched).not.toHaveBeenCalled()
})

it("asks before Kill session, and gives the focus back to the menu", async () => {
  stubDaemon(() => jsonResponse(SESSION))
  const user = userEvent.setup({ delay: null })
  renderScreen(<SessionActions host="local" session={aSession({ status: "running" })} />)

  await user.click(screen.getByRole("button", { name: "More session actions" }))
  await user.click(await screen.findByRole("menuitem", { name: "Kill session" }))
  expect(await screen.findByRole("dialog", { name: "Kill this session?" })).not.toBeNull()
  await user.keyboard("{Escape}")
  await waitFor(() =>
    expect(document.activeElement).toBe(
      screen.getByRole("button", { name: "More session actions" }),
    ),
  )
})

it("copies the session id from one button of the panel heading, with no menu", async () => {
  stubDaemon(() => jsonResponse(SESSION))
  const user = userEvent.setup({ delay: null })
  renderScreen(<SessionPanelHeader host="local" session={SESSION} />)

  expect(screen.queryByRole("button", { name: "Actions" })).toBeNull()
  await user.click(screen.getByRole("button", { name: "Copy session id" }))

  expect(await navigator.clipboard.readText()).toBe(SESSION.id)
})

it.each(["running", "exited"] as const)(
  "opens the console of a session that is %s, on its host, from the menu",
  async (status) => {
    stubDaemon(() => jsonResponse(SESSION))
    const user = userEvent.setup({ delay: null })
    renderScreen(<SessionActions host="box" session={aSession({ id: SESSION.id, status })} />)

    await user.click(await headerMenuItem("More session actions", "Open console"))

    // A browser tab has no terminal: it copies the command the desktop app runs.
    expect(await navigator.clipboard.readText()).toBe(`ariadne attach ${SESSION.id} --host box`)
  },
)

it("marks the menu while a resume is on its way", async () => {
  daemonFetch.mockImplementation(() => new Promise(() => {}))
  const user = userEvent.setup({ delay: null })
  renderScreen(<SessionActions host="local" session={aSession({ status: "exited" })} />)

  await user.click(await headerMenuItem("More session actions", "Resume session"))

  expect(await screen.findByText("Resuming session")).toBeTruthy()
})

it("keeps a kill in a list whose first read answers from before it", async () => {
  const user = userEvent.setup({ delay: null })
  const running = { ...SESSION, status: "running" as const }
  const reads: ((response: Response) => void)[] = []
  daemonFetch.mockImplementation(async (input: Request | string | URL, init?: RequestInit) => {
    const request = input instanceof Request ? input : new Request(input, init)
    const { pathname } = new URL(request.url)
    if (pathname.endsWith("/kill")) return jsonResponse({ ...running, status: "exited" })
    if (pathname !== "/v1/sessions") return jsonResponse([])
    return new Promise<Response>((resolve) => reads.push(resolve))
  })
  const { queryClient } = renderScreen(
    <>
      <SessionActions host="local" session={running} />
      <SessionsList host="local" filters={{}} onSelect={() => {}} />
    </>,
  )
  queryClient.setQueryData(qk.sessions.detail("local", running.id), running)
  await waitFor(() => expect(reads).toHaveLength(1))

  await user.click(await headerMenuItem("More session actions", "Kill session"))
  await user.click(await screen.findByRole("button", { name: /^Kill/ }))
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull())
  reads[0]?.(jsonResponse(aSessionPage([running])))

  expect(await screen.findByText("Exited")).toBeTruthy()
  expect(reads).toHaveLength(1)
})
