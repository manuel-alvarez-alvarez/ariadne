import { type ComponentProps, Fragment, type ReactNode } from "react"

import { type Host, LOCAL_HOST } from "@/api"
import { EmptyState } from "@/components/empty-state"
import { ErrorState, hostErrorDescription, RefreshWarning } from "@/components/error-state"
import { ScrollableTable } from "@/components/scroll-edge"
import { Skeleton } from "@/components/ui/skeleton"
import { TableBody, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table"
import { cn } from "@/lib/format"

// Scope the list styles to DataTable so the table primitives can also serve
// panels and Markdown.
const FRAME = [
  "rounded-xl border [&_table]:text-sm [&_tr[data-table-row]:hover]:bg-muted/50",
  "[&_th]:h-9 [&_th]:px-3 [&_th]:text-xs [&_th]:font-medium [&_th]:text-muted-foreground",
  // Under a grouped heading, the names of the columns share the first line and
  // the groups stand on a second one, with no rule between the two.
  "[&_tr[data-table-names]]:border-b-0 [&_tr[data-table-names]>th]:h-6.5 [&_tr[data-table-names]>th]:pt-2 [&_tr[data-table-names]>th]:align-top",
  "[&_tr[data-table-groups]>th]:h-6 [&_tr[data-table-groups]>th]:pb-1.5 [&_tr[data-table-groups]>th]:align-bottom",
  "[&_tbody>tr>td]:px-3 [&_tbody>tr>td]:py-2.5 [&_tbody>tr>td]:align-top",
  "[&_tbody>tr>td[data-table-empty]]:p-0 [&_tbody>tr>td[data-table-group]]:py-1.5",
].join(" ")

const FOLD = [
  "@max-[60rem]/table:[&_table]:block @max-[60rem]/table:[&_tbody]:block",
  "@max-[60rem]/table:[&_thead]:sr-only @max-[60rem]/table:[&_tbody>tr]:grid",
  "@max-[60rem]/table:[&_tr[data-table-loading]>td:nth-child(n+3)]:hidden",
  "@max-[60rem]/table:[&_tr[data-table-row]]:grid-cols-[minmax(0,1fr)_auto_auto]",
  "@max-[60rem]/table:[&_tr[data-table-row]]:items-center @max-[60rem]/table:[&_tr[data-table-row]]:gap-x-3 @max-[60rem]/table:[&_tr[data-table-row]]:gap-y-2",
  "@max-[60rem]/table:[&_tr[data-table-row]]:px-3 @max-[60rem]/table:[&_tr[data-table-row]]:py-2.5",
  "@max-[60rem]/table:[&_tr[data-table-row]>td]:p-0",
  "@min-[60rem]/table:[&_tr[data-table-row]>td:last-child]:w-0 @min-[60rem]/table:[&_tr[data-table-row]>td:last-child]:py-2",
].join(" ")

// The pinned cell inherits the row color, so each row state and each step of its
// fade shows in both. The row color can be translucent: the cell puts the page
// color on `before` and the inherited color again on `after`, above it.
const PINNED_END = [
  "[&_tr>:last-child:not([colspan])]:sticky [&_tr>:last-child:not([colspan])]:right-0",
  "[&_tr>:last-child:not([colspan])]:z-20 [&_tr>:last-child:not([colspan])]:bg-inherit",
  "[&_tr>:last-child:not([colspan])]:before:absolute [&_tr>:last-child:not([colspan])]:before:inset-0",
  "[&_tr>:last-child:not([colspan])]:before:-z-10 [&_tr>:last-child:not([colspan])]:before:bg-background",
  "[&_tr>:last-child:not([colspan])]:after:absolute [&_tr>:last-child:not([colspan])]:after:inset-0",
  "[&_tr>:last-child:not([colspan])]:after:-z-10 [&_tr>:last-child:not([colspan])]:after:bg-inherit",
].join(" ")

/** Rows drawn while the list loads. Enough to read as a table, not as a page. */
const PLACEHOLDER_ROWS = [0, 1, 2]

/** One column: its heading, and how wide the cell holding it may get. */
interface DataColumn {
  /** Absent for the actions column, which is labelled for screen readers only. */
  header?: ReactNode
  alignRight?: boolean
  className?: string
  /** What the column is one of: columns side by side of one group share its heading. */
  group?: string
}

/** The groups of `columns` in their order, each with how many columns it is over. */
function columnGroups(columns: readonly DataColumn[]): { name: string; span: number }[] {
  const groups: { name: string; span: number }[] = []
  for (const [index, { group }] of columns.entries()) {
    if (!group) continue
    const last = groups.at(-1)
    if (last && columns[index - 1]?.group === group) last.span += 1
    else groups.push({ name: group, span: 1 })
  }
  return groups
}

/** What every list screen reads off its query. */
type ListQuery<T> = {
  data?: T[]
  isPending: boolean
  /** Whether `data` holds an earlier answer. False for rows that need no read, such as `local`. */
  cached?: boolean
} & ({ isError: boolean; error: unknown; refetch: () => unknown } | { isError?: false })

export function DataTable<T>({
  query,
  label,
  errorTitle,
  columns,
  empty,
  rowKey,
  renderRow,
  loadingLabel,
  keepRowsWhilePending = false,
  pinnedEnd = false,
  fold = false,
  host = LOCAL_HOST,
}: {
  query: ListQuery<T>
  label?: string
  /** What the loading rows wait for, for a screen reader: "Loading hosts". */
  loadingLabel?: string
  /** Keep partial multi-host answers above the loading rows. */
  keepRowsWhilePending?: boolean
  /** "Could not load profiles" — the alert's heading when the read fails. */
  errorTitle: string
  columns: DataColumn[]
  /** What the table holds instead of rows when the daemon answered with none. */
  empty: ReactNode
  rowKey: (row: T) => string
  renderRow: (row: T) => ReactNode
  /** Keep the trailing column visible and opaque while the table scrolls sideways. */
  pinnedEnd?: boolean
  /** Fold item rows (marked data-table-row) into a grid below 60rem. */
  fold?: boolean
  /** The host the list is read from; its name goes on the error. */
  host?: Host
}) {
  // Rows on screen stay there, whether they were read before or need no read.
  const stale = query.isError && query.data !== undefined
  if (query.isError && !stale) {
    return (
      <ErrorState
        title={host === LOCAL_HOST ? errorTitle : `${errorTitle} on ${host}`}
        error={query.error}
        description={hostErrorDescription(host, query.error)}
        onRetry={() => void query.refetch()}
      />
    )
  }

  // Keep data rows in the same child slot when the loading rows disappear.
  const rows = !query.isPending || keepRowsWhilePending ? query.data : undefined
  const groups = columnGroups(columns)
  const table = (
    // A screen this narrow for its columns scrolls sideways, and says so:
    // macOS draws no scrollbar until something moves, so the fade at the edge
    // is the only sign that a column is cut short.
    <ScrollableTable
      className={cn(FRAME, fold && FOLD, pinnedEnd && !fold && PINNED_END)}
      pinnedEnd={pinnedEnd && !fold}
      label={label}
    >
      <TableHeader>
        <TableRow
          data-table-names={groups.length > 0 || undefined}
          className="hover:bg-transparent"
        >
          {columns.map((column, index) => (
            <TableHead
              // Columns are a fixed list per screen; a heading may repeat.
              // biome-ignore lint/suspicious/noArrayIndexKey: the position is the identity
              key={index}
              rowSpan={groups.length > 0 && !column.group ? 2 : undefined}
              className={cn(
                column.className,
                column.alignRight && "text-right",
                pinnedEnd && index === columns.length - 1 && "w-0 min-w-14",
              )}
            >
              {column.header ?? <span className="sr-only">Actions</span>}
            </TableHead>
          ))}
        </TableRow>
        {groups.length > 0 ? (
          <TableRow data-table-groups className="hover:bg-transparent">
            {groups.map((group) => (
              <TableHead key={group.name} colSpan={group.span} scope="colgroup">
                {/* A bracket under the names it holds, open upwards. */}
                <span className="flex items-center gap-1.5 before:mt-0.5 before:h-1.5 before:flex-1 before:self-start before:rounded-bl-sm before:border-b before:border-l after:mt-0.5 after:h-1.5 after:flex-1 after:self-start after:rounded-br-sm after:border-r after:border-b">
                  {group.name}
                </span>
              </TableHead>
            ))}
          </TableRow>
        ) : null}
      </TableHeader>
      <TableBody>
        {rows?.map((row) => (
          <Fragment key={rowKey(row)}>{renderRow(row)}</Fragment>
        ))}
        {query.isPending ? (
          PLACEHOLDER_ROWS.map((row) => (
            <TableRow key={row} data-table-loading className="hover:bg-transparent">
              {columns.map((_column, index) => (
                // biome-ignore lint/suspicious/noArrayIndexKey: placeholder cells have no identity
                <TableCell key={index}>
                  <Skeleton
                    aria-label={row === 0 && index === 0 ? loadingLabel : undefined}
                    className="h-4 w-full"
                  />
                </TableCell>
              ))}
            </TableRow>
          ))
        ) : !rows?.length && empty != null ? (
          <TableRow className="hover:bg-transparent">
            {/* The table's own frame is the box around the empty state. */}
            <TableCell colSpan={columns.length} data-table-empty className="whitespace-normal">
              {empty}
            </TableCell>
          </TableRow>
        ) : null}
      </TableBody>
    </ScrollableTable>
  )

  const layout = fold ? <div className="@container/table">{table}</div> : table
  // A refresh warning can appear while a cached row's menu is open.
  return (
    <div className={stale ? "flex flex-col gap-3" : "contents"}>
      {stale ? (
        <RefreshWarning
          what={errorTitle.replace(/^Could not load /, "")}
          error={query.error}
          cached={query.cached}
          onRetry={() => void query.refetch()}
        />
      ) : null}
      {layout}
    </div>
  )
}

/** A detail row opens from its cells or from Enter or Space on the focused row. */
export function OpenTableRow({
  onOpen,
  className,
  ...props
}: Omit<ComponentProps<typeof TableRow>, "onClick" | "onKeyDown"> & {
  onOpen: (row: HTMLTableRowElement) => void
}) {
  return (
    <TableRow
      {...props}
      data-table-row
      tabIndex={0}
      className={cn(
        "cursor-pointer focus-visible:outline-none focus-visible:-outline-offset-2 focus-visible:ring-2 focus-visible:ring-ring/50",
        className,
      )}
      onClick={(event) => {
        const row = event.currentTarget
        const target = event.target as Element
        if (!row.contains(target) || target.closest("button, a, input, [role=checkbox]")) return
        row.focus({ preventScroll: true })
        onOpen(row)
      }}
      onKeyDown={(event) => {
        if (event.currentTarget !== event.target || (event.key !== "Enter" && event.key !== " "))
          return
        event.preventDefault()
        onOpen(event.currentTarget)
      }}
    />
  )
}

/** The quiet empty state inside the table frame. */
export function TableEmpty(
  props: Pick<ComponentProps<typeof EmptyState>, "title" | "description" | "icon" | "action">,
) {
  return <EmptyState {...props} emphasis="quiet" className="border-0 py-10" />
}
