/**
 * ⌘K: everything the app can show or do, one search away.
 *
 * Mounted once by the shell (`src/components/app-shell.tsx`), so it opens over
 * whatever screen is up and its picks land relative to it — a task replaces
 * the goal already open, a session opens inside its task's panel.
 *
 * The lists it searches are the same cache entries the goals board, the
 * Sessions screen, the skills screen and the repositories screen read, so a
 * palette opened after them shows their data instantly and only refreshes it.
 * A closed palette reads none of them. The sessions are too many to read
 * whole: the daemons search them (`./palette-sessions`).
 *
 * With an empty query only what is stuck and the actions are listed. Every
 * goal, task and session of a busy orchestration is a long list to answer a
 * question nobody asked yet; the entities appear as soon as there is something
 * to match them against.
 *
 * Some of the actions depend on what is underneath — a task can only be created
 * in the goal whose panel is open, an attach command only copied for the task
 * or session that is — so the palette reads the screen's own search params,
 * the same way its picks are built against them.
 */

import { useQuery } from "@tanstack/react-query"
import { defaultFilter, useCommandState } from "cmdk"
import {
  BotIcon,
  CpuIcon,
  FolderGit2Icon,
  KeyboardIcon,
  ListChecksIcon,
  ListPlusIcon,
  MoonIcon,
  PanelLeftIcon,
  RadioTowerIcon,
  RefreshCwIcon,
  ScrollTextIcon,
  ServerIcon,
  SettingsIcon,
  SquareTerminalIcon,
  SunIcon,
  TargetIcon,
  TerminalIcon,
  TriangleAlertIcon,
  WorkflowIcon,
} from "lucide-react"
import { useTheme } from "next-themes"
import { type ReactNode, useMemo, useState } from "react"
import { useLocation, useNavigate, useSearchParams } from "react-router-dom"

import { type GoalDto, type Host, type HostRow, useHostLists } from "@/api"
import { HostLabel } from "@/components/host-label"
import {
  Command,
  CommandDialog,
  CommandEmpty,
  CommandGroup,
  CommandInput,
  CommandItem,
  CommandList,
  CommandShortcut,
} from "@/components/ui/command"
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip"
import { useAttention, useFollowAttention } from "@/features/goals/attention"
import { goalQueryOptions, goalsQueryOptions } from "@/features/goals/queries"
import type { NewKind } from "@/features/new/choices"
import { useOpenNew } from "@/features/new/open-new-context"
import { repositoriesQueryOptions } from "@/features/repositories/queries"
import { type ConsoleSubject, useWebConsole } from "@/features/sessions/web-console"
import { skillsQueryOptions } from "@/features/skills/queries"
import { useEveryTaskPage, useTaskLists } from "@/features/tasks/queries"
import { useDaemonIdentities, withoutWorkerCopies } from "@/features/tasks/source-host"
import { type SubtaskPlace, useSubtaskPlace } from "@/features/tasks/subtasks"
import { CreateSubtaskDialog, CreateTaskDialog } from "@/features/tasks/task-form-dialog"
import { workflowsQueryOptions } from "@/features/workflows/queries"
import { useConnection } from "@/hooks/use-connection"
import {
  HELP_SHORTCUT,
  NEW_SHORTCUT,
  SETTINGS_SHORTCUT,
  SIDEBAR_SHORTCUT,
  screenShortcut,
} from "@/hooks/use-global-shortcuts"
import { useHasNamedHosts, useReachableHosts } from "@/hooks/use-host-filter"
import { openConsole } from "@/lib/clipboard"
import { shortId } from "@/lib/format"
import { keySequenceLabel, shortcutLabel } from "@/lib/shortcuts"
import { hostOf, paths, shownPanel, taskPanelFrom } from "@/routes/paths"
import { useSettingsStore } from "@/stores/settings"

import { splitDetail } from "./detail"
import {
  attentionEntries,
  buildPaletteEntries,
  type PaletteEntries,
  type PaletteEntry,
  type PaletteSource,
  paletteTargetTo,
} from "./entries"
import { usePaletteSessions } from "./palette-sessions"
import { bestScore, preferLiteralMatches } from "./score"

/** cmdk's subsequence scoring, with the rows the query names pulled on top. */
const PALETTE_FILTER = preferLiteralMatches(defaultFilter)

