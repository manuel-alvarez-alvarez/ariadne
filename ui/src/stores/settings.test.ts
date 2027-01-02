// @vitest-environment jsdom

/**
 * The migrations of a saved blob: a version-0 one carries its seat filter
 * forward under the renamed field, a version-1 one loses the removed fold of
 * the session facts, a version-2 one keeps the last choices of a task alone,
 * a version-3 one keeps its filter by a group of tasks as a tree, and the blob on disk is rewritten so the next load skips
 * the migration.
 */

import { beforeEach, describe, expect, it, vi } from "vitest"

const STORAGE_KEY = "ariadne.settings"

beforeEach(() => {
  localStorage.clear()
  vi.resetModules()
})

describe("useSettingsStore", () => {
  it("migrates a version-0 sessionRoleFilter onto sessionSeatFilter", async () => {
    localStorage.setItem(
      STORAGE_KEY,
      JSON.stringify({
        state: {
          baseUrl: "http://127.0.0.1:7676",
          diagnosticsEnabled: true,
          goalStatusFilter: "",
          sessionStatusFilter: "",
          sessionRoleFilter: "agent",
          sessionGoalFilter: "",
          sessionTaskFilter: "",
          sidebarCollapsed: false,
          panelWidth: 576,
        },
        version: 0,
      }),
    )

    const { useSettingsStore } = await import("./settings")
    await useSettingsStore.persist.rehydrate()

    expect(useSettingsStore.getState().sessionSeatFilter).toBe("agent")

    const stored = JSON.parse(localStorage.getItem(STORAGE_KEY) ?? "{}")
    expect(stored.version).toBe(4)
    expect(stored.state.sessionSeatFilter).toBe("agent")
    expect(stored.state.sessionRoleFilter).toBeUndefined()
  })

  it("drops a saved setting the app no longer has, and keeps the settings beside it", async () => {
    localStorage.setItem(
      STORAGE_KEY,
      JSON.stringify({
        state: { sessionFactsOpen: false, sessionSeatFilter: "agent", panelWidth: 700 },
        version: 1,
      }),
    )

    const { useSettingsStore } = await import("./settings")
    await useSettingsStore.persist.rehydrate()

    const state = useSettingsStore.getState()
    expect(state).not.toHaveProperty("sessionFactsOpen")
    expect(state.sessionSeatFilter).toBe("agent")
    expect(state.panelWidth).toBe(700)
    const stored = JSON.parse(localStorage.getItem(STORAGE_KEY) ?? "{}")
    expect(stored.state).not.toHaveProperty("sessionFactsOpen")
  })

  it("keeps the last choices of a task of version 2, and not those of another kind", async () => {
    const agents = {
      "ship/build": { pin: { host: "box", model: "claude-acp:opus", effort: "" }, skills: null },
    }
    const choices = (id: string) => ({
      host: "box",
      repositories: [{ host: "local", id }],
      workflow: "ship",
      agents,
    })
    localStorage.setItem(
      STORAGE_KEY,
      JSON.stringify({
        state: {
          lastNewKind: "session",
          newChoices: { session: choices("s"), task: choices("t") },
        },
        version: 2,
      }),
    )

    const { useSettingsStore } = await import("./settings")
    await useSettingsStore.persist.rehydrate()

    expect(useSettingsStore.getState().newChoices).toEqual({ host: "box", repository: "t", agents })
    expect(useSettingsStore.getState()).not.toHaveProperty("lastNewKind")
  })

  it("keeps the sessions filter of version 3 by a group of tasks as the tree of the task with its id", async () => {
    const stored = {
      goalStatusFilter: "planning",
      sessionStatusFilter: "live",
      sessionGoalFilter: "g1",
      sessionGoalHost: "box",
      sessionTaskFilter: "",
    }
    localStorage.setItem(STORAGE_KEY, JSON.stringify({ state: stored, version: 3 }))

    const { useSettingsStore } = await import("./settings")
    await useSettingsStore.persist.rehydrate()

    const state = useSettingsStore.getState()
    expect(state.sessionTreeFilter).toBe("g1")
    expect(state.sessionTaskHost).toBe("box")
    expect(state.sessionTaskFilter).toBe("")
    expect(state.sessionStatusFilter).toBe("live")
    for (const gone of ["goalStatusFilter", "sessionGoalFilter", "sessionGoalHost"]) {
      expect(state).not.toHaveProperty(gone)
    }
  })
})
