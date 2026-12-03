import { createContext } from "react"

/**
 * What the shell and its inspector pane share. The pin lives here, above the
 * panels, so it outlasts any one panel.
 */
export const InspectorLayoutContext = createContext<{
  reserve: (width: number) => void
  /** Whether the user pinned the inspector. A close keeps it (`inspector-prefs.ts`). */
  pinned: boolean
  setPinned: (pinned: boolean) => void
} | null>(null)