export function CommandPalette({
  open,
  onOpenChange,
  onOpenSettings,
  onOpenLogs,
  onOpenShortcuts,
  onToggleSidebar,
}: {
  open: boolean
  onOpenChange: (open: boolean) => void
  /** Settings is the shell's dialog: the palette asks for it rather than owning it. */
  onOpenSettings: () => void
  /** And the daemon-logs drawer, which the footer's status button also opens. */
  onOpenLogs: () => void
  /** And the cheat sheet, which `?` opens from outside the palette. */
  onOpenShortcuts: () => void
  /** The sidebar rail, which the shell owns and `[` toggles from outside here. */
  onToggleSidebar: () => void
}) {
  const navigate = useNavigate()
  const [search] = useSearchParams()
  // Where the palette was opened decides where a pick lands, not only which
  // params it keeps: see `paletteTargetTo`.
  const { pathname } = useLocation()
  const { resolvedTheme, setTheme } = useTheme()
  const { status, retry } = useConnection()

  const { source, tasks } = usePaletteSources(open)
  const follow = useFollowAttention()
  const panelHost = hostOf(search)
  // What the screen underneath is showing, which is what the actions below act
  // on: the goal a task would be created in, and the task or session an attach
  // command would be for. The goal is read on its own host, whatever the pick.
  // A panel on the sessions screen goes by its own params there (`shownPanel`).
  const panel = shownPanel(pathname, search)
  const goalId = panel?.kind === "goal" ? panel.id : search.get("goal")
  const openGoal = useOpenGoal(open, goalId, panelHost)
  // The console actions act on the most specific thing the screen has open.
  const sessionId = search.get("session")
  const taskId = panel?.kind === "task" ? panel.id : search.get("task")
  const subject: ConsoleSubject = sessionId
    ? { kind: "session", id: sessionId }
    : taskId
      ? { kind: "task", id: taskId }
      : { kind: "goal", id: goalId }
  const consoleTo = subject.id
  // A closed palette reads no session, so it asks for no console.
  const webConsole = useWebConsole(open ? subject : { kind: "goal", id: null }, panelHost)
  const openNew = useOpenNew()
  /** The kind `N` opens the New dialog on, whose row shows the chord. */
  const lastKind = useSettingsStore((state) => state.lastNewKind)
  /**
   * The goal the create-task dialog is open for. Held here rather than by the
   * shell, which knows nothing about which goal is on screen — and held as the
   * goal itself, since the palette's own lists stop being read the moment it
   * closes.
   */
  const [newTaskGoal, setNewTaskGoal] = useState<HostRow<GoalDto> | null>(null)
  // The task of the open panel, while it takes a subtask: in progress on its
  // fan-out step. It is read on the host of its `?host=`, whatever the pick.
  const subtaskPlace = useSubtaskPlace(panelHost, open && panel?.kind === "task" ? panel.id : null)
  /** The place that the form of a new subtask is open for, with its host. */
  const [newSubtask, setNewSubtask] = useState<(SubtaskPlace & { host: Host }) | null>(null)

  /** A pick always closes the palette; what it then does is the argument. */
  function run(action: () => void) {
    onOpenChange(false)
    action()
  }

  function go(entry: PaletteEntry) {
    const target = paletteTargetTo(entry.target, search, pathname)
    // A task target may ask to replace rather than push — see `entries.ts` —
    // which a plain string target never does.
    const replace = typeof target === "string" ? undefined : target.replace
    // The same rule the strip and the toast follow: an agents link to a host
    // outside the pick sets the pick to All hosts.
    if (typeof target !== "string") follow(target)
    run(() => void navigate(target, { replace }))
  }

  return (
    <>
      <CommandDialog
        open={open}
        onOpenChange={onOpenChange}
        className="sm:max-w-xl"
        title="Command palette"
        description="Search goals, tasks, sessions, skills and workflows, or run an action."
      >
        {/* The search is cmdk's own state, not React's: cmdk sorts the rows by
            reordering the DOM, and a re-render on every keystroke — which is
            what holding the query up here would cause — puts them back in the
            order they were written in. The palette is unmounted while closed,
            so that state also starts empty every time. */}
        <Command loop filter={PALETTE_FILTER}>
          <CommandInput autoFocus placeholder="Search goals, tasks, sessions, skills, workflows…" />
          <CommandList>
            <PaletteAttention onPick={go} />

            <CommandGroup heading="Actions">
              {/* The New dialog, on each of its kinds. Its task belongs to no
                  goal, on every screen. */}
              {NEW_ACTIONS.map(({ kind, label, icon: Icon, keywords }) => (
                <CommandItem
                  key={kind}
                  value={label}
                  keywords={["create", "add", ...keywords]}
                  onSelect={() => run(() => openNew({ kind }))}
                >
                  <Icon />
                  {label}
                  {kind === lastKind ? (
                    <CommandShortcut>{keySequenceLabel(NEW_SHORTCUT)}</CommandShortcut>
                  ) : null}
                </CommandItem>
              ))}
              {/* Only where there is a goal to create it in — its panel, or
                  on the sessions screen the goal that screen is narrowed to —
                  and only while that goal takes a task, which is the rule its
                  own panel puts on the button. */}
              {openGoal?.status === "active" ? (
                <CommandItem
                  value="New task in this goal"
                  keywords={["create", "add", openGoal.title]}
                  onSelect={() => run(() => setNewTaskGoal(openGoal))}
                >
                  <ListPlusIcon />
                  New task in this goal
                  {/* Which goal it would be created in — a name, so it drops
                      the letter-spacing this slot gives a chord. */}
                  <CommandShortcut className="max-w-[40%] truncate tracking-normal">
                    {openGoal.title}
                  </CommandShortcut>
                </CommandItem>
              ) : null}
              {subtaskPlace ? (
                <CommandItem
                  value="New subtask"
                  keywords={["create", "add", subtaskPlace.task.title]}
                  onSelect={() => run(() => setNewSubtask({ ...subtaskPlace, host: panelHost }))}
                >
                  <ListPlusIcon />
                  New subtask
                  {/* Which task it would be a subtask of. */}
                  <CommandShortcut className="max-w-[40%] truncate tracking-normal">
                    {subtaskPlace.task.title}
                  </CommandShortcut>
                </CommandItem>
              ) : null}
              {consoleTo ? (
                // The id is on its way into a terminal. "Open console" takes
                // the user there; "Open web console" is the same session in
                // the app, where there is one.
                <>
                  <CommandItem
                    value="Open console"
                    keywords={["ariadne", "attach", "terminal", consoleTo]}
                    onSelect={() => run(() => void openConsole(consoleTo, panelHost))}
                  >
                    <TerminalIcon />
                    Open console
                    <CommandShortcut className="font-mono tracking-normal">
                      {shortId(consoleTo)}
                    </CommandShortcut>
                  </CommandItem>
                  <CommandItem
                    value="Open web console"
                    keywords={["session", "terminal", consoleTo]}
                    disabled={webConsole === null}
                    onSelect={() => run(() => webConsole?.open())}
                  >
                    <SquareTerminalIcon />
                    Open web console
                  </CommandItem>
                </>
              ) : null}
              <CommandItem
                value="Open daemon logs"
                keywords={["ariadned", "stderr", "diagnostics", "trace"]}
                onSelect={() => run(onOpenLogs)}
              >
                <ScrollTextIcon />
                Open daemon logs
              </CommandItem>
              {/* The banner's own Retry, for when the banner is not what the
                  user is looking at. Absent while the daemon answers: there is
                  nothing to retry. */}
              {status === "disconnected" ? (
                <CommandItem
                  value="Retry connection"
                  keywords={["reconnect", "daemon", "stream", "offline"]}
                  onSelect={() => run(retry)}
                >
                  <RefreshCwIcon />
                  Retry connection
                </CommandItem>
              ) : null}
              <CommandItem
                value="Keyboard shortcuts"
                keywords={["chords", "keys", "help", "cheat sheet"]}
                onSelect={() => run(onOpenShortcuts)}
              >
                <KeyboardIcon />
                Keyboard shortcuts
                <CommandShortcut>{keySequenceLabel(HELP_SHORTCUT)}</CommandShortcut>
              </CommandItem>
              <CommandItem
                value="Open settings"
                keywords={["daemon", "url", "preferences"]}
                onSelect={() => run(onOpenSettings)}
              >
                <SettingsIcon />
                Open settings
                <CommandShortcut>{shortcutLabel(SETTINGS_SHORTCUT)}</CommandShortcut>
              </CommandItem>
              <CommandItem
                value="Toggle sidebar"
                keywords={["rail", "navigation", "collapse", "expand"]}
                onSelect={() => run(onToggleSidebar)}
              >
                <PanelLeftIcon />
                Toggle sidebar
                <CommandShortcut>{keySequenceLabel(SIDEBAR_SHORTCUT)}</CommandShortcut>
              </CommandItem>
              <CommandItem
                value="Toggle theme"
                keywords={["dark", "light", "appearance"]}
                onSelect={() => run(() => setTheme(resolvedTheme === "dark" ? "light" : "dark"))}
              >
                {resolvedTheme === "dark" ? <SunIcon /> : <MoonIcon />}
                Toggle theme
              </CommandItem>
              {PAGES.map((page) => {
                // The palette is where the screen chords are written down: a
                // `G S` nobody can see is a chord nobody types.
                const chord = screenShortcut(page.path)
                return (
                  <CommandItem
                    key={page.path}
                    value={`Go to ${page.label}`}
                    onSelect={() => run(() => void navigate(page.path))}
                  >
                    <page.icon />
                    Go to {page.label}
                    {chord ? <CommandShortcut>{keySequenceLabel(chord)}</CommandShortcut> : null}
                  </CommandItem>
                )
              })}
            </CommandGroup>

            <PaletteEntities source={source} tasks={tasks} onPick={go} />
          </CommandList>
          <PaletteHints />
        </Command>
      </CommandDialog>
      {/* Outside the palette, which is gone by the time this opens: the pick
          closes it and hands the dialog the goal it was made against. */}
      {newTaskGoal ? (
        <CreateTaskDialog
          host={newTaskGoal.host}
          goal={newTaskGoal}
          open
          onOpenChange={(dialogOpen) => dialogOpen || setNewTaskGoal(null)}
          // The same landing the goal panel's own button gives it: the new
          // task's panel, over whatever is on screen — or on the board, from
          // the one screen where that panel does not open (`taskPanelFrom`).
          // Replaces rather than pushes when that screen had the goal open
          // (`target.replace`), same as the goal panel's own create button.
          onCreated={(task) => {
            const target = taskPanelFrom(pathname, search, task.id, newTaskGoal.host)
            void navigate(target, { replace: target.replace })
          }}
        />
      ) : null}
      {newSubtask ? (
        <CreateSubtaskDialog
          host={newSubtask.host}
          parent={newSubtask}
          open
          onOpenChange={(dialogOpen) => dialogOpen || setNewSubtask(null)}
          // The panel of the new subtask takes the place of that of its parent.
          onCreated={(task) =>
            void navigate(taskPanelFrom(pathname, search, task.id, newSubtask.host), {
              replace: true,
            })
          }
        />
      ) : null}
    </>
  )
}

