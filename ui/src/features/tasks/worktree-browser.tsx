/**
 * The change of a task or a pull request, one file at a time: a tree of its
 * files with the changed ones marked, and a pane that shows the picked file's
 * diff or, for a file the change did not touch, its contents.
 *
 * The task's Diff tab and the pull request's Changes tab mount this one
 * component on a subject. The daemon answers `409` while there is nothing to
 * read yet — a branch with no commit, a request with no session — which is a
 * normal state for most of a task's life rather than an error, so it gets an
 * empty state of its own, and the caller says what that state is.
 *
 * The panel it lives in is narrow, and a wide diff does not fit it, so the same
 * browser can be lifted into a dialog that takes the width of the viewport,
 * with the tree beside the file. It is lifted rather than duplicated: one
 * instance, mounted in whichever of the two frames is showing.
 *
 * Explain asks an agent for a walkthrough of the change (explanations), and one control
 * of the toolbar moves over it (`explain-control.tsx`). Its steps and
 * the forge's review comments stand in the diff, at the lines they are about,
 * the same way for both subjects.
 */

import { useQuery } from "@tanstack/react-query"
import {
  ChevronDownIcon,
  ChevronRightIcon,
  ChevronUpIcon,
  EllipsisVerticalIcon,
  FileDiffIcon,
  FileIcon,
  FileMinusIcon,
  FilePlusIcon,
  FolderIcon,
  LightbulbIcon,
  Maximize2Icon,
  Minimize2Icon,
  WrapTextIcon,
} from "lucide-react"
import { type ReactNode, useEffect, useId, useMemo, useRef, useState } from "react"

