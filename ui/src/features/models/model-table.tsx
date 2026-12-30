/**
 * The model catalog of one agent: what it can be staffed on, which of those
 * the user allows, and how each one ranks against the rest.
 *
 * Discovery supplies the rows. An action in each row's menu turns the model
 * on or off. A model turned off is refused as a pin and never offered to an
 * orchestrator sizing a plan, while work already staffed on it keeps running.
 *
 * The rank beside it is a second, independent decision: flagship, frontier, balanced,
 * fast or local, so the orchestrator staffs the smallest one a task earns
 * rather than always reaching for the strongest model in the catalog. An
 * unranked model stays usable — a fresh install still works — with a ranked
 * one preferred over it.
 *
 * A table per agent rather than one flat list, because the agent is half of
 * what a model *is*: the id carries it, and turning a whole agent off is the
 * common gesture. The section around each of these is the agent it belongs to
 * (see `features/agents/agents-page.tsx`), which is why no row repeats the
 * agent's name — its heading has already said it.
 *
 * Over several hosts a model is still one row: the hosts that offer it are
 * pills in the Hosts column, beside a word where a host's rank or availability is
 * not `local`'s yet. A checkbox column picks rows for a bulk rank or availability.
 *
 * A gateway row's rank is fixed at `local`: its menu says so in place of the ranks, and a bulk
 * rank leaves it out.
 *
 * A disabled row stays where it is, greyed, rather than moving to a section
 * of its own: what a reader came for is "is this one on", and a row that
 * jumps when it is toggled is a row they then have to find again.
 */

import { type ReactNode, useRef, useState } from "react"
import { toast } from "sonner"
import { type Host, type HostRow, LOCAL_HOST, type ModelDto, type ModelRank, useHosts } from "@/api"
import { DataTable, TableEmpty } from "@/components/data-table"
import { HostLabel, HostName } from "@/components/host-label"
import { HostSelect } from "@/components/host-select"
import { PageHeaderFilters } from "@/components/page-header-filters"
import { RowMenu, RowMenuItem, RowMenuSubmenu } from "@/components/row-menu"
import { Badge } from "@/components/ui/badge"
import { Button } from "@/components/ui/button"
import { Checkbox } from "@/components/ui/checkbox"
import { DropdownMenuRadioGroup, DropdownMenuRadioItem } from "@/components/ui/dropdown-menu"
import { Input } from "@/components/ui/input"
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select"
import { Skeleton } from "@/components/ui/skeleton"
import { TableCell, TableRow } from "@/components/ui/table"
import { cn, describeError, plural } from "@/lib/format"

import {
  filterModels,
  filtersActive,
  type MergedModel,
  type ModelFilters,
  mergeModels,
  NO_FILTERS,
} from "./merge-models"
import { useBatchUpdateModels, useSetModelEnabled, useSetModelRank } from "./queries"

/** The value the picker sends for a model with no rank. Not `""`: a select's
 * value is never the empty string, and `null` is not a valid item value. */
const UNRANKED = "unranked"

/**
 * The ranks a model can be given, in ladder order, and the one line each
 * means on screen — the picker's own list is where a reader learns what they
 * are, since there is nowhere else on this screen to put it.
 *
 * `local` is last and out of ladder order on purpose: it says where a model
 * runs rather than how capable it is, so the orchestrator never reaches for
 * it on its own — only a pin that names it does.
 */
const RANKS: { value: ModelRank; label: string; meaning: string }[] = [
  {
    value: "flagship",
    label: "Flagship",
    meaning: "the vendor's most capable and most costly model, for the hardest work only",
  },
  { value: "frontier", label: "Frontier", meaning: "a highly capable model, for hard work" },
  { value: "balanced", label: "Balanced", meaning: "the default for most tasks" },
  { value: "fast", label: "Fast", meaning: "the cheapest model that still earns a task" },
  {
    value: "local",
    label: "Local",
    meaning: "off the ladder — staffed only where a task names it",
  },
]

const RANK_ITEMS = [
  { value: UNRANKED, label: "Unranked" },
  ...RANKS.map(({ value, label }) => ({ value, label })),
]

/** What the filter bar's rank control offers, and what each sends. */
const RANK_FILTER_ITEMS = [
  { value: "all", label: "All" },
  ...RANKS.map(({ value, label }) => ({ value, label })),
  { value: "unranked", label: "Unranked" },
]

const AVAILABLE_FILTER_ITEMS = [
  { value: "all", label: "All" },
  { value: "available", label: "Available" },
  { value: "off", label: "Off" },
]

