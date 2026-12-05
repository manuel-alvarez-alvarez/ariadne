// @vitest-environment jsdom
import { act, fireEvent, screen, waitFor } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { Link } from "react-router-dom"
import { toast } from "sonner"
import { afterEach, expect, it, vi } from "vitest"
import { qk } from "@/api"
import { DetailPanels } from "@/components/detail-panels"
import { HostPicker } from "@/components/host-picker"
import { useSettingsStore } from "@/stores/settings"
import { FakeEventSource, stubEventSource } from "@/test/event-source"
import { aSession } from "@/test/fixtures"
import { daemonFetch, errorResponse, jsonResponse, renderScreen } from "@/test/harness"
import { forgetHosts, stubHosts } from "@/test/hosts"
import { CATALOG } from "@/test/pin-picker-kit"
import { aSnapshot } from "@/test/trajectory"
import { WatchdogPage } from "./watchdog-page"

afterEach(() => {
  forgetHosts()
  useSettingsStore.getState().setHostFilter("")
})

it("shows the selected host's setting and explains an absent session", async () => {
  stubHosts({
    local: {
      "/v1/watchdog": {
        enabled: false,
        state: "disabled",
        model: null,
        effort: null,
        session_id: null,
        open_incidents: 0,
      },
      "/v1/watchdog/incidents": { incidents: [] },
      "/v1/watchdog/notes": { body: "", updated_at: "", updated_by: "" },
      "/v1/watchdog/mutes": { mutes: [] },
      "/v1/models": [],
      "/v1/acp-agents": [],
    },
  })
  renderScreen(<WatchdogPage />)
  expect(await screen.findByText("disabled")).toBeTruthy()
  expect(screen.getByText(/no.*session/i)).toBeTruthy()
})

it("follows a renewed session while its console is open", async () => {
  const setting = {
    enabled: true,
    state: "running",
    model: "codex:test",
    effort: "high",
    session_id: "old",
    open_incidents: 0,
  }
  stubHosts({
    local: {
      "/v1/watchdog": setting,
      "/v1/watchdog/incidents": { incidents: [] },
      "/v1/watchdog/notes": { body: "", updated_at: "", updated_by: "" },
      "/v1/watchdog/mutes": { mutes: [] },
      "/v1/models": [],
      "/v1/acp-agents": [],
    },
  })
  const { queryClient, location } = renderScreen(<WatchdogPage />, {
    route: "/watchdog?session=old&tab=terminal",
  })
  expect(await screen.findByRole("link", { name: "Open session" })).toBeTruthy()
  act(() =>
    queryClient.setQueryData(qk.watchdog.setting("local"), { ...setting, session_id: "new" }),
  )
  await waitFor(() => expect(location.url).toContain("session=new"))
})

it("updates notes when another client changes them", async () => {
  stubHosts({
    local: {
      "/v1/watchdog": { enabled: false, state: "disabled", open_incidents: 0 },
      "/v1/watchdog/incidents": { incidents: [] },
      "/v1/watchdog/notes": { body: "first", updated_at: "", updated_by: "" },
      "/v1/watchdog/mutes": { mutes: [] },
      "/v1/models": [],
      "/v1/acp-agents": [],
    },
  })
  const { queryClient } = renderScreen(<WatchdogPage />)
  const editor = (await screen.findByRole("textbox", {
    name: "Watchdog notes",
  })) as HTMLTextAreaElement
  expect(editor.value).toBe("first")
  act(() =>
    queryClient.setQueryData(qk.watchdog.notes("local"), {
      body: "second",
      updated_at: "",
      updated_by: "",
    }),
  )
  await waitFor(() => expect(editor.value).toBe("second"))
})

