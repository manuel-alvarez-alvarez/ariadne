// @vitest-environment jsdom

import { fireEvent, render } from "@testing-library/react"
import { expect, it } from "vitest"

import { useIgnoreFileDrops } from "./use-ignore-file-drops"

function Shell() {
  useIgnoreFileDrops()
  return <p>shell</p>
}

it("keeps the webview from opening a dropped file, and leaves a dragged text alone", () => {
  render(<Shell />)

  // `fireEvent` answers false where a listener prevented the default.
  expect(fireEvent.dragOver(document.body, { dataTransfer: { types: ["Files"] } })).toBe(false)
  expect(fireEvent.drop(document.body, { dataTransfer: { types: ["Files"] } })).toBe(false)
  expect(fireEvent.drop(document.body, { dataTransfer: { types: ["text/plain"] } })).toBe(true)
})
