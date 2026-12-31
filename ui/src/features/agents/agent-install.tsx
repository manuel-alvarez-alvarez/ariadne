/**
 * The install, upgrade and uninstall of a registry agent (agent-install,
 * "Tabs of the Agents page", "Add agent dialog", "Running operation on the page"). Every control
 * acts on `local`, so each reads `local`'s own agent.
 */

import { CircleArrowUpIcon, Trash2Icon } from "lucide-react"
import { type ReactNode, type RefObject, useState } from "react"
import { toast } from "sonner"

import type { AcpAgentDto } from "@/api"
import { ConfirmDialog } from "@/components/confirm-dialog"
import type { HeaderAction } from "@/components/header-actions"
import { Button } from "@/components/ui/button"
import { Dialog, DialogContent } from "@/components/ui/dialog"
import { Input } from "@/components/ui/input"
import { OverlayHeader } from "@/components/ui/overlay-header"
import { Skeleton } from "@/components/ui/skeleton"
import { describeError } from "@/lib/format"
import { formatBytes } from "@/lib/host-load"

import { useInstallAcpAgent, useUninstallAcpAgent, useUpgradeAcpAgent } from "./queries"

type Operation = NonNullable<AcpAgentDto["operation"]>

const PHASES: Record<Operation["phase"], string> = {
  downloading: "Downloading",
  installing: "Installing",
  probing: "Probing",
}

/** How far a running operation is, or why the last one failed. */
export function OperationNote({ operation }: { operation: Operation }) {
  if (operation.state === "failed") {
    const action = operation.action === "upgrade" ? "Upgrade" : "Install"
    return (
      <span className="text-destructive text-sm">
        {action} failed: {operation.error}
      </span>
    )
  }
  const { phase, received_bytes: received, total_bytes: total } = operation
  const bytes =
    received == null
      ? ""
      : ` ${formatBytes(received)}${total == null ? "" : ` of ${formatBytes(total)}`}`
  return (
    <span role="status" className="text-muted-foreground text-sm tabular-nums">
      {PHASES[phase]}
      {bytes}
    </span>
  )
}

const failed = (what: string) => ({
  onError: (error: Error) => toast.error(what, { description: describeError(error) }),
})

/** An agent that is not installed, with its Install control. */
function AvailableAgent({ agent }: { agent: AcpAgentDto }) {
  const install = useInstallAcpAgent()
  const running = agent.operation?.state === "running"
  return (
    <li className="flex items-center justify-between gap-3">
      <div className="flex min-w-0 flex-col">
        <span className="flex items-center gap-2 text-sm">
          <span className="font-medium">{agent.name || agent.id}</span>
          <span className="text-muted-foreground tabular-nums">{agent.index_version}</span>
        </span>
        {agent.description ? (
          <span className="text-muted-foreground text-sm">{agent.description}</span>
        ) : null}
        {agent.kind == null ? (
          <span className="text-muted-foreground text-sm">No build for this machine</span>
        ) : null}
        {agent.operation ? <OperationNote operation={agent.operation} /> : null}
      </div>
      <Button
        variant="outline"
        size="sm"
        aria-label={`Install ${agent.id}`}
        pending={install.isPending}
        disabled={agent.kind == null || running}
        onClick={() => install.mutate(agent.id, failed(`Could not install ${agent.id}`))}
      >
        Install
      </Button>
    </li>
  )
}

/**
 * The agents that are not installed and need a look: a goal or a task pins one
 * of its models, or its install runs or failed.
 */
export function MissingAgents({ agents }: { agents: AcpAgentDto[] }) {
  const missing = agents.filter(
    (agent) => agent.status === "not_installed" && (agent.pinned || agent.operation),
  )
  if (missing.length === 0) return null
  return (
    <ul aria-label="Agents to install" className="flex flex-col gap-2 rounded-xl border p-3">
      {missing.map((agent) => (
        <AvailableAgent key={agent.id} agent={agent} />
      ))}
    </ul>
  )
}

/**
 * The dialog of the agents that are not installed. The page mounts it outside
 * its tabs: an install gives the page its first tab, and the dialog stays.
 */
export function AddAgentDialog({
  open,
  onOpenChange,
  agents,
  pending,
}: {
  open: boolean
  onOpenChange: (open: boolean) => void
  agents: AcpAgentDto[]
  pending: boolean
}) {
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="max-h-[80vh]">
        <OverlayHeader
          title="Add agent"
          description="Ariadne installs the agent on the settings daemon."
        />
        <AvailableAgents agents={agents} pending={pending} />
      </DialogContent>
    </Dialog>
  )
}

/** The search and its rows. The dialog unmounts them, so each open starts empty. */
function AvailableAgents({ agents, pending }: { agents: AcpAgentDto[]; pending: boolean }) {
  const [search, setSearch] = useState("")
  const query = search.trim().toLowerCase()
  const shown = agents.filter(
    (agent) =>
      agent.status === "not_installed" &&
      [agent.id, agent.name, agent.description].some((text) => text?.toLowerCase().includes(query)),
  )
  return (
    <>
      <Input
        type="search"
        aria-label="Search agents"
        placeholder="Search agents"
        value={search}
        onChange={(event) => setSearch(event.target.value)}
      />
      {pending ? (
        <Skeleton aria-label="Loading agents to add" className="h-24" />
      ) : shown.length > 0 ? (
        <ul className="flex min-h-0 flex-col gap-3 overflow-y-auto">
          {shown.map((agent) => (
            <AvailableAgent key={agent.id} agent={agent} />
          ))}
        </ul>
      ) : (
        <p className="text-muted-foreground text-sm">No agent to add.</p>
      )}
    </>
  )
}

/**
 * The version, the upgrade and the uninstall of an installed agent, for the
 * flags row of its tab. A custom agent has no install record, so it has none of
 * them.
 */
export function useInstallActions(
  agent: AcpAgentDto | undefined,
  /** The control that the uninstall dialog gives the focus back to. */
  finalFocus: RefObject<HTMLButtonElement | null>,
): { version: string | null; actions: HeaderAction[]; dialog: ReactNode } {
  const [asking, setAsking] = useState(false)
  const upgrade = useUpgradeAcpAgent()
  const uninstall = useUninstallAcpAgent()
  if (!agent?.install) return { version: null, actions: [], dialog: null }
  const { install, upgrade_version: newer } = agent
  const running = agent.operation?.state === "running"
  const actions: HeaderAction[] = []
  if (newer)
    actions.push({
      label: `Upgrade to ${newer}`,
      icon: <CircleArrowUpIcon />,
      primary: true,
      pending: upgrade.isPending,
      disabled: running,
      onSelect: () => upgrade.mutate(agent.id, failed(`Could not upgrade ${agent.id}`)),
    })
  actions.push({
    label: "Uninstall",
    icon: <Trash2Icon />,
    destructive: true,
    disabled: running,
    onSelect: () => {
      uninstall.reset()
      setAsking(true)
    },
  })
  return {
    version: `${install.version} · ${install.kind}`,
    actions,
    dialog: (
      <ConfirmDialog
        open={asking}
        onClose={() => setAsking(false)}
        finalFocus={finalFocus}
        title={`Uninstall ${agent.id}?`}
        description="Ariadne removes the files of this agent. Its flags, pins and model settings stay."
        confirmLabel="Uninstall"
        destructive
        pending={uninstall.isPending}
        error={uninstall.error}
        onConfirm={() => uninstall.mutate(agent.id, { onSuccess: () => setAsking(false) })}
      />
    ),
  }
}
