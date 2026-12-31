/**
 * The agents screen: each agent of the daemon's ACP registry, how it is
 * launched, and what it can be staffed on.
 *
 * The flags used to live on the profile that ran on the agent, which meant the
 * same flag written into every profile and drifting between them. They belong
 * to the agent, not to the persona, so there is one tab per installed or
 * custom agent: the flag list to edit, and the switches deciding which of that
 * agent's models a plan may use. A registry agent is installed, upgraded and
 * uninstalled here too (agent-install), always on `local`.
 *
 * The models were a screen of their own, a flat list of every agent's catalog
 * at once with the agent repeated under each id. They are here instead
 * because the agent is half of what a model *is* — the id carries it — so the
 * two questions a reader has about an agent, "how does it run" and "what can
 * it run on", are answered in one place.
 *
 * A tab rather than a section per agent: catalogs stacked ran to a page and a
 * half of scrolling, and nothing on it wanted comparing across agents — a
 * model belongs to exactly one, and the gesture this screen exists for is
 * turning one agent's models on and off. One at a time is that gesture, and
 * the tab strip is also the list of agents there are, which the stacked
 * version made a reader scroll to find.
 *
 * The tabs are the agents of the selected hosts, in the order the hosts
 * listed them, and each tab is every selected host at once: the flags, the
 * rank and the switch of an agent are `local`'s to set and are pushed to the
 * other hosts (hosts), so there is one set of controls per tab rather than one
 * per host. What each host's discovery made of the agent is the one thing a
 * tab's header says per host.
 */

import { useQuery } from "@tanstack/react-query"
import { PencilIcon, RefreshCwIcon } from "lucide-react"
import { useRef, useState } from "react"
import { toast } from "sonner"
import {
  type AcpAgentDto,
  type AgentConfigDto,
  type Host,
  type HostRow,
  LOCAL_HOST,
  type ModelDto,
  useHostLists,
} from "@/api"
import { EmptyState } from "@/components/empty-state"
import { HostListErrors } from "@/components/error-state"
import { HeaderActions } from "@/components/header-actions"
import { HostLabel } from "@/components/host-label"
import { LocalNote } from "@/components/local-note"
import { PageHeader } from "@/components/page-header"
import { TabCount } from "@/components/tab-count"
import { Badge } from "@/components/ui/badge"
import { Button } from "@/components/ui/button"
import { Skeleton } from "@/components/ui/skeleton"
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs"
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip"
import { mergeModels } from "@/features/models/merge-models"
import { ModelTable } from "@/features/models/model-table"
import { modelRankingQueryOptions, modelsQueryOptions } from "@/features/models/queries"
import { useHostSelection } from "@/hooks/use-host-filter"
import { useRowsShowHost } from "@/hooks/use-host-label"
import { describeError, plural } from "@/lib/format"

import { AgentFlagsDialog } from "./agent-flags-dialog"
import { sameFlags } from "./agent-flags-values"
import { AgentIcon } from "./agent-icon"
import { AddAgentDialog, MissingAgents, OperationNote, useInstallActions } from "./agent-install"
import { acpAgentsQueryOptions, agentConfigsQueryOptions, useRefreshAcpAgents } from "./queries"

/**
 * What refreshing does, in the few sentences it takes to say it — on the
 * button's tooltip and nowhere else, since there is no dialog to put it in.
 */
const REFRESH_HINT =
  "The daemon downloads the registry index and reprobes every agent. It installs nothing. With a default decision model, it ranks each unranked model in the background."

/** A host's read, from the hosts the reader selected only. */
function selectedOf<T extends { host: Host }>(rows: readonly T[], hosts: readonly Host[]): T[] {
  return rows.filter((row) => hosts.includes(row.host))
}

