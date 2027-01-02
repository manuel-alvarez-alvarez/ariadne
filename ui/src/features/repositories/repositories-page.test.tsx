// @vitest-environment jsdom

/**
 * The repositories screen against a stubbed daemon.
 *
 * The table is five data columns, and the one thing about it
 * worth asserting is that the path leaves with the user: it is shown cut short
 * to fit its column, and it is the *whole* path that has to reach the
 * clipboard. Its facts are pills, each with a name and a hint. The widths and the
 * fold are `repositories-table.browser.test.tsx`. The rest is the two places the daemon
 * can say no and the screen has to keep the user somewhere useful: an empty
 * list, which is the normal state of a fresh install, and the 409 that says a
 * goal or a task still holds the repository being removed. That refusal has to
 * stay on screen, and the button that caused it has to stop being clickable,
 * because nothing about clicking it again would change the answer.
 *
 * jsdom is asked for by this file alone (the docblock above): every other test
 * in the app is pure and has no business paying for a DOM.
 */

import { screen, waitFor, within } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { afterEach, beforeEach, describe, expect, it } from "vitest"
import type { ForgeTunnelDto, HostDto, RepositoryDto } from "@/api"
import { aForge, aRepository } from "@/test/fixtures"
import { daemonFetch, errorResponse, jsonResponse, renderScreen } from "@/test/harness"
import { BOX, forgetHosts, LOCAL } from "@/test/hosts"
import { openRowMenu } from "@/test/row-menu"
import { RepositoriesPage } from "./repositories-page"

const ARIADNE: RepositoryDto = aRepository({
  id: "01JREPO00000000000000ARI",
})

// The other row: another checkout, on another branch, with no description,
// whose agents learn their permissions.
const SANDBOX: RepositoryDto = aRepository({
  id: "01JREPO00000000000000SND",
  path: "/home/me/dev/sandbox",
  base_branch: "trunk",
  description: null,
  permission_mode: "learn",
  default_workflow: "release",
})

/** `DELETE /v1/repositories/{id}` answers this instead of 204, when set. */
let deleteFailure: { status: number; code: string; message: string } | null = null

/** What `GET /v1/forge/tunnel` answers: the tunnel is up unless a test says otherwise. */
let tunnel: ForgeTunnelDto

/** What `GET /v1/hosts` answers: `local` alone unless a test names another. */
let hosts: HostDto[]

function aTunnel(overrides: Partial<ForgeTunnelDto> = {}): ForgeTunnelDto {
  return {
    enabled: true,
    state: "up",
    url: "https://smee.io/Tl13s4JZbHs6Ww60eXq7Ab",
    listen: "127.0.0.1:49152",
    since: "2026-10-08T10:00:00.000Z",
    error: null,
    ...overrides,
  }
}

function stubDaemon(repositories: RepositoryDto[]) {
  deleteFailure = null
  tunnel = aTunnel()
  hosts = [LOCAL]
  daemonFetch.mockImplementation(async (input: Request | string | URL, init?: RequestInit) => {
    const request = input instanceof Request ? input : new Request(String(input), init)
    const { pathname } = new URL(request.url)
    if (pathname === "/v1/forge/tunnel") return jsonResponse(tunnel)
    if (pathname === "/v1/hosts") return jsonResponse(hosts)
    if (request.method === "DELETE") {
      if (!deleteFailure) return new Response(null, { status: 204 })
      const { status, code, message } = deleteFailure
      return errorResponse(status, code, message)
    }
    return jsonResponse(repositories)
  })
}

/** The header's "Register repository", which the empty state repeats below. */
function registerButton(): HTMLElement {
  const [header] = screen.getAllByRole("button", { name: "Register repository" })
  if (!header) throw new Error("the screen offers no way to register a repository")
  return header
}

beforeEach(() => {
  stubDaemon([ARIADNE, SANDBOX])
})

// Testing Library only unmounts by itself under `globals: true`, which this
// project does not use — without this every screen stays in the document.

