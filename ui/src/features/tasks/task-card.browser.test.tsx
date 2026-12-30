/**
 * The task card in real layout, in Chromium and WebKit: what jsdom cannot
 * lay out. Its cost stays whole down to its narrowest width.
 */

import { QueryClient, QueryClientProvider } from "@tanstack/react-query"
import { cleanup, render, screen } from "@testing-library/react"
import { MemoryRouter } from "react-router-dom"
import { afterEach, expect, it } from "vitest"
import { page } from "vitest/browser"

import { TooltipProvider } from "@/components/ui/tooltip"
import { aTaskRow, aTokenUsage } from "@/test/fixtures"
import { TaskCard } from "./task-card"

afterEach(cleanup)

const widest = aTokenUsage({
  input_tokens: 999_000_000,
  cached_input_tokens: 999_000_000,
  output_tokens: 999_000_000,
  cost_usd: 999.99,
  cost_estimated: true,
})

const ago = (ms: number) => new Date(Date.now() - ms).toISOString()
const MINUTE = 60_000

/** A card of `width` with a pull request link and the widest figure. */
async function mountCard(width: string, activity: number, usage = widest) {
  await page.viewport(1200, 600)
  render(
    <QueryClientProvider client={new QueryClient()}>
      <TooltipProvider>
        <MemoryRouter>
          <div className={width}>
            <TaskCard
              host="local"
              task={aTaskRow({
                usage: { total: usage, agents: [] },
                pr_url: "https://github.com/o/r/pull/123456",
                updated_at: ago(activity),
              })}
              steps={[]}
            />
          </div>
        </MemoryRouter>
      </TooltipProvider>
    </QueryClientProvider>,
  )
}

const box = (element: Element) => element.getBoundingClientRect()

/** An amount no work costs: its spelling stays short. */
const boundless = { ...widest, cost_usd: 1e100 }

it.each([
  ["w-[18rem]", MINUTE, widest],
  ["w-[18rem]", 400 * 24 * 60 * MINUTE, widest],
  ["w-[20rem]", 400 * 24 * 60 * MINUTE, widest],
  ["w-[16rem]", MINUTE, widest],
  ["w-[16rem]", MINUTE, boundless],
])("keeps the whole figure and cost of a %s card", async (width, activity, usage) => {
  await mountCard(width, activity, usage)

  const cost = document.querySelector("[data-cost]") as HTMLElement
  const figure = cost.parentElement as HTMLElement
  const clip = figure.parentElement as HTMLElement
  for (const part of figure.children) {
    expect(box(part).left).toBeGreaterThanOrEqual(box(clip).left - 0.5)
    expect(box(part).right).toBeLessThanOrEqual(box(clip).right + 0.5)
    expect(box(part).bottom).toBeLessThanOrEqual(box(clip).bottom + 0.5)
    expect(box(part).top).toBeGreaterThanOrEqual(box(clip).top - 0.5)
  }

  // The link laid over the row stays on the line of the time, past the figure.
  const link = box(screen.getByRole("link", { name: /123456/ }))
  const time = box(clip.parentElement?.lastElementChild as Element)
  expect(Math.abs(link.top + link.height / 2 - (time.top + time.height / 2))).toBeLessThan(2)
  expect(link.left).toBeGreaterThanOrEqual(box(clip).right)
  expect(link.right).toBeLessThanOrEqual(time.left)
})

it("draws the cost on the line of the tokens where the card has room", async () => {
  await mountCard("w-[30rem]", MINUTE)

  const cost = document.querySelector("[data-cost]") as HTMLElement
  const sent = box(cost.parentElement?.firstElementChild as Element)
  expect(Math.abs(box(cost).top - sent.top)).toBeLessThan(4)
  expect(box(cost).left).toBeGreaterThan(sent.right)
})