export function AgentsPage() {
  // The dialog keeps its subject after closing so the exit animation still has
  // something to render; only `open` flips on close.
  const [editOpen, setEditOpen] = useState(false)
  const [adding, setAdding] = useState(false)
  const [editing, setEditing] = useState<AgentConfigDto | null>(null)
  // Undefined until the reader picks one: the first agent is the tab until
  // then, and that is not known before the list arrives.
  const [picked, setPicked] = useState<string>()

  // The hosts the host picker selects: one host, or every reachable one.
  // `local` is read besides them whenever there are any: it owns the flags, the
  // rank and the switch of every agent, and a row shows its values.
  const selection = useHostSelection()
  const hosts = selection.read
  const readHosts = hosts.length > 0 && !hosts.includes(LOCAL_HOST) ? [...hosts, LOCAL_HOST] : hosts
  const configReads = useHostLists(readHosts, agentConfigsQueryOptions)
  const configs: ConfigsQuery = {
    all: configReads.rows,
    rows: selectedOf(configReads.rows, hosts),
    errors: selectedOf(configReads.errors, hosts),
    pending: configReads.pending.filter((host) => hosts.includes(host)),
    localPending: configReads.pending.includes(LOCAL_HOST),
    isPending: selection.isPending || configReads.pending.some((host) => hosts.includes(host)),
    refetch: configReads.refetch,
  }
  const modelReads = useHostLists(readHosts, modelsQueryOptions)
  const models: ModelsQuery = {
    all: modelReads.rows,
    errors: selectedOf(modelReads.errors, hosts),
    loading: modelReads.loading.filter((host) => hosts.includes(host)),
    localLoading: modelReads.loading.includes(LOCAL_HOST),
    refetch: modelReads.refetch,
  }
  const refresh = useRefreshAcpAgents()
  // The merged catalog count is whole only once every selected host has answered.
  const catalogKnown = models.loading.length === 0 && models.errors.length === 0
  // Which models are off is local's say, so wait for it too.
  const off =
    catalogKnown && !models.localLoading
      ? mergeModels(models.all, hosts).filter((model) => !model.enabled).length
      : undefined

  // What each host's discovery made of its agents, and the registry's icon
  // URLs; the page reads fine without them, so a failed request leaves the
  // bundled icons and the letters, with no error of its own.
  const acpReads = useHostLists(readHosts, acpAgentsQueryOptions)
  const acp = selectedOf(acpReads.rows, hosts)
  // The install state that the controls act on is `local`'s.
  const localAcp = acpReads.rows.filter((agent) => agent.host === LOCAL_HOST)
  const localAcpPending = hosts.length === 0 || acpReads.pending.includes(LOCAL_HOST)
  const icons = new Map<string, { icon: string | null | undefined; host: Host }>()
  for (const agent of acp) {
    const existing = icons.get(agent.id)
    if (!existing || (existing.icon == null && agent.icon != null)) {
      icons.set(agent.id, { icon: agent.icon, host: agent.host })
    }
  }

  function openEdit(config: AgentConfigDto) {
    setEditing(config)
    setEditOpen(true)
  }

  return (
    <div className="flex flex-col gap-4">
      <PageHeader
        title="Agents"
        description="The ACP agents Ariadne spawns sessions with, over every selected host. The flags are appended to every launch of that agent, whichever profile is running on it, and a model turned off is taken out of the catalog the orchestrator sizes a plan from. Flags, ranks and switches are written to the settings daemon, which pushes them to the other hosts."
        actions={
          <>
            <Button variant="outline" onClick={() => setAdding(true)}>
              Add agent
            </Button>
            <RefreshAgents refresh={refresh} hosts={readHosts} off={off} />
          </>
        }
      />

      {/*
        The catalog failing is said once per host, above the tabs, rather than
        inside whichever one happens to be open: it is one request for every
        agent, and one thing went wrong. The flags are a separate request and
        still show.
      */}
      <HostListErrors
        what="the models"
        errors={models.errors}
        hostCount={hosts.length}
        hasRows={selectedOf(models.all, hosts).length > 0}
        onRetry={() => models.refetch()}
      />

      {/* Each host whose agents failed to load is named, apart from the hosts
          that answered, which stay on screen — empty or not. */}
      <HostListErrors
        what="the agents"
        errors={configs.errors}
        hostCount={hosts.length}
        hasRows={configs.rows.length > 0}
        onRetry={() => configs.refetch()}
      />

      <HostListErrors
        what="the agent registry"
        errors={acpReads.errors}
        hostCount={readHosts.length}
        hasRows={acpReads.rows.length > 0}
        onRetry={() => acpReads.refetch()}
      />

      <MissingAgents agents={localAcp} />

      <AgentTabs
        hosts={hosts}
        localAcp={localAcp}
        configs={configs}
        acp={acp}
        icons={icons}
        models={models}
        catalogKnown={catalogKnown}
        picked={picked}
        onPick={setPicked}
        onEdit={openEdit}
      />

      <LocalNote />

      <AddAgentDialog
        open={adding}
        onOpenChange={setAdding}
        agents={localAcp}
        pending={localAcpPending}
      />

      {editing ? (
        <AgentFlagsDialog
          open={editOpen}
          onOpenChange={setEditOpen}
          config={editing}
          hosts={readHosts}
          showHost={hosts.length > 1}
        />
      ) : null}
    </div>
  )
}

