/**
 * The New dialog in real layout, in Chromium and WebKit, at the narrowest
 * window the app has: `minWidth` by `minHeight` of `src-tauri/tauri.conf.json`.
 * jsdom lays nothing out, so only this proves that no setting is cut off.
 */

import { QueryClient, QueryClientProvider } from "@tanstack/react-query"
import { fireEvent, render, screen, waitFor, within } from "@testing-library/react"
import { MemoryRouter } from "react-router-dom"
import { beforeEach, expect, it } from "vitest"
import { page, userEvent } from "vitest/browser"

import { TooltipProvider } from "@/components/ui/tooltip"
import { PinPicker } from "@/features/models/pin-picker"
import { useSettingsStore } from "@/stores/settings"
import { frames } from "@/test/browser-frames"
import { daemonFetch } from "@/test/browser-setup"
import { aModel, anEffort, aRepository, aStep, aWorkflow } from "@/test/fixtures"
import tauri from "../../../src-tauri/tauri.conf.json"
import type { SavedChoices } from "./choices"
import { NewDialogProvider } from "./new-dialog-provider"
import { useOpenNew } from "./open-new-context"

const [WINDOW] = tauri.app.windows
const HOST = "desktop-build-worker-west-01"
const LOCAL = {
  name: "local",
  kind: "local",
  status: "ready",
  endpoint: "http://127.0.0.1:7676",
  sync: { state: "in_sync", missing_repositories: [], skipped_permissions: 0 },
}
/** The widest load a host can show, held for a long reason. */
const HELD = {
  stats: {
    sampled_at: "2026-12-30T10:00:00Z",
    cpu_percent: 100,
    load_per_core: 12,
    cores: 8,
    memory_used_percent: 100,
    memory_total_bytes: 16 * 1024 ** 3,
    memory_available_bytes: 0,
    swap_used_bytes: 0,
    disk_free_bytes: 99.9 * 1024 ** 3,
    disk_total_bytes: 500 * 1024 ** 3,
  },
  pressure: { level: "hold", cpu: "hold", load: "hold", memory: "hold", swap: "ok", disk: "ok" },
  held: true,
  held_reason: "CPU 100 %, load 12 per core, memory 100 %",
} as const
const MODEL = aModel({
  id: "claude-agent-acp:claude-sonnet-5-with-a-long-name",
  efforts: [anEffort({ id: "medium" })],
})
const step = (id: string, title: string) =>
  aStep({
    id,
    title,
    description: "",
    skills: [id],
    ranks: [],
  })
const WORKFLOW = aWorkflow({
  name: "develop-review-babysit-pr",
  description:
    "Build the task, review the change, then keep its pull request answered, checked and current until it merges.",
  steps: [step("develop", "Develop"), step("review", "Review"), step("babysit", "Babysit")],
})
const REPOSITORIES = ["ariadne", "a-website-with-a-long-folder-name"].map((name) =>
  aRepository({
    id: name,
    path: `/Users/me/dev/workspace/${name}`,
    default_workflow: WORKFLOW.name,
  }),
)

const pin = { host: HOST, model: MODEL.id, effort: "medium" }
const CHOICES: SavedChoices = {
  host: HOST,
  repository: "a-website-with-a-long-folder-name",
  agents: Object.fromEntries(
    ["develop", "review", "babysit"].map((id) => [`${WORKFLOW.name}/${id}`, { pin, skills: null }]),
  ),
}

function Opener() {
  const openNew = useOpenNew()
  return (
    <button type="button" onClick={() => openNew({})}>
      Open New
    </button>
  )
}

async function open() {
  await page.viewport(WINDOW?.minWidth ?? 0, WINDOW?.minHeight ?? 0)
  useSettingsStore.setState({ newChoices: CHOICES })
  render(
    <QueryClientProvider
      client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}
    >
      <TooltipProvider>
        <MemoryRouter>
          <NewDialogProvider>
            <Opener />
          </NewDialogProvider>
        </MemoryRouter>
      </TooltipProvider>
    </QueryClientProvider>,
  )
  fireEvent.click(screen.getByRole("button", { name: "Open New" }))
  const dialog = await screen.findByRole("dialog", { name: "New task" })
  // Every setting has its value, and the dialog its last size.
  await waitFor(() => expect(dialog.querySelector('[data-slot="skeleton"]')).toBeNull())
  await expect.poll(() => dialog.getAnimations().length).toBe(0)
  await frames()
  return dialog
}

