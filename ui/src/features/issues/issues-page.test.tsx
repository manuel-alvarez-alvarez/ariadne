// @vitest-environment jsdom

import { screen, waitFor, within } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { expect, it } from "vitest"

import { NewDialogProvider } from "@/features/new/new-dialog-provider"
import { aForge, aRepository } from "@/test/fixtures"
import { daemonFetch, jsonResponse, renderScreen } from "@/test/harness"
import { TestPageHeader } from "@/test/page-header"

import { IssuesPage } from "./issues-page"

it("lists forge issues with their facts and fills the goal dialog from a chosen issue", async () => {
  const user = userEvent.setup({ delay: null })
  const repository = aRepository({
    id: "repo-1",
    forge: {
      webhook: { state: "polling", url: null, error: null, last_delivery_at: null },
      kind: "github",
      host: "github.com",
      owner: "acme",
      name: "widgets",
      remote: "origin",
      enabled: true,
      login: "octocat",
      webhook_enabled: true,
      poll_interval_minutes: null,
    },
  })
  const url = "https://github.com/acme/widgets/issues/12"
  daemonFetch.mockImplementation(async (input: Request | string | URL, init?: RequestInit) => {
    const request = input instanceof Request ? input : new Request(String(input), init)
    const path = new URL(request.url).pathname
    if (path === "/v1/repositories") return jsonResponse([repository])
    if (path === `/v1/repositories/${repository.id}/issues`)
      return jsonResponse([
        {
          number: 12,
          title: "Fix the widget",
          body: "The widget fails.",
          url,
          labels: ["bug"],
          assignees: ["octocat"],
          updated_at: "2026-10-01T00:00:00Z",
        },
      ])
    return new Response("not stubbed", { status: 404 })
  })
  renderScreen(
    <NewDialogProvider>
      <IssuesPage />
    </NewDialogProvider>,
    { route: "/forge/issues" },
  )

  const link = await screen.findByRole("link", { name: "#12 Fix the widget" })
  expect(link.getAttribute("href")).toBe(url)
  expect(link.textContent).toBe("Fix the widget")
  // The number and the repository are the title's line of facts.
  const row = link.closest("tr") as HTMLElement
  const headers = screen.getAllByRole("columnheader").map((header) => header.textContent)
  expect(headers).toEqual(["Issue", "Labels", "Assignees", "Updated", "Actions"])
  const [issue, labels, assignees, updated] = row.querySelectorAll("td")
  expect(issue?.textContent).toBe("Fix the widget#12·acme/widgets")
  expect(labels?.textContent).toBe("Labels: bug")
  expect(assignees?.textContent).toBe("Assigned to octocat")
  expect(updated?.querySelector("time")?.getAttribute("datetime")).toBe("2026-10-01T00:00:00Z")
  const trigger = screen.getByRole("button", { name: "Actions for #12 Fix the widget" })
  await user.click(trigger)
  await user.click(await screen.findByRole("menuitem", { name: "Create goal" }))
  const dialog = await screen.findByRole("dialog", { name: "New goal" })
  expect(within(dialog).getByRole("textbox", { name: "Description" })).toHaveProperty(
    "value",
    `The widget fails.\n\nIssue: ${url}`,
  )
  expect(await within(dialog).findByTitle(repository.path)).toBeTruthy()
})