it("saves notes and clears a mute on the selected daemon", async () => {
  const seen = stubHosts({
    local: {
      "/v1/watchdog": { enabled: false, state: "disabled", open_incidents: 0 },
      "/v1/watchdog/incidents": { incidents: [] },
      "/v1/watchdog/notes": { body: "first", updated_at: "", updated_by: "" },
      "/v1/watchdog/mutes": {
        mutes: [{ id: "mute-1", location: "worker", reason: "noise", created_at: "" }],
      },
      "/v1/watchdog/mutes/mute-1": {},
      "/v1/models": [],
      "/v1/acp-agents": [],
    },
  })
  renderScreen(<WatchdogPage />)
  fireEvent.change(await screen.findByRole("textbox", { name: "Watchdog notes" }), {
    target: { value: "new note" },
  })
  fireEvent.click(screen.getByRole("button", { name: "Save notes" }))
  fireEvent.click(await screen.findByRole("button", { name: "Clear" }))
  await waitFor(() =>
    expect(
      seen.some(
        (r) =>
          r.method === "PUT" &&
          r.url.pathname === "/v1/watchdog/notes" &&
          JSON.parse(r.body).body === "new note",
      ),
    ).toBe(true),
  )
  await waitFor(() =>
    expect(
      seen.some((r) => r.method === "DELETE" && r.url.pathname === "/v1/watchdog/mutes/mute-1"),
    ).toBe(true),
  )
})

it("shows incident facts, evidence, and recorded actions", async () => {
  const incident = {
    id: "incident-1",
    state: "with_user",
    kind: "fetch_failed",
    subject: "repo",
    count: 3,
    disposition: "waiting",
    evidence: "failure evidence",
    deadline_at: "",
    first_seen_at: "",
    fold_key: "",
    last_seen_at: "",
  }
  stubHosts({
    local: {
      "/v1/watchdog": { enabled: false, state: "disabled", open_incidents: 1 },
      "/v1/watchdog/incidents": { incidents: [incident] },
      "/v1/watchdog/incidents/incident-1": {
        ...incident,
        actions: [
          {
            id: "action-1",
            action: "answer",
            outcome: "done",
            reason: "resolved",
            arguments: "the answer",
            subject: "repo",
            at: "",
          },
        ],
      },
      "/v1/watchdog/notes": { body: "", updated_at: "", updated_by: "" },
      "/v1/watchdog/mutes": { mutes: [] },
      "/v1/models": [],
      "/v1/acp-agents": [],
    },
  })
  renderScreen(<WatchdogPage />)
  const row = await screen.findByRole("button", {
    name: /with_user.*fetch_failed.*repo.*3.*waiting/,
  })
  fireEvent.click(row)
  expect(screen.getByText(/failure evidence/)).toBeTruthy()
  expect(await screen.findByText(/answer.*done.*resolved/)).toBeTruthy()
  expect(screen.getByText(/the answer/)).toBeTruthy()
})

it("sends a switch change to the selected host", async () => {
  const setting = { enabled: false, state: "disabled", open_incidents: 0 }
  const seen = stubHosts({
    box: {
      "/v1/watchdog": setting,
      "/v1/watchdog/incidents": { incidents: [] },
      "/v1/watchdog/notes": { body: "", updated_at: "", updated_by: "" },
      "/v1/watchdog/mutes": { mutes: [] },
      "/v1/models": [],
      "/v1/acp-agents": [],
    },
  })
  useSettingsStore.getState().setHostFilter("box")
  renderScreen(<WatchdogPage />)
  fireEvent.click(await screen.findByRole("switch", { name: "Enable watchdog" }))
  await waitFor(() =>
    expect(
      seen.some(
        (r) =>
          r.origin === "http://box.test:7676" &&
          r.method === "PUT" &&
          r.url.pathname === "/v1/watchdog" &&
          JSON.parse(r.body).enabled === true,
      ),
    ).toBe(true),
  )
  useSettingsStore.getState().setHostFilter("")
})

