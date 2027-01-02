/**
 * `ariadne task ls` as a board: every task and subtask of the selected hosts,
 * narrowed by status and by title.
 *
 * Nothing here polls. The rows come out of the query cache, which the single
 * SSE connection patches and invalidates, so a task created or cancelled
 * anywhere — this window, another one, the CLI, the daemon itself — shows up
 * without a refresh.
 */

import { FilterIcon, ListChecksIcon, PlusIcon, SearchIcon } from "lucide-react"
import { useSearchParams } from "react-router-dom"

import { EmptyState } from "@/components/empty-state"
import { IconButton } from "@/components/icon-button"
import { PageHeader } from "@/components/page-header"
import { HEADER_TABS } from "@/components/page-header-context"
import { PageHeaderFilters } from "@/components/page-header-filters"
import { Button } from "@/components/ui/button"
import {
  DropdownMenu,
  DropdownMenuCheckboxItem,
  DropdownMenuContent,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu"
import { Input } from "@/components/ui/input"
import { Tabs, TabsList, TabsTrigger } from "@/components/ui/tabs"
import { useOpenNew } from "@/features/new/open-new-context"
import { TASK_STATUS_META } from "@/features/tasks/status"
import { NEW_SHORTCUT } from "@/hooks/use-global-shortcuts"
import { useHostSelection } from "@/hooks/use-host-filter"
import { useRowsShowHost } from "@/hooks/use-host-label"
import { keySequenceLabel } from "@/lib/shortcuts"
import { TAB_ICONS } from "@/lib/tab-icons"
import {
  ACTIVE_FILTER,
  FINISHED_FILTER,
  isActiveFilter,
  NO_STATUS_FILTER,
  sameFilter,
  TASK_STATUSES,
  toggleStatusFilter,
} from "./filters"
import { TaskBoard } from "./task-board"
import { useStatusFilter } from "./use-status-filter"

export function TasksPage() {
  const [search, setSearch] = useSearchParams()
  const { statuses, filterBy } = useStatusFilter()
  const openNew = useOpenNew()
  const query = search.get("q") ?? ""
  function setQuery(value: string) {
    const next = new URLSearchParams(search)
    if (value) next.set("q", value)
    else next.delete("q")
    setSearch(next, { replace: true })
  }

  // A daemon also lists the tasks it runs on another host, so the tasks are read
  // from every reachable host, and the board shows what runs on the selected ones.
  const selection = useHostSelection()
  const showHost = useRowsShowHost()
  const active = isActiveFilter(statuses)
  const all = statuses.length === 0
  const finished = sameFilter(statuses, FINISHED_FILTER)
  const custom = !active && !all && !finished

  // The board owns the scrolling (its headers stick to it), so the screen is a
  // fixed-height column rather than a page that grows: `h-full` against the
  // shell's `<main>`, which is itself a `flex-1 min-h-0` item, and both engines
  // resolve it — measured in the Tauri window, the board comes out exactly as
  // tall as what is left. Keeping `<main>` from scrolling behind it is the
  // board's own job, on `BOARD_BOX`: what a scrollport hides is still overflow
  // for the scroller above it unless the scrollport says otherwise.
  return (
    <div className="flex h-full min-h-0 flex-col gap-4">
      <PageHeader
        title="Tasks"
        description="What Ariadne is working on, and what it has finished."
        actions={
          <>
            <div className="flex items-center gap-1">
              <Tabs
                value={custom ? "custom" : active ? "active" : all ? "all" : "finished"}
                onValueChange={(value) =>
                  filterBy(
                    value === "active"
                      ? ACTIVE_FILTER
                      : value === "all"
                        ? NO_STATUS_FILTER
                        : FINISHED_FILTER,
                  )
                }
              >
                <TabsList aria-label="Task status" className={HEADER_TABS}>
                  <TabsTrigger value="active" icon={<TAB_ICONS.active />} label="Active" />
                  <TabsTrigger value="all" icon={<TAB_ICONS.all />} label="All" />
                  <TabsTrigger value="finished" icon={<TAB_ICONS.finished />} label="Finished" />
                </TabsList>
              </Tabs>
              <DropdownMenu>
                <DropdownMenuTrigger
                  render={
                    <IconButton
                      variant={custom ? "secondary" : "outline"}
                      size="icon"
                      icon={<FilterIcon />}
                      label="Filter by status"
                      aria-pressed={custom}
                    />
                  }
                />
                {/* Checkbox items stay open on a click, which is what a filter
                built out of several of them needs. */}
                <DropdownMenuContent align="end" className="w-40">
                  <DropdownMenuCheckboxItem
                    checked={statuses.length === 0}
                    onCheckedChange={() => filterBy(NO_STATUS_FILTER)}
                  >
                    All statuses
                  </DropdownMenuCheckboxItem>
                  <DropdownMenuSeparator />
                  {TASK_STATUSES.map((status) => (
                    <DropdownMenuCheckboxItem
                      key={status}
                      checked={statuses.includes(status)}
                      onCheckedChange={() => filterBy(toggleStatusFilter(statuses, status))}
                    >
                      {TASK_STATUS_META[status].label}
                    </DropdownMenuCheckboxItem>
                  ))}
                </DropdownMenuContent>
              </DropdownMenu>
            </div>
            <Button aria-keyshortcuts={NEW_SHORTCUT.key} onClick={() => openNew({})}>
              <PlusIcon />
              New
              <kbd aria-hidden className="font-sans text-xs opacity-70">
                {keySequenceLabel(NEW_SHORTCUT)}
              </kbd>
            </Button>
          </>
        }
      />

      <TaskBoard
        renderControls={(viewFilters) => (
          <PageHeaderFilters
            filters={[
              {
                id: "title",
                active: Boolean(query.trim()),
                control: (
                  <div className="relative">
                    <SearchIcon className="pointer-events-none absolute top-2.5 left-2 size-4 text-muted-foreground" />
                    <Input
                      aria-label="Search tasks by title"
                      placeholder="Search titles"
                      className="w-44 pl-8"
                      value={query}
                      onChange={(event) => setQuery(event.target.value)}
                    />
                  </div>
                ),
              },
              ...viewFilters,
            ]}
          />
        )}
        hosts={selection.scope}
        selected={selection.selected}
        absent={selection.listed.length > 1 ? selection.absent : undefined}
        statuses={statuses}
        pending={selection.isPending}
        query={query}
        showHost={showHost}
        // The screen is the one the user is here to fill, so the empty state
        // carries the way to fill it rather than only naming the gap.
        empty={
          <EmptyState
            icon={<ListChecksIcon className="size-5" />}
            title="No tasks yet"
            description="A task is what Ariadne works on: describe one, and agents take it through the steps of its workflow."
            action={
              <Button variant="outline" size="sm" onClick={() => openNew({})}>
                <PlusIcon />
                New
              </Button>
            }
          />
        }
      />
    </div>
  )
}
