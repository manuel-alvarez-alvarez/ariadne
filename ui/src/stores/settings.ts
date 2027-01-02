/**
 * Persisted app settings: the daemon base URL — the address of `tcp_listen`
 * from `~/.ariadne/config.toml` — and the bits of screen state that should
 * outlive both a navigation and a restart.
 *
 * The store owns the API client's base URL: nothing else should call
 * `setApiBaseUrl`.
 */

import { create } from "zustand"
import { persist } from "zustand/middleware"

import { DEFAULT_BASE_URL, normalizeBaseUrl, setApiBaseUrl } from "@/api"
import { DEFAULT_TASK_STATUS_FILTER } from "@/features/board/filters"
import type { SavedChoices } from "@/features/new/choices"

const SETTINGS_STORAGE_KEY = "ariadne.settings"

interface SettingsState {
  /** e.g. `http://127.0.0.1:7676`, without a trailing slash. */
  baseUrl: string
  setBaseUrl: (url: string) => void
  resetBaseUrl: () => void
  /** Whether the app exports its own diagnostics to the selected daemon. */
  diagnosticsEnabled: boolean
  setDiagnosticsEnabled: (enabled: boolean) => void
  /**
   * The status filter the tasks board was last left with, spelled the way its
   * `?status=` param spells it: `"failed,pending"`, or `""` for all statuses.
   *
   * Kept as the param rather than as a parsed selection so the store stays out
   * of the board feature: `readStatusFilter` is what makes sense of the value,
   * and one that has aged out of the daemon's statuses is dropped there like
   * any other bad `?status=`. The one thing borrowed from that feature is what
   * a board with nothing remembered opens on, which is the filter's own
   * default and not this store's to invent.
   */
  taskStatusFilter: string
  setTaskStatusFilter: (value: string) => void
  /**
   * The filters the sessions screen was last left with, each spelled the
   * way its own param spells it: `"failed"`, `"live"` or `"attention"` for the
   * status, `"agent"` for the seat, and `""` for no filter at all.
   *
   * Raw params again, for the same reason `taskStatusFilter` is one: the store
   * has no business knowing what a session status or a seat is, and a value
   * that has aged out of the daemon's vocabulary is dropped where it is read.
   */
  sessionStatusFilter: string
  setSessionStatusFilter: (value: string) => void
  sessionSeatFilter: string
  setSessionSeatFilter: (value: string) => void
  /**
   * And the task the screen was narrowed to, as the id its param carries:
   * `?task=` for that task alone, `?tree=` with its subtasks. One of the two at
   * most is set — the chip in the header. Remembered like the other two, and
   * cleared the same way: the screen shows what it was left showing, and the
   * chip is what says so.
   */
  sessionTaskFilter: string
  setSessionTaskFilter: (value: string) => void
  sessionTreeFilter: string
  setSessionTreeFilter: (value: string) => void
  /** The host that id belongs to; `""` is `local`. */
  sessionTaskHost: string
  setSessionTaskHost: (value: string) => void
  /**
   * Whether the sidebar is folded down to an icon rail.
   *
   * Persisted rather than kept per window: it is how this user works, and a
   * board that fits a 1280px laptop with the rail down should still fit it
   * after a restart. See `components/app-shell.tsx` and the `[` chord.
   */
  sidebarCollapsed: boolean
  toggleSidebar: () => void
  /** The inspector width in pixels, clamped to the window by its frame. */
  panelWidth: number
  setPanelWidth: (width: number) => void
  /**
   * Whether the model picker lists the models turned off on the agents
   * screen. One value for every picker: it is how this user picks, not a
   * property of one form. See `features/models/pin-picker.tsx`.
   */
  showDisabledModels: boolean
  setShowDisabledModels: (show: boolean) => void
  /**
   * What the last explanation of a change was started on: `<agent>:<model>`
   * and its effort, each `""` for none. The picker of the next one opens on
   * them. See `features/tasks/explain-control.tsx`.
   */
  explainModel: string
  explainEffort: string
  setExplainPin: (pin: { model: string; effort: string }) => void
  /**
   * What the last create of the New dialog was made with, or null before the
   * first one. The dialog checks each value against the live lists before it
   * uses it. See `features/new/choices.ts`.
   */
  newChoices: SavedChoices | null
  /** Keep the choices of a create that succeeded. */
  saveNewChoices: (choices: SavedChoices) => void
  /**
   * The host the host picker selected: a host's name from
   * `GET /v1/hosts`, or `""` for All. Read it through `useHostFilter`, which
   * resolves All to the hosts it means.
   */
  hostFilter: string
  setHostFilter: (host: string) => void
}

/** The choices of a task as version 2 has them, beside those of the other kinds of work. */
interface TaskChoicesOfKinds extends Pick<SavedChoices, "host" | "agents"> {
  repositories: { id: string }[]
}

/** The last choices of a task of version 2. Those of the other kinds do not count. */
function taskChoices(task: TaskChoicesOfKinds | undefined): SavedChoices | null {
  return task
    ? { host: task.host, repository: task.repositories[0]?.id ?? "", agents: task.agents }
    : null
}

/**
 * The filters of version 3 as version 4 has them. The upgrade of the daemon made
 * a task of each group of tasks, with the same id, so the sessions of one are
 * those of a tree. A filter by the statuses of a group says nothing about tasks.
 */