it("opens the mocked watchdog session and sends a message to it", async () => {
  stubEventSource()
  const id = "watchdog-session"
  const seen = stubHosts({
    local: {
      "/v1/watchdog": {
        enabled: true,
        state: "running",
        model: "codex:test",
        session_id: id,
        open_incidents: 0,
      },
      "/v1/watchdog/incidents": { incidents: [] },
      "/v1/watchdog/notes": { body: "", updated_at: "", updated_by: "" },
      "/v1/watchdog/mutes": { mutes: [] },
      "/v1/models": [],
      "/v1/acp-agents": [],
      [`/v1/sessions/${id}`]: aSession({
        id,
        seat: null,
        goal_id: null,
        task_id: null,
        status: "idle",
      }),
      [`/v1/sessions/${id}/questions`]: [],
      [`/v1/sessions/${id}/console/input`]: {},
    },
  })
  renderScreen(
    <>
      <WatchdogPage />
      <DetailPanels />
    </>,
    { route: "/watchdog" },
  )
  fireEvent.click(await screen.findByRole("link", { name: "Open session" }))
  await waitFor(() =>
    expect(
      FakeEventSource.instances.some((source) =>
        source.url.includes(`/sessions/${id}/trajectory/stream`),
      ),
    ).toBe(true),
  )
  const source = FakeEventSource.instances.find((entry) =>
    entry.url.includes(`/sessions/${id}/trajectory/stream`),
  )
  if (!source) throw new Error("Watchdog console stream did not open")
  act(() => {
    source.succeed()
    source.emit("snapshot", aSnapshot([]))
  })
  const input = await screen.findByRole("textbox", { name: "Message the agent" })
  fireEvent.change(input, { target: { value: "Hello watchdog" } })
  fireEvent.keyDown(input, { key: "Enter", code: "Enter" })
  await waitFor(() =>
    expect(
      seen.some(
        (r) =>
          r.method === "POST" &&
          r.url.pathname === `/v1/sessions/${id}/console/input` &&
          JSON.parse(r.body).text === "Hello watchdog",
      ),
    ).toBe(true),
  )
})

it("sends only the changed effort from the host model picker", async () => {
  const setting = {
    enabled: true,
    state: "running",
    model: "claude-agent-acp:claude-sonnet-5",
    effort: "high",
    open_incidents: 0,
  }
  const seen = stubHosts({
    local: {
      "/v1/watchdog": setting,
      "/v1/watchdog/incidents": { incidents: [] },
      "/v1/watchdog/notes": { body: "", updated_at: "", updated_by: "" },
      "/v1/watchdog/mutes": { mutes: [] },
      "/v1/models": CATALOG,
      "/v1/acp-agents": [],
    },
  })
  renderScreen(<WatchdogPage />)
  const user = userEvent.setup({ delay: null })
  await user.click(await screen.findByRole("button", { name: "Watchdog model" }))
  await user.click(await screen.findByRole("option", { name: /^medium/ }))
  await waitFor(() =>
    expect(
      seen.some(
        (r) =>
          r.method === "PUT" &&
          r.url.pathname === "/v1/watchdog" &&
          r.body === '{"effort":"medium"}',
      ),
    ).toBe(true),
  )
})

it("shows the held wait and sends only its change", async () => {
  const seen = stubHosts({
    local: {
      "/v1/watchdog": {
        enabled: true,
        state: "running",
        model: "codex:test",
        effort: null,
        held_wait_secs: 600,
        open_incidents: 0,
      },
      "/v1/watchdog/incidents": { incidents: [] },
      "/v1/watchdog/notes": { body: "", updated_at: "", updated_by: "" },
      "/v1/watchdog/mutes": { mutes: [] },
      "/v1/models": [],
      "/v1/acp-agents": [],
    },
  })
  renderScreen(<WatchdogPage />)
  const input = await screen.findByRole("spinbutton", { name: "Held wait in seconds" })
  expect((input as HTMLInputElement).value).toBe("600")
  fireEvent.blur(input)
  fireEvent.change(input, { target: { value: "900" } })
  fireEvent.keyDown(input, { key: "Enter", code: "Enter" })
  await waitFor(() =>
    expect(
      seen.some(
        (r) =>
          r.method === "PUT" &&
          r.url.pathname === "/v1/watchdog" &&
          r.body === '{"held_wait_secs":900}',
      ),
    ).toBe(true),
  )
  expect(seen.filter((r) => r.method === "PUT")).toHaveLength(1)
})

it("reports when no incidents exist", async () => {
  stubHosts({
    local: {
      "/v1/watchdog": { enabled: false, state: "disabled", open_incidents: 0 },
      "/v1/watchdog/incidents": { incidents: [] },
      "/v1/watchdog/mutes": { mutes: [] },
    },
  })
  renderScreen(<WatchdogPage />)
  expect(await screen.findByText("No incidents.")).toBeTruthy()
})

it("reports when no mutes exist", async () => {
  stubHosts({
    local: {
      "/v1/watchdog": { enabled: false, state: "disabled", open_incidents: 0 },
      "/v1/watchdog/incidents": { incidents: [] },
      "/v1/watchdog/mutes": { mutes: [] },
    },
  })
  renderScreen(<WatchdogPage />)
  expect(await screen.findByText("No mutes.")).toBeTruthy()
})

