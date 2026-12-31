// @vitest-environment jsdom

/** The permissions screens over a settings daemon and a named host. */

import { screen } from "@testing-library/react"
import { afterEach, expect, it } from "vitest"
import { factsOf } from "@/test/facts"
import { anAiPermissionsStatus } from "@/test/fixtures"
import { renderScreen } from "@/test/harness"
import { forgetHosts, stubHosts } from "@/test/hosts"
import { PermissionsPage } from "./permissions-page"

afterEach(() => forgetHosts())

it("shows each host's own state and choice, with the settings on local's card alone", async () => {
  stubHosts({
    local: {
      "/v1/permissions/ai": anAiPermissionsStatus({
        enabled: true,
        state: "ready",
        gateway: "omlx",
        model: "d3-27b",
      }),
      "/v1/ai-gateways": [],
      "/v1/ai-gateways/omlx/models": { items: [] },
    },
    box: {
      "/v1/permissions/ai": anAiPermissionsStatus({
        enabled: true,
        state: "unavailable",
        in_use: { gateway: "omlx", model: "d3-27b", source: "default" },
        unavailable_reason: "AI gateway omlx: connection refused",
      }),
    },
  })
  renderScreen(<PermissionsPage />, { route: "/permissions?section=ai" })

  await screen.findByRole("heading", { name: "AI on box" })
  expect(screen.getByText("d3-27b on omlx answers permission requests.")).toBeDefined()
  expect(
    screen.getByText("Requests go to the console: AI gateway omlx: connection refused."),
  ).toBeDefined()
  const facts = factsOf()
  expect([...facts.keys()]).toEqual(["Gateway", "Model"])
  expect(facts.get("Model")?.textContent).toBe("d3-27b(default)")
  expect(await screen.findAllByRole("combobox", { name: "Gateway" })).toHaveLength(1)
  expect(screen.getAllByRole("switch")).toHaveLength(1)
})