function ofTasksAlone(persisted: Record<string, unknown>): Record<string, unknown> {
  const { goalStatusFilter, sessionGoalFilter, sessionGoalHost, ...rest } = persisted
  const tree = sessionGoalFilter && !rest.sessionTaskFilter
  return tree
    ? { ...rest, sessionTreeFilter: sessionGoalFilter, sessionTaskHost: sessionGoalHost ?? "" }
    : rest
}

export const useSettingsStore = create<SettingsState>()(
  persist(
    (set) => ({
      baseUrl: DEFAULT_BASE_URL,
      setBaseUrl: (url) => set({ baseUrl: normalizeBaseUrl(url) }),
      resetBaseUrl: () => set({ baseUrl: DEFAULT_BASE_URL }),
      diagnosticsEnabled: true,
      setDiagnosticsEnabled: (diagnosticsEnabled) => set({ diagnosticsEnabled }),
      taskStatusFilter: DEFAULT_TASK_STATUS_FILTER,
      setTaskStatusFilter: (value) => set({ taskStatusFilter: value }),
      sessionStatusFilter: "",
      setSessionStatusFilter: (value) => set({ sessionStatusFilter: value }),
      sessionSeatFilter: "",
      setSessionSeatFilter: (value) => set({ sessionSeatFilter: value }),
      sessionTaskFilter: "",
      setSessionTaskFilter: (value) => set({ sessionTaskFilter: value }),
      sessionTreeFilter: "",
      setSessionTreeFilter: (value) => set({ sessionTreeFilter: value }),
      sessionTaskHost: "",
      setSessionTaskHost: (value) => set({ sessionTaskHost: value }),
      panelWidth: 576,
      setPanelWidth: (panelWidth) => set({ panelWidth }),
      sidebarCollapsed: false,
      toggleSidebar: () => set((state) => ({ sidebarCollapsed: !state.sidebarCollapsed })),
      showDisabledModels: false,
      setShowDisabledModels: (showDisabledModels) => set({ showDisabledModels }),
      explainModel: "",
      explainEffort: "",
      setExplainPin: ({ model, effort }) => set({ explainModel: model, explainEffort: effort }),
      newChoices: null,
      saveNewChoices: (choices) =>
        set(({ newChoices }) => ({
          // The agent rows of the other workflows stay remembered.
          newChoices: { ...choices, agents: { ...newChoices?.agents, ...choices.agents } },
        })),
      hostFilter: "",
      setHostFilter: (hostFilter) => set({ hostFilter }),
    }),
    {
      name: SETTINGS_STORAGE_KEY,
      // Version 0 (the implicit default of the first releases) has
      // `sessionRoleFilter`, which version 1 renamed: without the migration the
      // user loses the seat the sessions screen was filtered to. Version 1 has
      // `sessionFactsOpen`, the removed fold of the session facts. Version 2
      // has the last choices of the New dialog for each kind of work. Version 3
      // has the filters of the screens before each piece of work was a task.
      version: 4,
      migrate: (persisted, version) => {
        if (version >= 4 || !persisted || typeof persisted !== "object") return persisted
        const taskOnly = ofTasksAlone(persisted as Record<string, unknown>)
        if (version >= 3) return taskOnly
        const { sessionRoleFilter, sessionFactsOpen, lastNewKind, newChoices, ...rest } =
          taskOnly as {
            sessionRoleFilter?: string
            sessionFactsOpen?: boolean
            lastNewKind?: string
            newChoices?: { task?: TaskChoicesOfKinds }
          } & Record<string, unknown>
        return {
          ...rest,
          newChoices: taskChoices(newChoices?.task),
          ...(version < 1 ? { sessionSeatFilter: sessionRoleFilter ?? "" } : {}),
        }
      },
      partialize: (state) => ({
        baseUrl: state.baseUrl,
        diagnosticsEnabled: state.diagnosticsEnabled,
        taskStatusFilter: state.taskStatusFilter,
        sessionStatusFilter: state.sessionStatusFilter,
        sessionSeatFilter: state.sessionSeatFilter,
        sessionTaskFilter: state.sessionTaskFilter,
        sessionTreeFilter: state.sessionTreeFilter,
        sessionTaskHost: state.sessionTaskHost,
        sidebarCollapsed: state.sidebarCollapsed,
        panelWidth: state.panelWidth,
        showDisabledModels: state.showDisabledModels,
        explainModel: state.explainModel,
        explainEffort: state.explainEffort,
        newChoices: state.newChoices,
        hostFilter: state.hostFilter,
      }),
      onRehydrateStorage: () => (state) => {
        if (state) setApiBaseUrl(state.baseUrl)
      },
    },
  ),
)

// Keep the HTTP client pointed at the configured daemon, now and on every change.
setApiBaseUrl(useSettingsStore.getState().baseUrl)
useSettingsStore.subscribe((state, previous) => {
  if (state.baseUrl !== previous.baseUrl) setApiBaseUrl(state.baseUrl)
})

export const useBaseUrl = () => useSettingsStore((state) => state.baseUrl)
export const useDiagnosticsEnabled = () => useSettingsStore((state) => state.diagnosticsEnabled)
