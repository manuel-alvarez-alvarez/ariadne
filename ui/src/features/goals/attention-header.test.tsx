// @vitest-environment jsdom
import { fireEvent, screen, waitFor } from "@testing-library/react"
import { beforeEach, expect, it, vi } from "vitest"
import type { AttentionItemDto } from "@/api"
import { aGoal, aSessionPage, aTask, aTaskPage } from "@/test/fixtures"
import { daemonFetch, jsonResponse, renderScreen } from "@/test/harness"
import { AttentionPopover } from "./attention-strip"

const goal = aGoal()
const task = aTask({ goal_id: goal.id })
let recovery: AttentionItemDto[]
let complete = true
let failAttention = false
beforeEach(() => {
  recovery = []
  complete = true
  failAttention = false
  daemonFetch.mockImplementation((input: Request | string | URL) => {
    const url = new URL(
      typeof input === "string" ? input : input instanceof URL ? input : input.url,
    )
    if (url.pathname === "/v1/goals") return Promise.resolve(jsonResponse([goal]))
    if (url.pathname === "/v1/tasks") return Promise.resolve(jsonResponse(aTaskPage([task])))
    if (url.pathname.endsWith("/dismiss")) {
      recovery = recovery.filter(
        (item) =>
          !url.pathname.includes(encodeURIComponent(item.id)) && !url.pathname.includes(item.id),
      )
      return Promise.resolve(new Response(null, { status: 204 }))
    }
    if (url.pathname === "/v1/attention")
      return Promise.resolve(
        failAttention
          ? jsonResponse({ message: "offline" }, 503)
          : jsonResponse({ items: recovery, complete }),
      )
    return Promise.resolve(jsonResponse(aSessionPage([])))
  })
})
function item(
  target: AttentionItemDto["target"] = { kind: "task", task_id: task.id },
): AttentionItemDto {
  return {
    id: "recovery:resource:test",
    occurrence: "",
    producer: "recovery",
    reason: "resource",
    summary: "Resource limit reached",
    required_action: "Free resources",
    since: "2026-01-01T00:00:00Z",
    affected: [],
    target,
  }
}
it("hides after a complete successful empty read", async () => {
  recovery = []
  const { queryClient } = renderScreen(<AttentionPopover />, { route: "/profiles" })
  await waitFor(() => expect(queryClient.isFetching()).toBe(0))
  expect(screen.queryByRole("button", { name: /Needs attention/ })).toBeNull()
})
it("shows a failed attention read with a Retry that reads it again", async () => {
  failAttention = true
  const { queryClient } = renderScreen(<AttentionPopover />, { route: "/profiles" })
  await waitFor(() => expect(queryClient.isFetching()).toBe(0))
  fireEvent.click(screen.getByRole("button", { name: /Needs attention/ }))
  expect(await screen.findByText(/Could not load attention/)).not.toBeNull()

  failAttention = false
  recovery = [item()]
  fireEvent.click(screen.getByRole("button", { name: "Retry" }))
  expect(await screen.findByText("Resource limit reached")).not.toBeNull()
  expect(screen.queryByText(/Could not load attention/)).toBeNull()
})
it("reads an incomplete attention list again on Retry", async () => {
  complete = false
  const { queryClient } = renderScreen(<AttentionPopover />, { route: "/profiles" })
  await waitFor(() => expect(queryClient.isFetching()).toBe(0))
  fireEvent.click(screen.getByRole("button", { name: /Needs attention/ }))
  expect(await screen.findByText(/Could not load attention/)).not.toBeNull()

  complete = true
  recovery = [item()]
  fireEvent.click(screen.getByRole("button", { name: "Retry" }))
  expect(await screen.findByText("Resource limit reached")).not.toBeNull()
  expect(screen.queryByText(/Could not load attention/)).toBeNull()
})
it("opens the item target, closes on selection, and closes on Escape", async () => {
  recovery = [item()]
  renderScreen(<AttentionPopover />, { route: "/profiles" })
  const trigger = await screen.findByRole("button", { name: /Needs attention/ })
  fireEvent.click(trigger)
  expect(await screen.findByText("Resource limit reached")).not.toBeNull()
  fireEvent.keyDown(document, { key: "Escape" })
  await waitFor(() => expect(screen.queryByText("Resource limit reached")).toBeNull())
  fireEvent.click(trigger)
  fireEvent.click(await screen.findByText("Resource limit reached"))
  await waitFor(() => expect(screen.queryByText("Resource limit reached")).toBeNull())
})
it("opens a drawer from View all and filters a goal-less item by goal", async () => {
  recovery = [item()]
  renderScreen(<AttentionPopover />, { route: "/profiles" })
  fireEvent.click(await screen.findByRole("button", { name: /Needs attention/ }))
  expect((await screen.findByRole("button", { name: "View all" })).textContent).toBe("")
  fireEvent.click(await screen.findByRole("button", { name: "View all" }))
  expect(await screen.findByText("Showing 1 of 1")).not.toBeNull()
  expect(screen.getAllByText("Free resources").length).toBeGreaterThan(0)
  fireEvent.change(screen.getByLabelText("Goal"), { target: { value: "__no_goal__" } })
  expect(await screen.findByText("Showing 1 of 1")).not.toBeNull()
  fireEvent.change(screen.getByLabelText("Reason"), { target: { value: "recovery:resource" } })
  expect(screen.getByText("Resource limit reached")).not.toBeNull()
})