/**
 * What is asking for a person, above everything else, before anything has been
 * typed.
 *
 * It is a child rather than part of the palette so that {@link useAttention}'s
 * list is only observed while the dialog is up: the palette is unmounted while
 * closed.
 *
 * It shows only for an empty query, which is what keeps its rows from being a
 * second copy of whatever the `Tasks` and `Sessions` groups are already
 * matching: with something typed, the entity groups are the answer.
 */
function PaletteAttention({ onPick }: { onPick: (entry: PaletteEntry) => void }) {
  const query = useCommandState((state) => state.search).trim()
  const { items } = useAttention()
  const entries = useMemo(() => attentionEntries(items), [items])

  if (query || entries.length === 0) return null
  return (
    <EntryGroup
      heading="Needs attention"
      icon={TriangleAlertIcon}
      entries={entries}
      onPick={onPick}
    />
  )
}

/**
 * What the keyboard can do in here, along the bottom — the convention every
 * palette follows, and the only place `esc` is written down (the key itself
 * belongs to Base UI; see `@/hooks/use-global-shortcuts`).
 */
function PaletteHints() {
  return (
    <div className="flex items-center gap-4 border-t px-3 py-2 text-xs text-muted-foreground">
      <Hint keys="↑↓">navigate</Hint>
      <Hint keys="↵">open</Hint>
      <Hint keys="esc">close</Hint>
    </div>
  )
}

