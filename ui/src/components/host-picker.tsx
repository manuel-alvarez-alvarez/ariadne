/**
 * The host picker of Settings: which hosts the screens read, and how each one is.
 *
 * All, `local`, and each named host of the settings daemon's `GET /v1/hosts`,
 * live through `host_updated`. The pick is `hostFilter` in the settings store,
 * so it persists; `useHostFilter` is how a screen reads it. `local`'s own
 * connection state is the connection banner's and the status button's.
 *
 * Each row says how its host is in one state line (`HostSyncState`), with its
 * load, its held note and the app's stream to it while that is not connected.
 * A row with sync problems has a control that opens them in place, grouped,
 * each failure and warning with a copy control; a failed host starts open.
 * The trigger counts the hosts with failures in red, or else the hosts with
 * warnings or pending work in amber. A push takes a moment and each one makes
 * its host `pending`, so the trigger shows a `pending` host only once that has
 * lasted `PENDING_GRACE_MS`. The drop down manages nothing: its
 * footer opens the Hosts page, which does.
 */

import {
  ChevronDownIcon,
  CircleXIcon,
  CopyIcon,
  PlugIcon,
  PlugZapIcon,
  PowerOffIcon,
  RadioTowerIcon,
  ServerIcon,
  SettingsIcon,
  TriangleAlertIcon,
  UnplugIcon,
} from "lucide-react"
import { type ReactNode, useEffect, useId, useRef, useState } from "react"
import { Link } from "react-router-dom"
import { toast } from "sonner"

import { type HostView, LOCAL_HOST, useHosts } from "@/api"
import type { Mark } from "@/components/fact-pill"
import { HostDot } from "@/components/host-dot"
import { HostName } from "@/components/host-label"
import { HostLoadLines, HostLoadMarks } from "@/components/host-load"
import {
  ago,
  HostSyncIcon,
  HostSyncState,
  type SyncTone,
  useClock,
} from "@/components/host-sync-state"
import { SectionTitle } from "@/components/section-title"
import { Button } from "@/components/ui/button"
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuLinkItem,
  DropdownMenuRadioGroup,
  DropdownMenuRadioItem,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu"
import { Skeleton } from "@/components/ui/skeleton"
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip"
import { useHasNamedHosts } from "@/hooks/use-host-filter"
import { copyText } from "@/lib/clipboard"
import { cn, formatAbsolute, plural } from "@/lib/format"
import { paths } from "@/routes/paths"
import { useSettingsStore } from "@/stores/settings"
import { type HostStream, useHostStreamStore } from "@/stores/stream"

/** The radio value of All; a host name is never empty. */
const ALL = ""

/** What a host's status reads as: its word, its icon and its tint. */
const STATUS_MARKS: Record<HostView["status"] | "unreachable", Mark> = {
  ready: { label: "ready", icon: PlugIcon, tone: "bg-status-done-soft text-status-done-fg" },
  connecting: {
    label: "connecting",
    icon: PlugZapIcon,
    tone: "bg-status-warn-soft text-status-warn-fg",
  },
  down: { label: "down", icon: PowerOffIcon, tone: "bg-status-danger-soft text-status-danger-fg" },
  unreachable: { label: "not reachable", icon: UnplugIcon, tone: "bg-muted text-foreground/75" },
}

/**
 * What a host reads as in the Hosts table: its own status, except that a
 * `ready` host the app cannot reach is "not reachable", so a socket-path host
 * never reads as ready.
 */
export function hostStatus(host: HostView): Mark {
  const { url, status } = host
  return STATUS_MARKS[status === "ready" && url === null ? "unreachable" : status]
}

/** What the app's stream to a reachable host says while it is not connected. */
function streamNote(host: HostView, stream: HostStream | undefined): string | null {
  if (host.url === null || !stream || stream.status === "open" || stream.status === "idle") {
    return null
  }
  return `Stream ${stream.status}`
}

/** Whether a host has anything for its problem list to show. */
function hasProblems(host: HostView): boolean {
  const { sync } = host
  return (
    (sync.problems?.length ?? 0) > 0 ||
    sync.missing_repositories.length > 0 ||
    (sync.skipped_agents?.length ?? 0) > 0 ||
    sync.skipped_permissions > 0
  )
}

