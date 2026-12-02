// @vitest-environment jsdom

import { act, renderHook } from "@testing-library/react"
import { createElement } from "react"
import { BrowserRouter, useLocation } from "react-router-dom"
import { describe, expect, it } from "vitest"
import { startAt } from "@/test/harness"
import {
  carriedPanelSearch,
  hostOf,
  paths,
  sessionPanelFrom,
  shownPanel,
  taskPanelFrom,
  taskSessionPanelFrom,
  usePanelSessionNavigation,
  usePanelSessionTo,
} from "./paths"

/** Any screen but the sessions one, where a task panel opens over the screen. */
const OVER = paths.goals()

describe("taskPanelFrom over a screen", () => {
  it("keeps the params the screen owns", () => {
    const to = taskPanelFrom(OVER, new URLSearchParams("goal=g1&status=running"), "t1")
    const params = new URLSearchParams(to.search)
    expect(params.get("status")).toBe("running")
    expect(params.get("task")).toBe("t1")
  })

  it("drops the goal it replaces, along with the panel's own params", () => {
    const to = taskPanelFrom(OVER, new URLSearchParams("goal=g1&task=t1&tab=diff&session=s1"), "t2")
    const params = new URLSearchParams(to.search)
    expect(params.get("task")).toBe("t2")
    expect(params.has("goal")).toBe(false)
    expect(params.has("tab")).toBe(false)
    expect(params.has("session")).toBe(false)
  })
})

describe("sessionPanelFrom", () => {
  it("keeps the filters of the screen it opens over", () => {
    const to = sessionPanelFrom(OVER, new URLSearchParams("status=failed&seat=reviewer"), "s1")
    const params = new URLSearchParams(to.search)
    expect(params.get("status")).toBe("failed")
    expect(params.get("seat")).toBe("reviewer")
    expect(params.get("session")).toBe("s1")
  })

  it("leaves no panel around the session", () => {
    const to = sessionPanelFrom(
      OVER,
      new URLSearchParams("goal=g1&task=t1&tab=diff&session=s1"),
      "s2",
    )
    const params = new URLSearchParams(to.search)
    expect(params.get("session")).toBe("s2")
    expect(params.has("goal")).toBe(false)
    expect(params.has("task")).toBe(false)
    expect(params.has("tab")).toBe(false)
  })

  it("leaves the sessions screen's own two params alone, being its filters", () => {
    const to = sessionPanelFrom(paths.sessions(), new URLSearchParams("goal=g1&task=t1"), "s1")
    const params = new URLSearchParams(to.search)
    expect(params.get("goal")).toBe("g1")
    expect(params.get("task")).toBe("t1")
    expect(params.get("session")).toBe("s1")
  })
})

describe("taskSessionPanelFrom", () => {
  it("opens the task's panel on the session, keeping the screen's filters", () => {
    const to = taskSessionPanelFrom(
      OVER,
      new URLSearchParams("status=failed&seat=reviewer"),
      "t1",
      "s1",
    )
    const params = new URLSearchParams(to.search)
    expect(to.pathname).toBeUndefined()
    expect(params.get("status")).toBe("failed")
    expect(params.get("seat")).toBe("reviewer")
    expect(params.get("task")).toBe("t1")
    expect(params.get("tab")).toBe("sessions")
    expect(params.get("session")).toBe("s1")
  })

  it("moves a panel that was open on another task's session", () => {
    const to = taskSessionPanelFrom(
      OVER,
      new URLSearchParams("task=t1&tab=diff&session=s1"),
      "t2",
      "s2",
    )
    const params = new URLSearchParams(to.search)
    expect(params.get("task")).toBe("t2")
    expect(params.get("tab")).toBe("sessions")
    expect(params.get("session")).toBe("s2")
  })

  it("takes the whole thing to the board from the screen that has no task panel", () => {
    const to = taskSessionPanelFrom(paths.sessions(), new URLSearchParams("goal=g1"), "t1", "s1")
    expect(to.pathname).toBe(paths.goals())
    const params = new URLSearchParams(to.search)
    // The sessions screen's own filters stay behind on the sessions screen:
    // this is a navigation away from it, not a panel over it.
    expect(params.has("goal")).toBe(false)
    expect(params.get("task")).toBe("t1")
    expect(params.get("session")).toBe("s1")
  })
})

describe("taskPanelFrom", () => {
  it("opens over the screen it was asked from, dropping any goal behind it", () => {
    const to = taskPanelFrom(OVER, new URLSearchParams("goal=g1"), "t1")
    expect(to).toEqual({ search: "?task=t1", replace: true })
    expect(new URLSearchParams(to.search).has("goal")).toBe(false)
  })

  it("opens on the board from the sessions screen, whose `?task=` is a filter", () => {
    // Narrowing the list to the task is what `?task=` does there, and it is
    // not what somebody who picked the task asked for.
    expect(taskPanelFrom(paths.sessions(), new URLSearchParams("status=failed"), "t1")).toEqual({
      pathname: paths.goals(),
      search: "?task=t1",
    })
  })
})