function Hint({ keys, children }: { keys: string; children: ReactNode }) {
  return (
    <span className="flex items-center gap-1.5">
      <kbd className="rounded border bg-muted px-1 font-mono text-[0.7rem] leading-4">{keys}</kbd>
      {children}
    </span>
  )
}

/**
 * The screens the palette can jump to: every entry the sidebar has, with its
 * icon and its label, in its order — the palette is the sidebar for people who
 * do not reach for it (see `@/components/app-sidebar`).
 */
const PAGES = [
  { label: "Goals", path: paths.goals(), icon: TargetIcon },
  { label: "Sessions", path: paths.sessions(), icon: RadioTowerIcon },
  { label: "Skills", path: paths.skills(), icon: CpuIcon },
  { label: "Workflows", path: paths.workflows(), icon: WorkflowIcon },
  { label: "Agents", path: paths.agents(), icon: BotIcon },
  { label: "Hosts", path: paths.hosts(), icon: ServerIcon },
  { label: "Repositories", path: paths.repositories(), icon: FolderGit2Icon },
] as const

/** The kinds of the New dialog, in the order of its switch. */
const NEW_ACTIONS = [
  { kind: "session", label: "New session", icon: RadioTowerIcon, keywords: ["agent", "chat"] },
  {
    kind: "task",
    label: "New task",
    icon: ListPlusIcon,
    keywords: ["standalone", "goal-less", "outside any goal"],
  },
  { kind: "goal", label: "New goal", icon: TargetIcon, keywords: [] },
] as const satisfies readonly {
  kind: NewKind
  label: string
  icon: typeof TargetIcon
  keywords: readonly string[]
}[]