/** What this page reads off the agent-config queries of the hosts it reads. */
interface ConfigsQuery {
  /** Every host read, `local` included even where it is not selected. */
  all: HostRow<AgentConfigDto>[]
  /** The selected hosts' rows alone: what decides which agents there are. */
  rows: HostRow<AgentConfigDto>[]
  pending: Host[]
  /** `local` has not answered: the flags shown would be a host's, not `local`'s. */
  localPending: boolean
  errors: { host: Host; error: Error }[]
  isPending: boolean
  refetch: () => void
}

/** What this page reads off the model queries of the hosts it reads. */
interface ModelsQuery {
  /** Every host read, `local` included even where it is not selected. */
  all: HostRow<ModelDto>[]
  errors: { host: Host; error: Error }[]
  /** The selected hosts whose catalog has neither answered nor failed yet. */
  loading: Host[]
  /** `local` has not answered: a rank or a switch shown would be a host's, not `local`'s. */
  localLoading: boolean
  refetch: () => void
}

function AgentTabs({
  hosts,
  localAcp,
  configs,
  acp,
  icons,
  models,
  catalogKnown,
  picked,
  onPick,
  onEdit,
}: {
  hosts: Host[]
  localAcp: HostRow<AcpAgentDto>[]
  configs: ConfigsQuery
  acp: HostRow<AcpAgentDto>[]
  icons: Map<string, { icon: string | null | undefined; host: Host }>
  models: ModelsQuery
  catalogKnown: boolean
  picked: string | undefined
  onPick: (kind: string) => void
  onEdit: (config: AgentConfigDto) => void
}) {
  // The agents of the selected hosts: the configs the daemons list, in their
  // order, then an agent a host discovered that it lists no config for. An
  // agent that each host that knows it reports as not installed has no tab.
  const present = acp.filter((one) => one.status !== "not_installed").map((one) => one.id)
  const agents = [...new Set([...configs.rows.map((row) => row.agent_id), ...present])].filter(
    (agent) => present.includes(agent) || !acp.some((one) => one.id === agent),
  )
  // Every selected host failed: the errors above say why, and Refresh stays.
  if (agents.length === 0 && configs.errors.length > 0 && configs.errors.length === hosts.length) {
    return <RankingNote />
  }

  if (configs.isPending && agents.length === 0) {
    return (
      <>
        <RankingNote />
        {hosts.length ? (
          hosts.map((host) => (
            <Skeleton key={host} aria-label={`Loading agents on ${host}`} className="h-10 w-28" />
          ))
        ) : (
          <Skeleton aria-label="Loading agents" className="h-10 w-28" />
        )}
        <Skeleton className="h-96 rounded-xl" />
      </>
    )
  }
  if (agents.length === 0) {
    return (
      <>
        <RankingNote />
        <NoAgents />
      </>
    )
  }

  // The reader's choice while they have one, the first agent before
  // that — and again if the agent they were on stops being one of the answers.
  const current = picked && agents.includes(picked) ? picked : (agents[0] as string)
  const hostOf = (agent: string) =>
    icons.get(agent)?.host ??
    configs.rows.find((row) => row.agent_id === agent)?.host ??
    (hosts[0] as Host)

  return (
    <Tabs value={current} onValueChange={(value) => onPick(value as string)}>
      <div className="flex items-center justify-between gap-2">
        <TabsList>
          {configs.pending.map((host) => (
            <Skeleton key={host} aria-label={`Loading agents on ${host}`} className="h-8 w-24" />
          ))}
          {agents.map((agent) => (
            <TabsTrigger
              key={agent}
              value={agent}
              icon={
                <AgentIcon agentId={agent} icon={icons.get(agent)?.icon} host={hostOf(agent)} />
              }
              label={agent}
            >
              {/* How big that agent's catalog is — the rows behind the tab, which
                  is what this pill means everywhere else. Which of them are on
                  is the switch column's answer, not a number's. */}
              <TabCount
                count={
                  catalogKnown
                    ? mergeModels(
                        models.all.filter((model) => model.agent_id === agent),
                        hosts,
                      ).length
                    : undefined
                }
                noun="model"
              />
              {localAcp.some((one) => one.id === agent && one.upgrade_version) ? (
                <Badge variant="secondary" className="h-4 px-1.5 text-[10px]">
                  update
                </Badge>
              ) : null}
            </TabsTrigger>
          ))}
        </TabsList>
        <RankingNote />
      </div>
      {agents.map((agent) => (
        <TabsContent key={agent} value={agent} className="pt-3">
          <AgentPanel
            agent={agent}
            hosts={hosts}
            configs={configs.all.filter((config) => config.agent_id === agent)}
            acp={acp.filter((one) => one.id === agent)}
            local={localAcp.find((one) => one.id === agent)}
            // The catalog is one list per host; each tab takes its own agent's.
            models={models.all.filter((model) => model.agent_id === agent)}
            modelsLoading={models.loading}
            localModelsLoading={models.localLoading}
            localConfigPending={configs.localPending}
            modelErrors={models.errors}
            onRetry={models.refetch}
            onEdit={onEdit}
          />
        </TabsContent>
      ))}
    </Tabs>
  )
}