/** How long a host is `pending` before the trigger shows it: longer than a push takes. */
const PENDING_GRACE_MS = 3_000

/**
 * The hosts as the trigger shows them: one that became `pending` less than
 * `PENDING_GRACE_MS` ago reads `in_sync`, so a push that ends at once shows
 * nothing. Failures, warnings and a pending restart show at once.
 */
function useTriggerHosts(hosts: HostView[]): HostView[] {
  const since = useRef(new Map<string, number>())
  const [, setTick] = useState(0)
  const now = Date.now()
  const pending = new Set(
    hosts
      // A host the app cannot reach waits for longer than a push: it shows at once.
      // One that keeps a failure does too: it must not read as in sync.
      .filter((host) => host.sync.state === "pending" && host.url !== null && !hasFailures(host))
      .map((host) => host.name),
  )
  for (const name of since.current.keys()) if (!pending.has(name)) since.current.delete(name)
  for (const name of pending) if (!since.current.has(name)) since.current.set(name, now)
  const waits = [...since.current.values()]
    .map((began) => began + PENDING_GRACE_MS - now)
    .filter((wait) => wait > 0)
  const next = waits.length > 0 ? Math.min(...waits) : null
  useEffect(() => {
    if (next === null) return
    const timer = setInterval(() => setTick((tick) => tick + 1), next)
    return () => clearInterval(timer)
  }, [next])
  return hosts.map((host) =>
    pending.has(host.name) && now - (since.current.get(host.name) ?? now) < PENDING_GRACE_MS
      ? { ...host, sync: { ...host.sync, state: "in_sync" } }
      : host,
  )
}

export function HostPicker({
  id,
  onManage,
}: {
  id?: string
  /** Runs when "Manage hosts" opens the Hosts page. */
  onManage?: () => void
}) {
  const { hosts, isPending } = useHosts()
  const shownHosts = useTriggerHosts(hosts)
  const pick = useSettingsStore((state) => state.hostFilter)
  const setPick = useSettingsStore((state) => state.setHostFilter)
  // A pick the hosts no longer list reads as All, which is what it filters to.
  const shown = hosts.some((host) => host.name === pick) ? pick : ALL
  const shownHost = shownHosts.find((host) => host.name === shown)
  const named = useHasNamedHosts()
  const countId = useId()
  // With `local` alone there is nothing to pick.
  if (isPending) {
    return <Skeleton aria-label="Loading hosts" className="h-8 w-32" />
  }
  if (!named) return null

  return (
    <DropdownMenu>
      <Tooltip>
        <DropdownMenuTrigger
          render={
            <TooltipTrigger
              render={
                <Button
                  id={id}
                  variant="outline"
                  className="gap-2 font-normal"
                  aria-label="Host"
                  aria-describedby={countId}
                />
              }
            />
          }
        >
          {shown === ALL ? <ServerIcon /> : <HostDot host={shown} decorative />}
          <span className="max-w-32 truncate">{shown === ALL ? "All hosts" : shown}</span>
          {shownHost && shownHost.name !== LOCAL_HOST ? <HostSyncIcon host={shownHost} /> : null}
          <AttentionCount id={countId} hosts={shownHosts} />
        </DropdownMenuTrigger>
        <TooltipContent>{shown === ALL ? "All hosts" : shown}</TooltipContent>
      </Tooltip>
      <DropdownMenuContent className="flex max-h-[min(var(--available-height),40rem)] w-[26rem] max-w-[calc(100vw-1rem)] flex-col overflow-hidden p-0">
        <HostRows hosts={hosts} shown={shown} onPick={setPick} />
        <DropdownMenuSeparator className="mx-0 my-0" />
        <div className="p-1">
          <DropdownMenuLinkItem
            render={<Link to={paths.hosts()} />}
            onClick={onManage}
            className="text-muted-foreground"
          >
            <SettingsIcon />
            Manage hosts
          </DropdownMenuLinkItem>
        </div>
      </DropdownMenuContent>
    </DropdownMenu>
  )
}

