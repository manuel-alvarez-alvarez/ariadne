import { QueryClient, QueryClientProvider } from "@tanstack/react-query"
import { render, screen, within } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { expect, it } from "vitest"

import { TooltipProvider } from "@/components/ui/tooltip"
import { daemonFetch } from "@/test/browser-setup"
import { AiGatewaysPage } from "./ai-gateways-page"

it("pins both menus when an expanded gateway and its models scroll independently", async () => {
  daemonFetch.mockImplementation(async (input) => {
    const url = input instanceof Request ? input.url : input
    switch (new URL(url).pathname) {
      case "/v1/ai-gateways":
        return Response.json([
          { name: "office", base_url: "https://office.example", api_key_set: true },
        ])
      case "/v1/ai-gateways/office/models":
        return Response.json({
          items: [{ id: "example", model_type: "decision", decision: true, details: {} }],
        })
      case "/v1/decision-model":
        return Response.json({ gateway: null, model: null })
      default:
        return Response.json([])
    }
  })
  const client = new QueryClient({ defaultOptions: { queries: { retry: false, gcTime: 0 } } })
  render(
    <QueryClientProvider client={client}>
      <TooltipProvider delay={0}>
        <div className="bg-background" style={{ width: "320px" }}>
          <AiGatewaysPage />
        </div>
      </TooltipProvider>
    </QueryClientProvider>,
  )
  const user = userEvent.setup({ delay: null })
  const gateway = await screen.findByRole("button", { name: "Actions for office" })
  const gateways = screen.getByRole("table", { name: "AI Gateways" })
  const outer = gateways.parentElement as HTMLElement
  expect(outer.scrollWidth).toBeGreaterThan(outer.clientWidth)
  outer.scrollLeft = 100
  await user.click(gateway)
  await user.click(await screen.findByRole("menuitem", { name: "Show models" }))

  const models = await screen.findByRole("table", { name: "Models of office" })
  const model = await within(models).findByRole("button", { name: "Actions for example" })
  const inner = models.parentElement as HTMLElement
  expect(inner.scrollWidth).toBeGreaterThan(inner.clientWidth)
  for (const [port, button] of [
    [outer, gateway],
    [inner, model],
  ] as const) {
    port.scrollLeft = 0
    const right = button.getBoundingClientRect().right
    port.scrollLeft = port.scrollWidth
    expect(Math.abs(button.getBoundingClientRect().right - right)).toBeLessThan(1)
    const { left, top, width, height } = button.getBoundingClientRect()
    expect(button.contains(document.elementFromPoint(left + width / 2, top + height / 2))).toBe(
      true,
    )
  }
  await user.click(model)
  await user.click(await screen.findByRole("menuitem", { name: "Open" }))
  expect(await screen.findByRole("dialog", { name: "example" })).toBeTruthy()
  await user.keyboard("{Escape}")
  await expect.poll(() => document.activeElement).toBe(model)
})
