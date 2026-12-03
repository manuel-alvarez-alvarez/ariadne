// @vitest-environment jsdom
import { fireEvent, screen, waitFor } from "@testing-library/react"
import { afterEach, expect, it } from "vitest"
import { renderScreen } from "@/test/harness"
import { forgetHosts, stubHosts } from "@/test/hosts"
import type { AttentionItem } from "./attention"
import { attentionTarget, recoveryHeadline } from "./attention"
import { AttentionBlock } from "./attention-block"

afterEach(() => forgetHosts())

it.each([false, true])(
  "keeps a watchdog row readable and dismissible without an Open action (expanded=%s)",
  async (expanded) => {
    const seen = stubHosts({ local: { "/v1/attention/watchdog%3Aincident/dismiss": {} } })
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
    expect(recoveryHeadline(item.recovery)).toBe("Watchdog needs attention")
    renderScreen(
      <ul>
        <AttentionBlock item={item} expanded={expanded} />
      </ul>,
    )
    expect(screen.getByText("Forge fetch failed")).not.toBeNull()
    expect(screen.getByText("Read the incident with the CLI.")).not.toBeNull()
    expect(screen.queryAllByRole("link")).toHaveLength(0)
    expect(screen.getAllByRole("button")).toHaveLength(1)
    expect(attentionTarget(item, new URLSearchParams(), "/goals").canOpen).toBe(false)
    fireEvent.click(screen.getByRole("button", { name: "Dismiss" }))
    await waitFor(() =>
      expect(
        seen.some(
          (request) =>
            request.method === "POST" &&
            decodeURIComponent(request.url.pathname) === "/v1/attention/watchdog:incident/dismiss",
        ),
      ).toBe(true),
    )
  },
)
