// @vitest-environment jsdom

import { screen } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { expect, it } from "vitest"

import { aTokenUsage } from "@/test/fixtures"
import { renderScreen } from "@/test/harness"

import { TokenFigure } from "./token-figure"

const spent = aTokenUsage({ input_tokens: 1234, output_tokens: 56 })

function figure(cost_usd: number | null, cost_estimated = false) {
  renderScreen(<TokenFigure usage={{ ...spent, cost_usd, cost_estimated }} />)
}

it("shows the cost after the tokens, and names it", () => {
  figure(1.42)
  expect(screen.getByText("$1.42").parentElement?.textContent).toBe(
    "1.2k in, 0.0% cached, 56 out, cost $1.42",
  )
})

it("marks an estimate, and says it in the name and in the hint", async () => {
  figure(1.42, true)
  const cost = screen.getByText("~$1.42")
  expect(cost.parentElement?.textContent).toContain(", estimated cost ~$1.42")

  await userEvent.setup({ delay: null }).hover(cost)
  expect(await screen.findByText("estimate")).toBeTruthy()
})

it("says no estimate in the hint of a cost that is not one", async () => {
  figure(1.42)
  await userEvent.setup({ delay: null }).hover(screen.getByText("$1.42"))
  expect(await screen.findByText("Cost")).toBeTruthy()
  expect(screen.queryByText("estimate")).toBeNull()
})

it("shows no figure, no zero and no hint line for an empty cost", async () => {
  figure(null)
  expect(document.body.textContent).not.toContain("$")
  await userEvent.setup({ delay: null }).hover(screen.getByText("1.2k"))
  expect((await screen.findAllByText("Input")).length).toBeGreaterThan(0)
  expect(screen.queryByText("Cost")).toBeNull()
})