/** The entity groups, in the order they are listed when nothing separates them. */
const GROUPS = [
  { key: "goals", heading: "Goals", icon: TargetIcon },
  { key: "tasks", heading: "Tasks", icon: ListChecksIcon },
  { key: "sessions", heading: "Sessions", icon: RadioTowerIcon },
  { key: "skills", heading: "Skills", icon: CpuIcon },
  { key: "workflows", heading: "Workflows", icon: WorkflowIcon },
  { key: "repositories", heading: "Repositories", icon: FolderGit2Icon },
] as const satisfies readonly {
  key: keyof PaletteEntries
  heading: string
  icon: typeof TargetIcon
}[]

/**
 * The entity half of the list, which only exists once something has been typed.
 *
 * It subscribes to cmdk's search itself rather than being handed it, so that a
 * keystroke re-renders these rows and nothing above them — the input keeps its
 * focus and its cursor, and the palette's own layout is not rebuilt under
 * cmdk's ordering.
 *
 * It reads the sessions for the same reason: their search follows the text.
 *
 * The groups are then ordered by their best match, because cmdk only sorts the
 * rows within a group: without this, one strong match would sit under a group
 * of weak ones, and the row Enter takes would be the wrong one.
 */
function PaletteEntities({
  source,
  tasks,
  onPick,
}: {
  source: Omit<PaletteSource, "sessions">
  tasks: ReturnType<typeof useTaskLists>
  onPick: (entry: PaletteEntry) => void
}) {
  const query = useCommandState((state) => state.search).trim()
  // A search is over every task, so it reads the pages that are not loaded.
  useEveryTaskPage(tasks, query !== "")
  const { sessions, isSearching } = usePaletteSessions(query)
  const entries = useMemo(() => buildPaletteEntries({ ...source, sessions }), [source, sessions])

  // Stable sort: groups that match equally well keep the order declared above.
  const ordered = useMemo(
    () =>
      GROUPS.map((group) => ({
        ...group,
        rows: entries[group.key],
        best: query ? bestScore(PALETTE_FILTER, entries[group.key], query) : 0,
      })).sort((a, b) => b.best - a.best),
    [entries, query],
  )

  if (!query) return null
  return (
    <>
      <CommandEmpty>{tasks.isComplete && !isSearching ? "No matches." : "Searching…"}</CommandEmpty>
      {ordered.map((group) => (
        <EntryGroup
          key={group.key}
          heading={group.heading}
          icon={group.icon}
          entries={group.rows}
          onPick={onPick}
        />
      ))}
    </>
  )
}

