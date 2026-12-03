import { QueryClient, QueryClientProvider } from "@tanstack/react-query"
import { render, screen } from "@testing-library/react"
import { MemoryRouter } from "react-router-dom"
import { expect, it } from "vitest"
import { TooltipProvider } from "@/components/ui/tooltip"
import { daemonFetch } from "@/test/browser-setup"
import { WatchdogPage } from "./watchdog-page"

it.each([542, 960, 1100])("keeps watchdog controls inside a %i pixel view", async (width) => {
  const sync = { state: "in_sync", error: null, missing_repositories: [], skipped_permissions: 0 }
  const responses: Record<string, unknown> = {
    "/v1/hosts": [
      {
        name: "local",
        kind: "local",
        status: "ready",
        endpoint: "http://127.0.0.1:7676",
        error: null,
        remote: null,
        sync,
      },
    ],
    "/v1/watchdog": {
      enabled: true,
      state: "running",
      model: "codex:test",
      effort: "high",
      session_id: "session-1",
      open_incidents: 0,
    },
    "/v1/watchdog/incidents": {
      incidents: [
        {
          id: "incident",
          state: "open",
          kind: "fetch_failed",
          subject: "a".repeat(150),
          count: 3,
          disposition: "waiting",
          evidence: {},
          deadline_at: "",
          first_seen_at: "",
          fold_key: "",
          last_seen_at: "",
        },
      ],
    },
    "/v1/watchdog/notes": { body: "notes", updated_at: "", updated_by: "" },
    "/v1/watchdog/mutes": {
      mutes: [{ id: "mute", location: "b".repeat(150), reason: "noise", created_at: "" }],
    },
    "/v1/models": [],
    "/v1/acp-agents": [],
  }
  daemonFetch.mockImplementation(async (input) =>
    Response.json(
      responses[new URL(input instanceof Request ? input.url : String(input)).pathname] ?? [],
    ),
  )
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } })
  const view = render(
    <QueryClientProvider client={client}>
      <TooltipProvider>
        <MemoryRouter>
          <div style={{ width }}>
            <WatchdogPage />
          </div>
        </MemoryRouter>
      </TooltipProvider>
    </QueryClientProvider>,
  )
  await screen.findByRole("link", { name: "Open session" })
  await screen.findByRole("button", { name: /fetch_failed/ })
  await screen.findByRole("button", { name: "Clear" })
  const box = view.container.firstElementChild as HTMLElement
  expect(box.scrollWidth).toBeLessThanOrEqual(box.clientWidth + 1)
})
