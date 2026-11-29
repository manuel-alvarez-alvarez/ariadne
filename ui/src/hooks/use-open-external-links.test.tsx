// @vitest-environment jsdom

import { fireEvent, render, screen } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { afterEach, expect, it, vi } from "vitest"

import { useOpenExternalLinks } from "./use-open-external-links"

const { isTauri, openUrl } = vi.hoisted(() => ({
  isTauri: vi.fn(() => true),
  openUrl: vi.fn(),
}))

vi.mock("@tauri-apps/api/core", () => ({ isTauri }))
vi.mock("@tauri-apps/plugin-opener", () => ({ openUrl }))

function Screen() {
  useOpenExternalLinks()
  return (
    <>
      <a href="https://example.com/pr/1">Pull request</a>
      <a href="https://example.com/direct">https://example.com/direct</a>
      <a href="mailto:security@example.com">Report a problem</a>
      <a href="file:///tmp/secret">File</a>
      <a href="https://example.com/blocked-script">Script</a>
      <a href="ariadne://settings">Custom</a>
      <a href="#/goals">Goals</a>
    </>
  )
}

function mount() {
  isTauri.mockReturnValue(true)
  openUrl.mockClear()
  const view = render(<Screen />)
  view.getByText("Script").setAttribute("href", ["java", "script:alert('unsafe')"].join(""))
  return view
}

afterEach(() => {
  vi.restoreAllMocks()
})

it("opens an external link directly, whatever its text says", async () => {
  const user = userEvent.setup({ delay: null })
  const { getByText } = mount()

  await user.click(getByText("Pull request"))

  expect(openUrl).toHaveBeenCalledWith("https://example.com/pr/1")
  expect(screen.queryByRole("dialog")).toBeNull()
})

it("opens a mailto link directly", async () => {
  const user = userEvent.setup({ delay: null })
  const { getByText } = mount()

  await user.click(getByText("Report a problem"))

  expect(openUrl).toHaveBeenCalledWith("mailto:security@example.com")
  expect(screen.queryByRole("dialog")).toBeNull()
})

it("blocks unsafe link schemes before the webview follows them", () => {
  const { getByText } = mount()

  for (const label of ["File", "Script", "Custom"]) {
    expect(fireEvent.click(getByText(label))).toBe(false)
  }

  expect(openUrl).not.toHaveBeenCalled()
})

it("ignores an internal link", async () => {
  const user = userEvent.setup({ delay: null })
  const { getByText } = mount()

  await user.click(getByText("Goals"))

  expect(openUrl).not.toHaveBeenCalled()
})

it("leaves a same-origin Tauri fragment link alone", () => {
  mount()
  const target = document.createElement("span")
  const anchor = {
    href: "tauri://localhost/#goals",
    origin: window.location.origin,
    protocol: "tauri:",
    textContent: "Goals",
  } as HTMLAnchorElement
  vi.spyOn(target, "closest").mockReturnValue(anchor)
  document.body.append(target)

  expect(fireEvent.click(target)).toBe(true)
  expect(openUrl).not.toHaveBeenCalled()

  target.remove()
})

it("leaves a plain browser's link behavior alone", async () => {
  isTauri.mockReturnValue(false)
  const user = userEvent.setup({ delay: null })
  const { getByText } = render(<Screen />)

  await user.click(getByText("Pull request"))

  expect(openUrl).not.toHaveBeenCalled()
})
