/** The shell's persistent entry point to the shared live attention list. */

import { useQueries } from "@tanstack/react-query"
import { BellIcon, ListIcon, RotateCcwIcon } from "lucide-react"
import { useRef, useState } from "react"
import type { Host } from "@/api"
import { HostName } from "@/components/host-label"
import { IconButton } from "@/components/icon-button"
import { OverlayHeader } from "@/components/ui/overlay-header"
import { Popover, PopoverContent, PopoverTrigger } from "@/components/ui/popover"
import { Sheet, SheetContent } from "@/components/ui/sheet"
import { Skeleton } from "@/components/ui/skeleton"
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip"
import { SESSION_ATTENTION_META } from "@/features/sessions/session-display"
import { taskQueryOptions } from "@/features/tasks/queries"
import { STALLED_META } from "@/features/tasks/stalled"
import { TASK_STATUS_META } from "@/features/tasks/status"
import { describeError, shortId } from "@/lib/format"

import { type AttentionItem, affectedTasks, recoveryHeadline, useAttention } from "./attention"
import { AttentionBlock } from "./attention-block"

/** The shared attention list, available from every screen. */
export function AttentionPopover() {
  const attention = useAttention()
  const [open, setOpen] = useState(false)
  const [drawerOpen, setDrawerOpen] = useState(false)
  const triggerRef = useRef<HTMLButtonElement>(null)
  const picked = useRef(false)
  const unavailable = attention.items.length === 0 && attention.error !== null
  const empty =
    attention.items.length === 0 && !attention.isPending && !unavailable && !attention.partial
  if (empty && !drawerOpen) return null
  return (
    <>
      <Popover open={open} onOpenChange={setOpen}>
        <Tooltip>
          <PopoverTrigger
            render={
              <TooltipTrigger
                render={
                  <button
                    type="button"
                    ref={triggerRef}
                    className="relative flex h-8 shrink-0 items-center justify-center gap-1 rounded-md border px-2 text-sm text-status-warn-fg @max-[48rem]/header:w-8 @max-[48rem]/header:px-0"
                    aria-label={
                      attention.isPending
                        ? "Needs attention, loading"
                        : `Needs attention, ${attention.items.length} items`
                    }
                  />
                }
              />
            }
          >
            <BellIcon aria-hidden className="hidden size-4 @max-[72rem]/header:block" />
            <span className="@max-[72rem]/header:sr-only">Needs attention</span>
            <span className="@max-[48rem]/header:absolute @max-[48rem]/header:-top-1 @max-[48rem]/header:-right-1 @max-[48rem]/header:rounded-full @max-[48rem]/header:bg-status-warn-soft @max-[48rem]/header:px-1 @max-[48rem]/header:text-[0.6875rem] @max-[48rem]/header:leading-4 @max-[48rem]/header:font-medium @max-[48rem]/header:tabular-nums">
              {attention.isPending ? (
                <Skeleton className="inline-block h-4 w-6" />
              ) : (
                attention.items.length || "!"
              )}
            </span>
          </PopoverTrigger>
          <TooltipContent>Needs attention</TooltipContent>
        </Tooltip>
        <PopoverContent align="end" className="w-[min(24rem,calc(100vw-1rem))] p-0">
          <header className="flex items-center justify-between border-b px-3 py-2 font-semibold">
            <span>
              Needs attention ·{" "}
              {attention.isPending ? (
                <Skeleton className="inline-block h-4 w-6" />
              ) : (
                attention.items.length
              )}
            </span>
            <IconButton
              variant="ghost"
              size="icon-xs"
              icon={<ListIcon />}
              label="View all"
              onClick={() => {
                setOpen(false)
                setDrawerOpen(true)
              }}
            />
          </header>
          {unavailable ? <HostErrors attention={attention} className="px-3 py-2" /> : null}
          <ul className="max-h-[min(70vh,32rem)] divide-y overflow-y-auto">
            {attention.items.map((item) => (
              <AttentionBlock key={rowKey(item)} item={item} onSelect={() => setOpen(false)} />
            ))}
          </ul>
          {attention.isPending ? (
            <div role="status" aria-label="Loading attention" className="px-3 py-2">
              <Skeleton className="h-10 w-full" />
            </div>
          ) : null}

          {attention.partial ? (
            <HostErrors
              attention={attention}
              className="border-t px-3 py-2 text-xs text-muted-foreground"
              partial
            />
          ) : null}
        </PopoverContent>
      </Popover>
      <Sheet
        open={drawerOpen}
        onOpenChange={setDrawerOpen}
        onOpenChangeComplete={(next) => {
          // A picked row moved the keyboard to its target; only a dismissal returns it here.
          if (!next && !picked.current) triggerRef.current?.focus()
          picked.current = false
        }}
      >
        <SheetContent className="sm:max-w-3xl">
          <AttentionDrawer
            attention={attention}
            onSelect={() => {
              picked.current = true
              setDrawerOpen(false)
            }}
          />
        </SheetContent>
      </Sheet>
    </>
  )
}

const NO_TASK = "__none__"

/** The reasons a row is on the list, as filter keys with their labels. */
function reasonsOf(item: AttentionItem): { key: string; label: string }[] {
  const out: { key: string; label: string }[] = []
  if (item.taskReason === "stalled") out.push({ key: "task:stalled", label: STALLED_META.label })
  else if (item.taskReason && item.task)
    out.push({ key: "task:failed", label: TASK_STATUS_META[item.task.status].label })
  else if (item.taskReason) out.push({ key: "task:failed", label: "Failed" })
  if (item.sessionReason)
    out.push({
      key: `session:${item.sessionReason}`,
      label: SESSION_ATTENTION_META[item.sessionReason].label,
    })
  if (item.recovery)
    out.push({ key: `recovery:${item.recovery.reason}`, label: recoveryHeadline(item.recovery) })
  return out
}