/**
 * Whether a host's sync has failures: a failed state, or a failure problem in
 * any state, since a pending host keeps its failures until a push repairs
 * them. A host the app cannot reach has none for that alone.
 */
function hasFailures(host: HostView): boolean {
  return (
    host.sync.state === "failed" ||
    (host.sync.problems ?? []).some((problem) => problem.kind === "failure")
  )
}

/** Whether a host's sync has a warning, or work that is not pushed yet. */
function hasWarningsOrPendingWork(host: HostView): boolean {
  return (
    host.sync.state !== "in_sync" ||
    (host.sync.problems ?? []).some((problem) => problem.kind === "warning")
  )
}

const COUNT_CLASS: Record<"danger" | "warn", string> = {
  danger: "bg-status-danger-soft text-status-danger-fg",
  warn: "bg-status-warn-soft text-status-warn-fg",
}

/**
 * The trigger's count: the named hosts with failures, in red; with none, the
 * named hosts with warnings or pending work, in amber; with neither, nothing.
 */
function AttentionCount({ id, hosts }: { id: string; hosts: HostView[] }) {
  const named = hosts.filter((host) => host.name !== LOCAL_HOST)
  const failing = named.filter(hasFailures).length
  const waiting = named.filter(hasWarningsOrPendingWork).length
  if (failing === 0 && waiting === 0) return null
  const tone = failing > 0 ? "danger" : "warn"
  const count = failing > 0 ? failing : waiting
  const label =
    failing > 0
      ? `${plural(count, "host")} with failures`
      : `${plural(count, "host")} with warnings or pending work`
  const Icon = failing > 0 ? CircleXIcon : TriangleAlertIcon
  return (
    <span
      id={id}
      role="img"
      aria-label={label}
      title={label}
      data-tone={tone}
      className={cn(
        "flex items-center gap-0.5 rounded-full px-1.5 py-px text-[0.6875rem] leading-4 font-medium tabular-nums",
        COUNT_CLASS[tone],
      )}
    >
      <Icon aria-hidden className="size-3" />
      {count}
    </span>
  )
}

/**
 * The rows, in a box of their own that scrolls while the footer stays. Which
 * problem lists are open lives here, so each opening of the drop down starts
 * with the failed hosts open and every other host closed.
 */
function HostRows({
  hosts,
  shown,
  onPick,
}: {
  hosts: HostView[]
  shown: string
  onPick: (name: string) => void
}) {
  const [toggled, setToggled] = useState<Record<string, boolean>>({})
  return (
    <div className="min-h-0 flex-1 overflow-y-auto overscroll-contain p-1">
      <DropdownMenuRadioGroup value={shown} onValueChange={(value) => onPick(String(value))}>
        <div className="flex items-center gap-1">
          <DropdownMenuRadioItem value={ALL} className="min-w-0 flex-1 py-1.5">
            <ServerIcon className="text-muted-foreground" />
            All hosts
          </DropdownMenuRadioItem>
          <span aria-hidden className="size-7 shrink-0" />
        </div>
        <DropdownMenuSeparator />
        {hosts.map((host) => {
          const open = toggled[host.name] ?? host.sync.state === "failed"
          return (
            <HostRow
              key={host.name}
              host={host}
              open={open && hasProblems(host)}
              onToggle={() => setToggled((all) => ({ ...all, [host.name]: !open }))}
            />
          )
        })}
      </DropdownMenuRadioGroup>
    </div>
  )
}

