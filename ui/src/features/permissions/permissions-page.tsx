/**
 * The Permissions screen: what a repository's agents may do without asking
 * again, in two tabs.
 *
 * Learned opens first-class, ahead of AI, because it is where every mode —
 * `learn` and `ai` alike — leaves what it decided; AI, unchanged from before
 * this screen had a second tab, holds the one settings row behind the model
 * itself (see `ai-card.tsx`). The tab lives in the URL, like every other panel
 * and screen state in the app, so a link can point at either and a reload
 * stays put.
 *
 * A screen of its own, rather than a section of Repositories, because both are
 * the daemon's: the AI model is one install shared by every repository that
 * picks `ai`, and a learned approval outlives the session or the console pick
 * that made it.
 */

import { useQuery } from "@tanstack/react-query"
import { useSearchParams } from "react-router-dom"
import { type Host, LOCAL_HOST, useHosts } from "@/api"
import { ErrorState, hostErrorDescription } from "@/components/error-state"
import { HostLabel } from "@/components/host-label"
import { LocalNote } from "@/components/local-note"
import { PageHeader, PageHeaderLead } from "@/components/page-header"
import { HEADER_TABS } from "@/components/page-header-context"
import { Skeleton } from "@/components/ui/skeleton"
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs"
import { TAB_ICONS } from "@/lib/tab-icons"

import { AiCard } from "./ai-card"
import { LearnedPermissionsTab } from "./learned-tab"
import { aiPermissionsStatusQueryOptions } from "./queries"

const TABS = ["learned", "ai"] as const
type Tab = (typeof TABS)[number]

/** The screen's tab in the URL. `?tab=` is a panel's, and one can be open beside the screen. */
const SECTION_PARAM = "section"

/** Where the screen opens when the URL does not say: Learned, where every mode leaves what it decided. */
const DEFAULT_TAB: Tab = "learned"

export function PermissionsPage() {
  const [search, setSearch] = useSearchParams()
  const tab = TABS.find((value) => value === search.get(SECTION_PARAM)) ?? DEFAULT_TAB

  function setTab(next: Tab) {
    const params = new URLSearchParams(search)
    params.set(SECTION_PARAM, next)
    setSearch(params, { replace: true })
  }

  return (
    <Tabs value={tab} onValueChange={(value) => setTab(value as Tab)} className="gap-4">
      <PageHeader
        title="Permissions"
        description="What a repository's agents may do without asking again — approvals learned from a console pick or added by hand, and the AI model that answers the rest."
      />
      <PageHeaderLead>
        <TabsList aria-label="Permissions" className={HEADER_TABS}>
          <TabsTrigger value="learned" icon={<TAB_ICONS.learned />} label="Learned" />
          <TabsTrigger value="ai" icon={<TAB_ICONS.ai />} label="AI" />
        </TabsList>
      </PageHeaderLead>

      <LocalNote />

      <TabsContent value="learned">
        <LearnedPermissionsTab />
      </TabsContent>
      <TabsContent value="ai">
        <AiTab />
      </TabsContent>
    </Tabs>
  )
}

function AiTab() {
  const { hosts, isPending } = useHosts()
  if (isPending)
    return <Skeleton aria-label="Loading host permissions" className="h-80 rounded-xl" />
  return (
    <div className="flex flex-col gap-4">
      <AiHost host={LOCAL_HOST} />
      {hosts
        .filter((host) => host.name !== LOCAL_HOST)
        .map((host) => (
          <AiHost key={host.name} host={host.name} unreachable={host.unreachable} />
        ))}
    </div>
  )
}

/** One host's model, read from that host's own `GET /v1/permissions/ai`. */
function AiHost({ host, unreachable }: { host: Host; unreachable?: string | null }) {
  const status = useQuery({ ...aiPermissionsStatusQueryOptions(host), enabled: !unreachable })

  return (
    <div className="flex flex-col gap-4">
      {unreachable ? (
        <ErrorState
          title={
            <>
              Host <HostLabel host={host} /> is not reachable
            </>
          }
          error={new Error(unreachable)}
        />
      ) : null}
      {status.isPending && !unreachable ? <Skeleton className="h-80 rounded-xl" /> : null}

      {status.isError ? (
        <ErrorState
          title={
            host === LOCAL_HOST ? (
              "Could not load the model's settings"
            ) : (
              <>
                Could not load the model's settings on <HostLabel host={host} />
              </>
            )
          }
          error={status.error}
          description={hostErrorDescription(host, status.error)}
          onRetry={() => void status.refetch()}
        />
      ) : null}

      {status.data ? <AiCard status={status.data} host={host} /> : null}
    </div>
  )
}
