// @vitest-environment jsdom
import { fireEvent, screen, waitFor } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { expect, it, vi } from "vitest"

import { qk } from "@/api"
import { aForge, aRepository, aWorkflow } from "@/test/fixtures"
import { daemonFetch, jsonResponse, renderScreen } from "@/test/harness"
import { RepositoryFormDialog } from "./repository-form-dialog"

/** Routes `GET /v1/workflows` and `POST /v1/forge/detect` the same way every
 * create-form test needs them, plus whatever `extra` wants. */
function stubDaemon(
  detected: unknown,
  extra?: (
    pathname: string,
    request: Request,
  ) => Response | Promise<Response | undefined> | undefined,
  catalog: string[] = ["build-test"],
) {
  daemonFetch.mockImplementation(async (input: Request | string | URL, init?: RequestInit) => {
    const request = input instanceof Request ? input : new Request(String(input), init)
    const { pathname } = new URL(request.url)
    if (pathname === "/v1/workflows") {
      return jsonResponse(catalog.map((name) => aWorkflow({ name })))
    }
    if (pathname === "/v1/forge/detect" && request.method === "POST") return jsonResponse(detected)
    const extraResponse = await extra?.(pathname, request)
    if (extraResponse) return extraResponse
    return new Response("not found", { status: 404 })
  })
}

/** The label a select shows, without the arrow of its trigger. */
function shown(select: HTMLElement): string | null | undefined {
  return select.querySelector('[data-slot="select-value"]')?.textContent
}

/** Registering with no workflow picked is refused before it reaches the daemon. */
it("refuses to register without a workflow picked", async () => {
  const user = userEvent.setup({ delay: null })
  const post = vi.fn(async () => new Response("not found", { status: 404 }))
  stubDaemon(null, (pathname, request) => {
    if (pathname === "/v1/repositories" && request.method === "POST") return post()
    return undefined
  })
  renderScreen(<RepositoryFormDialog open onOpenChange={vi.fn()} repository={null} />)

  await user.type(await screen.findByLabelText("Path"), "/home/me/dev/widgets")
  await user.click(screen.getByRole("button", { name: /register/i }))

  expect(await screen.findByText("Pick a workflow.")).toBeDefined()
  expect(post).not.toHaveBeenCalled()
})

/** The create form probes `POST /v1/forge/detect` once the path loses focus. */
it("shows the forge switch, off, once a path with a forge is entered", async () => {
  const user = userEvent.setup({ delay: null })
  stubDaemon({
    kind: "github",
    host: "github.com",
    owner: "acme",
    name: "widgets",
    remote: "origin",
  })
  renderScreen(<RepositoryFormDialog open onOpenChange={vi.fn()} repository={null} />)

  await user.type(await screen.findByLabelText("Path"), "/home/me/dev/widgets")
  await user.tab()

  const switchControl = await screen.findByRole("switch", { name: "GitHub integration" })
  expect(switchControl.getAttribute("aria-checked")).toBe("false")
  expect(screen.getByTestId("forge-remote").textContent).toContain("github.com/acme/widgets")
})

/** A checkout with no forge remote Ariadne supports shows no switch at all. */
it("shows no forge switch for a path with no forge", async () => {
  const user = userEvent.setup({ delay: null })
  stubDaemon(null)
  renderScreen(<RepositoryFormDialog open onOpenChange={vi.fn()} repository={null} />)

  await user.type(await screen.findByLabelText("Path"), "/home/me/dev/widgets")
  await user.tab()

  await screen.findByLabelText("Base branch") // Something settled before asserting an absence.
  expect(screen.queryByRole("switch", { name: /integration/i })).toBeNull()
})

/** Turning the detected switch on sends `forge: {enabled: true}` on register. */
it("sends forge enabled in the create request once the switch is turned on", async () => {
  const user = userEvent.setup({ delay: null })
  const post = vi.fn(async () =>
    jsonResponse(aRepository({ forge: aForge({ enabled: true }) }), 201),
  )
  let sentBody: unknown
  stubDaemon(
    { kind: "github", host: "github.com", owner: "acme", name: "widgets", remote: "origin" },
    async (pathname, request) => {
      if (pathname === "/v1/repositories" && request.method === "POST") {
        sentBody = await request.clone().json()
        return post()
      }
      return undefined
    },
  )
  renderScreen(<RepositoryFormDialog open onOpenChange={vi.fn()} repository={null} />)

  await user.type(await screen.findByLabelText("Path"), "/home/me/dev/widgets")
  await user.tab()
  await user.click(await screen.findByRole("switch", { name: "GitHub integration" }))
  await user.click(screen.getByLabelText("Default workflow"))
  await user.click(await screen.findByRole("option", { name: "build-test" }))
  await user.click(screen.getByRole("button", { name: /register/i }))

  expect(post).toHaveBeenCalled()
  expect(sentBody).toMatchObject({ forge: { enabled: true } })
})

