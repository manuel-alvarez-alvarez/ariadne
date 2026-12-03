/**
 * The app's navigation. Six screens, in the order an orchestrator asks for
 * them: what is being worked on, who is working on it right now, what the
 * agents run as, how the agents themselves are launched, how their permission
 * requests are judged, and the checkouts they work in.
 *
 * What is *stuck* has no entry of its own — it is a strip on the goals board,
 * above the lanes it is about (see `features/goals/attention-strip.tsx`), and a
 * count on the Goals entry here, which is what says an agent is waiting while
 * the user is on one of the other five screens. "Sessions" is
 * the agents that are running, across every goal; "Agents" is the CLIs, their flags
 * and the models they can be staffed on, not what is running on them. A single session still has no entry
 * of its own: it opens as a panel over whichever list picked it (see
 * `features/sessions/session-panel.tsx`).
 *
 * The labels are the ones the shell's header shows, which come from each
 * route's own `handle` (see `src/routes/router.tsx`) — they are written
 * twice on purpose rather than derived from the route table, because a sidebar
 * entry and a route are not the same list: not every route belongs here.
 *
 * Forge is one entry for what the forge integration (GitHub today) of an
 * enabled repository reads — the pull requests that ask for a review and the
 * open issues — each a tab of its screen. Its link is the screen's own
 * address, so it stays active on either tab.
 *
 * Folded down to a rail ({@link AppSidebar.collapsed}) it is the same list with
 * the labels taken off the screen but not out of the accessibility tree: each
 * entry keeps its name as an `aria-label`, and a pointer gets it back as a
 * tooltip on the icon. The tooltip is inside the link and takes no tab stop of
 * its own — the link is already the stop, and its name already says this.
 *
 * A link goes to its screen's bare address, except while the inspector is
 * pinned: then it takes the open panel along (`carriedPanelSearch`).
 */

import {
  BotIcon,
  ChartColumnIcon,
  CpuIcon,
  FolderGit2Icon,
  type LucideIcon,
  ServerIcon,
  ShieldAlertIcon,
  ShieldIcon,
  TargetIcon,
  WorkflowIcon,
} from "lucide-react"
import { useContext } from "react"
import { NavLink, useLocation } from "react-router-dom"

import { InspectorLayoutContext } from "@/components/inspector-layout-context"
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip"
import { AttentionBadge } from "@/features/goals/attention-alerts"
import { cn } from "@/lib/format"
import { TAB_ICONS } from "@/lib/tab-icons"
import { carriedPanelSearch, paths } from "@/routes/paths"

/**
 * `counts` is what needs attention, on the entry the strip that lists it lives
 * under: a badge here is the only thing that says an agent is waiting on the
 * user while they are on another screen (see `attention-alerts.tsx`).
 */
interface NavItem {
  to: string
  label: string
  icon: LucideIcon
  counts?: boolean
}

const NAV_ITEMS: NavItem[] = [
  { to: paths.goals(), label: "Goals", icon: TargetIcon, counts: true },
  { to: paths.sessions(), label: "Sessions", icon: TAB_ICONS.sessions },
  { to: paths.forge(), label: "Forge", icon: TAB_ICONS.pullRequests },
  { to: paths.repositories(), label: "Repositories", icon: FolderGit2Icon },
  { to: paths.workflows(), label: "Workflows", icon: WorkflowIcon },
  { to: paths.agents(), label: "Agents", icon: BotIcon },
  { to: paths.hosts(), label: "Hosts", icon: ServerIcon },
  { to: paths.skills(), label: "Skills", icon: CpuIcon },
  { to: paths.permissions(), label: "Permissions", icon: ShieldIcon },
  { to: paths.watchdog(), label: "Watchdog", icon: ShieldAlertIcon },
  { to: paths.dashboards(), label: "Dashboards", icon: ChartColumnIcon },
]

export function AppSidebar({ collapsed = false }: { collapsed?: boolean }) {
  return (
    <nav aria-label="Main" className="flex flex-col gap-1 p-2">
      {NAV_ITEMS.map((item) => (
        <NavEntry key={item.to} item={item} collapsed={collapsed} />
      ))}
    </nav>
  )
}

function NavEntry({
  item: { to, label, icon: Icon, counts },
  collapsed,
}: {
  item: NavItem
  collapsed: boolean
}) {
  const location = useLocation()
  const pinned = useContext(InspectorLayoutContext)?.pinned
  const search = pinned
    ? carriedPanelSearch(location.pathname, new URLSearchParams(location.search), to)
    : ""

  return (
    <NavLink
      key={to}
      to={{ pathname: to, search }}
      aria-label={label}
      className={({ isActive }) =>
        cn(
          "flex items-center gap-2 rounded-md py-1.5 text-sm font-medium transition-colors",
          collapsed ? "justify-center px-0" : "px-2",
          isActive
            ? "bg-sidebar-accent text-sidebar-accent-foreground"
            : "text-sidebar-foreground/70 hover:bg-sidebar-accent/60 hover:text-sidebar-foreground",
        )
      }
    >
      {collapsed ? (
        // The count comes with the icon rather than after it: the row is
        // centred and sized to its content here, so the badge's own
        // `ml-auto` has no free space to push into and the two read as one
        // mark. It stays inside the trigger so hovering either half names
        // the screen.
        <Tooltip>
          <TooltipTrigger tabIndex={-1} render={<span className="flex items-center gap-1" />}>
            <Icon className="size-4 shrink-0" />
            {counts ? <AttentionBadge /> : null}
          </TooltipTrigger>
          <TooltipContent side="right">{label}</TooltipContent>
        </Tooltip>
      ) : (
        <>
          <Icon className="size-4 shrink-0" />
          {label}
          {counts ? <AttentionBadge /> : null}
        </>
      )}
    </NavLink>
  )
}
