/**
 * The sessions table on its own, told what to show and what is selected.
 *
 * Rows select instead of linking anywhere, so the same table serves the
 * session tabs of both the goal panel and the task panel — a panel picks a
 * session without leaving the panel it is floating over.
 *
 * The session *is* one cell — the seat it ran as, with its id after it on the
 * same line, small and quiet enough to read as the aside it is — and what it
 * spent rides in the hint behind its last activity, beside the two stamps
 * that were already there. This is the panel's own table: the merged listing
 * over every session, of both kinds, is `sessions-page.tsx`'s own table, built
 * for the paging and the columns that screen alone needs.
 *
 * The filters come from the caller (`{goal, seat: "orchestrator"}`, `{task}`)
 * and always scope the list to one goal or one task, which is what decides
 * what an empty list is called: the subject is the panel's own heading, and
 * repeating it on every row says nothing.
 *
 * The list stays live on its own: `session_created` and `session_updated`
 * invalidate `sessions.lists()` in the event dispatcher, so a session starting,
 * going idle or being killed shows up here without a refresh. It is ordered by
 * what moved last (see {@link byLastActivity}), which is what keeps the row
 * that just changed at the top rather than wherever the daemon listed it.
 */

import { useQueries } from "@tanstack/react-query"
import { type ReactNode, useState } from "react"
import { useSearchParams } from "react-router-dom"

import type { Host, SessionDto } from "@/api"
import { DataTable, OpenTableRow, TableEmpty } from "@/components/data-table"
import { ErrorState, hostTitle } from "@/components/error-state"
import { HostLabel } from "@/components/host-label"
import { TokenHalves } from "@/components/token-figure"
import { TableCell } from "@/components/ui/table"
import { When, WhenDetail } from "@/components/when"
import { ModelPin } from "@/features/models/model-pin"
import { shortId } from "@/lib/format"

import { type SessionListFilters, sessionsQueryOptions } from "./queries"
import {
  SessionAttentionBadge,
  SessionStatusBadge,
  seatLabel,
  shownAttention,
} from "./session-display"
import { type SessionRowDialog, SessionRowDialogs, SessionRowMenu } from "./session-row-menu"

const COLUMNS = [
  { header: "Session", className: "min-w-36" },
  { header: "Model", className: "min-w-36" },
  { header: "Status" },
  { header: "Last activity", alignRight: true },
  {},
]

/**
 * The rows in the order the table shows them: whatever moved last, first.
 *
 * The daemon lists sessions oldest-first, which puts the agent that is working
 * right now at the bottom of a long screen — and this table is read for what is
 * happening, not for what a goal's history was. `created_at` stands in for a
 * session that has never reported activity, so the order is total and a session
 * with nothing to say still sits where it belongs.
 */
function byLastActivity(sessions: SessionDto[]): SessionDto[] {
  const movedAt = (session: SessionDto) => session.last_activity_at ?? session.created_at ?? ""
  return [...sessions].sort((a, b) => movedAt(b).localeCompare(movedAt(a)))
}

/**
 * What an empty list is called where it is empty; never claims more than the
 * list is actually showing.
 *
 * A list narrowed to one seat is that seat's list — the goal panel's tab is
 * the orchestrator's sessions alone — so an empty one says the seat is
 * missing rather than that the goal has no sessions, which is a thing it can
 * say while four of them are running.
 */
function emptyTitle(filters: SessionListFilters): string {
  if (filters.seat) return `No ${seatLabel(filters.seat).toLowerCase()} session yet`
  if (filters.pull_request) return "No Ariadne session on this request yet"
  if (filters.task) return "No sessions yet for this task"
  if (filters.goal) return "No sessions yet for this goal"
  return "No sessions yet"
}

export function SessionsList({
  host,
  filters,
  selectedId,
  sessionStep,
  onSelect,
}: {
  /** The host the sessions run on. */
  host: Host
  filters: SessionListFilters
  /**
   * Id of the row to mark as selected. Defaults to `?session=` — the one param
   * every caller drives a session selection with — so a list that stays on
   * screen under an open panel marks the row that opened it without being
   * told which one that was.
   */
  selectedId?: string
  /**
   * The workflow step a row's agent works, read by title under its seat.
   * The task panel's table and the pull request panel's table of its task
   * pass this. The goal panel's leaves it out, and its rows show no step.
   */
  sessionStep?: (session: SessionDto) => string | undefined
  /** Called with the whole session, so callers do not have to look it up again. */
  onSelect: (session: SessionDto) => void
}) {
  return (
    <HostSessionsList
      lists={[{ host, filters }]}
      selectedId={selectedId}
      sessionStep={sessionStep}
      onSelect={(session) => onSelect(session)}
    />
  )
}

/**
 * The same table over the sessions of several hosts, one read per host,
 * merged by what moved last. Where `showHost` says so, each row names its
 * host, and a host that failed shows its error above the rest.
 */
