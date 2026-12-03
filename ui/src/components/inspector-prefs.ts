/**
 * Whether *this* reader keeps the inspector pinned, remembered across restarts.
 *
 * The pin is how someone lays out the window, not a property of the panel it
 * was set on, so it is local state rather than a URL param: a close does not
 * clear it, only the Unpin control does. A store that cannot be read or written
 * (a webview with storage disabled) degrades to the default, an overlay.
 */

import { useCallback, useState } from "react"

const INSPECTOR_PIN_KEY = "ariadne.inspector.pin"

export function useInspectorPin(): { pinned: boolean; setPinned: (pinned: boolean) => void } {
  const [pinned, setState] = useState(load)

  const setPinned = useCallback((next: boolean) => {
    setState(next)
    save(next)
  }, [])

  return { pinned, setPinned }
}

/** Only an explicit "on" pins; anything else is the default. */
function load(): boolean {
  try {
    return localStorage.getItem(INSPECTOR_PIN_KEY) === "on"
  } catch {
    return false
  }
}

function save(pinned: boolean): void {
  try {
    localStorage.setItem(INSPECTOR_PIN_KEY, pinned ? "on" : "off")
  } catch {
    // A viewer that cannot remember the preference still pins for this run.
  }
}
