// @vitest-environment jsdom

/** The one status row under the composer: one line, whatever the tool's name holds. */

import { cleanup, render, screen } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { afterEach, expect, it, vi } from "vitest"

import { StatusRow } from "./status"

afterEach(() => {
  cleanup()
  vi.restoreAllMocks()
})

it("holds the turn activity to half of the row, cut with an ellipsis, and never cuts a fact", () => {
  vi.spyOn(HTMLElement.prototype, "clientWidth", "get").mockReturnValue(400)
  render(
    <StatusRow
      state="running"
      turn={{ tools: 1, tool: "Bash\nnpm run build", seconds: 3 }}
      facts={[{ key: "context", text: "context 25%", name: "Context used: 25%" }]}
    />,
  )

  const turn = screen.getByText("running 1 tool · Bash")
  // Half of the whole row, not of the state group, which only sizes to its contents.
  expect(turn.style.maxWidth).toBe("200px")
  expect(turn.className).toContain("truncate")
  // A fact has no truncate and no shrink: it shows whole or drops out of the first line.
  const fact = screen.getByLabelText("Context used: 25%")
  expect(fact.className).not.toContain("truncate")
  const line = screen.getByRole("list", { name: "Session facts" })
  // The row is one line high, so no part of a second line shows.
  expect(line.className).toContain("h-4")
  expect(line.className).toContain("overflow-hidden")
})

it("shows only the first line of a multiline tool name, whole on hover", async () => {
  render(
    <StatusRow
      state="running"
      turn={{ tools: 1, tool: "Bash\nnpm run build\n--verbose", seconds: 3 }}
    />,
  )

  const shown = screen.getByText("running 1 tool · Bash")
  expect(shown.textContent).not.toContain("npm run build")
  expect(shown.className).toContain("truncate")
  const row = screen.getByRole("region", { name: "Session status" })
  expect((row.firstElementChild as HTMLElement).className).toContain("whitespace-nowrap")
  expect(row.textContent).toContain("3s")

  await userEvent.setup({ delay: null }).hover(shown)
  const whole = await screen.findByText(/npm run build/)
  expect(whole.textContent).toBe("Bash\nnpm run build\n--verbose")
})