/**
 * A re-probed path answers differently than the one the switch was turned
 * on for, so the stale "on" must not survive it — neither the switch itself,
 * which this path no longer has one for.
 */
it("resets the switch once a re-probed path has no forge", async () => {
  const user = userEvent.setup({ delay: null })
  const detected = {
    kind: "github",
    host: "github.com",
    owner: "acme",
    name: "widgets",
    remote: "origin",
  }
  daemonFetch.mockImplementation(async (input: Request | string | URL, init?: RequestInit) => {
    const request = input instanceof Request ? input : new Request(String(input), init)
    const { pathname } = new URL(request.url)
    if (pathname === "/v1/workflows") return jsonResponse([aWorkflow({ name: "build-test" })])
    if (pathname === "/v1/forge/detect" && request.method === "POST") {
      const body = (await request.clone().json()) as { path: string }
      return jsonResponse(body.path === "/home/me/dev/widgets" ? detected : null)
    }
    return new Response("not found", { status: 404 })
  })
  renderScreen(<RepositoryFormDialog open onOpenChange={vi.fn()} repository={null} />)

  const pathInput = await screen.findByLabelText("Path")
  await user.type(pathInput, "/home/me/dev/widgets")
  await user.tab()
  const forgeSwitch = await screen.findByRole("switch", { name: "GitHub integration" })
  await user.click(forgeSwitch)
  expect(forgeSwitch.getAttribute("aria-checked")).toBe("true")

  await user.clear(pathInput)
  await user.type(pathInput, "/home/me/dev/other")
  await user.tab()

  await waitFor(() => expect(screen.queryByRole("switch", { name: /integration/i })).toBeNull())
})

/**
 * A path that turns relative after a forge was detected and switched on
 * answers no detection at all — the probe never asks the daemon about a
 * path that cannot be a checkout — so the stale switch must still clear.
 */
it("resets the switch once the path turns relative after a forge was detected", async () => {
  const user = userEvent.setup({ delay: null })
  stubDaemon({
    kind: "github",
    host: "github.com",
    owner: "acme",
    name: "widgets",
    remote: "origin",
  })
  renderScreen(<RepositoryFormDialog open onOpenChange={vi.fn()} repository={null} />)

  const pathInput = await screen.findByLabelText("Path")
  await user.type(pathInput, "/home/me/dev/widgets")
  await user.tab()
  const forgeSwitch = await screen.findByRole("switch", { name: "GitHub integration" })
  await user.click(forgeSwitch)

  await user.clear(pathInput)
  await user.type(pathInput, "relative/dir")
  await user.tab()

  await waitFor(() => expect(screen.queryByRole("switch", { name: /integration/i })).toBeNull())
})

/**
 * Clicking the switch blurs the path field first, since it still holds
 * focus from typing — a second probe of the same, unchanged path, right as
 * the click turns the switch on. That redundant answer must not undo it.
 */
