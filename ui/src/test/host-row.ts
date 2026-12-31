import { screen, within } from "@testing-library/react"

/** The Hosts table's row of one host: the first whose Host cell holds `name` as a text of its own. */
export function hostRow(name: string): HTMLElement {
  const row = within(screen.getByRole("table"))
    .getAllByRole("row")
    .find((one) => {
      const host = within(one).queryAllByRole("cell")[0]
      return host && within(host).queryAllByText(name).length > 0
    })
  if (!row) throw new Error(`no row for ${name}`)
  return row
}