/**
 * How far the ranking that the last refresh started is, and how many models
 * it left unranked. Only `local` ranks, so it is `local`'s. Nothing while no
 * ranking runs and none failed.
 */
function RankingNote() {
  const { data: ranking } = useQuery(modelRankingQueryOptions(LOCAL_HOST))
  if (!ranking) return null
  if (ranking.running) {
    return (
      <span role="status" className="text-muted-foreground text-xs">
        Ranking models: {ranking.ranked + ranking.failed.length} of {ranking.total}
      </span>
    )
  }
  if (ranking.failed.length === 0) return null
  return (
    <Tooltip>
      <TooltipTrigger render={<span role="status" className="text-destructive text-xs" />}>
        {ranking.failed.length} of {plural(ranking.total, "model")} got no rank
      </TooltipTrigger>
      <TooltipContent>
        The default decision model failed, gave an invalid answer or took too long for:{" "}
        {ranking.failed.join(", ")}. Refresh to ask again, or set the rank yourself.
      </TooltipContent>
    </Tooltip>
  )
}

function RefreshAgents({
  refresh,
  hosts,
  off,
}: {
  refresh: ReturnType<typeof useRefreshAcpAgents>
  hosts: Host[]
  /** The models turned off, once every selected host's catalog is known. */
  off: number | undefined
}) {
  return (
    <Tooltip>
      <TooltipTrigger
        render={
          <Button
            variant="outline"
            pending={refresh.isPending}
            onClick={() =>
              refresh.mutate(hosts, {
                onError: (error) =>
                  toast.error("Could not refresh agents", {
                    description: describeError(error),
                  }),
              })
            }
          />
        }
      >
        <RefreshCwIcon />
        Refresh
      </TooltipTrigger>
      <TooltipContent>
        {REFRESH_HINT}{" "}
        {off === undefined ? (
          <Skeleton aria-label="Loading model count" className="inline-block h-4 w-24" />
        ) : (
          `${plural(off, "model")} turned off`
        )}
        .
      </TooltipContent>
    </Tooltip>
  )
}

function NoAgents() {
  return (
    <EmptyState
      title="No agents"
      description="No agent is installed. Use Add agent to install one from the registry."
    />
  )
}

/** The daemon's own words for what an optional capability's absence costs. */
const DEGRADED_HINT: Record<AcpAgentDto["degraded"][number], string> = {
  no_efforts: "no reasoning efforts to pick",
  no_restart_resume: "a session cannot be resumed after a restart",
}

/** What one host's discovery made of an agent: ready, degraded, or rejected and why. */
function AcpStatus({ agent, showHost }: { agent: HostRow<AcpAgentDto>; showHost: boolean }) {
  return (
    <li className="flex items-center gap-1.5 text-sm" data-testid={`acp-${agent.host}`}>
      {showHost ? <HostLabel host={agent.host} /> : null}
      {agent.install ? <span className="tabular-nums">{agent.install.version}</span> : null}
      {agent.status === "not_installed" ? (
        <Badge variant="outline">not installed</Badge>
      ) : agent.status === "rejected" ? (
        <>
          <Badge variant="destructive">rejected</Badge>
          {agent.rejection_reason ? (
            <span className="text-muted-foreground">{agent.rejection_reason}</span>
          ) : null}
        </>
      ) : (
        <>
          <Badge variant="outline">ready</Badge>
          {agent.degraded.map((flag) => (
            <Badge key={flag} variant="secondary" title={DEGRADED_HINT[flag]}>
              {flag}
            </Badge>
          ))}
        </>
      )}
      {agent.operation ? <OperationNote operation={agent.operation} /> : null}
    </li>
  )
}