it("shows the labels as plain muted text after one tag icon, and an empty cell with no label", async () => {
  const repository = aRepository({ id: "repo-1", forge: aForge({ enabled: true }) })
  const issue = (number: number, labels: string[]) => ({
    number,
    title: "Fix the widget",
    body: "",
    url: `https://github.com/acme/widgets/issues/${number}`,
    labels,
    assignees: [],
    updated_at: "2026-10-01T00:00:00Z",
  })
  daemonFetch.mockImplementation(async (input: Request | string | URL, init?: RequestInit) => {
    const request = input instanceof Request ? input : new Request(String(input), init)
    if (new URL(request.url).pathname === "/v1/repositories") return jsonResponse([repository])
    return jsonResponse([issue(1, ["bug", "help wanted", "ui"]), issue(2, [])])
  })
  renderScreen(<IssuesPage />, { route: "/forge/issues" })
  const cell = async (number: number) =>
    (await screen.findByRole("link", { name: `#${number} Fix the widget` }))
      .closest("tr")
      ?.querySelectorAll("td")[1] as HTMLElement
  const labelled = await cell(1)
  expect(labelled.textContent?.replace(/\s/g, " ")).toBe("Labels: bug · help wanted · ui")
  expect(labelled.querySelectorAll("svg")).toHaveLength(1)
  expect(labelled.querySelector("svg.lucide-tag")).toBeTruthy()
  expect(labelled.querySelector("[data-slot=badge]")).toBeNull()
  expect((labelled.firstElementChild as HTMLElement).className).toContain("text-muted-foreground")
  for (const part of labelled.querySelectorAll("*"))
    expect(part.getAttribute("class") ?? "").not.toMatch(/(^|\s)(border|bg-)/)
  expect((await cell(2)).childElementCount).toBe(0)
})

it("asks for issues assigned to me first, and for every open one once the toggle is off", async () => {
  const user = userEvent.setup({ delay: null })
  const repository = aRepository({ id: "repo-1", forge: aForge({ enabled: true }) })
  const asked: string[] = []
  daemonFetch.mockImplementation(async (input: Request | string | URL, init?: RequestInit) => {
    const request = input instanceof Request ? input : new Request(String(input), init)
    const url = new URL(request.url)
    if (url.pathname === "/v1/repositories") return jsonResponse([repository])
    asked.push(url.searchParams.get("assigned") ?? "")
    return jsonResponse([])
  })
  const { location } = renderScreen(<IssuesPage />, { route: "/forge/issues" })

  expect(await screen.findByText("No open issues are assigned to you")).toBeDefined()
  expect(asked).toContain("me")
  await user.click(screen.getByRole("button", { name: "Assigned to me", pressed: true }))
  expect(await screen.findByText("No open issues")).toBeDefined()
  expect(asked).toContain("all")
  expect(location.url).toBe("/forge/issues?assigned=all")

  // Refresh reads the issues from the forge again.
  const before = asked.length
  await user.click(screen.getByRole("button", { name: "Refresh" }))
  await waitFor(() => expect(asked.length).toBeGreaterThan(before))
})

it("narrows the issues to the words of their title or description", async () => {
  const user = userEvent.setup({ delay: null })
  const repository = aRepository({ id: "repo-1", forge: aForge({ enabled: true }) })
  const issue = (number: number, title: string, body: string) => ({
    number,
    title,
    body,
    url: `https://github.com/acme/widgets/issues/${number}`,
    labels: [],
    assignees: [],
    updated_at: "2026-10-01T00:00:00Z",
  })
  daemonFetch.mockImplementation(async (input: Request | string | URL, init?: RequestInit) => {
    const request = input instanceof Request ? input : new Request(String(input), init)
    if (new URL(request.url).pathname === "/v1/repositories") return jsonResponse([repository])
    return jsonResponse([
      issue(12, "Fix the widget", "The widget fails on an empty list."),
      issue(13, "Add gadgets", "Gadgets are missing."),
    ])
  })
  renderScreen(<IssuesPage />, { route: "/forge/issues" })
  await screen.findByRole("link", { name: "#13 Add gadgets" })

  await user.type(screen.getByRole("searchbox", { name: "Filter by text" }), "empty")
  await waitFor(() => expect(screen.queryByRole("link", { name: "#13 Add gadgets" })).toBeNull())
  expect(screen.getByRole("link", { name: "#12 Fix the widget" })).toBeDefined()
})

it("places the Issues filters in the header", () => {
  renderScreen(
    <TestPageHeader>
      <IssuesPage />
    </TestPageHeader>,
    { route: "/forge/issues" },
  )

  const header = within(screen.getByRole("banner"))
  expect(header.getByRole("searchbox", { name: "Filter by text" })).toBeTruthy()
  expect(header.getByRole("combobox", { name: "Filter by repository" })).toBeTruthy()
  expect(header.getByRole("button", { name: "Assigned to me", pressed: true })).toBeTruthy()
})