it("shows loading while an incident's details are requested", async () => {
  stubHosts({
    local: {
      "/v1/watchdog": { enabled: false, state: "disabled", open_incidents: 1 },
      "/v1/watchdog/incidents": {
        incidents: [
          {
            id: "incident",
            state: "open",
            kind: "failure",
            subject: "repo",
            count: 1,
            evidence: "evidence",
          },
        ],
      },
    },
  })
  renderScreen(<WatchdogPage />)
  fireEvent.click(await screen.findByRole("button", { name: /open.*failure/ }))
  expect(screen.getByLabelText("Loading incident details")).toBeTruthy()
})

it("shows the error when incident details cannot be loaded", async () => {
  stubHosts({
    local: {
      "/v1/watchdog": { enabled: false, state: "disabled", open_incidents: 1 },
      "/v1/watchdog/incidents": {
        incidents: [
          {
            id: "incident",
            state: "open",
            kind: "failure",
            subject: "repo",
            count: 1,
            evidence: "evidence",
          },
        ],
      },
      "/v1/watchdog/incidents/incident": () => errorResponse(404, "not_found", "Incident is gone"),
    },
  })
  renderScreen(<WatchdogPage />)
  fireEvent.click(await screen.findByRole("button", { name: /open.*failure/ }))
  expect(await screen.findByText(/Could not load incident details: Incident is gone/)).toBeTruthy()
})

it("closes the watchdog console when the user selects another host", async () => {
  stubEventSource()
  const id = "watchdog-local"
  const answers = {
    "/v1/watchdog/incidents": { incidents: [] },
    "/v1/watchdog/notes": { body: "", updated_at: "", updated_by: "" },
    "/v1/watchdog/mutes": { mutes: [] },
    "/v1/models": [],
    "/v1/acp-agents": [],
  }
  stubHosts({
    local: {
      ...answers,
      "/v1/watchdog": {
        enabled: true,
        state: "running",
        model: "codex:test",
        session_id: id,
        open_incidents: 0,
      },
      [`/v1/sessions/${id}`]: aSession({ id, goal_id: null, task_id: null, status: "idle" }),
      [`/v1/sessions/${id}/questions`]: [],
    },
    box: {
      ...answers,
      "/v1/watchdog": { enabled: false, state: "disabled", session_id: null, open_incidents: 0 },
    },
  })
  const user = userEvent.setup({ delay: null })
  const { location } = renderScreen(
    <>
      <HostPicker />
      <WatchdogPage />
      <DetailPanels />
    </>,
    { route: "/watchdog" },
  )
  await user.click(await screen.findByRole("link", { name: "Open session" }))
  await screen.findByRole("textbox", { name: "Message the agent" })
  await user.click(screen.getByRole("button", { name: "Host" }))
  await user.click(await screen.findByRole("menuitemradio", { name: /box/ }))
  expect(await screen.findByText("Watchdog on box")).toBeTruthy()
  await waitFor(() =>
    expect(screen.queryByRole("textbox", { name: "Message the agent" })).toBeNull(),
  )
  expect(location.url).not.toContain("session=")
})

it("keeps an unrelated session panel when the user selects another host", async () => {
  stubEventSource()
  const answers = {
    "/v1/watchdog/incidents": { incidents: [] },
    "/v1/watchdog/notes": { body: "", updated_at: "", updated_by: "" },
    "/v1/watchdog/mutes": { mutes: [] },
    "/v1/models": [],
    "/v1/acp-agents": [],
  }
  stubHosts({
    local: {
      ...answers,
      "/v1/watchdog": {
        enabled: true,
        state: "running",
        session_id: "watchdog-local",
        open_incidents: 0,
      },
      "/v1/sessions/other": aSession({ id: "other", goal_id: null, task_id: null, status: "idle" }),
      "/v1/sessions/other/questions": [],
    },
    box: { ...answers, "/v1/watchdog": { enabled: false, state: "disabled", open_incidents: 0 } },
  })
  const user = userEvent.setup({ delay: null })
  const { location } = renderScreen(
    <>
      <HostPicker />
      <WatchdogPage />
      <DetailPanels />
    </>,
    { route: "/watchdog?session=other" },
  )
  await screen.findByRole("textbox", { name: "Message the agent" })
  await screen.findByText("Watchdog on local")
  await user.click(screen.getByRole("button", { name: "Host" }))
  await user.click(await screen.findByRole("menuitemradio", { name: /box/ }))
  await screen.findByText("Watchdog on box")
  expect(screen.getByRole("textbox", { name: "Message the agent" })).toBeTruthy()
  expect(location.url).toContain("session=other")
})