describe("RepositoriesPage", () => {
  it("lists what the daemon holds, and says so where a description is missing", async () => {
    renderScreen(<RepositoriesPage />)

    // The paths are truncated in the middle, so each one is on screen as two
    // halves under the title that carries it whole.
    expect(await screen.findByTitle(ARIADNE.path)).toBeDefined()
    expect(screen.getByTitle("main")).toBeDefined()
    expect(screen.getByText("The orchestrator itself.")).toBeDefined()
    expect(screen.getByTitle(SANDBOX.path)).toBeDefined()
    expect(screen.getByText("no description")).toBeDefined()
    expect(screen.getByText("Auto")).toBeDefined()
    expect(screen.getByText("Learn")).toBeDefined()
    expect(screen.getAllByRole("columnheader").map((header) => header.textContent)).toEqual([
      "Repository",
      "Forge",
      "Setup",
      "Description",
      "Actions",
    ])
    expect(screen.queryByText("2 repositories")).toBeNull()
  })

  it("shows each repository workflow and opens its workflow", async () => {
    const user = userEvent.setup({ delay: null })
    const { location } = renderScreen(<RepositoriesPage />)

    expect(await screen.findByRole("columnheader", { name: "Setup" })).toBeDefined()
    expect(
      await screen.findByRole("link", { name: `Workflow: ${ARIADNE.default_workflow}` }),
    ).toBeDefined()

    await user.click(screen.getByRole("link", { name: `Workflow: ${SANDBOX.default_workflow}` }))

    expect(location.url).toBe("/workflows?workflow=release")
    expect(screen.queryByRole("dialog")).toBeNull()
  })

  it("shows smee green while the hook is live, and red with the error when it is not", async () => {
    const user = userEvent.setup({ delay: null })
    stubDaemon([
      {
        ...ARIADNE,
        forge: aForge({
          enabled: true,
          webhook: {
            state: "live",
            url: "https://smee.io/Tl13s4JZbHs6Ww60eXq7Ab?route=/webhooks/github/repo",
            error: null,
            last_delivery_at: "2026-10-07T10:00:00Z",
            fetch_error: null,
          },
        }),
      },
      {
        ...SANDBOX,
        forge: aForge({
          enabled: true,
          name: "sandbox",
          webhook: {
            state: "failed",
            url: null,
            error: "HTTP 403: needs admin rights",
            last_delivery_at: null,
            fetch_error: null,
          },
        }),
      },
    ])
    renderScreen(<RepositoriesPage />)

    const working = await screen.findByRole("group", { name: "Webhook: smee, working" })
    expect(working.textContent).toBe("smee")
    expect(working.className).toContain("bg-status-done-soft")
    expect(screen.queryByText("2026-10-07T10:00:00Z")).toBeNull()
    await user.hover(working)
    expect(
      await screen.findByText("https://smee.io/Tl13s4JZbHs6Ww60eXq7Ab?route=/webhooks/github/repo"),
    ).toBeDefined()

    const failing = screen.getByRole("group", { name: "Webhook: smee, not working" })
    expect(failing.className).toContain("bg-status-danger-soft")
    await user.hover(failing)
    expect(await screen.findByText("Webhook: HTTP 403: needs admin rights")).toBeDefined()
  })

  it("ends the webhook skeleton when the tunnel cannot be read", async () => {
    stubDaemon([{ ...ARIADNE, forge: aForge({ enabled: true }) }])
    const answer = daemonFetch.getMockImplementation()
    daemonFetch.mockImplementation(async (input, init) => {
      const request = input instanceof Request ? input : new Request(String(input), init)
      if (new URL(request.url).pathname === "/v1/forge/tunnel") {
        return errorResponse(500, "internal", "no tunnel")
      }
      return (answer as NonNullable<typeof answer>)(input, init)
    })
    renderScreen(<RepositoriesPage />)

    const pill = await screen.findByRole("group", { name: "Webhook: Unknown" })
    await userEvent.setup({ delay: null }).hover(pill)
    expect(await screen.findByText("The tunnel could not be read")).toBeDefined()
    expect(screen.queryByLabelText("Loading webhook mode")).toBeNull()
  })

  it("shows polling at once for a repository whose webhook is off, whatever the tunnel does", async () => {
    stubDaemon([{ ...ARIADNE, forge: aForge({ enabled: true, webhook_enabled: false }) }])
    const answer = daemonFetch.getMockImplementation()
    daemonFetch.mockImplementation(async (input, init) => {
      const request = input instanceof Request ? input : new Request(String(input), init)
      if (new URL(request.url).pathname === "/v1/forge/tunnel") {
        return errorResponse(500, "internal", "no tunnel")
      }
      return (answer as NonNullable<typeof answer>)(input, init)
    })
    renderScreen(<RepositoriesPage />)

    expect(await screen.findByRole("group", { name: "Webhook: polling, working" })).toBeDefined()
    expect(screen.queryByRole("group", { name: "Webhook: Unknown" })).toBeNull()
  })

  it("shows polling with the tunnel off: green with how to turn it on, red with the fetch error", async () => {
    const user = userEvent.setup({ delay: null })
    stubDaemon([
      { ...ARIADNE, forge: aForge({ enabled: true }) },
      {
        ...SANDBOX,
        forge: aForge({
          enabled: true,
          name: "sandbox",
          webhook: {
            state: "polling",
            url: null,
            error: "tunnel off",
            last_delivery_at: null,
            fetch_error: "gh: HTTP 502",
          },
        }),
      },
    ])
    tunnel = aTunnel({ enabled: false, state: "off", url: null })
    renderScreen(<RepositoriesPage />)

    const working = await screen.findByRole("group", { name: "Webhook: polling, working" })
    expect(working.textContent).toBe("polling")
    await user.hover(working)
    expect(await screen.findByText(/turn on the webhook tunnel in Settings/i)).toBeDefined()

    await user.hover(screen.getByRole("group", { name: "Webhook: polling, not working" }))
    expect(await screen.findByText("gh: HTTP 502")).toBeDefined()
    expect(screen.queryByRole("group", { name: /smee/ })).toBeNull()
  })

  it("shows green polling with the webhook off, and says so with the interval", async () => {
    const user = userEvent.setup({ delay: null })
    stubDaemon([
      {
        ...ARIADNE,
        forge: aForge({ enabled: true, webhook_enabled: false, poll_interval_minutes: 15 }),
      },
    ])
    // The tunnel is up, yet this repository registers no hook.
    renderScreen(<RepositoriesPage />)

    const pill = await screen.findByRole("group", { name: "Webhook: polling, working" })
    expect(pill.className).toContain("bg-status-done-soft")
    await user.hover(pill)
    expect(await screen.findByText("The webhook is off for this repository.")).toBeDefined()
    expect(await screen.findByText(/every 15 minutes/)).toBeDefined()
  })

  it("shows amber polling when the forge refused the hook for rights, and says how to fix it", async () => {
    const user = userEvent.setup({ delay: null })
    stubDaemon([
      {
        ...ARIADNE,
        forge: aForge({
          enabled: true,
          host: "github.example.com",
          webhook: {
            state: "polling",
            url: null,
            error:
              'gh: Not Found (HTTP 404)\nThis API operation needs the "admin:repo_hook" scope.',
            last_delivery_at: null,
            fetch_error: null,
            rights_refused: true,
          },
        }),
      },
    ])
    // The tunnel is up, yet the forge refused the hook.
    renderScreen(<RepositoriesPage />)

    const pill = await screen.findByRole("group", { name: "Webhook: polling, no webhook rights" })
    expect(pill.textContent).toBe("polling")
    expect(pill.className).toContain("bg-status-warn-soft")
    expect(screen.queryByRole("group", { name: /smee/ })).toBeNull()
    await user.hover(pill)
    expect(await screen.findByText(/admin rights on the repository/)).toBeDefined()
    expect(await screen.findByText(/admin:repo_hook scope on the gh token/)).toBeDefined()
    expect(
      await screen.findByText("gh auth refresh -h github.example.com -s admin:repo_hook"),
    ).toBeDefined()
    expect(await screen.findByText(/Turn off the webhook for this repository/)).toBeDefined()
  })

  it("shows amber polling for a rights refusal while the tunnel cannot be read", async () => {
    stubDaemon([
      {
        ...ARIADNE,
        forge: aForge({
          enabled: true,
          webhook: {
            state: "polling",
            url: null,
            error: "HTTP 404: Not Found",
            last_delivery_at: null,
            fetch_error: null,
            rights_refused: true,
          },
        }),
      },
    ])
    const answer = daemonFetch.getMockImplementation()
    daemonFetch.mockImplementation(async (input, init) => {
      const request = input instanceof Request ? input : new Request(String(input), init)
      if (new URL(request.url).pathname === "/v1/forge/tunnel") {
        return errorResponse(500, "internal", "no tunnel")
      }
      return (answer as NonNullable<typeof answer>)(input, init)
    })
    renderScreen(<RepositoriesPage />)

    const pill = await screen.findByRole("group", { name: "Webhook: polling, no webhook rights" })
    expect(pill.className).toContain("bg-status-warn-soft")
    expect(screen.queryByRole("group", { name: "Webhook: Unknown" })).toBeNull()
  })

  it("shows the forge each remote is on, whether it is enabled, and its webhook in one cell", async () => {
    stubDaemon([
      { ...ARIADNE, forge: aForge({ enabled: true, login: "octocat" }) },
      { ...SANDBOX, forge: aForge({ name: "sandbox" }) },
      aRepository({ id: "01JREPO00000000000000LOC", path: "/home/me/dev/local" }),
    ])
    renderScreen(<RepositoriesPage />)

    expect(await screen.findByRole("columnheader", { name: "Forge" })).toBeDefined()
    const cellOf = async (title: string) =>
      within((await screen.findByTitle(title)).closest("td") as HTMLElement)
    const enabled = await cellOf("github.com/acme/widgets")
    expect(enabled.getByTitle("github.com/acme/widgets").textContent).toBe("acme/widgets")
    expect(enabled.getByRole("group", { name: "Forge: GitHub" }).textContent).toBe("GitHub")
    const webhook = await enabled.findByRole("group", { name: "Webhook: smee, not working" })
    expect(webhook.textContent).toBe("smee")
    const off = await cellOf("github.com/acme/sandbox")
    const kind = off.getByRole("group", { name: "Forge: GitHub · off" })
    expect(kind.textContent).toBe("GitHub · off")
    expect(off.queryByRole("group", { name: /^Webhook/ })).toBeNull()
    const none = (await screen.findByTitle("/home/me/dev/local")).closest("tr")
    expect(none?.textContent).toContain("none")
  })

  it("shows the base branch as text under the path, and the workflow and the permission mode as two labelled pills", async () => {
    renderScreen(<RepositoriesPage />)

    const row = (await screen.findByTitle(SANDBOX.path)).closest("tr") as HTMLElement
    const [repository, , setup] = [...row.querySelectorAll<HTMLElement>("td")] as HTMLElement[] as [
      HTMLElement,
      HTMLElement,
      HTMLElement,
    ]
    expect(repository.textContent).toContain("trunk")
    expect(repository.querySelector("svg.lucide-git-branch")).not.toBeNull()
    expect(repository.querySelectorAll("button")).toHaveLength(1)
    expect(within(repository).queryByRole("group")).toBeNull()
    expect(setup.textContent).toBe("WorkflowreleaseLandingMergeSpecOpenSpecPermissionsLearn")
    const workflow = within(setup).getByRole("link", { name: "Workflow: release" })
    expect(workflow.textContent).toBe("release")
    const mode = within(setup).getByRole("group", { name: "Permission mode: Learn" })
    expect(mode.textContent).toBe("Learn")
    for (const pill of [workflow, mode]) expect(pill.querySelector("svg")).not.toBeNull()
  })

  it("shows the landing and the tool of each repository", async () => {
    stubDaemon([ARIADNE, { ...SANDBOX, landing: "pr" }])
    renderScreen(<RepositoriesPage />)

    for (const [path, landing] of [
      [ARIADNE.path, "Merge"],
      [SANDBOX.path, "Request"],
    ] as const) {
      const row = within((await screen.findByTitle(path)).closest("tr") as HTMLElement)
      expect(row.getByRole("group", { name: `Landing: ${landing}` }).textContent).toBe(landing)
      const tool = row.getByRole("group", { name: "Specification: OpenSpec" })
      expect(tool.textContent).toBe("OpenSpec")
    }
  })

  it.each([
    ["auto", "Auto"],
    ["ask", "Ask"],
    ["learn", "Learn"],
    ["ai", "AI"],
  ] as const)("shows the permission mode %s as a pill", async (permission_mode, label) => {
    stubDaemon([{ ...ARIADNE, permission_mode }])
    renderScreen(<RepositoriesPage />)

    const pill = await screen.findByRole("group", { name: `Permission mode: ${label}` })
    expect(pill.textContent).toBe(label)
  })

  it("says the fact and the value of each pill in its hint", async () => {
    const user = userEvent.setup({ delay: null })
    stubDaemon([{ ...ARIADNE, forge: aForge({ enabled: true, webhook_enabled: false }) }])
    hosts = [LOCAL, { ...BOX, sync: { ...BOX.sync, last_in_sync_at: SYNCED_AT } }]
    renderScreen(<RepositoriesPage />)

    await screen.findByRole("group", { name: "box: Checkout" })
    const pills = [
      screen.getByRole("group", { name: "Forge: GitHub" }),
      screen.getByRole("group", { name: "Webhook: polling, working" }),
      screen.getByRole("link", { name: `Workflow: ${ARIADNE.default_workflow}` }),
      screen.getByRole("group", { name: "Permission mode: Auto" }),
      screen.getByRole("group", { name: "box: Checkout" }),
    ]
    for (const pill of pills) {
      await user.hover(pill)
      expect(await screen.findByText(pill.getAttribute("aria-label") as string)).toBeDefined()
      await user.unhover(pill)
    }
    forgetHosts()
  })

  it("says nothing about how work ends, which is the task's own", async () => {
    renderScreen(<RepositoriesPage />)
    await screen.findByTitle(ARIADNE.path)

    // The column that used to carry it is gone with the field behind it.
    expect(screen.queryByText("Merge strategy")).toBeNull()
    expect(screen.queryByText("Direct")).toBeNull()
    expect(screen.queryByText("Pull request")).toBeNull()
  })

  it("copies the whole path, which is longer than what the column shows", async () => {
    const user = userEvent.setup({ delay: null })
    renderScreen(<RepositoriesPage />)

    const [path] = await screen.findAllByRole("button", { name: "Copy repository path" })
    if (!path) throw new Error("the first row offers no way to copy its path")
    await user.click(path)

    expect(await navigator.clipboard.readText()).toBe(ARIADNE.path)
    expect(screen.queryByRole("button", { name: "Copy base branch" })).toBeNull()
  })

  it("offers the way out of an empty list, which is where a fresh install starts", async () => {
    const user = userEvent.setup({ delay: null })
    stubDaemon([])
    renderScreen(<RepositoriesPage />)

    // The same words the new-goal dialog uses for the same state.
    expect(await screen.findByText("No repositories registered")).toBeDefined()

    // Two buttons say it — the header's and the empty state's own.
    await user.click(registerButton())

    expect(await screen.findByRole("dialog")).toBeDefined()
    expect(screen.getByLabelText("Path")).toBeDefined()
  })

  it("opens the edit dialog on the repository of the row it was clicked in", async () => {
    const user = userEvent.setup({ delay: null })
    renderScreen(<RepositoriesPage />)

    await user.click((await openRowMenu(SANDBOX.path)).getByRole("menuitem", { name: "Edit" }))

    const path = (await screen.findByLabelText("Path")) as HTMLInputElement
    expect(path.value).toBe(SANDBOX.path)
    expect((screen.getByLabelText("Base branch") as HTMLInputElement).value).toBe("trunk")
  })
})