export function HostSessionsList({
  lists,
  showHost = new Set(lists.map((list) => list.host)).size > 1,
  selectedId,
  sessionStep,
  onSelect,
}: {
  /** One read per host: the host and the filters it is read with. */
  lists: readonly { host: Host; filters: SessionListFilters }[]
  /** Whether each row names its host: by default, when `lists` reads more than one. */
  showHost?: boolean
  selectedId?: string
  /** The step of a row, as in {@link SessionsList}, or what stands in while it loads. */
  sessionStep?: (session: SessionDto, host: Host) => ReactNode
  onSelect: (session: SessionDto, host: Host) => void
}) {
  const [search] = useSearchParams()
  const [dialog, setDialog] = useState<SessionRowDialog | null>(null)
  const selected = selectedId ?? search.get("session") ?? undefined
  const reads = useQueries({
    queries: lists.map(({ host, filters }) => sessionsQueryOptions(host, filters)),
  })
  const pending = reads.some((read) => read.isPending)
  const hostOf = new Map(
    reads.flatMap((read, index) =>
      (read.data ?? []).map((session) => [session, lists[index]?.host as Host] as const),
    ),
  )
  const rows = byLastActivity([...hostOf.keys()]).map((session) => ({
    session,
    host: hostOf.get(session) as Host,
  }))
  const empty = !pending && rows.length === 0 && reads.every((read) => read.data !== undefined)

  return (
    <div className="space-y-4">
      {reads.map((read, index) =>
        read.isError ? (
          <ErrorState
            // biome-ignore lint/suspicious/noArrayIndexKey: one read per entry of `lists`, in its order
            key={index}
            title={hostTitle(
              "Could not load sessions",
              lists[index]?.host as Host,
              new Set(lists.map((list) => list.host)).size,
            )}
            error={read.error}
            onRetry={() => void read.refetch()}
          />
        ) : null,
      )}

      <DataTable
        pinnedEnd
        keepRowsWhilePending
        label="Sessions"
        query={{ data: rows, isPending: pending }}
        errorTitle="Could not load sessions"
        columns={COLUMNS}
        empty={empty ? <TableEmpty title={emptyTitle(lists[0]?.filters ?? {})} /> : null}
        rowKey={({ host, session }) => `${host} ${session.id}`}
        renderRow={({ host, session }) => (
          <SessionRow
            host={host}
            showHost={showHost}
            session={session}
            selected={session.id === selected}
            step={sessionStep?.(session, host)}
            onSelect={(next) => onSelect(next, host)}
            onDialog={setDialog}
          />
        )}
      />
      <SessionRowDialogs dialog={dialog} onClose={() => setDialog(null)} />
    </div>
  )
}

function SessionRow({
  host,
  showHost,
  session,
  selected,
  step,
  onSelect,
  onDialog,
}: {
  host: Host
  /** Whether the row names its host: the list reads more than one. */
  showHost: boolean
  session: SessionDto
  selected: boolean
  /** The title of the workflow step the session's agent works, if any. */
  step?: ReactNode
  onSelect: (session: SessionDto) => void
  onDialog: (dialog: SessionRowDialog) => void
}) {
  const attention = shownAttention(session)
  const seat = seatLabel(session.seat)
  return (
    <OpenTableRow
      onOpen={() => onSelect(session)}
      aria-label={`Open ${seat} session ${shortId(session.id)}`}
      data-focus-return={session.id}
      data-state={selected ? "selected" : undefined}
    >
      {/* The seat and the id on the same line, small and quiet enough that
          the seat is still what the cell reads as. The step, where the
          caller names one, rides underneath — an agent of a task, not the
          goal panel's orchestrator. */}
      <TableCell>
        <span className="flex items-center gap-2">
          <span>{seat}</span>
          {showHost ? <HostLabel host={host} /> : null}
          <span className="font-mono text-xs text-muted-foreground" title={session.id}>
            {shortId(session.id)}
          </span>
        </span>
        {step ? <span className="block text-xs text-muted-foreground">{step}</span> : null}
      </TableCell>
      {/* What the agent runs on, and nothing else: an agent has no name to
          carry it any more, so this column is the model itself — the agent and
          the model of it as one id, with the effort after an `@` where one is
          pinned. The seat is already on the row, so it is not repeated here.
          It is the session's own snapshot: what it was launched on. */}
      <TableCell className="max-w-36 text-muted-foreground lg:max-w-56">
        <ModelPin model={session.model} effort={session.effort} mode="row" />
      </TableCell>
      {/* The reason rides in the status cell rather than taking a fifth
          column: it is empty for almost every row, and where it is not it is
          the one thing on the row worth reading — a session can be `running`
          and still be waiting on a permission prompt. */}
      <TableCell>
        <div className="flex flex-wrap items-center gap-1.5">
          <SessionStatusBadge status={session.status} />
          {attention ? <SessionAttentionBadge attention={attention} /> : null}
        </div>
      </TableCell>
      {/* The compact age is the column's text — the heading says what it is
          the age of, and "N minutes ago" down a column is a column of repeated
          words. Everything else about the session's clock is the hint behind
          it, which is where the columns this table has no room for live. */}
      <TableCell className="text-right tabular-nums text-muted-foreground">
        <When
          at={session.last_activity_at}
          format="age"
          label="last activity"
          detail={
            <>
              <WhenDetail label="started" at={session.created_at} />
              <WhenDetail label="ended" at={session.ended_at} />
              <span className="flex items-center gap-2 text-background/70">
                tokens
                <TokenHalves usage={session.usage} />
              </span>
            </>
          }
        />
      </TableCell>
      <TableCell className="text-right">
        <SessionRowMenu host={host} session={session} onSelect={onSelect} onDialog={onDialog} />
      </TableCell>
    </OpenTableRow>
  )
}