it("closes a reloaded watchdog console when the host changes before settings load", async () => {
  stubEventSource()
  const id = "watchdog-local"
  stubHosts({
    local: {
      [`/v1/sessions/${id}`]: aSession({ id, goal_id: null, task_id: null, status: "idle" }),
      [`/v1/sessions/${id}/questions`]: [],
    },
    box: {
      "/v1/watchdog": { enabled: false, state: "disabled", open_incidents: 0 },
      "/v1/watchdog/incidents": { incidents: [] },
      "/v1/watchdog/notes": { body: "", updated_at: "", updated_by: "" },
      "/v1/watchdog/mutes": { mutes: [] },
      "/v1/models": [],
      "/v1/acp-agents": [],
    },
  })
  const user = userEvent.setup({ delay: null })
  const { location } = renderScreen(
    <>
      <HostPicker />
      <WatchdogPage />
      <DetailPanels />
    </>,
    { route: `/watchdog?session=${id}&tab=terminal` },
  )
  await screen.findByRole("textbox", { name: "Message the agent" })
  await user.click(await screen.findByRole("button", { name: "Host" }))
  await user.click(await screen.findByRole("menuitemradio", { name: /box/ }))
  await screen.findByText("Watchdog on box")
  await waitFor(() =>
    expect(screen.queryByRole("textbox", { name: "Message the agent" })).toBeNull(),
  )
  expect(location.url).not.toContain("session=")
})

it("requests closed incidents and opens a linked incident on the same host", async () => {
  const incident = {
    id: "incident-linked",
    state: "closed",
    kind: "fetch_failed",
    subject: "repo",
    count: 1,
    disposition: "done",
    evidence: "linked evidence",
    deadline_at: "",
    first_seen_at: new Date(Date.now() - 5400000).toISOString(),
    fold_key: "",
    last_seen_at: "",
  }
  const seen = stubHosts({
    local: {
      "/v1/watchdog": { enabled: false, state: "disabled", open_incidents: 0 },
      "/v1/watchdog/incidents": (url: URL) =>
        jsonResponse({ incidents: url.searchParams.get("state") === "all" ? [incident] : [] }),
      "/v1/watchdog/incidents/incident-linked": { incident, actions: [] },
      "/v1/watchdog/notes": { body: "", updated_at: "", updated_by: "" },
      "/v1/watchdog/mutes": { mutes: [] },
      "/v1/models": [],
      "/v1/acp-agents": [],
    },
  })
  renderScreen(
    <>
      <Link to="/watchdog?incident=incident-linked&host=local">Incident link</Link>
      <WatchdogPage />
    </>,
    { route: "/watchdog" },
  )
  await screen.findByText("No incidents.")
  fireEvent.click(screen.getByRole("button", { name: "Show closed" }))
  const row = await screen.findByRole("button", { name: /incident-linked/ })
  expect(row.textContent).toContain("1h")
  expect(seen.some((r) => r.url.searchParams.get("state") === "all")).toBe(true)
  fireEvent.click(screen.getByRole("link", { name: "Incident link" }))
  expect(await screen.findByText(/linked evidence/)).toBeTruthy()
})

it("keeps edits made while notes are saving", async () => {
  stubHosts({
    local: {
      "/v1/watchdog": { enabled: false, state: "disabled", open_incidents: 0 },
      "/v1/watchdog/incidents": { incidents: [] },
      "/v1/watchdog/notes": { body: "original", updated_at: "", updated_by: "" },
      "/v1/watchdog/mutes": { mutes: [] },
      "/v1/models": [],
      "/v1/acp-agents": [],
    },
  })
  const fallback = daemonFetch.getMockImplementation()
  let finish: ((response: Response) => void) | undefined
  daemonFetch.mockImplementation((input) => {
    const request = input instanceof Request ? input : new Request(input)
    if (request.method === "PUT" && new URL(request.url).pathname === "/v1/watchdog/notes") {
      return new Promise<Response>((resolve) => {
        finish = resolve
      })
    }
    if (!fallback) throw new Error("Missing daemon stub")
    return fallback(input)
  })
  renderScreen(<WatchdogPage />)
  const editor = (await screen.findByRole("textbox", {
    name: "Watchdog notes",
  })) as HTMLTextAreaElement
  fireEvent.change(editor, { target: { value: "first" } })
  fireEvent.click(screen.getByRole("button", { name: "Save notes" }))
  await waitFor(() => expect(finish).toBeDefined())
  fireEvent.change(editor, { target: { value: "second" } })
  await act(async () => finish?.(jsonResponse({ body: "first", updated_at: "", updated_by: "" })))
  expect(editor.value).toBe("second")
})

