// @vitest-environment jsdom

/** The permissions screens over a settings daemon and a named host. */

import { screen, waitFor } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { afterEach, expect, it } from "vitest"

import { anAiPermissionsStatus } from "@/test/fixtures"
import { jsonResponse, renderScreen } from "@/test/harness"
import { BOX, forgetHosts, stubHosts } from "@/test/hosts"
import { PermissionsPage } from "./permissions-page"

afterEach(() => forgetHosts())

it("shows each host's own device and writes a device change to that host alone", async () => {
  const seen = stubHosts({
    local: { "/v1/permissions/ai": anAiPermissionsStatus({ device: "mlx" }) },
    box: {
      "/v1/permissions/ai": (_url: URL, request: Request) =>
        request.method === "PUT"
          ? jsonResponse(anAiPermissionsStatus({ device: "cpu" }))
          : jsonResponse(anAiPermissionsStatus({ device: "cuda" })),
    },
  })
  renderScreen(<PermissionsPage />, { route: "/permissions?section=ai" })

  await screen.findByRole("heading", { name: "AI on box" })
  const devices = screen.getAllByRole("combobox", { name: "Device" })
  expect(devices.map((device) => device.textContent?.replace(/\W/g, ""))).toEqual(["mlx", "cuda"])
  // Settings stay local's: one flavour select, one switch.
  expect(screen.getAllByRole("combobox", { name: "Flavour" })).toHaveLength(1)

  await userEvent.setup({ delay: null }).click(devices[1] as HTMLElement)
  await userEvent.setup({ delay: null }).click(await screen.findByRole("option", { name: /^mlx/ }))

  await waitFor(() => {
    const write = seen.find((request) => request.method === "PUT")
    expect(write?.origin).toBe(new URL(BOX.endpoint ?? "").origin)
    expect(JSON.parse(write?.body ?? "{}")).toEqual({ device: "mlx" })
  })
  expect(seen.filter((request) => request.method === "PUT")).toHaveLength(1)
})