describe("usePanelSessionTo", () => {
  it("keeps the open panel and moves its selected session", () => {
    startAt("/?goal=g1&task=t1&tab=diff")
    const { result } = renderHook(() => usePanelSessionTo("s2"), {
      wrapper: ({ children }) => createElement(BrowserRouter, null, children),
    })

    const params = new URLSearchParams(result.current.search)
    expect(params.get("goal")).toBe("g1")
    expect(params.get("task")).toBe("t1")
    expect(params.get("tab")).toBe("sessions")
    expect(params.get("session")).toBe("s2")
  })
})

describe("usePanelSessionNavigation", () => {
  it("comes back out of the session onto the list it came from", () => {
    startAt("/?task=t1&tab=sessions&session=s1")
    const { result } = renderHook(
      () => ({ navigate: usePanelSessionNavigation(), location: useLocation() }),
      { wrapper: ({ children }) => createElement(BrowserRouter, null, children) },
    )

    act(() => result.current.navigate(null))

    const params = new URLSearchParams(result.current.location.search)
    expect(params.get("task")).toBe("t1")
    expect(params.get("tab")).toBe("sessions")
    expect(params.has("session")).toBe(false)
  })
})

describe("pull request panel navigation", () => {
  it("replaces the request panel with a task or session and keeps list filters", () => {
    const current = new URLSearchParams("pr=p1&repo=r1&state=all")
    for (const target of [
      taskPanelFrom(paths.pullRequests(), current, "t1"),
      sessionPanelFrom(paths.pullRequests(), current, "s1"),
    ]) {
      const params = new URLSearchParams(target.search)
      expect(params.has("pr")).toBe(false)
      expect(params.get("repo")).toBe("r1")
      expect(params.get("state")).toBe("all")
    }
  })
})

describe("the host param", () => {
  it("writes ?host= beside a named host's panel param", () => {
    expect(paths.goal("g1", "box")).toBe("/goals?goal=g1&host=box")
    expect(
      new URLSearchParams(taskPanelFrom(OVER, new URLSearchParams(), "t1", "box").search).get(
        "host",
      ),
    ).toBe("box")
    expect(
      new URLSearchParams(sessionPanelFrom(OVER, new URLSearchParams(), "s1", "box").search).get(
        "host",
      ),
    ).toBe("box")
    expect(paths.pullRequest("p1", new URLSearchParams(), "box")).toBe(
      "/forge/pull-requests?host=box&pr=p1",
    )
  })

  it("leaves ?host= out for local, and drops the one a named host's panel left", () => {
    expect(paths.goal("g1", "local")).toBe("/goals?goal=g1")
    const to = taskPanelFrom(OVER, new URLSearchParams("goal=g1&host=box"), "t1", "local")
    expect(new URLSearchParams(to.search).has("host")).toBe(false)
  })

  it("resolves a link without ?host= to local", () => {
    expect(hostOf(new URLSearchParams("goal=g1"))).toBe("local")
    expect(hostOf(new URLSearchParams("goal=g1&host=box"))).toBe("box")
  })
})

describe("a pinned panel the sidebar carries", () => {
  const carried = (from: string, search: string, to: string) =>
    carriedPanelSearch(from, new URLSearchParams(search), to)

  it("takes the panel's own params and leaves the screen's behind", () => {
    expect(
      carried(OVER, "task=t1&tab=diff&session=s1&host=box&q=x&status=all", paths.hosts()),
    ).toBe("?task=t1&tab=diff&session=s1&host=box")
    expect(
      carried(paths.pullRequests(), "pr=p1&tab=sessions&session=s1&repo=r1", paths.skills()),
    ).toBe("?pr=p1&tab=sessions&session=s1")
    expect(carried(OVER, "session=s1&tab=activity&focus=terminal", paths.skills())).toBe(
      "?session=s1&tab=activity",
    )
    expect(carried(OVER, "q=x", paths.skills())).toBe("")
  })

  it("names a goal or task panel apart from the sessions screen's filters, both ways", () => {
    expect(carried(OVER, "goal=g1&tab=sessions&session=s1", paths.sessions())).toBe(
      "?panel_goal=g1&tab=sessions&session=s1",
    )
    expect(carried(OVER, "task=t1&goal=stray", paths.sessions())).toBe("?panel_task=t1")
    expect(carried(paths.sessions(), "panel_goal=g1&goal=g2&task=t2", paths.skills())).toBe(
      "?goal=g1",
    )
    expect(carried(paths.sessions(), "panel_task=t1&goal=g2", paths.sessions())).toBe(
      "?panel_task=t1",
    )
  })

  it("reads no panel from the sessions screen's filters", () => {
    expect(shownPanel(paths.sessions(), new URLSearchParams("goal=g1&task=t1"))).toBeNull()
  })

  it("gives way to a session picked from the list and to a pull request", () => {
    const current = new URLSearchParams("panel_goal=g1&goal=g2&tab=tasks")
    expect(sessionPanelFrom(paths.sessions(), current, "s1").search).toBe("?goal=g2&session=s1")
    expect(paths.pullRequest("p1", new URLSearchParams("panel_task=t1"))).toBe(
      "/forge/pull-requests?pr=p1",
    )
  })

  it("gives its history entry to a task opened from a goal panel on the sessions screen", () => {
    const from = (search: string) =>
      taskPanelFrom(paths.sessions(), new URLSearchParams(search), "t1")
    expect(from("panel_goal=g1").replace).toBe(true)
    expect(from("goal=g1&session=s1").replace).toBeUndefined()
  })
})