describe("removing a repository", () => {
  it("keeps the daemon's refusal on screen and stops offering the click", async () => {
    const user = userEvent.setup({ delay: null })
    renderScreen(<RepositoriesPage />)
    deleteFailure = {
      status: 409,
      code: "conflict",
      message: `repository ${ARIADNE.id} is still used by 2 goals`,
    }

    await user.click((await openRowMenu(ARIADNE.path)).getByRole("menuitem", { name: "Remove" }))
    await user.click(await screen.findByRole("button", { name: "Remove repository" }))

    expect(await screen.findByText("This repository is still in use")).toBeDefined()
    expect(screen.getByText(/still used by 2 goals/)).toBeDefined()
    // The dialog stays up, and re-confirming would only ask the same question.
    expect(screen.getByRole("button", { name: "Remove repository" }).hasAttribute("disabled")).toBe(
      true,
    )
  })

  it("closes on a 204, which is the whole of a successful delete", async () => {
    const user = userEvent.setup({ delay: null })
    renderScreen(<RepositoriesPage />)

    await user.click((await openRowMenu(SANDBOX.path)).getByRole("menuitem", { name: "Remove" }))
    await user.click(await screen.findByRole("button", { name: "Remove repository" }))

    await waitFor(() => {
      expect(screen.queryByRole("button", { name: "Remove repository" })).toBeNull()
    })
  })
})

