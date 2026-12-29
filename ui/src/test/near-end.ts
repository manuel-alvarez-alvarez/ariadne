import { act } from "@testing-library/react"
import { vi } from "vitest"

/**
 * An `IntersectionObserver` stand-in: jsdom has none. `reach()` tells the
 * newest observer that its mark under the list scrolled into view.
 */
export function stubObserver() {
  type Callback = (entries: { isIntersecting: boolean }[]) => void
  const observers: Callback[] = []
  let made = 0
  vi.stubGlobal(
    "IntersectionObserver",
    class {
      callback: Callback
      constructor(callback: Callback) {
        this.callback = callback
        observers.push(callback)
        made += 1
      }
      observe() {}
      disconnect() {
        observers.splice(observers.indexOf(this.callback), 1)
      }
    },
  )
  return {
    reach: () => act(() => observers.at(-1)?.([{ isIntersecting: true }])),
    count: () => made,
  }
}