it("keeps the switch on through a redundant probe of the same path, and sends it enabled", async () => {
  const user = userEvent.setup({ delay: null })
  let detectCalls = 0
  const post = vi.fn(async () =>
    jsonResponse(aRepository({ forge: aForge({ enabled: true }) }), 201),
  )
  let sentBody: unknown
  daemonFetch.mockImplementation(async (input: Request | string | URL, init?: RequestInit) => {
    const request = input instanceof Request ? input : new Request(String(input), init)
    const { pathname } = new URL(request.url)
    if (pathname === "/v1/workflows") return jsonResponse([aWorkflow({ name: "build-test" })])
    if (pathname === "/v1/forge/detect" && request.method === "POST") {
      detectCalls += 1
      return jsonResponse({
        kind: "github",
        host: "github.com",
        owner: "acme",
        name: "widgets",
        remote: "origin",
      })
    }
    if (pathname === "/v1/repositories" && request.method === "POST") {
      sentBody = await request.clone().json()
      return post()
    }
    return new Response("not found", { status: 404 })
  })
  renderScreen(<RepositoryFormDialog open onOpenChange={vi.fn()} repository={null} />)

  const pathInput = await screen.findByLabelText("Path")
  await user.type(pathInput, "/home/me/dev/widgets")
  await user.tab()
  const forgeSwitch = await screen.findByRole("switch", { name: "GitHub integration" })
  expect(detectCalls).toBe(1)

  await user.click(pathInput) // focus back on the path field, nothing typed
  await user.click(forgeSwitch) // its own mousedown blurs the field first
  await waitFor(() => expect(detectCalls).toBe(2))
  expect(forgeSwitch.getAttribute("aria-checked")).toBe("true")

  await user.click(screen.getByLabelText("Default workflow"))
  await user.click(await screen.findByRole("option", { name: "build-test" }))
  await user.click(screen.getByRole("button", { name: /register/i }))

  expect(post).toHaveBeenCalled()
  expect(sentBody).toMatchObject({ forge: { enabled: true } })
})

/**
 * Changing the path after enabling its detected forge, then registering
 * before the next probe (the blur fires) returns, must not carry the
 * previous path's choice along: neither enabling a different forge the user
 * never chose, nor failing to register over a stale selection.
 */
it("drops the stale forge choice from a changed path submitted before its next probe returns", async () => {
  const user = userEvent.setup({ delay: null })
  const post = vi.fn(async () => jsonResponse(aRepository({ forge: null }), 201))
  let sentBody: unknown
  let detectCalls = 0
  let resolveSecondDetect: (() => void) | undefined
  daemonFetch.mockImplementation(async (input: Request | string | URL, init?: RequestInit) => {
    const request = input instanceof Request ? input : new Request(String(input), init)
    const { pathname } = new URL(request.url)
    if (pathname === "/v1/workflows") return jsonResponse([aWorkflow({ name: "build-test" })])
    if (pathname === "/v1/forge/detect" && request.method === "POST") {
      detectCalls += 1
      if (detectCalls === 1) {
        return jsonResponse({
          kind: "github",
          host: "github.com",
          owner: "acme",
          name: "widgets",
          remote: "origin",
        })
      }
      return new Promise<Response>((resolve) => {
        resolveSecondDetect = () => resolve(jsonResponse(null))
      })
    }
    if (pathname === "/v1/repositories" && request.method === "POST") {
      sentBody = await request.clone().json()
      return post()
    }
    return new Response("not found", { status: 404 })
  })
  renderScreen(<RepositoryFormDialog open onOpenChange={vi.fn()} repository={null} />)

  const pathInput = await screen.findByLabelText("Path")
  await user.type(pathInput, "/home/me/dev/widgets")
  await user.tab()
  const forgeSwitch = await screen.findByRole("switch", { name: "GitHub integration" })
  await user.click(forgeSwitch)
  expect(forgeSwitch.getAttribute("aria-checked")).toBe("true")

  await user.type(pathInput, "2") // the switch's choice no longer describes this path
  expect(screen.queryByRole("switch", { name: /integration/i })).toBeNull()
  await user.tab() // starts the next probe, left unresolved
  await waitFor(() => expect(detectCalls).toBe(2))

  await user.click(screen.getByLabelText("Default workflow"))
  await user.click(await screen.findByRole("option", { name: "build-test" }))
  await user.click(screen.getByRole("button", { name: /register/i }))

  expect(post).toHaveBeenCalled()
  expect(sentBody).not.toHaveProperty("forge")
  resolveSecondDetect?.()
})

/** An enabled integration shows the webhook switch and the interval, and a save sends what moved. */
it("shows the webhook switch and interval of an enabled integration, and sends what changed", async () => {
  const user = userEvent.setup({ delay: null })
  const repository = aRepository({
    id: "repo-1",
    default_workflow: "build-test",
    forge: aForge({ enabled: true }),
  })
  let sentBody: unknown
  stubDaemon(null, async (pathname, request) => {
    if (pathname === "/v1/repositories/repo-1" && request.method === "PUT") {
      sentBody = await request.clone().json()
      return jsonResponse(repository)
    }
    return undefined
  })
  renderScreen(<RepositoryFormDialog open onOpenChange={vi.fn()} repository={repository} />)

  const webhook = await screen.findByRole("switch", { name: "Webhook" })
  expect(webhook.getAttribute("aria-checked")).toBe("true")
  await user.click(webhook)
  await user.type(screen.getByLabelText("Poll interval (minutes)"), "15")
  await user.click(screen.getByRole("button", { name: /save/i }))

  await waitFor(() =>
    expect(sentBody).toMatchObject({
      forge: { webhook: false, poll_interval_minutes: 15 },
    }),
  )
  expect((sentBody as { forge: object }).forge).not.toHaveProperty("enabled")
})

