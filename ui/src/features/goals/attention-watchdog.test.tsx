// @vitest-environment jsdom
import { screen } from "@testing-library/react"
import { afterEach, expect, it } from "vitest"
import { renderScreen } from "@/test/harness"
import { forgetHosts, stubHosts } from "@/test/hosts"
import type { AttentionItem } from "./attention"
import { attentionTarget, recoveryHeadline } from "./attention"
import { AttentionBlock } from "./attention-block"

afterEach(() => forgetHosts())

it("shows a watchdog incident with a safe target before its page exists", () => {
  stubHosts({ local: {} })
  const item = {
    host: "local",
    id: "watchdog:incident",
    goalId: "",
    goal: undefined,
    at: "2026-01-01T00:00:00Z",
    taskId: null,
    task: undefined,
    taskReason: null,
    session: undefined,
    sessionReason: null,
    recovery: {
      id: "watchdog:incident",
      occurrence: "incident",
      producer: "watchdog",
      reason: "unknown",
      summary: "Forge fetch failed",
      required_action: "Read the incident with the CLI.",
      since: "2026-01-01T00:00:00Z",
      affected: [],
      target: { kind: "watchdog", incident_id: "incident" },
    },
  } satisfies AttentionItem
  expect(attentionTarget(item, new URLSearchParams("host=build"), "/goals")).toEqual({
    pathname: "/goals",
    search: "?host=build",
  })
  expect(recoveryHeadline(item.recovery)).toBe("Watchdog needs attention")
  renderScreen(
    <ul>
      <AttentionBlock item={item} expanded />
    </ul>,
  )
  expect(screen.getByText("Forge fetch failed")).not.toBeNull()
  expect(screen.getByRole("button", { name: "Watchdog incident" })).not.toBeNull()
  expect(screen.getByRole("button", { name: "Dismiss" })).not.toBeNull()
})
