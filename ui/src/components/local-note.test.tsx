// @vitest-environment jsdom

/** The note of `local` on the screens that write it, which show no host sync. */

import { screen, waitFor } from "@testing-library/react"
import { createBrowserRouter, RouterProvider } from "react-router-dom"
import { afterEach, describe, expect, it } from "vitest"

import { AgentsPage } from "@/features/agents/agents-page"
import { PermissionsPage } from "@/features/permissions/permissions-page"
import { RepositoriesPage } from "@/features/repositories/repositories-page"
import { SkillsPage } from "@/features/skills/skills-page"
import { WorkflowsPage } from "@/features/workflows/workflows-page"
import { renderScreen, startAt } from "@/test/harness"
import { BOX, forgetHosts, LOCAL, stubHosts } from "@/test/hosts"

afterEach(() => forgetHosts())

const SCREENS = [
  ["skills", SkillsPage],
  ["workflows", WorkflowsPage],
  ["permissions", PermissionsPage],
  ["repositories", RepositoriesPage],
  ["agents", AgentsPage],
] as const

function renderOnRouter(Screen: () => React.ReactNode) {
  startAt("/")
  const router = createBrowserRouter([{ path: "/", element: <Screen /> }])
  return renderScreen(<RouterProvider router={router} />, { route: null })
}

const ANSWERS = {
  "/v1/skills": [],
  "/v1/workflows": [],
  "/v1/permissions/learned": { items: [] },
  "/v1/repositories": [],
  "/v1/agents": [],
  "/v1/models": [],
  "/v1/acp-agents": [],
}

const FAILED = {
  ...BOX,
  sync: {
    state: "failed" as const,
    error: "connection reset",
    missing_repositories: [],
    skipped_permissions: 3,
    skipped_agents: [{ id: "codex", command: "codex-acp" }],
  },
}

describe.each(SCREENS)("the %s screen", (name, Screen) => {
  it("says it shows and writes local, and shows no sync of the named hosts", async () => {
    stubHosts({ local: ANSWERS, box: ANSWERS }, [LOCAL, FAILED])
    renderOnRouter(Screen)

    expect((await screen.findByTestId("local-note")).textContent).toBe(
      "This screen reads and writes settings through the settings daemon, whichever host the picker selects. Ariadne pushes those settings to the other hosts.",
    )
    expect(screen.queryByRole("heading", { name: "Sync to other hosts" })).toBeNull()
    expect(screen.queryByRole("list", { name: "Sync" })).toBeNull()
    expect(document.body.textContent).not.toMatch(/connection reset|skipped/)
  })

  it("shows no note with only local listed", async () => {
    stubHosts({ local: ANSWERS }, [LOCAL])
    renderOnRouter(Screen)

    // Each screen's own control is up once it has mounted; the hosts answer in the
    // same tick as the stub, so a note that was going to show has shown by then.
    await screen.findAllByRole(name === "permissions" ? "tab" : "button")
    await waitFor(() => expect(screen.queryByLabelText("Loading local note")).toBeNull())
    expect(screen.queryByTestId("local-note")).toBeNull()
    await waitFor(() => expect(screen.queryByRole("columnheader", { name: "Hosts" })).toBeNull())
    expect(screen.queryByRole("list", { name: "Checkouts" })).toBeNull()
  })
})
