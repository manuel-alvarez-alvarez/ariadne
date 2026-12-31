/** The design of a facts block in real layout: its columns follow its own box, not the window. */

import { QueryClientProvider } from "@tanstack/react-query"
import { render, screen } from "@testing-library/react"
import { MemoryRouter } from "react-router-dom"
import { beforeEach, expect, it } from "vitest"
import { page } from "vitest/browser"

import { createQueryClient, qk } from "@/api"
import { DetailPanels } from "@/components/detail-panels"
import { Fact, FactList } from "@/components/fact-list"
import { TooltipProvider } from "@/components/ui/tooltip"
import { useSettingsStore } from "@/stores/settings"
import { frames } from "@/test/browser-frames"
import { daemonFetch } from "@/test/browser-setup"
import { stubEventSource } from "@/test/event-source"
import { aGoal, aSessionPage, aTask, aTaskPage } from "@/test/fixtures"

const task = aTask({
  id: "t1",
  goal_id: "g1",
  worktree_path: `/home/me/.ariadne/worktrees/${"a-long-folder-name/".repeat(8)}`,
  merge_commit: "0123456789abcdef0123456789abcdef01234567",
  pr_url: "https://github.com/acme/widgets/pull/42",
})

beforeEach(() => {
  localStorage.clear()
  stubEventSource()
  daemonFetch.mockImplementation(async (input) => {
    const { pathname } = new URL(input instanceof Request ? input.url : String(input))
    const answers: Record<string, unknown> = {
      "/v1/goals/g1": aGoal({ id: "g1" }),
      "/v1/tasks/t1": task,
      "/v1/tasks": aTaskPage([]),
      "/v1/sessions": aSessionPage([]),
    }
    return Response.json(answers[pathname] ?? [])
  })
})

const columns = (list: Element) => getComputedStyle(list).gridTemplateColumns.split(" ").length

it.each(
  [
    [300, 1],
    [352, 2],
    [480, 2],
    [544, 3],
    [800, 4],
  ].flatMap(([width, count]) => [500, 1600].map((viewport) => ({ width, count, viewport }))),
)(
  "draws $count columns in a box of $width px in a window of $viewport px",
  async ({ width, count, viewport }) => {
    await page.viewport(viewport as number, 720)
    render(
      <div style={{ width }}>
        <FactList>
          <Fact label="One">1</Fact>
          <Fact label="Two" wide>
            2
          </Fact>
        </FactList>
      </div>,
    )
    const list = document.querySelector("dl") as HTMLElement

    expect(columns(list)).toBe(count)
    // A wide fact takes the full width, and adds no column of its own.
    const wide = screen.getByText("Two").parentElement as HTMLElement
    expect(wide.getBoundingClientRect().width).toBeCloseTo(width as number, 0)
    // The one look: small text, the label above the value, and no frame.
    const label = screen.getByText("One")
    const value = screen.getByText("1")
    expect(getComputedStyle(label).fontSize).toBe("12px")
    expect(getComputedStyle(value).fontSize).toBe("12px")
    expect(label.getBoundingClientRect().bottom).toBeLessThanOrEqual(
      value.getBoundingClientRect().top,
    )
    expect(getComputedStyle(list).borderTopWidth).toBe("0px")
    expect(getComputedStyle(list).paddingLeft).toBe("0px")
  },
)

it("gives a text of over 40 characters the full width, and a text of 40 one column", () => {
  render(
    <div style={{ width: 544 }}>
      <FactList>
        <Fact label="Short" text={"a".repeat(40)}>
          short
        </Fact>
        <Fact label="Long" text={"a".repeat(41)}>
          long
        </Fact>
      </FactList>
    </div>,
  )
  const width = (text: string) =>
    (screen.getByText(text).parentElement as HTMLElement).getBoundingClientRect().width

  expect(width("Short")).toBeLessThan(200)
  expect(width("Long")).toBeCloseTo(544, 0)
})

it.each([
  [384, 2],
  [576, 3],
  [900, 4],
])(
  "draws the facts of a pane of %s px in %s columns, with no fact cut or past the pane",
  async (width, count) => {
    await page.viewport(1600, 720)
    useSettingsStore.setState({ panelWidth: width })
    const queryClient = createQueryClient()
    queryClient.setQueryData(qk.tasks.detail("local", "t1"), task)
    render(
      <QueryClientProvider client={queryClient}>
        <TooltipProvider>
          <MemoryRouter initialEntries={["/goals?task=t1"]}>
            <DetailPanels />
          </MemoryRouter>
        </TooltipProvider>
      </QueryClientProvider>,
    )
    await screen.findByText("Merge commit")
    await frames()
    const list = screen.getByText("Merge commit").closest("dl") as HTMLElement

    expect(columns(list)).toBe(count)
    const right = list.getBoundingClientRect().right
    for (const value of list.querySelectorAll("dd")) {
      expect(value.getBoundingClientRect().right).toBeLessThanOrEqual(right + 1)
      expect(value.scrollWidth).toBeLessThanOrEqual(value.clientWidth + 1)
    }
  },
)