it("clears a named effort by sending null for auto", async () => {
  const setting = {
    enabled: true,
    state: "running",
    model: "claude-agent-acp:claude-sonnet-5",
    effort: "medium",
    open_incidents: 0,
  }
  const seen = stubHosts({
    local: {
      "/v1/watchdog": setting,
      "/v1/watchdog/incidents": { incidents: [] },
      "/v1/watchdog/notes": { body: "", updated_at: "", updated_by: "" },
      "/v1/watchdog/mutes": { mutes: [] },
      "/v1/models": CATALOG,
      "/v1/acp-agents": [],
    },
  })
  renderScreen(<WatchdogPage />)
  const user = userEvent.setup({ delay: null })
  await user.click(await screen.findByRole("button", { name: "Watchdog model" }))
  await user.click(await screen.findByRole("option", { name: /^auto/ }))
  await waitFor(() =>
    expect(
      seen.some(
        (r) =>
          r.method === "PUT" && r.url.pathname === "/v1/watchdog" && r.body === '{"effort":null}',
      ),
    ).toBe(true),
  )
})

it("puts the old values back and shows the daemon's message on a refusal", async () => {
  const error = vi.spyOn(toast, "error").mockImplementation(() => "")
  stubHosts({
    local: {
      "/v1/watchdog": (_url: URL, request: Request) =>
        request.method === "PUT"
          ? errorResponse(422, "watchdog_model_required", "Select a watchdog model first.")
          : jsonResponse({ enabled: false, state: "off", model: null, open_incidents: 0 }),
      "/v1/watchdog/incidents": { incidents: [] },
      "/v1/watchdog/notes": { body: "", updated_at: "", updated_by: "" },
      "/v1/watchdog/mutes": { mutes: [] },
      "/v1/models": [],
      "/v1/acp-agents": [],
    },
  })
  renderScreen(<WatchdogPage />)
  const toggle = await screen.findByRole("switch", { name: "Enable watchdog" })
  fireEvent.click(toggle)
  await waitFor(() => expect(error).toHaveBeenCalled())
  expect(JSON.stringify(error.mock.calls[0])).toContain("Select a watchdog model first.")
  expect(toggle.getAttribute("aria-checked")).toBe("false")
})

it("puts the old held wait back and shows the daemon's message on a refusal", async () => {
  const error = vi.spyOn(toast, "error").mockImplementation(() => "")
  stubHosts({
    local: {
      "/v1/watchdog": (_url: URL, request: Request) =>
        request.method === "PUT"
          ? errorResponse(
              422,
              "watchdog_held_wait_invalid",
              "Set the held wait from 60 to 86400 seconds.",
            )
          : jsonResponse({
              enabled: false,
              state: "off",
              model: null,
              held_wait_secs: 600,
              open_incidents: 0,
            }),
      "/v1/watchdog/incidents": { incidents: [] },
      "/v1/watchdog/notes": { body: "", updated_at: "", updated_by: "" },
      "/v1/watchdog/mutes": { mutes: [] },
      "/v1/models": [],
      "/v1/acp-agents": [],
    },
  })
  renderScreen(<WatchdogPage />)
  const input = await screen.findByRole("spinbutton", { name: "Held wait in seconds" })
  fireEvent.change(input, { target: { value: "30" } })
  fireEvent.keyDown(input, { key: "Enter", code: "Enter" })
  await waitFor(() => expect(error).toHaveBeenCalled())
  expect(JSON.stringify(error.mock.calls[0])).toContain(
    "Set the held wait from 60 to 86400 seconds.",
  )
  await waitFor(() => expect((input as HTMLInputElement).value).toBe("600"))
})
