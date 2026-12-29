import { render, screen } from "@testing-library/react"
import { expect, it } from "vitest"

import { DataTable, TableEmpty } from "./data-table"
import { TableCell, TableRow } from "./ui/table"

it("pins the opaque final header, loading cells and row cells while the table scrolls", async () => {
  const view = (isPending: boolean) => (
    <div style={{ width: "33.9rem" }}>
      <DataTable
        pinnedEnd
        columns={[{ header: "Item", className: "min-w-[48rem]" }, {}]}
        query={{ data: ["Item A"], isPending, isError: false, error: null, refetch: () => {} }}
        errorTitle="Could not load items"
        empty="No items"
        rowKey={(row) => row}
        renderRow={(row) => (
          <TableRow>
            <TableCell>{row}</TableCell>
            <TableCell>
              <button type="button">Example action</button>
            </TableCell>
          </TableRow>
        )}
      />
    </div>
  )
  const { rerender } = render(view(true))
  const table = screen.getByRole("table") as HTMLTableElement
  const port = table.parentElement as HTMLElement
  const pinnedCells = () => [...table.querySelectorAll("th:last-child, td:last-child")]
  const rightEdge = port.getBoundingClientRect().right
  const expectPinned = () => {
    for (const cell of pinnedCells()) {
      expect(Math.abs(cell.getBoundingClientRect().right - rightEdge)).toBeLessThan(1)
      const canvas = document.createElement("canvas")
      const context = canvas.getContext("2d") as CanvasRenderingContext2D
      context.fillStyle = getComputedStyle(cell).backgroundColor
      context.fillRect(0, 0, 1, 1)
      expect(context.getImageData(0, 0, 1, 1).data[3]).toBe(255)
    }
  }

  expect(port.scrollWidth).toBeGreaterThan(port.clientWidth)
  expectPinned()
  rerender(view(false))
  expectPinned()
  const position = table.getBoundingClientRect().left
  port.scrollLeft = 100
  await expect.poll(() => table.getBoundingClientRect().left).toBeLessThan(position - 90)
  expectPinned()
})

it("draws the pinned cell of a selected row in the color of the row", async () => {
  render(
    <DataTable
      pinnedEnd
      columns={[{ header: "Item" }, {}]}
      query={{ data: ["Item A"], isPending: false }}
      errorTitle="Could not load items"
      empty="No items"
      rowKey={(row) => row}
      renderRow={(row) => (
        <TableRow data-table-row data-state="selected">
          <TableCell>{row}</TableCell>
          <TableCell>Menu</TableCell>
        </TableRow>
      )}
    />,
  )
  const row = screen.getByRole("row", { name: "Item A Menu" }) as HTMLTableRowElement
  const color = (element: Element) => getComputedStyle(element).backgroundColor
  await expect.poll(() => color(row.cells[1] as Element)).toBe(color(row))
  expect(color(row)).not.toBe(color(screen.getAllByRole("columnheader")[1] as Element))
})

it("keeps the loading and empty rows inside the folded table frame and shows a retry on failure", () => {
  const view = (state: "loading" | "empty" | "error") => (
    <div style={{ width: "33.9rem" }}>
      <DataTable<string>
        fold
        columns={[{ header: "Item" }, { header: "State" }, {}]}
        query={{
          isPending: state === "loading",
          isError: state === "error",
          error: new Error("Offline"),
          refetch: () => {},
        }}
        errorTitle="Could not load items"
        empty={<TableEmpty title="No items" />}
        rowKey={(row) => row}
        renderRow={() => null}
      />
    </div>
  )
  const { rerender } = render(view("loading"))
  const table = screen.getByRole("table") as HTMLTableElement
  const port = table.parentElement as HTMLElement
  const rows = [...table.querySelectorAll<HTMLTableRowElement>("tbody tr")]
  expect(rows).toHaveLength(3)
  for (const row of rows) {
    const lines = [...row.cells].filter((cell) => cell.getBoundingClientRect().height > 0)
    expect(lines).toHaveLength(2)
    expect(lines[1]?.getBoundingClientRect().top).toBe(lines[0]?.getBoundingClientRect().bottom)
  }
  expect(port.scrollWidth).toBe(port.clientWidth)

  rerender(view("empty"))
  expect(screen.getByRole("cell", { name: "No items" }).closest("table")).toBe(table)
  expect(port.scrollWidth).toBe(port.clientWidth)

  rerender(view("error"))
  expect(screen.getByRole("alert").textContent).toContain("Could not load items")
  expect(screen.getByRole("button", { name: "Retry" })).toBeTruthy()
})