/** One host: the row that picks it, the control that opens its problems, and the problems. */
function HostRow({
  host,
  open,
  onToggle,
}: {
  host: HostView
  open: boolean
  onToggle: () => void
}) {
  const problemsId = useId()
  const local = host.name === LOCAL_HOST
  const toggle = hasProblems(host)
  const action = `${open ? "Hide" : "Show"} sync problems of ${host.name}`
  return (
    <div data-host-row={host.name} className="flex flex-col">
      <div className="flex items-start gap-1">
        <DropdownMenuRadioItem value={host.name} className="min-w-0 flex-1 items-start py-1.5">
          <span className="flex min-w-0 flex-1 flex-col gap-0.5">
            <span className="flex min-w-0 flex-wrap items-center gap-x-2 gap-y-0.5">
              <HostName host={host.name} className="max-w-full" wrap />
              <HostLoadMarks load={host} />
            </span>
            <HostSyncState host={host} />
            {!local && host.unreachable ? (
              <span className="text-xs break-words text-muted-foreground">{host.unreachable}</span>
            ) : null}
            {local ? null : <StreamNote host={host} />}
            <HostLoadLines load={host} />
          </span>
        </DropdownMenuRadioItem>
        {toggle ? (
          <DropdownMenuItem
            closeOnClick={false}
            aria-label={action}
            aria-expanded={open}
            aria-controls={open ? problemsId : undefined}
            title={action}
            onClick={onToggle}
            className="mt-1 size-7 shrink-0 justify-center p-0 text-muted-foreground"
          >
            <ChevronDownIcon
              aria-hidden
              className={cn("size-4 transition-transform", open && "rotate-180")}
            />
          </DropdownMenuItem>
        ) : (
          <span aria-hidden className="size-7 shrink-0" />
        )}
      </div>
      {open ? <ProblemList id={problemsId} host={host} /> : null}
    </div>
  )
}

/** The app's stream to a host while it is not connected, drawn as a state line is. */
function StreamNote({ host }: { host: HostView }) {
  const stream = useHostStreamStore((state) => state.streams[host.name])
  const note = streamNote(host, stream)
  if (note === null) return null
  return (
    <span
      data-stream-note
      className="flex min-w-0 items-center gap-1.5 text-xs text-status-warn-fg"
    >
      <RadioTowerIcon aria-hidden className="size-3.5 shrink-0 text-status-warn" />
      <span className="min-w-0 break-words">{note}</span>
    </span>
  )
}

/** Pairs each problem with a key from its kind, item and message; identical entries get a counter. */
function problemKeys<T extends { kind: string; item: string; message: string }>(
  problems: T[],
): [string, T][] {
  const seen = new Map<string, number>()
  return problems.map((problem) => {
    const base = `${problem.kind}:${problem.item}:${problem.message}`
    const n = seen.get(base) ?? 0
    seen.set(base, n + 1)
    return [`${base}#${n}`, problem]
  })
}

/** A host's problems, grouped, under its row. */
function ProblemList({ id, host }: { id: string; host: HostView }) {
  const now = useClock(15_000)
  const { sync } = host
  const problems = sync.problems ?? []
  const failures = problems.filter((problem) => problem.kind === "failure")
  const warnings = problems.filter((problem) => problem.kind === "warning")
  const agents = sync.skipped_agents ?? []
  return (
    <section
      id={id}
      aria-label={`Sync problems of ${host.name}`}
      data-problems={host.name}
      className="mx-1 mt-0.5 mb-2 flex min-w-0 flex-col gap-3 rounded-md bg-muted/50 p-2.5 text-xs ring-1 ring-foreground/5"
    >
      <p className="text-muted-foreground">
        {sync.last_in_sync_at ? (
          <>
            Last in sync{" "}
            <time dateTime={sync.last_in_sync_at} title={formatAbsolute(sync.last_in_sync_at)}>
              {ago(sync.last_in_sync_at, now)}
            </time>
          </>
        ) : (
          "Never in sync"
        )}
      </p>
      {failures.length > 0 ? (
        <ProblemGroup title="Failures" count={failures.length}>
          {problemKeys(failures).map(([key, problem]) => (
            <Problem key={key} problem={problem} tone="danger" now={now} />
          ))}
        </ProblemGroup>
      ) : null}
      {warnings.length > 0 ? (
        <ProblemGroup title="Warnings" count={warnings.length}>
          {problemKeys(warnings).map(([key, problem]) => (
            <Problem key={key} problem={problem} tone="warn" now={now} />
          ))}
        </ProblemGroup>
      ) : null}
      {sync.missing_repositories.length > 0 ? (
        <ProblemGroup
          title="Missing repositories"
          count={sync.missing_repositories.length}
          note="No checkout of the same forge repository on this host."
        >
          {sync.missing_repositories.map((repository) => (
            <li key={repository.id} className="font-mono [overflow-wrap:anywhere]">
              {repository.forge ?? `${repository.id} (no forge)`}
            </li>
          ))}
        </ProblemGroup>
      ) : null}
      {agents.length > 0 ? (
        <ProblemGroup title="Skipped agents" count={agents.length}>
          {agents.map((agent) => (
            <li key={agent.id} className="flex flex-col gap-0.5">
              <span className="[overflow-wrap:anywhere]">
                <span className="font-mono font-medium">{agent.id}</span>
                <span className="text-muted-foreground"> · </span>
                <span className="font-mono text-muted-foreground">{agent.command}</span>
              </span>
              <span className="text-muted-foreground [overflow-wrap:anywhere]">
                Install <span className="font-mono">{agent.command}</span> on this host.
              </span>
            </li>
          ))}
        </ProblemGroup>
      ) : null}
      {sync.skipped_permissions > 0 ? (
        <ProblemGroup title="Skipped permissions" count={sync.skipped_permissions}>
          <li className="text-muted-foreground">
            {plural(sync.skipped_permissions, "learned permission")} not pushed: no checkout of
            their repository on this host.
          </li>
        </ProblemGroup>
      ) : null}
    </section>
  )
}