function AgentPanel({
  agent,
  hosts,
  configs,
  acp,
  local: localAgent,
  models,
  modelsLoading,
  localModelsLoading,
  localConfigPending,
  modelErrors,
  onRetry,
  onEdit,
}: {
  agent: string
  /** The selected hosts. */
  hosts: Host[]
  /** The agent's config on every host read that has it, `local` included. */
  configs: HostRow<AgentConfigDto>[]
  /** What discovery made of the agent on each selected host that knows it. */
  acp: HostRow<AcpAgentDto>[]
  /** What `local` says of the agent, selected or not. */
  local: HostRow<AcpAgentDto> | undefined
  /** The agent's models on every host read. */
  models: HostRow<ModelDto>[]
  modelsLoading: Host[]
  /** `local`'s catalog has not answered: no rank or switch is shown before it does. */
  localModelsLoading: boolean
  /** `local`'s agents have not answered: no flag is shown before they do. */
  localConfigPending: boolean
  modelErrors: { host: Host; error: Error }[]
  onRetry: () => void
  onEdit: (config: AgentConfigDto) => void
}) {
  // A pill per host where the rows show their host.
  const showHosts = useRowsShowHost()
  const control = useRef<HTMLButtonElement>(null)
  const install = useInstallActions(localAgent, control)
  // The flags are `local`'s where it has the agent, else the first host's that
  // does; an agent no host lists a config for starts from an empty list.
  const local = configs.find((one) => one.host === LOCAL_HOST)
  const config: AgentConfigDto = local ??
    configs.find((one) => hosts.includes(one.host)) ?? {
      agent_id: agent,
      extra_flags: [],
      default_flags: [],
    }
  const customized = !sameFlags(config.extra_flags, config.default_flags)
  // `local`'s operation shows also where `local` is not selected: the
  // controls here are its own.
  const statuses = localAgent?.operation && !hosts.includes(LOCAL_HOST) ? [...acp, localAgent] : acp
  return (
    <div className="flex flex-col gap-3">
      {statuses.length > 0 ? (
        <ul aria-label="ACP status" className="flex flex-col gap-1">
          {statuses.map((one) => (
            <AcpStatus
              key={one.host}
              agent={one}
              // `local`'s line beside a selected host's: each says whose it is.
              showHost={showHosts || statuses.length > acp.length}
            />
          ))}
        </ul>
      ) : null}
      <div data-slot="agent-flags" className="flex items-center gap-2">
        {/* The flags scroll, and the actions keep their place. */}
        <div className="flex min-w-0 flex-1 items-center gap-2 overflow-x-auto">
          {install.version ? (
            <span className="shrink-0 text-muted-foreground text-sm tabular-nums">
              {install.version}
            </span>
          ) : null}
          <span className="shrink-0 text-muted-foreground text-sm">Extra flags</span>
          {localConfigPending ? (
            // The flags are `local`'s: a host's would be shown as its own value.
            <Skeleton aria-label="Loading flags" className="h-5 w-40" />
          ) : config.extra_flags.length > 0 ? (
            <div className="flex gap-1.5">
              {config.extra_flags.map((flag) => (
                <Badge key={flag} variant="outline" className="font-mono">
                  {flag}
                </Badge>
              ))}
            </div>
          ) : (
            <span className="text-muted-foreground text-sm italic">
              none — Ariadne's own arguments only
            </span>
          )}
          {/* Whether this list is still what Ariadne ships — the one thing a
            flag list does not say about itself — and the way to change it.
            Both to the trailing end, away from the flags: a pill beside the
            mono ones reads as another flag rather than as a word about them. */}
          {localConfigPending ? (
            <Skeleton aria-label="Loading flag state" className="ms-auto h-5 w-20" />
          ) : customized ? (
            <Badge variant="secondary" className="ms-auto">
              Customized
            </Badge>
          ) : (
            <Badge variant="outline" className="ms-auto text-muted-foreground">
              Default
            </Badge>
          )}
        </div>
        <HeaderActions
          menuLabel={`Actions for ${agent}`}
          controlRef={control}
          actions={[
            {
              label: `Edit ${agent} flags`,
              icon: <PencilIcon />,
              primary: true,
              disabled: localConfigPending,
              onSelect: () => onEdit(config),
            },
            ...install.actions,
          ]}
        />
        {install.dialog}
      </div>

      <ModelTable
        hosts={hosts}
        models={models}
        loading={modelsLoading}
        localLoading={localModelsLoading}
        errors={modelErrors}
        onRetry={onRetry}
      />
    </div>
  )
}