async function openDrawer() {
  const trigger = await screen.findByRole("button", { name: /Needs attention/ })
  fireEvent.click(trigger)
  fireEvent.click(await screen.findByRole("button", { name: "View all" }))
  return trigger
}
it("labels a console row and a task row by where each one navigates", async () => {
  recovery = [
    item({ kind: "console", session_id: "01JSESS0000000000000000009" }),
    { ...item(), id: "recovery:resource:other", summary: "Other limit" },
  ]
  renderScreen(<AttentionPopover />, { route: "/profiles" })
  await openDrawer()
  expect(await screen.findByRole("button", { name: "Open console" })).not.toBeNull()
  expect(screen.getByRole("button", { name: "Open task" })).not.toBeNull()
})
it("navigates to the row target from the drawer and closes it", async () => {
  recovery = [item()]
  const { location } = renderScreen(<AttentionPopover />, { route: "/profiles" })
  await openDrawer()
  fireEvent.click(await screen.findByRole("button", { name: "Open task" }))
  await waitFor(() => expect(screen.queryByText("Showing 1 of 1")).toBeNull())
  expect(location.url).toContain(`task=${task.id}`)
})
it("returns focus to the trigger when the drawer closes", async () => {
  recovery = [item()]
  renderScreen(<AttentionPopover />, { route: "/profiles" })
  const trigger = await openDrawer()
  await screen.findByText("Showing 1 of 1")
  fireEvent.keyDown(document, { key: "Escape" })
  await waitFor(() => expect(screen.queryByText("Showing 1 of 1")).toBeNull())
  await waitFor(() => expect(document.activeElement).toBe(trigger))
})
it("narrows the drawer list by reason and counts what is shown", async () => {
  recovery = [
    item(),
    { ...item(), id: "recovery:access:other", reason: "access", summary: "Sign in to continue" },
  ]
  renderScreen(<AttentionPopover />, { route: "/profiles" })
  await openDrawer()
  expect(await screen.findByText("Showing 2 of 2")).not.toBeNull()
  fireEvent.change(screen.getByLabelText("Reason"), { target: { value: "recovery:access" } })
  expect(screen.getByText("Showing 1 of 2")).not.toBeNull()
  expect(screen.queryByText("Resource limit reached")).toBeNull()
})
it("keeps items and reports a partial read in the drawer", async () => {
  recovery = [item()]
  complete = false
  renderScreen(<AttentionPopover />, { route: "/profiles" })
  await openDrawer()
  expect(await screen.findByText(/Some items could not load/)).not.toBeNull()
  expect(screen.getByText("Showing 1 of 1")).not.toBeNull()
})
it("reports a failed read in the drawer when nothing loaded", async () => {
  failAttention = true
  renderScreen(<AttentionPopover />, { route: "/profiles" })
  await openDrawer()
  expect(await screen.findByText(/Could not load attention/)).not.toBeNull()
})
it("does not return focus to the trigger after a row is picked", async () => {
  recovery = [item({ kind: "console", session_id: "01JSESS0000000000000000009" })]
  renderScreen(<AttentionPopover />, { route: "/profiles" })
  const trigger = await openDrawer()
  const refocus = vi.spyOn(trigger, "focus")
  fireEvent.click(await screen.findByRole("button", { name: "Open console" }))
  await waitFor(() => expect(screen.queryByText("Showing 1 of 1")).toBeNull())
  expect(refocus).not.toHaveBeenCalled()
})
it("drops a filter whose last item resolved instead of hiding every row", async () => {
  recovery = [
    item(),
    { ...item(), id: "recovery:access:other", reason: "access", summary: "Sign in to continue" },
  ]
  const { queryClient } = renderScreen(<AttentionPopover />, { route: "/profiles" })
  await openDrawer()
  await screen.findByText("Showing 2 of 2")
  fireEvent.change(screen.getByLabelText("Reason"), { target: { value: "recovery:access" } })
  expect(screen.getByText("Showing 1 of 2")).not.toBeNull()
  recovery = [item()]
  await queryClient.invalidateQueries()
  expect(await screen.findByText("Showing 1 of 1")).not.toBeNull()
  expect((screen.getByLabelText("Reason") as HTMLSelectElement).value).toBe("")
})

it("dismisses one item immediately and updates the shared count", async () => {
  recovery = [item()]
  renderScreen(<AttentionPopover />, { route: "/profiles" })
  fireEvent.click(await screen.findByRole("button", { name: /Needs attention/ }))
  fireEvent.click(await screen.findByRole("button", { name: "Dismiss" }))
  await waitFor(() => expect(screen.queryByRole("button", { name: /Needs attention/ })).toBeNull())
  expect(recovery).toEqual([])
})

it("dismisses directly from the expanded drawer", async () => {
  recovery = [item()]
  renderScreen(<AttentionPopover />, { route: "/profiles" })
  fireEvent.click(await screen.findByRole("button", { name: /Needs attention/ }))
  fireEvent.click(await screen.findByRole("button", { name: "View all" }))
  fireEvent.click(await screen.findByRole("button", { name: "Dismiss" }))
  await waitFor(() => expect(recovery).toEqual([]))
  await waitFor(() => expect(screen.queryByText("Resource limit reached")).toBeNull())
})

it("opens agent settings for quota recovery", async () => {
  recovery = [item({ kind: "settings", section: "agents" })]
  const { location } = renderScreen(<AttentionPopover />, { route: "/sessions" })
  await openDrawer()
  fireEvent.click(await screen.findByRole("button", { name: "Open agents" }))
  expect(location.url).toBe("/agents")
})

it("opens the active goal for orchestrator recovery from the sessions screen", async () => {
  recovery = [item({ kind: "goal", goal_id: goal.id })]
  const { location } = renderScreen(<AttentionPopover />, { route: "/sessions" })
  await openDrawer()
  fireEvent.click(await screen.findByRole("button", { name: "Open goal" }))
  expect(location.url).toBe(`/goals?goal=${goal.id}`)
})
