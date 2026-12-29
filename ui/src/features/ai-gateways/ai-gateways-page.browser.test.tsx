/**
 * The models of a gateway and the locked rank of a gateway row in real layout,
 * in Chromium and WebKit (042, rules 25a and 25b; 015, rule 33a): what jsdom
 * cannot lay out.
 */

import { QueryClient, QueryClientProvider } from "@tanstack/react-query"
import { render, screen } from "@testing-library/react"
import type { ReactNode } from "react"
import { expect, it } from "vitest"
import { page } from "vitest/browser"

import type { AiGatewayDto } from "@/api"
import { TooltipProvider } from "@/components/ui/tooltip"
import { ModelTable } from "@/features/models/model-table"
import { daemonFetch } from "@/test/browser-setup"
import { aModel } from "@/test/fixtures"
import { AiGatewaysPage } from "./ai-gateways-page"

/** The overview beside a pinned pane at the narrowest window (015 rule 2). */
const NARROWEST = 33.9 * 16

const LONG_ID = "mlx-community/Qwen3-Coder-480B-A35B-Instruct-MLX-DWQ-4bit-with-a-long-suffix"

const gateway: AiGatewayDto = {
  name: "omlx",
  base_url: "http://127.0.0.1:8000/v1",
  api_key_set: true,
  coding_models: [LONG_ID],
  created_at: "2026-12-28T00:00:00Z",
  updated_at: "2026-12-28T00:00:00Z",
}

function mount(children: ReactNode) {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } })
  return render(
    <QueryClientProvider client={client}>
      <TooltipProvider>
        <div data-testid="frame" style={{ width: NARROWEST }}>
          {children}
        </div>
      </TooltipProvider>
    </QueryClientProvider>,
  )
}

const box = (element: Element) => element.getBoundingClientRect()

it("keeps the coding controls of a gateway's models inside the narrowest screen", async () => {
  await page.viewport(800, 600)
  daemonFetch.mockImplementation(async (input) => {
    const { pathname } = new URL((input as Request).url)
    const answer =
      pathname === "/v1/ai-gateways"
        ? [gateway]
        : pathname === "/v1/decision-model"
          ? { gateway: null, model: null }
          : {
              items: [
                { id: LONG_ID, model_type: "llm", decision: false, details: { owned_by: "omlx" } },
                { id: "d3-ultra", model_type: "decision", decision: true, details: {} },
              ],
            }
    return Response.json(answer)
  })
  mount(<AiGatewaysPage />)
  ;(await screen.findByRole("button", { name: "Models of omlx" })).click()

  const remove = await screen.findByRole("button", { name: "Remove from coding" })
  const set = await screen.findByRole("button", { name: "Set as default" })
  const frame = box(screen.getByTestId("frame"))
  for (const control of [remove, set, screen.getByText("coding", { exact: true })]) {
    expect(box(control).right).toBeLessThanOrEqual(frame.right)
  }
  const table = screen.getByRole("table", { name: "Models of omlx" })
  const scroller = table.parentElement as HTMLElement
  expect(scroller.scrollWidth).toBeLessThanOrEqual(scroller.clientWidth)
})

it("keeps the reason of a locked rank inside its cell, under the control", async () => {
  await page.viewport(1100, 600)
  const id = "claude-agent-acp:omlx/qwen3-coder"
  const rows = [
    { ...aModel({ id, rank: "local" as const, gateway: "omlx" }), host: "local" },
    { ...aModel({ description: "Everyday work" }), host: "local" },
  ]
  mount(
    <ModelTable hosts={["local"]} models={rows} loading={[]} localLoading={false} errors={[]} />,
  )

  const rank = screen.getByRole("combobox", { name: `${id} rank` })
  const reason = screen.getByText("A gateway model is always local")
  const cell = box(rank.closest("td") as HTMLElement)
  expect(box(reason).top).toBeGreaterThanOrEqual(box(rank).bottom)
  expect(box(reason).left).toBeGreaterThanOrEqual(cell.left)
  expect(box(reason).right).toBeLessThanOrEqual(cell.right)
  expect(box(reason).bottom).toBeLessThanOrEqual(cell.bottom)
})
