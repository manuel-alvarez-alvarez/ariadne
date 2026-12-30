/**
 * The toolbar of the worktree browser in real layout, in Chromium and WebKit:
 * no state of the explanation adds a row or a pane to the browser, at any width.
 */

import { cleanup, fireEvent, screen } from "@testing-library/react"
import { afterEach, expect, it } from "vitest"

import { aStep, LINES, mount, settle } from "@/test/worktree-browser-kit"

afterEach(cleanup)

/** The narrowest inspector is 24rem; its border and its padding take 33 pixels. */
const NARROWEST = 24 * 16 - 33
/** The inspector as it opens the first time. */
const DEFAULT = 576 - 33

/** The width from which the choice of files and Wrap are inline: 32rem. */
const INLINE = 512
/** From the narrowest inspector to past the widest toolbar, and each side of the menu. */
const WIDTHS = [
  ...Array.from({ length: 26 }, (_, index) => NARROWEST + index * 16),
  INLINE - 1,
  INLINE,
  450,
  ...Array.from({ length: 8 }, (_, index) => 465 + index),
  DEFAULT,
].sort((one, other) => one - other)

/** The toolbar is what these cases measure, so the file and its cards are short. */
const SHORT = [
  "diff --git a/src/big.ts b/src/big.ts",
  "new file mode 100644",
  "--- /dev/null",
  "+++ b/src/big.ts",
  "@@ -0,0 +1,12 @@",
  ...LINES.slice(0, 12).map((line) => `+${line}`),
  "",
].join("\n")
const TWELVE = Array.from({ length: 12 }, (_, index) => ({
  ...aStep(`Card ${index + 1}`, index + 1),
  body: "What it does.",
}))

/** A control of the toolbar, also one the width hides, which has no accessible name. */
function controlOf(toolbar: HTMLElement, name: string): HTMLElement {
  const found = [...toolbar.querySelectorAll("button")].find(
    (each) => (each.getAttribute("aria-label") ?? each.textContent) === name,
  )
  if (!found) throw new Error(`no ${name} in the toolbar`)
  return found
}

/** Whether the toolbar draws a control with this name, inside its own box. */
function shows(toolbar: HTMLElement, name: string): boolean {
  const box = controlOf(toolbar, name).getBoundingClientRect()
  return box.width > 0 && box.right <= toolbar.getBoundingClientRect().right
}

const never = () => new Promise<never>(() => {})
const RUNNING = { status: "running", steps: [] }
const FAILED = { status: "failed", steps: [], error: "it quit" }
const OLD_HEAD = { head_sha: "c".repeat(40) }

/**
 * Every state of the control: what the daemon answers, and what the control
 * then says. The first one is of a change with no explanation, and each other
 * one has the same toolbar at each width.
 */
const STATES: {
  state: string
  says: RegExp
  change: Parameters<typeof mount>[0]
  /** The reader is on the last step. */
  last?: boolean
  /** The notice row of the state is under the toolbar. */
  notice?: boolean
}[] = [
  { state: "no", says: /^Explain$/, change: { explanation: null } },
  { state: "an unread", says: /^$/, change: { explanation: never } },
  { state: "a running", says: /^Explaining…$/, change: { explanation: RUNNING } },
  { state: "a done", says: /^12 steps$/, change: {} },
  { state: "a read", says: /^Step 12 of 12$/, change: {}, last: true },
  {
    state: "a read, with comments to come,",
    says: /^Step 12 of 12$/,
    change: { comments: never },
    last: true,
  },
  {
    state: "an outdated",
    says: /^Step 12 of 12$/,
    change: { explanation: OLD_HEAD },
    last: true,
    notice: true,
  },
  { state: "a failed", says: /^Explain$/, change: { explanation: FAILED }, notice: true },
  {
    state: "a failed and outdated",
    says: /^Explain$/,
    change: { explanation: { ...FAILED, ...OLD_HEAD } },
    notice: true,
  },
]

const PLACES = [
  { files: 1, expanded: false },
  { files: 2, expanded: false },
  { files: 1, expanded: true },
] as const

it.each(STATES.flatMap((each) => PLACES.map((place) => ({ ...each, ...place }))))(
  "gives $state explanation no row and no pane at any width, with files $files and expanded $expanded",
  async ({ says, change, last = false, notice = false, files: count, expanded }) => {
    mount({
      explained: true,
      files: count,
      steps: TWELVE,
      diff: SHORT,
      comments: async () => [],
      width: DEFAULT,
      ...change,
    })
    let frame = screen.getByTestId("box")
    if (expanded) {
      const lift = await screen.findByRole("button", { name: "Expand the diff" })
      await expect.poll(() => (lift as HTMLButtonElement).disabled).toBe(false)
      fireEvent.click(lift)
      frame = await screen.findByRole("dialog")
      settle(frame)
    }
    if (last) {
      fireEvent.click(await screen.findByRole("button", { name: /12 steps$/ }))
      fireEvent.click(await screen.findByRole("button", { name: /Card 12/ }))
    }
    if (change?.explanation === never) await screen.findByLabelText("Loading explanation")
    else await screen.findByText(says)
    const reading = () => screen.queryByLabelText("Loading review comments") !== null
    await expect.poll(reading).toBe(change?.comments === never)

    const toolbar = screen.getByTestId("diff-toolbar")
    const files = screen.getByRole("navigation", { name: "Files of the change" })
    // The dialog is as wide as the window, and its width would move over time.
    Object.assign(frame.style, { maxWidth: "none", transition: "none" })
    const inset = frame.offsetWidth - toolbar.offsetWidth
    const found = WIDTHS.map((width) => {
      frame.style.width = `${width + inset}px`
      const row = toolbar.firstElementChild as HTMLElement
      const between = files.getBoundingClientRect().top - toolbar.getBoundingClientRect().bottom
      return {
        width: toolbar.offsetWidth,
        height: toolbar.offsetHeight,
        // The count gives way to the controls, and no control leaves the row.
        inside:
          row.scrollWidth <= row.clientWidth &&
          [...row.children].every(
            (each) => each.getBoundingClientRect().right <= row.getBoundingClientRect().right,
          ),
        inline: ["Changed only", "All files", "Wrap"].every((name) => shows(toolbar, name)),
        menu: shows(toolbar, "More diff options"),
        // The gap of the browser alone is between the toolbar and the files.
        apart: Math.round(between) > 12,
      }
    })
    // One row at each width, and the width alone decides what is in the menu.
    expect(found).toEqual(
      WIDTHS.map((width) => ({
        width,
        height: 28,
        inside: true,
        inline: width >= INLINE,
        menu: width < INLINE,
        apart: notice,
      })),
    )
  },
)

it("chooses the files and the wrap from the menu of a narrow toolbar", async () => {
  mount({ files: 2, width: NARROWEST })
  const toolbar = await screen.findByTestId("diff-toolbar")
  const trigger = screen.getByRole("button", { name: "More diff options" })
  const inline = (name: string) => controlOf(toolbar, name)
  await expect.poll(() => (trigger as HTMLButtonElement).disabled).toBe(false)

  fireEvent.click(trigger)
  fireEvent.click(await screen.findByRole("menuitemradio", { name: "All files" }))
  await expect.poll(() => inline("All files").getAttribute("aria-pressed")).toBe("true")
  const wrapped = inline("Wrap").getAttribute("aria-pressed")
  fireEvent.click(await screen.findByRole("menuitemcheckbox", { name: "Wrap" }))
  await expect.poll(() => inline("Wrap").getAttribute("aria-pressed")).not.toBe(wrapped)
})