beforeEach(() => {
  localStorage.clear()
  daemonFetch.mockImplementation(async (input) => {
    const url = new URL(input instanceof Request ? input.url : String(input))
    const path = url.pathname.replace(/^\/worker/, "")
    const answers: Record<string, unknown> = {
      "/v1/hosts": [
        LOCAL,
        { ...LOCAL, ...HELD, name: HOST, kind: "direct", endpoint: "http://127.0.0.1:7676/worker" },
      ],
      "/v1/repositories": REPOSITORIES,
      "/v1/workflows": [WORKFLOW],
      "/v1/models": [MODEL],
    }
    return Response.json(answers[path] ?? [])
  })
})

it("shows each setting and the last agent row at 900 by 600", async () => {
  expect([WINDOW?.minWidth, WINDOW?.minHeight]).toEqual([900, 600])
  const dialog = await open()
  const box = dialog.getBoundingClientRect()
  expect(box.left).toBeGreaterThanOrEqual(0)
  expect(box.right).toBeLessThanOrEqual(window.innerWidth)
  expect(box.top).toBeGreaterThanOrEqual(0)
  expect(box.bottom).toBeLessThanOrEqual(window.innerHeight)

  const row = dialog.querySelector('[data-slot="new-settings"]') as HTMLElement
  const body = row.closest('[data-slot="field-group"]') as HTMLElement
  const view = body.getBoundingClientRect()
  expect(body.scrollWidth).toBeLessThanOrEqual(body.clientWidth)
  const settings = [...row.children].map((one) => one.getBoundingClientRect())
  expect(settings).toHaveLength(3)
  // Side by side, each inside the part of the form on screen.
  expect(new Set(settings.map((one) => Math.round(one.top))).size).toBe(1)
  for (const [index, setting] of settings.entries()) {
    expect(setting.left).toBeGreaterThanOrEqual(
      index ? (settings[index - 1]?.right ?? 0) : view.left,
    )
    expect(setting.right).toBeLessThanOrEqual(view.right + 1)
    expect(setting.bottom).toBeLessThanOrEqual(view.bottom + 1)
  }
  // A workflow name too long for its setting says so with an ellipsis.
  const workflow = row.querySelector("#new-workflow [data-slot=select-value]") as HTMLElement
  expect(getComputedStyle(workflow).textOverflow).toBe("ellipsis")
  expect(getComputedStyle(workflow).display).toBe("block")
  // No control is wider than its setting.
  for (const control of row.querySelectorAll("button, [data-slot=badge]")) {
    const setting = control.closest('[data-slot="field"]')?.getBoundingClientRect()
    const drawn = control.getBoundingClientRect()
    expect(drawn.left, control.textContent ?? "").toBeGreaterThanOrEqual((setting?.left ?? 0) - 1)
    expect(drawn.right, control.textContent ?? "").toBeLessThanOrEqual((setting?.right ?? 0) + 1)
  }

  // The last agent row comes into view by scrolling, with its copy action.
  const last = screen.getByRole("button", { name: "Babysit runs on" })
  last.scrollIntoView({ block: "nearest" })
  await frames()
  const copy = screen.getByRole("button", { name: "Use for all steps: the model of Babysit" })
  for (const control of [last, copy]) {
    const drawn = control.getBoundingClientRect()
    expect(drawn.width).toBeGreaterThan(0)
    expect(drawn.bottom).toBeLessThanOrEqual(view.bottom + 1)
    expect(drawn.right).toBeLessThanOrEqual(view.right + 1)
  }
  expect(last.getBoundingClientRect().right).toBeLessThanOrEqual(copy.getBoundingClientRect().left)

  const effort = [...last.querySelectorAll("span")].find((one) => one.textContent === "medium")
  const chevron = last.querySelector(":scope > svg") as SVGElement
  expect(effort?.getBoundingClientRect().right).toBeLessThanOrEqual(
    chevron.getBoundingClientRect().left + 1,
  )
})

it("opens with the keyboard in the description", async () => {
  await open()
  await expect.element(page.getByRole("textbox", { name: "Description" })).toHaveFocus()
})

