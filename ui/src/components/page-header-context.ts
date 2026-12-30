/**
 * The slot `PageHeader` (`page-header.tsx`) reaches through to put itself in
 * the shell's header, and `AppShell` (`app-shell.tsx`) provides.
 *
 * Split from `app-shell.tsx` on purpose: `PageHeader` is mounted by every
 * feature screen, so a screen's test — and every test of anything that
 * renders one — paid to import the whole shell (the sidebar, the command
 * palette, every dialog it mounts) just to read this context's type.
 */

import { createContext, type ReactNode } from "react"

/** The shell's slots for a screen's foldable filters, fixed actions and title tooltip. */
export interface PageHeaderSlot {
  filtersSlot: HTMLDivElement | null
  actionsSlot: HTMLDivElement | null
  setDescription: (description: ReactNode) => void
}

export const PageHeaderContext = createContext<PageHeaderSlot | null>(null)
