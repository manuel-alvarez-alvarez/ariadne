/**
 * The New dialog in real layout, in Chromium and WebKit, at the narrowest
 * window the app has: `minWidth` by `minHeight` of `src-tauri/tauri.conf.json`.
 * jsdom lays nothing out, so only this proves that no setting is cut off.
 */

import { QueryClient, QueryClientProvider } from "@tanstack/react-query"
import { fireEvent, render, screen, waitFor } from "@testing-library/react"
import { MemoryRouter } from "react-router-dom"
import { beforeEach, expect, it } from "vitest"
import { page, userEvent } from "vitest/browser"

import { TooltipProvider } from "@/components/ui/tooltip"
import { useSettingsStore } from "@/stores/settings"
import { frames } from "@/test/browser-frames"
import { daemonFetch } from "@/test/browser-setup"
import { aModel, anEffort, aRepository, aWorkflow } from "@/test/fixtures"
import tauri from "../../../src-tauri/tauri.conf.json"
import type { NewKind, SavedChoices } from "./choices"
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
const MODEL = aModel({
  id: "claude-agent-acp:claude-sonnet-5-with-a-long-name",
  efforts: [anEffort({ id: "medium" })],
})
const step = (id: string, title: string) => ({
  id,
  title,
  description: "",
  skills: [id],
  ranks: [],
})
const WORKFLOW = aWorkflow({
  name: "develop-review-babysit-pr",
  steps: [step("develop", "Develop"), step("review", "Review"), step("babysit", "Babysit")],
})
const REPOSITORIES = ["ariadne", "a-website-with-a-long-folder-name"].map((name) =>
  aRepository({ id: name, path: `/Users/me/dev/workspace/${name}`, default_workflow: undefined }),
)

const pin = { host: HOST, model: MODEL.id, effort: "medium" }
const CHOICES: SavedChoices = {
  host: HOST,
  repositories: REPOSITORIES.map(({ id }) => ({ host: HOST, id })),
  workflow: WORKFLOW.name,
  agents: Object.fromEntries(
    ["-/", ...["develop", "review", "babysit"].map((id) => `${WORKFLOW.name}/${id}`)].map((key) => [
      key,
      { pin, skills: null },
    ]),
  ),
}

function Opener({ kind }: { kind: NewKind }) {
  const openNew = useOpenNew()
  return (
    <button type="button" onClick={() => openNew({ kind })}>
      Open New
    </button>
  )
}

async function open(kind: NewKind) {
  await page.viewport(WINDOW?.minWidth ?? 0, WINDOW?.minHeight ?? 0)
  const local = { ...CHOICES, repositories: REPOSITORIES.map(({ id }) => ({ host: "local", id })) }
  useSettingsStore.setState({ newChoices: { session: local, task: local, goal: CHOICES } })
  render(
    <QueryClientProvider
      client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}
    >
      <TooltipProvider>
        <MemoryRouter>
          <NewDialogProvider>
            <Opener kind={kind} />
          </NewDialogProvider>
        </MemoryRouter>
      </TooltipProvider>
    </QueryClientProvider>,
  )
  fireEvent.click(screen.getByRole("button", { name: "Open New" }))
  const dialog = await screen.findByRole("dialog", { name: `New ${kind}` })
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
        { ...LOCAL, name: HOST, kind: "direct", endpoint: "http://127.0.0.1:7676/worker" },
      ],
      "/v1/repositories": REPOSITORIES,
      "/v1/workflows": [WORKFLOW],
      "/v1/models": [MODEL],
    }
    return Response.json(answers[path] ?? [])
  })
})

it.each([
  ["session", 3],
  ["task", 3],
  ["goal", 4],
] as const)("shows every setting of a %s whole at the narrowest window", async (kind, count) => {
  const dialog = await open(kind)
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
  expect(settings).toHaveLength(count)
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
  const workflow = row.querySelector("#new-workflow [data-slot=select-value]")
  if (workflow) {
    expect(getComputedStyle(workflow).textOverflow).toBe("ellipsis")
    expect(getComputedStyle(workflow).display).toBe("block")
  }
  // No control is wider than its setting.
  for (const control of row.querySelectorAll("button, [data-slot=badge]")) {
    const setting = control.closest('[data-slot="field"]')?.getBoundingClientRect()
    const drawn = control.getBoundingClientRect()
    expect(drawn.left, control.textContent ?? "").toBeGreaterThanOrEqual((setting?.left ?? 0) - 1)
    expect(drawn.right, control.textContent ?? "").toBeLessThanOrEqual((setting?.right ?? 0) + 1)
  }
})

it("shows the effort of a long model whole, and reaches the last agent row by scrolling", async () => {
  const dialog = await open("task")
  const body = dialog.querySelector('[data-slot="field-group"]') as HTMLElement
  const last = screen.getByRole("button", { name: "Babysit runs on" })
  last.scrollIntoView({ block: "nearest" })
  await frames()
  const view = body.getBoundingClientRect()
  const drawn = last.getBoundingClientRect()
  expect(drawn.bottom).toBeLessThanOrEqual(view.bottom + 1)
  expect(drawn.right).toBeLessThanOrEqual(view.right + 1)

  const effort = [...last.querySelectorAll("span")].find((one) => one.textContent === "medium")
  const chevron = last.querySelector(":scope > svg") as SVGElement
  expect(effort?.getBoundingClientRect().right).toBeLessThanOrEqual(
    chevron.getBoundingClientRect().left + 1,
  )
})

it("opens with the keyboard in the description, and changes kind with its chord", async () => {
  await open("goal")
  await expect.element(page.getByRole("textbox", { name: "Description" })).toHaveFocus()
  await userEvent.keyboard("{Control>}1{/Control}")
  await expect.element(page.getByRole("dialog", { name: "New session" })).toBeVisible()
  await expect.element(page.getByRole("textbox", { name: "Description" })).toHaveFocus()
})