/** One group of the list: its title and count, an optional note, and its entries. */
function ProblemGroup({
  title,
  count,
  note,
  children,
}: {
  title: string
  count: number
  note?: string
  children: ReactNode
}) {
  const titleId = useId()
  return (
    <section aria-labelledby={titleId} data-group={title} className="flex flex-col gap-1.5">
      <SectionTitle id={titleId} className="flex items-baseline gap-1.5">
        {title}
        <span className="text-muted-foreground tabular-nums">{count}</span>
      </SectionTitle>
      {note ? <p className="text-muted-foreground">{note}</p> : null}
      <ul className="flex flex-col gap-2">{children}</ul>
    </section>
  )
}

type SyncProblem = NonNullable<HostView["sync"]["problems"]>[number]

const PROBLEM_EDGE: Record<Extract<SyncTone, "danger" | "warn">, string> = {
  danger: "border-status-danger",
  warn: "border-status-warn",
}

/** A failure or a warning: its item, its message, when, how many attempts, and its copy control. */
function Problem({
  problem,
  tone,
  now,
}: {
  problem: SyncProblem
  tone: "danger" | "warn"
  now: number
}) {
  const messageId = useId()
  return (
    <li
      data-problem={problem.item}
      className={cn("flex min-w-0 flex-col gap-0.5 border-l-2 pl-2", PROBLEM_EDGE[tone])}
    >
      <span className="flex min-w-0 items-start gap-1">
        <span className="min-w-0 flex-1 pt-0.5 font-mono font-medium [overflow-wrap:anywhere]">
          {problem.item}
        </span>
        <DropdownMenuItem
          closeOnClick={false}
          aria-label={`Copy ${problem.item}`}
          aria-describedby={messageId}
          title="Copy the item and its message"
          onClick={() => copyProblem(problem)}
          className="size-6 shrink-0 justify-center p-0 text-muted-foreground"
        >
          <CopyIcon aria-hidden className="size-3.5" />
        </DropdownMenuItem>
      </span>
      <span id={messageId} className="whitespace-pre-wrap [overflow-wrap:anywhere]">
        {problem.message}
      </span>
      <span className="text-muted-foreground tabular-nums">
        <time dateTime={problem.at} title={formatAbsolute(problem.at)}>
          {ago(problem.at, now)}
        </time>
        {" · "}
        {plural(problem.attempts, "attempt")}
      </span>
    </li>
  )
}

/** Put a problem's item and full message on the clipboard, and say whether it went. */
async function copyProblem(problem: SyncProblem) {
  if (await copyText(`${problem.item}: ${problem.message}`)) {
    toast.success(`Copied ${problem.item}`)
  } else {
    toast.error("Could not copy to the clipboard")
  }
}