import { ApiError, type StartExplanationRequest, type TreeEntryDto } from "@/api"
import { CodeBlock } from "@/components/code-block"
import { EmptyState } from "@/components/empty-state"
import { ErrorState } from "@/components/error-state"
import { IconButton } from "@/components/icon-button"
import { Badge } from "@/components/ui/badge"
import { Button } from "@/components/ui/button"
import { ButtonGroup } from "@/components/ui/button-group"
import { Dialog, DialogContent } from "@/components/ui/dialog"
import {
  DropdownMenu,
  DropdownMenuCheckboxItem,
  DropdownMenuContent,
  DropdownMenuRadioGroup,
  DropdownMenuRadioItem,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu"
import { Input } from "@/components/ui/input"
import { OverlayHeader } from "@/components/ui/overlay-header"
import { Skeleton } from "@/components/ui/skeleton"
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip"
import { cn, plural } from "@/lib/format"
import { languageForPath } from "@/lib/highlight"
import { DiffEditor, type DiffFocus, type InlineBlock, LARGE_FILE_LINES } from "./diff-editor"
import { type DiffFile, parseUnifiedDiff, showsLine } from "./diff-parse"
import { useDiffWrap } from "./diff-prefs"
import { ExplainControl, type ExplainPane } from "./explain-control"
import { KeepPlace } from "./keep-place"
import { ThreadCard, threadsOf } from "./review-threads"
import { ExplanationNotice, entryOf, StepCard } from "./walkthrough"
import {
  useExplain,
  useWorktreeComments,
  type WorktreeSubject,
  worktreeDiffQueryOptions,
  worktreeExplanationQueryOptions,
  worktreeFileQueryOptions,
  worktreeStatQueryOptions,
  worktreeTreeQueryOptions,
} from "./worktree-queries"
import { type FileStat, foldTree, parseStat, type TreeNode, treeFiles } from "./worktree-tree"

/** A file to open, and the lines of it to bring into view. */
interface WorktreeOpen {
  path: string
  /** The first line of the range, on `side`; none opens the file at its top. */
  start?: number
  /** The last line of the range; the first line alone where it is left out. */
  end?: number
  /** Which side of a diff the numbers are of; the new side where it is left out. */
  side?: "old" | "new"
  /** The key of a block of the file to bring into view, in place of the lines. */
  block?: string
}

/** A card of a file: at a line of its diff, or above the file where the diff shows no such line. */
interface FileBlock extends Omit<InlineBlock, "line"> {
  path: string
  /** `null` for one that is on no line. */
  line: number | null
  /** The cards of one group are one card above the file. */
  group: string
}

type Change = NonNullable<TreeEntryDto["change"]>

const CHANGE_META: Record<
  Change,
  { label: string; mark: string; icon: typeof FileIcon; tone: string }
> = {
  added: { label: "added", mark: "A", icon: FilePlusIcon, tone: "text-diff-add-fg" },
  deleted: { label: "deleted", mark: "D", icon: FileMinusIcon, tone: "text-diff-remove-fg" },
  renamed: { label: "renamed", mark: "R", icon: FileDiffIcon, tone: "text-muted-foreground" },
  modified: { label: "modified", mark: "M", icon: FileIcon, tone: "text-muted-foreground" },
}

interface WorktreeBrowserProps {
  subject: WorktreeSubject
  /** A file to open at a line range; pass a new object for each ask. */
  open?: WorktreeOpen
  /** What shows while the daemon answers `409`; its own message where left out. */
  unavailable?: ReactNode
}

/** One browser for one subject: another task or request opens in its own default view. */
export function WorktreeBrowser(props: WorktreeBrowserProps) {
  const { kind, host, id } = props.subject
  return <Browser key={`${kind}:${host}:${id}`} {...props} />
}

function Browser({ subject, open, unavailable }: WorktreeBrowserProps) {
  const tree = useQuery(worktreeTreeQueryOptions(subject))
  const [view, setView] = useState<"changed" | "all">("changed")
  const [selected, setSelected] = useState<string | null>(null)
  const [focus, setFocus] = useState<WorktreeOpen | null>(null)
  const [filter, setFilter] = useState("")
  const [openDirs, setOpenDirs] = useState<Record<string, boolean>>({})
  const [expanded, setExpanded] = useState(false)
  const { wrap, setWrap } = useDiffWrap()

  const explanation = useQuery({
    ...worktreeExplanationQueryOptions(subject),
    enabled: tree.data !== undefined,
  })
  const explain = useExplain(subject)
  const [explainPane, setExplainPane] = useState<ExplainPane>(null)
  // The pick of a start that the daemon has not taken. It is kept here, since
  // the control drops its picker while the refused explanation still runs.
  const [asked, setAsked] = useState<StartExplanationRequest | null>(null)
  // A running explanation has no popover, and none waits for its end.
  const explaining = explanation.data?.status === "running"
  useEffect(() => {
    if (explaining) setExplainPane(null)
  }, [explaining])
  const review = useWorktreeComments(subject, tree.data !== undefined)
  // The step of one walkthrough the reader is on, kept across the expanded view.
  const [onStep, setOnStep] = useState<{ id: string; index: number }>()

  // The caller's ask, or a step's of the walkthrough, whichever came last.
  const [ask, setAsk] = useState(open)
  useEffect(() => {
    if (open) setAsk(open)
  }, [open])

  // An ask to open a file picks it once, and brings the view to it once the
  // tree says whether it is a changed file or not.
  const picked = useRef<WorktreeOpen | null>(null)
  const switched = useRef<WorktreeOpen | null>(null)
  useEffect(() => {
    if (!ask) return
    if (picked.current !== ask) {
      picked.current = ask
      setSelected(ask.path)
      setFocus(ask)
    }
    if (!tree.data || switched.current === ask) return
    switched.current = ask
    if (!tree.data.entries.some((entry) => entry.path === ask.path && entry.change)) {
      setView("all")
    }
  }, [ask, tree.data])

  const entries = tree.data?.entries
  const changed = useMemo(() => (entries ?? []).filter((entry) => entry.change), [entries])
  // The counts of each changed file, from one `--stat` of the whole change.
  const stat = useQuery({
    ...worktreeStatQueryOptions(subject),
    enabled: changed.length > 0,
  })
  const stats = useMemo(
    () => (stat.data === undefined ? undefined : parseStat(stat.data)),
    [stat.data],
  )
  const shown = view === "changed" ? changed : (entries ?? [])
  const needle = filter.trim().toLowerCase()
  const visible = needle
    ? shown.filter((entry) => entry.path.toLowerCase().includes(needle))
    : shown
  const nodes = useMemo(() => foldTree(visible), [visible])
  const order = useMemo(() => treeFiles(nodes), [nodes])
  // The file the pane shows: the one picked, wherever the tree now stands, else the first it draws.
  const first = useMemo(() => treeFiles(foldTree(shown))[0], [shown])
  const current = (entries ?? []).find((entry) => entry.path === selected) ?? first

  const steps = explanation.data?.status === "done" ? explanation.data.steps : undefined
  const stepIndex = onStep && onStep.id === explanation.data?.id ? onStep.index : -1
  const explanationId = explanation.data?.id ?? ""
  // A step that no file of the tree holds shows above the file on show while the control is on it.
  const currentPath = current?.path
  const stepBlocks = useMemo(
    () =>
      (steps ?? []).flatMap((each, index): FileBlock[] => {
        const card = {
          group: `step:${index}`,
          place: "above" as const,
          content: (
            <StepCard
              step={each}
              number={index + 1}
              count={steps?.length ?? 0}
              current={index === stepIndex}
              entries={entries ?? []}
              onOpen={(target) => {
                setOnStep({ id: explanationId, index })
                setAsk(target)
              }}
            />
          ),
        }
        const seen = new Set<string>()
        const placed = each.anchors.flatMap((anchor, at): FileBlock[] => {
          const path = entryOf(entries ?? [], anchor.path, anchor.side)?.path
          const place = `${path}:${anchor.side}:${anchor.start_line}`
          if (path === undefined || seen.has(place)) return []
          seen.add(place)
          const { side, start_line: line } = anchor
          return [{ ...card, key: `step:${index}:${at}`, path, side, line }]
        })
        if (placed.length > 0 || index !== stepIndex || currentPath === undefined) return placed
        return [{ ...card, key: `step:${index}`, path: currentPath, side: "new", line: null }]
      }),
    [steps, stepIndex, entries, explanationId, currentPath],
  )
  // The numbers of the steps with an anchor in each file of the tree.
  const explained = useMemo(() => {
    const files = new Map<string, number[]>()
    for (const [index, each] of (steps ?? []).entries()) {
      for (const anchor of each.anchors) {
        const path = entryOf(entries ?? [], anchor.path, anchor.side)?.path
        const numbers = path === undefined ? undefined : (files.get(path) ?? [])
        if (path === undefined || !numbers || numbers.includes(index + 1)) continue
        files.set(path, [...numbers, index + 1])
      }
    }
    return files
  }, [steps, entries])
  const threadBlocks = useMemo(
    () =>
      threadsOf(review.comments ?? []).flatMap((thread): FileBlock[] => {
        const entry = entryOf(entries ?? [], thread.path, "new")
        if (!entry) return []
        const key = `thread:${thread.id}`
        // With no side from the forge, a line is of the new one, which a deleted file has not.
        const side = thread.side ?? (entry.change === "deleted" ? "old" : "new")
        // The line of an outdated thread is of an older head: another line has its number now.
        const line = thread.outdated ? null : thread.line
        const content = <ThreadCard key={thread.id} thread={thread} />
        return [{ key, group: key, path: entry.path, side, line, place: "below", content }]
      }),
    [review.comments, entries],
  )
  const blocks = useMemo(
    () => [...stepBlocks, ...threadBlocks].filter((block) => block.path === currentPath),
    [stepBlocks, threadBlocks, currentPath],
  )

  if (tree.isPending) {
    return (
      <div className="space-y-2">
        <Skeleton className="h-8 w-full" />
        <Skeleton className="h-40 w-full" />
      </div>
    )
  }

  if (tree.error) {
    return (
      <ReadError error={tree.error} unavailable={unavailable} onRetry={() => void tree.refetch()} />
    )
  }

  const none = changed.length === 0

  function select(path: string) {
    setSelected(path)
    setFocus(null)
  }

  function step(by: 1 | -1) {
    if (order.length === 0) return
    const at = order.findIndex((entry) => entry.path === current?.path)
    const next =
      at < 0 ? (by === 1 ? 0 : order.length - 1) : (at + by + order.length) % order.length
    const entry = order[next]
    if (entry) select(entry.path)
  }

  function goToStep(index: number) {
    const each = steps?.[index]
    if (!each) return
    setOnStep({ id: explanationId, index })
    const at = each.anchors.findIndex((anchor) => entryOf(entries ?? [], anchor.path, anchor.side))
    const anchor = each.anchors[at]
    const path = anchor && entryOf(entries ?? [], anchor.path, anchor.side)?.path
    if (anchor && path !== undefined) {
      const { start_line: start, end_line: end, side } = anchor
      setAsk({ path, start, end, side, block: `step:${index}:${at}` })
    } else if (current) {
      setAsk({ path: current.path, block: `step:${index}` })
    }
  }

  function openExplain(pane: ExplainPane) {
    // A refusal is of the pick it answered, not of the next one.
    if (pane !== null && explain.isError) explain.reset()
    setExplainPane(pane)
  }

  const toolbar = (
    <Toolbar
      count={changed.length}
      none={none}
      view={view}
      onView={(next) => {
        // The file on show stays on show, as the tree around it changes.
        if (current) setSelected(current.path)
        setView(next)
      }}
      reading={review.pending}
      wrap={wrap}
      onWrap={() => setWrap(!wrap)}
      expanded={expanded}
      onExpanded={() => setExpanded((value) => !value)}
      explain={
        explanation.isPending ? (
          <Skeleton aria-label="Loading explanation" className="h-7 w-20" />
        ) : (
          <ExplainControl
            host={subject.host}
            explanation={explanation.data}
            head={tree.data.head_sha}
            current={stepIndex}
            onGo={goToStep}
            pane={explainPane}
            onPane={openExplain}
            asked={asked}
            onStart={(body) => {
              setAsked(body)
              explain.mutate(body, {
                onSuccess: () => {
                  setAsked(null)
                  setExplainPane(null)
                },
                // The reason shows by the pick, also where it was closed since.
                onError: () => setExplainPane("picker"),
              })
            }}
            starting={explain.isPending}
            error={explain.error}
          />
        )
      }
    />
  )

  const notices = (
    <>
      <ExplanationNotice
        explanation={explanation.data}
        error={explanation.error}
        onRetry={() => void explanation.refetch()}
        head={tree.data.head_sha}
        onExplain={() => openExplain("picker")}
      />
      {review.error ? (
        <ErrorState
          title="Could not load the review comments"
          error={review.error}
          onRetry={review.retry}
        />
      ) : null}
    </>
  )

  const treePane = (
    <TreePane
      nodes={nodes}
      current={current?.path}
      filter={filter}
      onFilter={setFilter}
      filtering={needle !== ""}
      explained={explained}
      stats={stats}
      counting={stat.isPending && changed.length > 0}
      openDirs={openDirs}
      onToggleDir={(path, value) => setOpenDirs((dirs) => ({ ...dirs, [path]: value }))}
      onSelect={select}
      onStep={step}
      className={expanded ? "min-h-0 overflow-y-auto" : "max-h-60 overflow-y-auto"}
    />
  )

  const contentPane = (
    <KeepPlace cards={blocks} ask={focus}>
      <ContentPane
        subject={subject}
        entry={current}
        empty={view === "changed" && none && !current}
        unavailable={unavailable}
        wrap={wrap}
        focus={focus?.path === current?.path ? focus : null}
        blocks={blocks}
      />
    </KeepPlace>
  )

  if (!expanded) {
    return (
      <div className="space-y-3">
        {toolbar}
        {notices}
        {none && view === "changed" ? null : treePane}
        {contentPane}
      </div>
    )
  }

  return (
    <>
      {/* The browser itself is in the dialog; the tab keeps its height rather
          than collapsing behind it, and says where the diff went. */}
      <EmptyState
        emphasis="quiet"
        title="The diff is open in the expanded view"
        action={
          <Button variant="outline" size="sm" onClick={() => setExpanded(false)}>
            <Minimize2Icon />
            Back to the panel
          </Button>
        }
      />
      <Dialog open onOpenChange={(next) => next || setExpanded(false)}>
        {/* One size whatever file is open, the size of the expanded console and
            panel: a fixed height over the popup's own `h-fit`, so a move from a
            short file to a long one does not move the toolbar or the tree. The
            popup is already a flex column (see `dialog.tsx`), so the panes take
            the height the toolbar leaves, and only they scroll. */}
        <DialogContent className="h-[calc(100dvh-2rem)] w-[calc(100vw-2rem)] max-w-[calc(100vw-2rem)] sm:max-w-[calc(100vw-2rem)]">
          <OverlayHeader
            hidden
            title={subject.kind === "task" ? "Diff of the task branch" : "Diff of the pull request"}
          />
          {toolbar}
          {notices}
          <div
            className={cn(
              "grid min-h-0 flex-1 gap-3",
              none && view === "changed"
                ? "grid-cols-1"
                : "grid-cols-[minmax(12rem,20rem)_minmax(0,1fr)]",
            )}
          >
            {none && view === "changed" ? null : treePane}
            {/* The padding keeps the Linux scrollbar (see `index.css`) off the diff
                text on a WebKitGTK that has no `scrollbar-gutter`; where it is
                supported the gutter reserves the space and the padding is spare. */}
            <div
              data-testid="diff-scroll"
              className="min-h-0 overflow-y-auto pr-2 [scrollbar-gutter:stable]"
            >
              {contentPane}
            </div>
          </div>
        </DialogContent>
      </Dialog>
    </>
  )
}

function Toolbar({
  count,
  none,
  view,
  onView,
  reading,
  wrap,
  onWrap,
  expanded,
  onExpanded,
  explain,
}: {
  count: number
  none: boolean
  view: "changed" | "all"
  onView: (view: "changed" | "all") => void
  /** The review comments are still being read. */
  reading: boolean
  wrap: boolean
  onWrap: () => void
  expanded: boolean
  onExpanded: () => void
  explain: ReactNode
}) {
  // One row at each width. Below 32rem the choice of files and Wrap are in the
  // menu, and from there they are inline: the width alone decides, so no state
  // of the explanation moves what is under the toolbar.
  return (
    <div data-testid="diff-toolbar" className="@container">
      <div className="flex items-center gap-1">
        <span className="min-w-0 truncate text-sm text-muted-foreground">
          {none ? "No changes" : `${plural(count, "file")} changed`}
        </span>
        <ButtonGroup aria-label="Files shown" className="ml-1 shrink-0 @max-[32rem]:hidden">
          <Button
            variant={view === "changed" ? "secondary" : "ghost"}
            size="sm"
            aria-pressed={view === "changed"}
            onClick={() => onView("changed")}
          >
            Changed only
          </Button>
          <Button
            variant={view === "all" ? "secondary" : "ghost"}
            size="sm"
            aria-pressed={view === "all"}
            onClick={() => onView("all")}
          >
            All files
          </Button>
        </ButtonGroup>
        <div className="ml-auto flex shrink-0 items-center gap-1">
          {reading ? (
            <Skeleton aria-label="Loading review comments" className="size-2.5 rounded-full" />
          ) : null}
          {explain}
          <IconButton
            variant={wrap ? "secondary" : "ghost"}
            className="@max-[32rem]:hidden"
            icon={<WrapTextIcon />}
            label="Wrap"
            tooltip={wrap ? "Stop wrapping long lines" : "Wrap long lines"}
            aria-pressed={wrap}
            onClick={onWrap}
          />
          <DropdownMenu>
            <DropdownMenuTrigger
              render={
                <IconButton
                  variant="ghost"
                  className="@min-[32rem]:hidden"
                  icon={<EllipsisVerticalIcon />}
                  label="More diff options"
                />
              }
            />
            <DropdownMenuContent align="end" className="w-max min-w-40">
              <DropdownMenuRadioGroup
                aria-label="Files shown"
                value={view}
                onValueChange={(next: "changed" | "all") => onView(next)}
              >
                <DropdownMenuRadioItem value="changed">Changed only</DropdownMenuRadioItem>
                <DropdownMenuRadioItem value="all">All files</DropdownMenuRadioItem>
              </DropdownMenuRadioGroup>
              <DropdownMenuSeparator />
              <DropdownMenuCheckboxItem checked={wrap} onCheckedChange={onWrap}>
                Wrap
              </DropdownMenuCheckboxItem>
            </DropdownMenuContent>
          </DropdownMenu>
          <IconButton
            variant="ghost"
            icon={expanded ? <Minimize2Icon /> : <Maximize2Icon />}
            label={expanded ? "Collapse the diff back into the panel" : "Expand the diff"}
            disabled={!expanded && none && view === "changed"}
            aria-pressed={expanded}
            onClick={onExpanded}
          />
        </div>
      </div>
    </div>
  )
}

function TreePane({
  nodes,
  current,
  filter,
  onFilter,
  filtering,
  explained,
  stats,
  counting,
  openDirs,
  onToggleDir,
  onSelect,
  onStep,
  className,
}: {
  nodes: TreeNode[]
  current: string | undefined
  filter: string
  onFilter: (filter: string) => void
  filtering: boolean
  /** The numbers of the steps about each file. */
  explained: Map<string, number[]>
  /** The counts of each changed file, once read. */
  stats: Map<string, FileStat> | undefined
  /** The counts are still being read. */
  counting: boolean
  openDirs: Record<string, boolean>
  onToggleDir: (path: string, open: boolean) => void
  onSelect: (path: string) => void
  onStep: (by: 1 | -1) => void
  className?: string
}) {
  return (
    <nav aria-label="Files of the change" className={cn("flex min-w-0 flex-col gap-2", className)}>
      <div className="flex flex-wrap items-center gap-2">
        <Input
          type="search"
          value={filter}
          onChange={(event) => onFilter(event.target.value)}
          placeholder="Filter files by name"
          aria-label="Filter files by name"
          autoComplete="off"
          className="h-7 min-w-0 flex-1"
        />
        <IconButton
          variant="ghost"
          icon={<ChevronUpIcon />}
          label="Previous file"
          onClick={() => onStep(-1)}
        />
        <IconButton
          variant="ghost"
          icon={<ChevronDownIcon />}
          label="Next file"
          onClick={() => onStep(1)}
        />
      </div>
      {nodes.length === 0 ? (
        <p className="text-sm text-muted-foreground">No file matches “{filter.trim()}”.</p>
      ) : (
        <TreeList
          nodes={nodes}
          depth={0}
          current={current}
          forceOpen={filtering}
          explained={explained}
          stats={stats}
          counting={counting}
          openDirs={openDirs}
          onToggleDir={onToggleDir}
          onSelect={onSelect}
        />
      )}
    </nav>
  )
}

function TreeList({
  nodes,
  depth,
  current,
  forceOpen,
  explained,
  stats,
  counting,
  openDirs,
  onToggleDir,
  onSelect,
}: {
  nodes: TreeNode[]
  depth: number
  current: string | undefined
  forceOpen: boolean
  explained: Map<string, number[]>
  stats: Map<string, FileStat> | undefined
  counting: boolean
  openDirs: Record<string, boolean>
  onToggleDir: (path: string, open: boolean) => void
  onSelect: (path: string) => void
}) {
  const listId = useId()
  return (
    <ul>
      {nodes.map((node, at) => {
        const indent = { paddingLeft: `${depth * 0.75 + 0.25}rem` }
        if (node.type === "file") {
          const change = node.entry.change ? CHANGE_META[node.entry.change] : undefined
          const picked = node.entry.path === current
          const steps = explained.get(node.entry.path)
          const markId = `${listId}-${at}`
          return (
            <li key={node.entry.path}>
              <button
                type="button"
                onClick={() => onSelect(node.entry.path)}
                aria-current={picked ? "true" : undefined}
                aria-label={
                  change
                    ? `${node.name} ${change.label}${node.entry.from_path ? ` from ${node.entry.from_path}` : ""}`
                    : node.name
                }
                aria-describedby={steps ? markId : undefined}
                style={indent}
                className={cn(
                  "flex w-full items-center gap-2 rounded py-0.5 pr-2 text-left hover:bg-muted focus-visible:outline-2",
                  picked && "bg-muted",
                )}
              >
                <span className="min-w-0 flex-1 truncate font-mono text-xs">{node.name}</span>
                {steps ? (
                  <span
                    id={markId}
                    role="img"
                    aria-label={`Explained in step ${steps.join(", ")}`}
                    className="shrink-0 text-primary"
                  >
                    <LightbulbIcon className="size-3.5" />
                  </span>
                ) : null}
                {change && stats?.get(node.entry.path) ? (
                  <StatCounts stat={stats.get(node.entry.path) as FileStat} />
                ) : change && counting ? (
                  <Skeleton className="h-3 w-8 shrink-0" />
                ) : null}
                {change ? (
                  <span aria-hidden className={cn("shrink-0 font-mono text-xs", change.tone)}>
                    {change.mark}
                  </span>
                ) : null}
              </button>
            </li>
          )
        }
        const open =
          forceOpen ||
          (openDirs[node.path] ??
            (node.changed > 0 || (current?.startsWith(`${node.path}/`) ?? false)))
        return (
          <li key={node.path}>
            <button
              type="button"
              onClick={() => onToggleDir(node.path, !open)}
              aria-expanded={open}
              style={indent}
              className="flex w-full items-center gap-1 rounded py-0.5 pr-2 text-left hover:bg-muted focus-visible:outline-2"
            >
              {open ? (
                <ChevronDownIcon className="size-3.5 shrink-0" />
              ) : (
                <ChevronRightIcon className="size-3.5 shrink-0" />
              )}
              <FolderIcon className="size-3.5 shrink-0 text-muted-foreground" />
              <span className="min-w-0 flex-1 truncate font-mono text-xs">{node.name}</span>
            </button>
            {open ? (
              <TreeList
                nodes={node.children}
                depth={depth + 1}
                current={current}
                forceOpen={forceOpen}
                explained={explained}
                stats={stats}
                counting={counting}
                openDirs={openDirs}
                onToggleDir={onToggleDir}
                onSelect={onSelect}
              />
            ) : null}
          </li>
        )
      })}
    </ul>
  )
}

function ContentPane({
  subject,
  entry,
  empty,
  unavailable,
  wrap,
  focus,
  blocks,
}: {
  subject: WorktreeSubject
  entry: TreeEntryDto | undefined
  /** The change has no file at all. */
  empty: boolean
  unavailable: ReactNode
  wrap: boolean
  focus: WorktreeOpen | null
  /** The cards of this file. */
  blocks: FileBlock[]
}) {
  if (empty) {
    return (
      <EmptyState
        emphasis="quiet"
        title={
          subject.kind === "task"
            ? "The branch exists but has no changes against its base yet"
            : "The request has no changes against its base yet"
        }
      />
    )
  }
  if (!entry) return <EmptyState emphasis="quiet" title="Pick a file to read it" />
  if (entry.change) {
    return (
      <ChangedFile
        key={entry.path}
        subject={subject}
        entry={entry}
        unavailable={unavailable}
        wrap={wrap}
        focus={focus}
        blocks={blocks}
      />
    )
  }
  if (entry.kind === "submodule") {
    return (
      <>
        <AboveFile blocks={blocks} focus={focus} />
        <EmptyState emphasis="quiet" title="A submodule has no contents to show" />
      </>
    )
  }
  return (
    <PlainFile
      key={entry.path}
      subject={subject}
      entry={entry}
      unavailable={unavailable}
      focus={focus}
      blocks={blocks}
    />
  )
}

/** The cards of a file that no line of its diff takes, each group once. */
function AboveFile({ blocks, focus }: { blocks: FileBlock[]; focus: WorktreeOpen | null }) {
  const box = useRef<HTMLDivElement>(null)
  const cards = blocks.filter(
    (block, at) => blocks.findIndex((other) => other.group === block.group) === at,
  )
  const asked = blocks.find((block) => block.key === focus?.block)?.group
  // Brought into view for each ask, and not again as other cards arrive.
  useEffect(() => {
    if (!focus || asked === undefined) return
    // The same ask makes a new editor below, and the browser moves the box as
    // the old one goes: the next frame is after both.
    const frame = requestAnimationFrame(() =>
      box.current
        ?.querySelector(`[data-group="${CSS.escape(asked)}"]`)
        ?.scrollIntoView({ block: "start" }),
    )
    return () => cancelAnimationFrame(frame)
  }, [focus, asked])

  if (cards.length === 0) return null
  return (
    <div ref={box} className="mb-3 space-y-2">
      {cards.map((block) => (
        <div key={block.group} data-group={block.group}>
          {block.content}
        </div>
      ))}
    </div>
  )
}

function focusOf(focus: WorktreeOpen | null): DiffFocus | undefined {
  if (!focus || focus.start === undefined) return undefined
  const { start, end = start, side = "new", block } = focus
  return { side, start, end, block }
}

/** A changed file: its diff alone, narrowed on the daemon. */
function ChangedFile({
  subject,
  entry,
  unavailable,
  wrap,
  focus,
  blocks,
}: {
  subject: WorktreeSubject
  entry: TreeEntryDto
  unavailable: ReactNode
  wrap: boolean
  focus: WorktreeOpen | null
  blocks: FileBlock[]
}) {
  const diff = useQuery(worktreeDiffQueryOptions(subject, entry.path))
  const parsed = useMemo(() => parseUnifiedDiff(diff.data ?? ""), [diff.data])
  const [showAnyway, setShowAnyway] = useState(false)
  // One object for one ask, so the editor marks and scrolls again for a new ask alone.
  const diffFocus = useMemo(() => focusOf(focus), [focus])
  const file = parsed.files[0]
  const lineCount = useMemo(
    () => file?.hunks.reduce((total, hunk) => total + hunk.lines.length, 0) ?? 0,
    [file],
  )
  const huge = lineCount > LARGE_FILE_LINES
  // What the editor draws between its lines, and what is left to stand above the file.
  const { inline, above } = useMemo(() => {
    const inline: InlineBlock[] = []
    const above: FileBlock[] = []
    for (const block of blocks) {
      const { line } = block
      if (file && !file.binary && !huge && line !== null && showsLine(file, block.side, line)) {
        inline.push({ ...block, line })
      } else {
        above.push(block)
      }
    }
    return { inline, above }
  }, [blocks, file, huge])

  if (diff.isPending) return <Skeleton className="h-40 w-full" />
  if (diff.error) {
    return (
      <ReadError error={diff.error} unavailable={unavailable} onRetry={() => void diff.refetch()} />
    )
  }

  const change = entry.change ? CHANGE_META[entry.change] : CHANGE_META.modified
  return (
    <>
      <AboveFile blocks={above} focus={focus} />
      <section className="overflow-hidden rounded-lg border">
        <header className="flex flex-wrap items-center gap-2 border-b bg-muted/40 px-2 py-1.5">
          <change.icon className="size-3.5 shrink-0 text-muted-foreground" />
          {/* Truncated to the header's width, so the whole path is the hint —
            and a hint here is a tooltip a keyboard can open, never a `title=`. */}
          <Tooltip>
            <TooltipTrigger render={<span className="min-w-0 truncate font-mono text-xs" />}>
              {entry.from_path ? `${entry.from_path} → ${entry.path}` : entry.path}
            </TooltipTrigger>
            <TooltipContent className="font-mono">{entry.path}</TooltipContent>
          </Tooltip>
          <Badge variant="outline" className="shrink-0">
            {change.label}
          </Badge>
          {file && !file.binary ? (
            <DiffStat additions={file.additions} deletions={file.deletions} />
          ) : null}
        </header>
        {parsed.preamble ? <PlainText text={parsed.preamble} wrap={wrap} /> : null}
        {file?.unread ? <PlainText text={file.unread} wrap={wrap} /> : null}
        {!file ? (
          parsed.preamble ? null : (
            <p className="px-3 py-2 text-sm text-muted-foreground">
              No content changes (metadata only).
            </p>
          )
        ) : (
          <ChangedFileBody
            file={file}
            lineCount={lineCount}
            huge={huge}
            showAnyway={showAnyway}
            onShowAnyway={() => setShowAnyway(true)}
            wrap={wrap}
            focus={diffFocus}
            blocks={inline}
          />
        )}
      </section>
    </>
  )
}

function ChangedFileBody({
  file,
  lineCount,
  huge,
  showAnyway,
  onShowAnyway,
  wrap,
  focus,
  blocks,
}: {
  file: DiffFile
  lineCount: number
  huge: boolean
  showAnyway: boolean
  onShowAnyway: () => void
  wrap: boolean
  focus: DiffFocus | undefined
  blocks: InlineBlock[]
}) {
  return (
    <div className="min-w-0">
      {file.notes.length > 0 && (
        <p className="border-b bg-muted/20 px-3 py-1.5 font-mono text-xs text-muted-foreground">
          {file.notes.join(" · ")}
        </p>
      )}
      {file.binary ? (
        <p className="px-3 py-2 text-sm text-muted-foreground">Binary file — no textual diff.</p>
      ) : file.hunks.length === 0 ? (
        file.unread ? null : (
          <p className="px-3 py-2 text-sm text-muted-foreground">
            No content changes (metadata only).
          </p>
        )
      ) : huge && !showAnyway ? (
        <div className="flex flex-wrap items-center gap-2 px-3 py-2 text-sm text-muted-foreground">
          {lineCount.toLocaleString()} changed lines — too large to render.
          <Button variant="outline" size="xs" onClick={onShowAnyway}>
            Show anyway
          </Button>
        </div>
      ) : huge ? (
        <PlainText text={file.raw} wrap={wrap} />
      ) : (
        <DiffEditor file={file} wrap={wrap} focus={focus} blocks={blocks} />
      )}
    </div>
  )
}

/** A file the change did not touch: its contents at the head, highlighted by its extension. */
function PlainFile({
  subject,
  entry,
  unavailable,
  focus,
  blocks,
}: {
  subject: WorktreeSubject
  entry: TreeEntryDto
  unavailable: ReactNode
  focus: WorktreeOpen | null
  blocks: FileBlock[]
}) {
  const file = useQuery(worktreeFileQueryOptions(subject, entry.path))
  const box = useRef<HTMLDivElement>(null)
  const start = focus?.start
  const end = focus?.end ?? start
  const text = file.data?.text

  // Brought into view once the lines are drawn, and again for a new ask.
  useEffect(() => {
    // A card above the file is what a step asks for, in place of its lines.
    if (focus?.start === undefined || focus.block !== undefined || text == null) return
    box.current
      ?.querySelector(`[data-line="${focus.start}"]`)
      ?.scrollIntoView?.({ block: "center" })
  }, [focus, text])

  if (file.isPending) return <Skeleton className="h-40 w-full" />
  if (file.error) {
    return (
      <ReadError error={file.error} unavailable={unavailable} onRetry={() => void file.refetch()} />
    )
  }

  const { binary, truncated, size } = file.data
  return (
    <>
      <AboveFile blocks={blocks} focus={focus} />
      <section className="overflow-hidden rounded-lg border">
        <header className="flex flex-wrap items-center gap-2 border-b bg-muted/40 px-2 py-1.5">
          <FileIcon className="size-3.5 shrink-0 text-muted-foreground" />
          <span className="min-w-0 truncate font-mono text-xs">{entry.path}</span>
          <Badge variant="outline" className="shrink-0">
            unchanged
          </Badge>
        </header>
        <div ref={box} className="min-w-0 p-1">
          {binary ? (
            <p className="px-3 py-2 text-sm text-muted-foreground">
              Binary file of {size.toLocaleString()} bytes — no text to show.
            </p>
          ) : truncated ? (
            <p className="px-3 py-2 text-sm text-muted-foreground">
              File of {size.toLocaleString()} bytes — larger than 1 MiB, so no text to show.
            </p>
          ) : text == null || text === "" ? (
            <p className="px-3 py-2 text-sm text-muted-foreground">Empty file.</p>
          ) : (
            <CodeBlock
              code={text}
              language={languageForPath(entry.path)}
              firstLine={1}
              markLines={start === undefined || end === undefined ? undefined : [start, end]}
              className="border-0"
            />
          )}
        </div>
      </section>
    </>
  )
}

/** One file's counts in the tree: its added and removed lines, or that it is binary. */
function StatCounts({ stat }: { stat: FileStat }) {
  return stat.binary ? (
    <span className="shrink-0 font-mono text-xs text-muted-foreground">binary</span>
  ) : (
    <DiffStat additions={stat.additions} deletions={stat.deletions} />
  )
}

function DiffStat({ additions, deletions }: { additions: number; deletions: number }) {
  return (
    <span className="shrink-0 font-mono text-xs">
      <span className="text-diff-add-fg">+{additions}</span>{" "}
      <span className="text-diff-remove-fg">−{deletions}</span>
    </span>
  )
}

/** The fallback: text of the diff exactly as the daemon sent it. */
function PlainText({ text, wrap }: { text: string; wrap: boolean }) {
  return (
    <pre
      className={cn(
        "px-3 py-2 font-mono text-xs leading-relaxed",
        // The wrap toggle means the same thing here as it does in the editor.
        wrap ? "whitespace-pre-wrap break-words" : "overflow-x-auto",
      )}
    >
      {text}
    </pre>
  )
}

function ReadError({
  error,
  unavailable,
  onRetry,
}: {
  error: unknown
  unavailable?: ReactNode
  onRetry: () => void
}) {
  // 409 is the daemon saying "there is nothing to read yet", not a failure.
  if (ApiError.is(error) && error.status === 409) {
    return unavailable ?? <EmptyState emphasis="quiet" title={error.message} />
  }
  return <ErrorState title="Could not load the change" error={error} onRetry={onRetry} />
}
