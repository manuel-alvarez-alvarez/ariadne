import { QueryClient, QueryClientProvider } from "@tanstack/react-query"
import { fireEvent, render, screen } from "@testing-library/react"
import { expect, it } from "vitest"
import { HostLabel } from "@/components/host-label"
import { HostOption } from "@/components/host-option"
import { HostIconField } from "@/features/hosts/host-icon-field"
import { frames } from "@/test/browser-frames"
import { daemonFetch } from "@/test/browser-setup"

it("fits an icon-only host label and aligns the icon beside a visible host name", async () => {
  daemonFetch.mockResolvedValue(
    Response.json([
      { name: "local", kind: "local", status: "ready" },
      { name: "box", kind: "direct", status: "ready", color: "teal" },
    ]),
  )
  render(
    <QueryClientProvider client={new QueryClient()}>
      <HostLabel host="local" />
      <HostOption name="box" row={undefined} />
    </QueryClientProvider>,
  )
  const label = screen.getByRole("img", { name: "local" })
  expect(label.textContent).toBe("")
  expect(label.getAttribute("title")).toBe("local")
  const localIcon = label.querySelector("svg")
  const nameElement = screen.getByText("box")
  const remoteIcon = nameElement.closest(".gap-2")?.querySelector("svg")
  if (!localIcon || !remoteIcon) throw new Error("Missing host icons")
  await expect.poll(() => remoteIcon.parentElement?.dataset.hostColor).toBe("teal")
  await frames()
  const icon = remoteIcon.getBoundingClientRect()
  const name = nameElement.getBoundingClientRect()
  expect(localIcon.getBoundingClientRect().width).toBeGreaterThan(0)
  expect(icon.width).toBeGreaterThan(0)
  expect(icon.right).toBeLessThan(name.left)
  expect(Math.abs(icon.top + icon.height / 2 - (name.top + name.height / 2))).toBeLessThan(2)
})

it("shows a searchable icon picker within the viewport and focuses its search", async () => {
  render(<HostIconField value="" onChange={() => {}} />)
  fireEvent.click(screen.getByRole("button", { name: "Icon Default" }))
  const search = await screen.findByRole("textbox", { name: "Search icons" })
  await expect.poll(() => document.activeElement).toBe(search)
  fireEvent.change(search, { target: { value: "Turtle" } })
  const choice = await screen.findByRole("button", { name: "turtle" })
  await expect.poll(() => choice.querySelector(".lucide-turtle") !== null).toBe(true)
  await frames()
  const picker = screen.getByRole("dialog", { name: "Host icon" }).getBoundingClientRect()
  expect(picker.top).toBeGreaterThanOrEqual(0)
  expect(picker.left).toBeGreaterThanOrEqual(0)
  expect(picker.right).toBeLessThanOrEqual(window.innerWidth)
  expect(picker.bottom).toBeLessThanOrEqual(window.innerHeight)
})