it("refuses an interval outside 1 to 60", async () => {
  const user = userEvent.setup({ delay: null })
  const enabled = aRepository({
    id: "repo-1",
    forge: aForge({ enabled: true }),
  })
  stubDaemon(null)
  renderScreen(<RepositoryFormDialog open onOpenChange={vi.fn()} repository={enabled} />)
  await user.type(await screen.findByLabelText("Poll interval (minutes)"), "61")
  await user.click(screen.getByRole("button", { name: /save/i }))
  expect(
    await screen.findByText("Enter whole minutes from 1 to 60, or leave it empty."),
  ).toBeDefined()
})

it("shows no webhook fields for a disabled integration", async () => {
  stubDaemon(null)
  renderScreen(
    <RepositoryFormDialog
      open
      onOpenChange={vi.fn()}
      repository={aRepository({
        id: "repo-2",
        forge: aForge({ enabled: false }),
      })}
    />,
  )
  await screen.findByRole("switch", { name: "GitHub integration" })
  expect(screen.queryByRole("switch", { name: "Webhook" })).toBeNull()
})

it("reads and changes repository auto-merge", async () => {
  const user = userEvent.setup({ delay: null })
  let sentBody: unknown
  stubDaemon(null, async (pathname, request) => {
    if (pathname.startsWith("/v1/repositories/") && request.method === "PUT") {
      sentBody = await request.json()
      return jsonResponse(aRepository({ auto_merge: true }))
    }
    return undefined
  })
  renderScreen(<RepositoryFormDialog open onOpenChange={vi.fn()} repository={aRepository()} />)
  const toggle = await screen.findByRole("switch", { name: "GitHub auto-merge" })
  expect(toggle.getAttribute("aria-checked")).toBe("false")
  await user.click(toggle)
  await user.click(screen.getByRole("button", { name: /save/i }))
  await waitFor(() => expect(sentBody).toMatchObject({ auto_merge: true }))
})

it("sends the landing and the specification tool", async () => {
  const user = userEvent.setup({ delay: null })
  let sentBody: unknown
  stubDaemon(null, async (pathname, request) => {
    if (pathname.startsWith("/v1/repositories/") && request.method === "PUT") {
      sentBody = await request.json()
      return jsonResponse(aRepository({ landing: "pr" }))
    }
    return undefined
  })
  renderScreen(<RepositoryFormDialog open onOpenChange={vi.fn()} repository={aRepository()} />)

  const landing = await screen.findByRole("combobox", { name: "Landing" })
  expect(shown(landing)).toBe("Merge")
  await user.click(landing)
  await user.click(await screen.findByRole("option", { name: "Request" }))
  await user.click(screen.getByRole("button", { name: /save/i }))

  await waitFor(() =>
    expect(sentBody).toMatchObject({
      landing: "pr",
      specification: "openspec",
      auto_merge: false,
      permission_mode: "auto",
      default_workflow: "build-test",
    }),
  )
})

it("shows the stored landing of an edited repository", async () => {
  stubDaemon(null)
  renderScreen(
    <RepositoryFormDialog
      open
      onOpenChange={vi.fn()}
      repository={aRepository({ landing: "pr" })}
    />,
  )

  const landing = await screen.findByRole("combobox", { name: "Landing" })
  expect(shown(landing)).toBe("Request")
})

