/**
 * "Stacked on", wherever it is said.
 *
 * A task that started on the branches of upstream tasks that had not finished
 * (goal-and-task-lifecycle, "Start on the upstream branches") says so with one pill, on the board
 * card and in the
 * panel header: the first upstream's title, and a count of the others. The
 * full list is in the pill's hint and in its accessible name. The panel
 * header's pill instead links each title to that task.
 */

import { useQueries } from "@tanstack/react-query"
import { Link } from "react-router-dom"

import type { Host, TaskRowDto } from "@/api"
import { StatusBadge } from "@/components/status-badge"
import { Popover, PopoverContent, PopoverTrigger } from "@/components/ui/popover"
import { useTaskPanelTo } from "@/routes/paths"
import { taskQueryOptions } from "./queries"

const STACKED_TONE = "bg-muted text-muted-foreground"

/** The ids a task is stacked on; none for a task the daemon sent no field for. */
export function stackedOn(task: Pick<TaskRowDto, "stacked_on">): string[] {
  return task.stacked_on ?? []
}

/** Each upstream by title, or by id until its task has loaded. */
function useUpstreams(host: Host, ids: string[]): { id: string; title: string }[] {
  const results = useQueries({ queries: ids.map((id) => taskQueryOptions(host, id)) })
  return ids.map((id, index) => ({ id, title: results[index]?.data?.title ?? id }))
}

/** What the pill says: the first title, and how many more there are. */
function stackedLabel(titles: string[]): string {
  const more = titles.length > 1 ? ` +${titles.length - 1}` : ""
  return `Stacked on ${titles[0]}${more}`
}

/** The pill for the board card: the label, with the full list in its hint and name. */
export function StackedBadge({
  host,
  task,
  hintTabIndex,
}: {
  host: Host
  task: TaskRowDto
  hintTabIndex?: number
}) {
  const ids = stackedOn(task)
  const upstreams = useUpstreams(host, ids)
  if (ids.length === 0) return null
  const titles = upstreams.map((upstream) => upstream.title)
  const list = `Stacked on ${titles.join(", ")}`
  return (
    <StatusBadge
      size="sm"
      label={stackedLabel(titles)}
      tone={STACKED_TONE}
      hint={`Started on the branches of unfinished tasks: ${titles.join(", ")}`}
      hintTabIndex={hintTabIndex}
      ariaLabel={list}
      className="max-w-full min-w-0 truncate"
    />
  )
}

/**
 * The pill for the panel header: the same summary as the card's, with the
 * first title a link, and the others behind the count, each a link too.
 */
export function StackedLinks({ host, task }: { host: Host; task: Pick<TaskRowDto, "stacked_on"> }) {
  const ids = stackedOn(task)
  const upstreams = useUpstreams(host, ids)
  if (ids.length === 0) return null
  const [first, ...others] = upstreams
  if (!first) return null
  return (
    <span
      role="note"
      aria-label={`Stacked on ${upstreams.map((upstream) => upstream.title).join(", ")}`}
      className={`inline-flex min-w-0 items-center gap-1 rounded-full px-2 py-0.5 text-xs font-medium ${STACKED_TONE}`}
    >
      <span>Stacked on</span>
      <span className="min-w-0 truncate">
        <UpstreamLink host={host} id={first.id} title={first.title} />
      </span>
      {others.length > 0 && (
        <Popover>
          <PopoverTrigger
            aria-label={`${others.length} more upstream ${others.length === 1 ? "task" : "tasks"}`}
            className="rounded-full underline-offset-3 hover:underline"
          >
            +{others.length}
          </PopoverTrigger>
          <PopoverContent className="w-auto max-w-xs gap-1 p-2">
            {others.map((upstream) => (
              <UpstreamLink key={upstream.id} host={host} id={upstream.id} title={upstream.title} />
            ))}
          </PopoverContent>
        </Popover>
      )}
    </span>
  )
}

function UpstreamLink({ host, id, title }: { host: Host; id: string; title: string }) {
  const to = useTaskPanelTo(id, host)
  return (
    <Link to={to} replace className="underline-offset-3 hover:underline">
      {title}
    </Link>
  )
}
