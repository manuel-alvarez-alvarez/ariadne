import { createContext } from "react"

/**
 * What the shell and its inspector pane share. The pin lives here, above the
 * panels, so it outlasts the replacement of one panel by another.
 */
export const InspectorLayoutContext = createContext<{
  reserve: (width: number) => void
  /** Whether the user pinned the inspector. `DetailPanels` forgets it when the pane closes. */
  pinned: boolean
  setPinned: (pinned: boolean) => void
} | null>(null)