/** The label a rank word is shown with. */
function rankLabel(rank: ModelRank | null): string {
  return RANKS.find((one) => one.value === rank)?.label ?? "Unranked"
}

/**
 * One agent's catalog over the selected hosts: a row per model, whichever
 * hosts offer it. A switch, a rank or a bulk edit is written to `local`, which
 * owns them and pushes them to the others, so a model only a remote host
 * discovered is edited the same way.
 *
 * Only this agent's rows are passed in, and the table is mounted by the open
 * tab alone, so what is selected goes away with the tab.
 */
export function ModelTable({
  hosts,
  models,
  loading,
  localLoading,
  errors,
  onRetry,
}: {
  /** The selected hosts: a model is a row where one of them offers it. */
  hosts: Host[]
  /** The agent's models on every host read, `local`'s among them even when it is not selected. */
  models: HostRow<ModelDto>[]
  /** The selected hosts whose catalog has neither answered nor failed yet. */
  loading: Host[]
  /**
   * `local`'s catalog has not answered. A rank and a switch are `local`'s, so
   * until it does the rows show a Skeleton for them, never a host's value.
   */
  localLoading: boolean
  /** The selected hosts whose catalog failed to load. */
  errors: { host: Host; error: Error }[]
  onRetry?: () => void
}) {
  // The lists a write patches: every one the screen reads.
  const readHosts = hosts.includes(LOCAL_HOST) ? hosts : [...hosts, LOCAL_HOST]
  const showHosts = hosts.length > 1
  const merged = mergeModels(models, hosts)

  const [filters, setFilters] = useState<ModelFilters>(NO_FILTERS)
  const [selected, setSelected] = useState<ReadonlySet<string>>(new Set())
  // The row a Shift-click ranges from, and whether the click that is landing is one.
  const anchor = useRef<string | null>(null)
  const shift = useRef(false)
  const batch = useBatchUpdateModels(readHosts)

  const visible = filterModels(merged, filters)
  const chosen = visible.filter((model) => selected.has(model.id))
  const rankable = chosen.filter((model) => !model.gateway)
  const everyChosen = visible.length > 0 && chosen.length === visible.length

  /** A selection is always of what is on screen: a row a filter hides is let go. */
  function filter(next: ModelFilters) {
    const shown = new Set(filterModels(merged, next).map((model) => model.id))
    setFilters(next)
    setSelected((now) => new Set([...now].filter((id) => shown.has(id))))
  }

  function pick(model: MergedModel, checked: boolean) {
    const from = visible.findIndex((one) => one.id === anchor.current)
    const to = visible.findIndex((one) => one.id === model.id)
    const rows =
      shift.current && from >= 0
        ? visible.slice(Math.min(from, to), Math.max(from, to) + 1)
        : [model]
    shift.current = false
    anchor.current = model.id
    setSelected((now) => {
      const next = new Set(now)
      for (const row of rows) {
        if (checked) next.add(row.id)
        else next.delete(row.id)
      }
      return next
    })
  }

  function pickAll(checked: boolean) {
    anchor.current = null
    setSelected((now) => {
      const next = new Set(now)
      for (const row of visible) {
        if (checked) next.add(row.id)
        else next.delete(row.id)
      }
      return next
    })
  }

  function bulk(
    rows: MergedModel[],
    change: { enabled: boolean } | { rank: ModelRank | null },
    done: string,
  ) {
    batch.mutate(
      rows.map((model) => ({ id: model.id, ...change })),
      {
        onSuccess: () => toast.success(done),
        // The selection stays: a refused batch is one the reader will change
        // and send again, not one to select over from the start.
        onError: (error: Error) =>
          toast.error("Could not change the models", { description: describeError(error) }),
      },
    )
  }

  return (
    <div className="flex flex-col gap-3">
      {merged.length > 0 || filtersActive(filters) ? (
        <FilterBar
          filters={filters}
          onChange={filter}
          hosts={showHosts ? hosts : []}
          valuesPending={localLoading}
        />
      ) : null}

      {chosen.length > 0 ? (
        <div
          role="toolbar"
          aria-label="Bulk actions"
          className="flex flex-wrap items-center gap-2 rounded-lg border bg-muted/40 px-3 py-2"
        >
          <span className="text-sm">{plural(chosen.length, "model")} selected</span>
          <Select
            value={null}
            onValueChange={(value) => {
              if (value === null) return
              const rank = value === UNRANKED ? null : (value as ModelRank)
              bulk(
                rankable,
                { rank },
                rank === null
                  ? `Cleared the rank of ${plural(rankable.length, "model")}`
                  : `Ranked ${plural(rankable.length, "model")} ${rankLabel(rank)}`,
              )
            }}
            disabled={batch.isPending || rankable.length === 0}
            items={RANK_ITEMS}
          >
            <SelectTrigger size="sm" className="w-32" aria-label="Rank">
              <SelectValue placeholder="Rank" />
            </SelectTrigger>
            <SelectContent alignItemWithTrigger={false} align="start" className="w-72">
              <SelectItem value={UNRANKED}>Unranked</SelectItem>
              {RANKS.map((rank) => (
                <SelectItem key={rank.value} value={rank.value}>
                  {rank.label}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
          <Button
            variant="outline"
            size="sm"
            disabled={batch.isPending}
            onClick={() =>
              bulk(chosen, { enabled: true }, `Turned on ${plural(chosen.length, "model")}`)
            }
          >
            Turn on
          </Button>
          <Button
            variant="outline"
            size="sm"
            disabled={batch.isPending}
            onClick={() =>
              bulk(chosen, { enabled: false }, `Turned off ${plural(chosen.length, "model")}`)
            }
          >
            Turn off
          </Button>
          {rankable.length < chosen.length ? (
            <span className="text-muted-foreground text-xs">
              The rank of a gateway model stays local
            </span>
          ) : null}
          <Button
            variant="ghost"
            size="sm"
            className="ms-auto"
            onClick={() => {
              anchor.current = null
              setSelected(new Set())
            }}
          >
            Clear
          </Button>
        </div>
      ) : null}

      <DataTable
        pinnedEnd
        keepRowsWhilePending
        query={{
          data: visible,
          isPending: loading.length > 0,
          isError: false,
          error: null,
          refetch: onRetry ?? (() => {}),
        }}
        errorTitle="Could not load the models"
        columns={[
          {
            header: (
              <Checkbox
                aria-label="Select all models"
                checked={everyChosen}
                indeterminate={chosen.length > 0 && !everyChosen}
                disabled={visible.length === 0}
                onCheckedChange={pickAll}
              />
            ),
            className: "w-8",
          },
          { header: "Model", className: "min-w-40" },
          { header: "What it is for", className: "min-w-40" },
          { header: "Efforts" },
          ...(showHosts ? [{ header: "Hosts" }] : []),
          { header: "Rank" },
          { header: "Available" },
          {},
        ]}
        rowKey={(model) => model.id}
        renderRow={(model) => (
          <ModelRow
            model={model}
            showHosts={showHosts}
            readHosts={readHosts}
            valuesPending={localLoading}
            checked={selected.has(model.id)}
            onCheckedChange={(checked) => pick(model, checked)}
            onShift={(held) => {
              shift.current = held
            }}
          />
        )}
        empty={
          merged.length === 0 && errors.length > 0 ? (
            <TableEmpty
              title="Models unavailable"
              description={
                <span className="space-y-1">
                  {errors.map(({ host, error }) => (
                    <span key={host} className="block text-destructive">
                      Could not load the models on <HostName host={host} />: {describeError(error)}
                    </span>
                  ))}
                </span>
              }
              action={
                onRetry ? (
                  <Button variant="outline" size="sm" onClick={onRetry}>
                    Retry
                  </Button>
                ) : undefined
              }
            />
          ) : merged.length === 0 ? (
            <TableEmpty
              title="No models"
              description={
                <>
                  The daemon reported none for this agent. The same catalog is{" "}
                  <code className="font-mono text-xs">ariadne models ls</code>.
                </>
              }
            />
          ) : (
            <TableEmpty title="No model matches the filters." />
          )
        }
      />
    </div>
  )
}

/**
 * The controls over the table: text, rank, availability and, over several
 * hosts, which host offers the model. They narrow the rows on screen and
 * nothing else; every one must agree for a row to stay.
 */
function FilterBar({
  filters,
  onChange,
  hosts,
  valuesPending,
}: {
  filters: ModelFilters
  onChange: (filters: ModelFilters) => void
  /** `local` has not answered, so no rank or availability can be filtered on yet. */
  valuesPending: boolean
  /** The hosts to filter by; none where there is only one. */
  hosts: Host[]
}) {
  const { hosts: rows } = useHosts()
  return (
    <PageHeaderFilters
      filters={[
        {
          id: "search",
          active: Boolean(filters.search.trim()),
          control: (
            <Input
              type="search"
              aria-label="Search models"
              placeholder="Search models"
              autoComplete="off"
              value={filters.search}
              onChange={(event) => onChange({ ...filters, search: event.target.value })}
              className="w-56"
            />
          ),
        },
        {
          id: "rank",
          active: filters.rank !== NO_FILTERS.rank,
          control: (
            <FilterSelect
              label="Rank"
              disabled={valuesPending}
              value={filters.rank}
              items={RANK_FILTER_ITEMS}
              onChange={(rank) => onChange({ ...filters, rank: rank as ModelFilters["rank"] })}
            />
          ),
        },
        {
          id: "available",
          active: filters.available !== NO_FILTERS.available,
          control: (
            <FilterSelect
              label="Available"
              disabled={valuesPending}
              value={filters.available}
              items={AVAILABLE_FILTER_ITEMS}
              onChange={(available) =>
                onChange({ ...filters, available: available as ModelFilters["available"] })
              }
            />
          ),
        },
        ...(hosts.length > 0
          ? [
              {
                id: "host",
                active: filters.host !== NO_FILTERS.host,
                control: (
                  <LabelledFilter label="Host">
                    <HostSelect
                      hosts={hosts.map((name) => rows.find((row) => row.name === name) ?? { name })}
                      first={[{ value: "all", label: "All" }]}
                      value={filters.host}
                      onChange={(host) => onChange({ ...filters, host })}
                      // The filter reads the rows on screen, whatever the host does now.
                      isDisabled={() => false}
                      ariaLabel="Filter by host"
                      size="sm"
                      className="w-fit min-w-24"
                    />
                  </LabelledFilter>
                ),
              },
            ]
          : []),
        ...(filtersActive(filters)
          ? [
              {
                id: "clear",
                control: (
                  <Button variant="ghost" size="sm" onClick={() => onChange(NO_FILTERS)}>
                    Clear filters
                  </Button>
                ),
              },
            ]
          : []),
      ]}
    />
  )
}

/** One filter of the bar: its label before its control. */
function LabelledFilter({ label, children }: { label: string; children: ReactNode }) {
  return (
    <div className="flex items-center gap-1.5">
      <span className="text-muted-foreground text-xs">{label}</span>
      {children}
    </div>
  )
}

function FilterSelect({
  label,
  value,
  items,
  onChange,
  disabled = false,
}: {
  disabled?: boolean
  label: string
  value: string
  items: { value: string; label: string }[]
  onChange: (value: string) => void
}) {
  return (
    <LabelledFilter label={label}>
      <Select
        value={value}
        onValueChange={(next) => next !== null && onChange(next)}
        items={items}
        disabled={disabled}
      >
        <SelectTrigger
          size="sm"
          className="min-w-24"
          aria-label={`Filter by ${label.toLowerCase()}`}
        >
          <SelectValue />
        </SelectTrigger>
        <SelectContent alignItemWithTrigger={false} align="start">
          {items.map((item) => (
            <SelectItem key={item.value} value={item.value}>
              {item.label}
            </SelectItem>
          ))}
        </SelectContent>
      </Select>
    </LabelledFilter>
  )
}

/** What a host's copy of a model says that `local`'s does not. */
function differenceLabel(difference: { rank: boolean; enabled: boolean }): string {
  const fields = [difference.rank ? "rank" : null, difference.enabled ? "available" : null]
  return `${fields.filter(Boolean).join(" and ")} differs from the settings daemon`
}

function ModelRow({
  model,
  showHosts,
  readHosts,
  valuesPending,
  checked,
  onCheckedChange,
  onShift,
}: {
  model: MergedModel
  showHosts: boolean
  readHosts: Host[]
  /** `local` has not answered: the rank and the switch wait for it. */
  valuesPending: boolean
  checked: boolean
  onCheckedChange: (checked: boolean) => void
  /** Tells the table whether the click that is landing held Shift. */
  onShift: (held: boolean) => void
}) {
  const setEnabled = useSetModelEnabled(readHosts)
  const setRank = useSetModelRank(readHosts)

  function toggle(enabled: boolean) {
    setEnabled.mutate(
      { id: model.id, enabled },
      {
        onSuccess: () =>
          toast.success(enabled ? "Model turned on" : "Model turned off", {
            description: model.id,
          }),
        onError: (error: Error) =>
          toast.error("Could not change the model", { description: error.message }),
      },
    )
  }

  function changeRank(value: string) {
    const rank = value === UNRANKED ? null : (value as ModelRank)
    setRank.mutate(
      { id: model.id, rank },
      {
        onSuccess: () =>
          toast.success(rank === null ? "Rank cleared" : `Ranked ${rankLabel(rank)}`, {
            description: model.id,
          }),
        onError: (error: Error) =>
          toast.error("Could not change the rank", { description: error.message }),
      },
    )
  }

  return (
    <TableRow
      data-table-row
      data-state={checked ? "selected" : undefined}
      className={cn(!valuesPending && !model.enabled && "text-muted-foreground")}
    >
      <TableCell>
        <Checkbox
          aria-label={`Select ${model.id}`}
          checked={checked}
          onClick={(event) => onShift(event.shiftKey)}
          onCheckedChange={onCheckedChange}
        />
      </TableCell>
      {/*
        `break-all` rather than the cell's default `nowrap`: an opencode id runs
        to fifty characters with no space in it, and a cell that cannot break
        one sets the table's minimum width to however long the longest id is —
        which is what had every screen narrower than that scrolling sideways.
      */}
      <TableCell className="whitespace-normal">
        <span className="break-all font-mono">{model.id}</span>
      </TableCell>
      {/*
        `wrap-anywhere` for the same reason, on the other end of it: a
        description that names a model in parentheses carries a forty-character
        word, and wrapping between words alone cannot get below it.

        Not `break-words`, which is `overflow-wrap: break-word` and breaks such
        a word only once the column is already too narrow for it — it does not
        lower the column's *min-content* width, so the table's minimum stays
        that word wide and the last few pixels still scroll. `wrap-anywhere` is
        `overflow-wrap: anywhere`, which counts in that measurement.
      */}
      <TableCell className="whitespace-normal wrap-anywhere">
        {model.description ?? <span className="text-muted-foreground italic">nothing known</span>}
      </TableCell>
      <TableCell className="whitespace-normal">
        {model.efforts.length > 0 ? (
          <span className="flex flex-wrap gap-1">
            {model.efforts.map((effort) => (
              <Badge key={effort.id} variant="outline" className="font-mono">
                {effort.default ? `${effort.id} (default)` : effort.id}
              </Badge>
            ))}
          </span>
        ) : (
          <span className="text-muted-foreground italic">none</span>
        )}
      </TableCell>
      {showHosts ? (
        <TableCell className="whitespace-normal">
          <span className="flex flex-wrap gap-x-3 gap-y-1">
            {model.hosts.map((host) => {
              const difference = model.differs.find((one) => one.host === host)
              return (
                <span key={host} className="inline-flex items-center gap-1">
                  <HostLabel host={host} />
                  {difference ? (
                    <span className="text-status-warn text-xs">{differenceLabel(difference)}</span>
                  ) : null}
                </span>
              )
            })}
          </span>
        </TableCell>
      ) : null}
      <TableCell>
        {valuesPending ? (
          <Skeleton aria-label={`Loading ${model.id} rank`} className="h-4 w-16" />
        ) : (
          rankLabel(model.gateway ? "local" : (model.rank ?? null))
        )}
      </TableCell>
      <TableCell>
        {valuesPending ? (
          <Skeleton aria-label={`Loading ${model.id} available`} className="h-4 w-16" />
        ) : (
          <Badge variant={model.enabled ? "secondary" : "outline"}>
            {model.enabled ? "Available" : "Off"}
          </Badge>
        )}
      </TableCell>
      <TableCell className="text-right">
        {valuesPending ? null : (
          <RowMenu name={model.id} busy={setEnabled.isPending || setRank.isPending}>
            <RowMenuItem
              label={model.enabled ? "Turn off" : "Turn on"}
              pending={setEnabled.isPending}
              onClick={() => toggle(!model.enabled)}
            />
            {model.gateway ? (
              <RowMenuItem label="Rank" disabledReason="A gateway model is always local" />
            ) : (
              <RowMenuSubmenu label="Rank" pending={setRank.isPending}>
                <DropdownMenuRadioGroup value={model.rank ?? UNRANKED} onValueChange={changeRank}>
                  <DropdownMenuRadioItem value={UNRANKED} aria-label="Unranked">
                    Unranked
                  </DropdownMenuRadioItem>
                  {RANKS.map((rank) => (
                    <DropdownMenuRadioItem
                      key={rank.value}
                      value={rank.value}
                      aria-label={rank.label}
                    >
                      <span className="flex flex-col py-0.5">
                        <span>{rank.label}</span>
                        <span className="text-xs text-muted-foreground">{rank.meaning}</span>
                      </span>
                    </DropdownMenuRadioItem>
                  ))}
                </DropdownMenuRadioGroup>
              </RowMenuSubmenu>
            )}
          </RowMenu>
        )}
      </TableCell>
    </TableRow>
  )
}