/**
 * One group of rows. Always rendered, empty or not: cmdk hides a group with no
 * matches on its own, and a group that comes and goes is a group React has to
 * insert again — which is what would undo the ordering cmdk just applied.
 */
function EntryGroup({
  heading,
  icon: Icon,
  entries,
  onPick,
}: {
  heading: string
  icon: typeof TargetIcon
  entries: PaletteEntry[]
  onPick: (entry: PaletteEntry) => void
}) {
  // The palette searches every reachable host whatever the pick, so a row
  // names its host whenever a named host is listed.
  const showHost = useHasNamedHosts()
  return (
    <CommandGroup heading={heading}>
      {entries.map((entry) => (
        <CommandItem
          key={entry.value}
          value={entry.value}
          keywords={entry.keywords}
          onSelect={() => onPick(entry)}
        >
          <Icon className="text-muted-foreground" />
          {/* The row is named by its title, so the title is what gets the
              room: the detail is capped and truncated around it. */}
          <span className="min-w-0 flex-1 truncate">{entry.label}</span>
          {entry.host && showHost ? <HostLabel host={entry.host} /> : null}
          {entry.detail ? <EntryDetail text={entry.detail} /> : null}
        </CommandItem>
      ))}
    </CommandGroup>
  )
}

/**
 * The row's secondary text — an id, a branch, a seat — held to a third of the
 * row and truncated in the middle rather than at the end, so a branch keeps the
 * slug that tells it from the next one (see `./detail`).
 */
function EntryDetail({ text }: { text: string }) {
  const { head, tail } = splitDetail(text)
  return (
    // A tooltip, like every other hint in the app — but the one that takes no
    // focus: the palette keeps the caret in its input and every row is reached
    // with the arrow keys, so a tab stop per row would be a way *out* of the
    // search. Nothing is lost by it, since the whole detail is in the row's own
    // text either way and only the middle of it is truncated away visually.
    <Tooltip>
      <TooltipTrigger
        tabIndex={-1}
        render={
          <span className="flex max-w-[33%] min-w-0 justify-end pl-2 font-mono text-xs text-muted-foreground" />
        }
      >
        <span className="truncate">{head}</span>
        {tail ? <span className="shrink-0">{tail}</span> : null}
      </TooltipTrigger>
      <TooltipContent className="font-mono">{text}</TooltipContent>
    </Tooltip>
  )
}

const NO_HOSTS: Host[] = []

/**
 * The goal the screen has open, on the host of its `?host=`: the one "New task"
 * creates in. It is read on that host whichever host the host picked, from
 * the cache entry the goal's own panel reads.
 */
function useOpenGoal(open: boolean, goalId: string | null, host: Host): HostRow<GoalDto> | null {
  const goal = useQuery({ ...goalQueryOptions(host, goalId ?? ""), enabled: open && !!goalId })
  return goal.data && goal.data.id === goalId ? { ...goal.data, host } : null
}

/**
 * The lists but for the sessions, read through the same query options their
 * own screens use so the palette shares their cache entries.
 */
function usePaletteSources(open: boolean): {
  source: Omit<PaletteSource, "sessions">
  tasks: ReturnType<typeof useTaskLists>
} {
  // The goals and tasks of every reachable host, whatever the host picker
  // selected, read only while the palette is open. The skills, workflows and
  // repositories are `local`'s.
  const reachable = useReachableHosts()
  const hosts = open ? reachable : NO_HOSTS
  const goals = useHostLists(hosts, (host) => goalsQueryOptions(host))
  const tasks = useTaskLists(hosts)
  const daemonIds = useDaemonIdentities(open)
  const visibleTasks = withoutWorkerCopies(tasks.rows, daemonIds)
  const skills = useQuery({ ...skillsQueryOptions(), enabled: open })
  const workflows = useQuery({ ...workflowsQueryOptions("local"), enabled: open })
  const repositories = useQuery({ ...repositoriesQueryOptions("local"), enabled: open })

  const source = useMemo(
    () => ({
      goals: goals.rows,
      tasks: visibleTasks,
      skills: skills.data,
      workflows: workflows.data,
      repositories: repositories.data,
    }),
    [goals.rows, visibleTasks, skills.data, repositories.data, workflows.data],
  )

  return { source, tasks }
}