it("shows the description and the steps of a workflow whole in its list", async () => {
  const dialog = await open()
  await userEvent.click(within(dialog).getByRole("combobox", { name: "Workflow" }))
  const option = await screen.findByRole("option", { name: new RegExp(WORKFLOW.name) })
  await expect
    .poll(() => option.closest('[data-slot="select-content"]')?.getAnimations().length)
    .toBe(0)
  await frames()
  const row = option.getBoundingClientRect()
  expect(row.left).toBeGreaterThanOrEqual(0)
  expect(row.right).toBeLessThanOrEqual(window.innerWidth)
  for (const text of [WORKFLOW.name, WORKFLOW.description ?? "", "Develop · Review · Babysit"]) {
    const line = within(option).getByText(text)
    expect(line.scrollWidth, `${text} is not cut`).toBeLessThanOrEqual(line.clientWidth + 1)
    const drawn = line.getBoundingClientRect()
    expect(drawn.width).toBeGreaterThan(0)
    expect(drawn.right).toBeLessThanOrEqual(row.right + 1)
    expect(drawn.bottom).toBeLessThanOrEqual(row.bottom + 1)
  }
})

/** Every text of a host's row is drawn whole, inside the row and the window. */
function expectWhole(option: HTMLElement) {
  const row = option.getBoundingClientRect()
  expect(row.left).toBeGreaterThanOrEqual(0)
  expect(row.right).toBeLessThanOrEqual(window.innerWidth)
  for (const text of [HOST, "Held", /^CPU 100%/, /^New work waits/]) {
    const line = within(option).getByText(text)
    expect(line.scrollWidth, `${text} is not cut`).toBeLessThanOrEqual(line.clientWidth + 1)
    const drawn = line.getBoundingClientRect()
    expect(drawn.width).toBeGreaterThan(0)
    expect(drawn.left).toBeGreaterThanOrEqual(row.left)
    expect(drawn.right).toBeLessThanOrEqual(row.right + 1)
  }
}

it("shows the load and the hold of a host whole in the host list", async () => {
  const dialog = await open()
  await userEvent.click(within(dialog).getByRole("combobox", { name: "Host" }))
  const option = await screen.findByRole("option", { name: new RegExp(HOST) })
  await expect
    .poll(() => option.closest('[data-slot="select-content"]')?.getAnimations().length)
    .toBe(0)
  await frames()
  expectWhole(option)
})

it("shows the load and the hold of a host whole in the host column of the model picker", async () => {
  await page.viewport(WINDOW?.minWidth ?? 0, WINDOW?.minHeight ?? 0)
  render(
    <QueryClientProvider client={new QueryClient()}>
      <PinPicker
        host="local"
        hosts={[{ host: "local" }, { host: HOST, load: HELD }]}
        label="Model"
        model=""
        effort=""
        onChange={() => {}}
        models={[MODEL]}
      />
    </QueryClientProvider>,
  )
  await userEvent.click(screen.getByRole("button", { name: "Model" }))
  const option = await screen.findByRole("option", { name: new RegExp(HOST) })
  await frames()
  expectWhole(option)
  const column = option.parentElement?.parentElement as HTMLElement
  expect(column.scrollWidth).toBeLessThanOrEqual(column.clientWidth)
})

it("shows the base field whole in the smallest window", async () => {
  const dialog = await open()
  const field = within(dialog).getByRole("textbox", { name: "Base branch" })
  const body = field.closest('[data-slot="field-group"]') as HTMLElement
  const view = body.getBoundingClientRect()
  const drawn = field.getBoundingClientRect()
  expect(drawn.height).toBeGreaterThan(0)
  expect(drawn.left).toBeGreaterThanOrEqual(view.left)
  expect(drawn.right).toBeLessThanOrEqual(view.right + 1)
  expect(drawn.top).toBeGreaterThanOrEqual(view.top)
  expect(drawn.bottom).toBeLessThanOrEqual(view.bottom + 1)
  // On a line of its own, under the settings row.
  const row = dialog.querySelector('[data-slot="new-settings"]') as HTMLElement
  expect(drawn.top).toBeGreaterThanOrEqual(row.getBoundingClientRect().bottom)
})
