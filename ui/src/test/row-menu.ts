import { fireEvent, screen, within } from "@testing-library/react"

/** Open a row's portalled menu and scope assertions to its items. */
export async function openRowMenu(name: string, table?: HTMLElement) {
  const trigger = await (table ? within(table) : screen).findByRole("button", {
    name: `Actions for ${name}`,
  })
  fireEvent.click(trigger)
  return within(await screen.findByRole("menu"))
}