/** The popover's own list, wider, with a task and a reason filter over it. */
function AttentionDrawer({
  attention,
  onSelect,
}: {
  attention: ReturnType<typeof useAttention>
  onSelect: () => void
}) {
  const [task, setTask] = useState("")
  const [reason, setReason] = useState("")
  const unavailable = attention.items.length === 0 && attention.error !== null
  const named = attention.items.flatMap((item) =>
    affectedTasks(item).map((one) => ({ ...one, host: item.host })),
  )
  const tasks = useTaskTitles(named)
  const hasNoTask = attention.items.some((item) => affectedTasks(item).length === 0)
  const reasons = new Map<string, string>()
  for (const item of attention.items) {
    for (const r of reasonsOf(item)) reasons.set(r.key, r.label)
  }
  // A value whose option is gone (its last item resolved) is no filter, as the select shows.
  const activeTask = task === NO_TASK ? (hasNoTask ? task : "") : tasks.has(task) ? task : ""
  const activeReason = reasons.has(reason) ? reason : ""
  const ofTask = (item: AttentionItem) => {
    const own = affectedTasks(item)
    return activeTask === NO_TASK
      ? own.length === 0
      : own.some(({ id }) => taskKey(item.host, id) === activeTask)
  }
  const shown = attention.items.filter(
    (item) =>
      (!activeTask || ofTask(item)) &&
      (!activeReason || reasonsOf(item).some((r) => r.key === activeReason)),
  )
  const selectClass = "h-8 rounded-md border bg-background px-2 text-sm"
  return (
    <>
      <OverlayHeader
        title="Needs attention"
        description={
          attention.isPending ? (
            <Skeleton className="h-4 w-24" />
          ) : (
            `Showing ${shown.length} of ${attention.items.length}`
          )
        }
      />
      <div className="flex flex-wrap gap-2">
        <label className="flex items-center gap-1 text-xs">
          Task
          <select
            className={selectClass}
            value={activeTask}
            onChange={(event) => setTask(event.target.value)}
          >
            <option value="">All tasks</option>
            {[...tasks].map(([id, title]) => (
              <option key={id} value={id}>
                {title}
              </option>
            ))}
            {hasNoTask ? <option value={NO_TASK}>No task</option> : null}
          </select>
        </label>
        <label className="flex items-center gap-1 text-xs">
          Reason
          <select
            className={selectClass}
            value={activeReason}
            onChange={(event) => setReason(event.target.value)}
          >
            <option value="">All reasons</option>
            {[...reasons].map(([key, label]) => (
              <option key={key} value={key}>
                {label}
              </option>
            ))}
          </select>
        </label>
      </div>
      {unavailable ? <HostErrors attention={attention} /> : null}
      {!attention.isPending && !unavailable && attention.items.length === 0 ? (
        <p>Nothing needs attention.</p>
      ) : null}
      {!attention.isPending && attention.items.length > 0 && shown.length === 0 ? (
        <p>No attention items match these filters.</p>
      ) : null}
      <ul className="divide-y rounded-md border">
        {shown.map((item) => (
          <AttentionBlock key={rowKey(item)} item={item} onSelect={onSelect} expanded />
        ))}
      </ul>
      {attention.isPending ? (
        <div role="status" aria-label="Loading attention">
          <Skeleton className="h-10 w-full" />
        </div>
      ) : null}
      {attention.partial ? (
        <HostErrors attention={attention} className="text-xs text-muted-foreground" partial />
      ) : null}
    </>
  )
}

/**
 * One line per host whose attention read failed, naming it and giving its
 * reason, each with its own Retry. The other hosts' items stay on the list.
 */
function HostErrors({
  attention,
  className,
  partial = false,
}: {
  attention: ReturnType<typeof useAttention>
  className?: string
  partial?: boolean
}) {
  return attention.errors.map(({ host, error }) => (
    <p key={host} className={className}>
      {partial ? "Some items could not load" : "Could not load attention"} on{" "}
      <HostName host={host} /> — {describeError(error)}. <Retry onClick={attention.refetch} />
    </p>
  ))
}

function Retry({ onClick }: { onClick: () => void }) {
  return (
    <IconButton
      variant="ghost"
      size="icon-xs"
      icon={<RotateCcwIcon />}
      label="Retry"
      onClick={onClick}
    />
  )
}

/** A task as a filter key: ids are only unique on the host that minted them. */
function taskKey(host: Host, id: string): string {
  return `${host}\n${id}`
}

/**
 * The title of each task that an item names, by its key. An item that names a
 * session alone does not say the title of its task, so that one is read; the
 * short id stands in until it is there.
 */
function useTaskTitles(tasks: readonly { host: Host; id: string; title?: string }[]) {
  const titles = new Map<string, string>()
  for (const { host, id, title } of tasks) if (title) titles.set(taskKey(host, id), title)
  const unnamed = [
    ...new Map(tasks.map((task) => [taskKey(task.host, task.id), task])).entries(),
  ].filter(([key]) => !titles.has(key))
  const reads = useQueries({
    queries: unnamed.map(([, { host, id }]) => taskQueryOptions(host, id)),
  })
  unnamed.forEach(([key, { id }], index) => {
    titles.set(key, reads[index]?.data?.title ?? `Task ${shortId(id)}`)
  })
  return titles
}

/** A row's React key: ids are only unique on the host that raised them. */
function rowKey(item: AttentionItem): string {
  return `${item.host}\n${item.id}`
}
