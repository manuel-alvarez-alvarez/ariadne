/**
 * The Forge screen: what the forge integration (GitHub today) of an enabled
 * repository reads, in two tabs — the pull requests that ask for the user's
 * review (reviewing-a-request) and the open issues a goal can start from (issues-and-goals).
 *
 * One sidebar entry at the level of Goals or Repositories, rather than two:
 * neither list is Ariadne's own work, and both come from the same forge. Each
 * tab is a route of its own (`#/forge/pull-requests`, `#/forge/issues`), so a
 * link and a reload land on the tab, and the panels and filters a tab keeps
 * in its search params stay its own when the other is picked. A pinned panel
 * is the one thing that goes along. The tabs follow the title in the header.
 */

import { useContext } from "react"
import { Navigate, Outlet, useLocation, useNavigate } from "react-router-dom"

import { InspectorLayoutContext } from "@/components/inspector-layout-context"
import { PageHeaderLead } from "@/components/page-header"
import { HEADER_TABS } from "@/components/page-header-context"
import { Tabs, TabsList, TabsTrigger } from "@/components/ui/tabs"
import { TAB_ICONS } from "@/lib/tab-icons"
import { carriedPanelSearch, paths } from "@/routes/paths"

const TABS = [
  {
    value: "pull-requests",
    label: "Pull requests",
    icon: TAB_ICONS.pullRequests,
    to: paths.pullRequests(),
  },
  { value: "issues", label: "Issues", icon: TAB_ICONS.issues, to: paths.issues() },
] as const

/** The Forge screen's own address opens its first tab, params and all. */
export function ForgeIndex() {
  const { search } = useLocation()
  return <Navigate to={{ pathname: paths.pullRequests(), search }} replace />
}

export function ForgePage() {
  const { pathname, search } = useLocation()
  const navigate = useNavigate()
  const pinned = useContext(InspectorLayoutContext)?.pinned
  const tab = TABS.find((each) => pathname.startsWith(each.to)) ?? TABS[0]

  return (
    <div className="flex flex-col gap-4">
      <PageHeaderLead>
        <Tabs
          value={tab.value}
          onValueChange={(value) => {
            const next = TABS.find((each) => each.value === value)
            if (!next) return
            const kept = pinned
              ? carriedPanelSearch(pathname, new URLSearchParams(search), next.to)
              : ""
            navigate({ pathname: next.to, search: kept })
          }}
        >
          <TabsList aria-label="Forge" className={HEADER_TABS}>
            {TABS.map((each) => (
              <TabsTrigger
                key={each.value}
                value={each.value}
                icon={<each.icon />}
                label={each.label}
              />
            ))}
          </TabsList>
        </Tabs>
      </PageHeaderLead>
      <Outlet />
    </div>
  )
}
