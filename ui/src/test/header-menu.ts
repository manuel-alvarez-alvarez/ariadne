import { fireEvent, screen } from "@testing-library/react"

/** Open the overflow menu of a header, and find one of its items. */
export async function headerMenuItem(menu: string, name: string): Promise<HTMLElement> {
  fireEvent.click(await screen.findByRole("button", { name: menu }))
  return screen.findByRole("menuitem", { name })
}
