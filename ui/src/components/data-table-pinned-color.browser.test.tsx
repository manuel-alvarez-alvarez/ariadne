import { render, screen } from "@testing-library/react"
import { afterEach, describe, expect, it } from "vitest"
import { page, userEvent } from "vitest/browser"

import { DataTable } from "./data-table"
import { TableCell, TableRow } from "./ui/table"

const ROWS = ["Plain", "Selected", "Open menu"]

// A slow transition, so a test can stop it at any point and read the colors.
const SLOW = "tr { transition-duration: 100s !important }"

afterEach(() => document.documentElement.classList.remove("dark"))

function renderTable() {
  render(
    <div style={{ width: "33.9rem" }}>
      <style>{SLOW}</style>
      <button type="button">Outside</button>
      <DataTable
        pinnedEnd
        columns={[{ header: "Item", className: "min-w-[48rem]" }, {}]}
        query={{ data: ROWS, isPending: false }}
        errorTitle="Could not load items"
        empty="No items"
        rowKey={(row) => row}
        renderRow={(row) => (
          <TableRow
            aria-label={row}
            data-table-row
            data-state={row === "Selected" ? "selected" : undefined}
          >
            <TableCell>
              {/* Black content that lies under the pinned cell. */}
              <div className="h-6 w-full bg-black" />
            </TableCell>
            <TableCell>
              <button type="button" aria-expanded={row === "Open menu"} className="size-6" />
            </TableCell>
          </TableRow>
        )}
      />
    </div>,
  )
}

/** Stop each running transition at a part of its time, and draw it. */
async function seek(part: number) {
  for (const animation of document.getAnimations()) {
    animation.pause()
    animation.currentTime = part * Number(animation.effect?.getComputedTiming().duration)
  }
  await new Promise((resolve) => requestAnimationFrame(() => requestAnimationFrame(resolve)))
}

/** Wait until the row starts to fade. */
const fading = (row: Element) => expect.poll(() => row.getAnimations().length).toBeGreaterThan(0)

/** The colors on screen of the row beside the content and of its pinned cell. */
async function painted(row: HTMLTableRowElement) {
  const port = row.closest("table")?.parentElement as HTMLElement
  const shot = await page.elementLocator(port).screenshot({ base64: true, save: false })
  const image = new Image()
  image.src = `data:image/png;base64,${shot}`
  await image.decode()
  const canvas = document.createElement("canvas")
  canvas.width = image.width
  canvas.height = image.height
  const context = canvas.getContext("2d") as CanvasRenderingContext2D
  context.drawImage(image, 0, 0)
  const frame = port.getBoundingClientRect()
  const scale = image.width / frame.width
  const at = (x: number, y: number) => [
    ...context.getImageData((x - frame.left) * scale, (y - frame.top) * scale, 1, 1).data,
  ]
  const first = (row.cells[0] as Element).getBoundingClientRect()
  const last = (row.cells[1] as Element).getBoundingClientRect()
  return {
    // Clear of the frame and its edge fade, wherever the table is scrolled.
    row: at(frame.left + 200, first.top + 4),
    // Inside the cell's padding, at the height of the black content below it.
    pinned: at(last.left + 4, last.top + last.height / 2),
  }
}

function expectOneComputedColor(row: HTMLTableRowElement) {
  expect(getComputedStyle(row.cells[1] as Element, "::after").backgroundColor).toBe(
    getComputedStyle(row).backgroundColor,
  )
}

/** The pinned cell and its row hold one color, in computed style and on screen. */
async function expectOneColor(row: HTMLTableRowElement) {
  expectOneComputedColor(row)
  const colors = await painted(row)
  // Chromium can round the layer of a sticky cell by one step of 255.
  const apart = colors.row.map((value, i) => Math.abs(value - (colors.pinned[i] as number)))
  expect(Math.max(...apart), `row ${colors.row}, pinned ${colors.pinned}`).toBeLessThanOrEqual(1)
  return colors.row.join()
}

/** Follow a fade: computed colors at each quarter, painted colors at its middle. */
async function followFade(row: HTMLTableRowElement) {
  await fading(row)
  await seek(0.25)
  expectOneComputedColor(row)
  await seek(0.5)
  await expectOneColor(row)
  await seek(0.75)
  expectOneComputedColor(row)
}

describe.each(["light", "dark"])("the pinned cell in the %s theme", (theme) => {
  it.each(ROWS)("follows the color of the %s row through hover and back", async (name) => {
    document.documentElement.classList.toggle("dark", theme === "dark")
    renderTable()
    const row = screen.getByRole("row", { name }) as HTMLTableRowElement
    const outside = screen.getByRole("button", { name: "Outside" })
    // A row with an open menu keeps its color on hover, with nothing to fade.
    const fades = name !== "Open menu"
    await userEvent.hover(outside)
    await seek(1)
    const base = await expectOneColor(row)
    if (name !== "Plain") {
      const plain = screen.getByRole("row", { name: "Plain" })
      expect(getComputedStyle(row).backgroundColor).not.toBe(
        getComputedStyle(plain).backgroundColor,
      )
    }

    await userEvent.hover(row.cells[1] as Element)
    if (fades) await followFade(row)
    await seek(1)
    const hovered = await expectOneColor(row)
    if (name === "Plain") expect(hovered).not.toBe(base)

    await userEvent.hover(outside)
    if (fades) await followFade(row)
    await seek(1)
    expect(await expectOneColor(row)).toBe(base)
  })
})

it.each([true, false])("draws no hover color on a loading or empty row (%s)", async (isPending) => {
  render(
    <DataTable<string>
      pinnedEnd
      columns={[{ header: "Item" }, {}]}
      query={{ isPending, data: isPending ? undefined : [] }}
      errorTitle="Could not load items"
      empty="No items"
      rowKey={(row) => row}
      renderRow={() => null}
    />,
  )
  const row = screen.getAllByRole("row")[1] as HTMLTableRowElement
  const cell = row.cells[row.cells.length - 1] as Element
  const colors = () =>
    [row, cell].map((element) => getComputedStyle(element).backgroundColor).join(" ")
  const before = colors()
  await userEvent.hover(cell)
  for (const animation of document.getAnimations()) {
    if (animation instanceof CSSTransition) animation.finish()
  }
  expect(row.matches(":hover")).toBe(true)
  expect(colors()).toBe(before)
})