/** When a host that has synced was last in sync. */
const SYNCED_AT = "2026-12-05T08:00:00Z"

/** The accessible name of a host's pill in a Checkouts list: the host and why. */
function hostPill(list: HTMLElement | undefined): string | null {
  return list?.querySelector('[role="group"]')?.getAttribute("aria-label") ?? null
}

describe("hosts", () => {
  afterEach(() => forgetHosts())

  it("marks each repository of a host that never synced as not known yet, with a dash", async () => {
    stubDaemon([ARIADNE, { ...SANDBOX, forge: null }])
    hosts = [
      LOCAL,
      {
        ...BOX,
        sync: {
          state: "failed",
          error: "connection reset",
          missing_repositories: [{ id: SANDBOX.id, forge: null }],
          skipped_permissions: 0,
          last_in_sync_at: null,
        },
      },
    ]
    renderScreen(<RepositoriesPage />)

    const lists = await screen.findAllByRole("list", { name: "Checkouts" })
    expect(lists).toHaveLength(2)
    for (const list of lists) {
      const mark = within(list).getByRole("group", { name: "box: Not known yet" })
      expect(mark.textContent).toBe("Not known yet")
      expect(mark.querySelector("[data-slot=host-icon]")).not.toBeNull()
      expect(mark.querySelector("svg.lucide-minus")).not.toBeNull()
      expect(mark.querySelector("svg.lucide-check, svg.lucide-x")).toBeNull()
    }
    expect(document.body.textContent).not.toContain("connection reset")
  })

  it("says which hosts hold a checkout of each repository and which lack one", async () => {
    stubDaemon([ARIADNE, { ...SANDBOX, forge: aForge({ name: "sandbox" }) }])
    hosts = [
      LOCAL,
      {
        ...BOX,
        sync: {
          state: "failed",
          error: "connection reset",
          missing_repositories: [{ id: SANDBOX.id, forge: null }],
          skipped_permissions: 0,
          last_in_sync_at: SYNCED_AT,
        },
      },
    ]
    renderScreen(<RepositoriesPage />)

    const [ariadne, sandbox] = await screen.findAllByRole("list", { name: "Checkouts" })
    expect(hostPill(ariadne)).toBe("box: Checkout")
    expect(hostPill(sandbox)).toBe("box: No checkout")
    expect(document.body.textContent).not.toContain("connection reset")
  })

  it("says a repository with no forge has none to match a checkout by, not that it has no checkout", async () => {
    hosts = [
      LOCAL,
      {
        ...BOX,
        sync: {
          state: "in_sync",
          error: null,
          missing_repositories: [{ id: SANDBOX.id, forge: null }],
          skipped_permissions: 0,
          last_in_sync_at: SYNCED_AT,
        },
      },
    ]
    renderScreen(<RepositoriesPage />)

    const [ariadne, sandbox] = await screen.findAllByRole("list", { name: "Checkouts" })
    expect(hostPill(ariadne)).toBe("box: Checkout")
    expect(hostPill(sandbox)).toBe("box: No forge to match by")
  })

  it("marks a checkout of a host whose sync is pending with no pending style", async () => {
    hosts = [
      LOCAL,
      {
        ...BOX,
        name: "far",
        kind: "ssh",
        endpoint: null,
        status: "down",
        error: "no forward",
        sync: {
          state: "pending",
          error: null,
          missing_repositories: [],
          skipped_permissions: 0,
          last_in_sync_at: SYNCED_AT,
        },
      },
    ]
    renderScreen(<RepositoriesPage />)

    const [ariadne] = await screen.findAllByRole("list", { name: "Checkouts" })
    expect(hostPill(ariadne)).toBe("far: Checkout")
    const mark = ariadne?.querySelector('[role="group"]')
    expect(mark?.querySelector("svg.lucide-check")).not.toBeNull()
  })

  it("shows each host state as a tinted pill with its own icon and word", async () => {
    stubDaemon([
      ARIADNE,
      { ...SANDBOX, forge: aForge({ name: "sandbox" }) },
      aRepository({ id: "01JREPO00000000000000LOC", path: "/home/me/dev/local" }),
    ])
    hosts = [
      LOCAL,
      {
        ...BOX,
        sync: {
          ...BOX.sync,
          missing_repositories: [
            { id: SANDBOX.id, forge: null },
            { id: "01JREPO00000000000000LOC", forge: null },
          ],
          last_in_sync_at: SYNCED_AT,
        },
      },
      { ...BOX, name: "far", sync: { ...BOX.sync, last_in_sync_at: null } },
    ]
    renderScreen(<RepositoriesPage />)

    const lists = await screen.findAllByRole("list", { name: "Checkouts" })
    const pills = lists.map((list) => within(list).getAllByRole("group"))
    expect(pills.map((each) => each.map((pill) => pill.textContent))).toEqual([
      ["Checkout", "Not known yet"],
      ["No checkout", "Not known yet"],
      ["No forge to match by", "Not known yet"],
    ])
    // The hint names the host: a native title on its icon would cover it.
    const icons = pills.flat().map((pill) => pill.querySelector("[data-slot=host-icon]"))
    expect(icons.map((icon) => icon?.getAttribute("title") || null)).toEqual(Array(6).fill(null))
    const states = [...pills.map(([box]) => box), pills[0]?.[1]] as HTMLElement[]
    const shapes = states.map((pill) => pill.querySelector("svg")?.getAttribute("class"))
    expect(new Set(shapes).size).toBe(4)
    expect(states.map((pill) => /\bbg-\S+/.test(pill.className))).toEqual([true, true, true, true])
  })

  it("has no Hosts column when only local is listed", async () => {
    renderScreen(<RepositoriesPage />)

    await screen.findByTitle(ARIADNE.path)
    expect(screen.queryByRole("columnheader", { name: "Hosts" })).toBeNull()
    expect(screen.queryByRole("list", { name: "Checkouts" })).toBeNull()
  })

  it("shows a skeleton in the Hosts column while the hosts load", async () => {
    const answer = daemonFetch.getMockImplementation()
    daemonFetch.mockImplementation(async (input, init) => {
      const request = input instanceof Request ? input : new Request(String(input), init)
      if (new URL(request.url).pathname === "/v1/hosts") return new Promise<Response>(() => {})
      return (answer as NonNullable<typeof answer>)(input, init)
    })
    renderScreen(<RepositoriesPage />)

    await screen.findByTitle(ARIADNE.path)
    expect(screen.getByRole("columnheader", { name: "Hosts" })).toBeDefined()
    expect(screen.getAllByLabelText("Loading hosts")).toHaveLength(2)
    expect(screen.queryByRole("list", { name: "Checkouts" })).toBeNull()
  })
})
