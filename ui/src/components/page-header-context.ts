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

/**
 * The shell's slots for what follows a screen's title, its foldable filters,
 * its fixed actions and its title tooltip.
 */
export interface PageHeaderSlot {
  leadSlot: HTMLDivElement | null
  filtersSlot: HTMLDivElement | null
  actionsSlot: HTMLDivElement | null
  setDescription: (description: ReactNode) => void
}

/**
 * For the tabs of a screen header: a narrow header shows their icons alone.
 * The height is set here because a list that `PageHeaderLead` moves out of its
 * `Tabs` loses the one that `Tabs` gives it.
 */
export const HEADER_TABS = "h-8 @max-[72rem]/header:[&_[data-slot=tabs-trigger]>span]:sr-only"

export const PageHeaderContext = createContext<PageHeaderSlot | null>(null)