it("starts a new repository on Merge and OpenSpec", async () => {
  const user = userEvent.setup({ delay: null })
  let sentBody: unknown
  stubDaemon(null, async (pathname, request) => {
    if (pathname === "/v1/repositories" && request.method === "POST") {
      sentBody = await request.json()
      return jsonResponse(aRepository(), 201)
    }
    return undefined
  })
  renderScreen(<RepositoryFormDialog open onOpenChange={vi.fn()} repository={null} />)

  const landing = await screen.findByRole("combobox", { name: "Landing" })
  const specification = screen.getByRole("combobox", { name: "Specification" })
  expect([shown(landing), shown(specification)]).toEqual(["Merge", "OpenSpec"])

  fireEvent.change(screen.getByLabelText("Path"), {
    target: { value: "/home/me/dev/widgets" },
  })
  await user.click(await screen.findByLabelText("Default workflow"))
  await user.click(await screen.findByRole("option", { name: "build-test" }))
  await user.click(specification)
  const options = await screen.findAllByRole("option")
  expect(options.map((option) => option.textContent)).toEqual(["OpenSpec"])
  await user.keyboard("{Escape}")
  await user.click(screen.getByRole("button", { name: /register/i }))

  await waitFor(() =>
    expect(sentBody).toMatchObject({ landing: "merge", specification: "openspec" }),
  )
})

/** The shipped default is picked with no click, and a registration sends it. */
it("starts a new repository on specification", async () => {
  const user = userEvent.setup({ delay: null })
  let sentBody: unknown
  stubDaemon(
    null,
    async (pathname, request) => {
      if (pathname === "/v1/repositories" && request.method === "POST") {
        sentBody = await request.json()
        return jsonResponse(aRepository(), 201)
      }
      return undefined
    },
    ["develop-review-land", "specification"],
  )
  renderScreen(<RepositoryFormDialog open onOpenChange={vi.fn()} repository={null} />)

  const workflow = await screen.findByRole("combobox", { name: "Default workflow" })
  await waitFor(() => expect(shown(workflow)).toBe("specification"))

  fireEvent.change(screen.getByLabelText("Path"), {
    target: { value: "/home/me/dev/widgets" },
  })
  await user.click(screen.getByRole("button", { name: /register/i }))

  await waitFor(() => expect(sentBody).toMatchObject({ default_workflow: "specification" }))
})

/** A workflow that the user picks stays, and an edit shows the workflow of its repository. */
it("keeps a picked workflow and the workflow of an edited repository", async () => {
  const user = userEvent.setup({ delay: null })
  stubDaemon(null, undefined, ["develop-review-land", "specification"])
  const { rerender } = renderScreen(
    <RepositoryFormDialog open onOpenChange={vi.fn()} repository={null} />,
  )
  const workflow = await screen.findByRole("combobox", { name: "Default workflow" })
  await waitFor(() => expect(shown(workflow)).toBe("specification"))
  await user.click(workflow)
  await user.click(await screen.findByRole("option", { name: "develop-review-land" }))
  await waitFor(() => expect(shown(workflow)).toBe("develop-review-land"))

  rerender(
    <RepositoryFormDialog
      open
      onOpenChange={vi.fn()}
      repository={aRepository({ default_workflow: "build-test" })}
    />,
  )
  const edited = await screen.findByRole("combobox", { name: "Default workflow" })
  // The catalog has no `build-test`, so the value is read from the form.
  await waitFor(() => expect(shown(edited)).not.toBe("specification"))
})

// The stream can be down while REST is up, so the save itself must do it.
it("reads the goals and the tasks again after a save, with no event", async () => {
  const user = userEvent.setup({ delay: null })
  stubDaemon(null, (pathname, request) =>
    pathname.startsWith("/v1/repositories/") && request.method === "PUT"
      ? jsonResponse(aRepository({ base_branch: "trunk" }))
      : undefined,
  )
  const goal = qk.goals.detail("local", "goal-1")
  const task = qk.tasks.detail("local", "task-1")
  const { queryClient } = renderScreen(
    <RepositoryFormDialog open onOpenChange={vi.fn()} repository={aRepository()} />,
  )
  // Neither is on screen here, so keep the entries past the test client's `gcTime: 0`.
  for (const key of [goal, task]) {
    queryClient.setQueryDefaults(key, { gcTime: Number.POSITIVE_INFINITY })
    queryClient.setQueryData(key, {})
  }

  await user.click(await screen.findByRole("switch", { name: "GitHub auto-merge" }))
  await user.click(screen.getByRole("button", { name: /save/i }))

  await waitFor(() => expect(queryClient.getQueryState(task)?.isInvalidated).toBe(true))
  expect(queryClient.getQueryState(goal)?.isInvalidated).toBe(true)
})
