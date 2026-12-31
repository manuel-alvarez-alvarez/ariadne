/**
 * Both sessions tables in real layout, in Chromium and WebKit (desktop-app,
 * "Shared look of the application tables"): in a narrow window the row menu stays at the right edge
 * and opens. The Sessions screen reads its next page at the end of a scroll.
 */

import { QueryClient, QueryClientProvider } from "@tanstack/react-query"
import { render, screen, within } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { MemoryRouter } from "react-router-dom"
import { expect, it } from "vitest"
import { userEvent as realInput } from "vitest/browser"

import { createQueryClient, qk, type SessionRowDto } from "@/api"
import { DetailPanels } from "@/components/detail-panels"
import { TooltipProvider } from "@/components/ui/tooltip"
import { dispatchDomainEvent } from "@/events/dispatch"
import { frames } from "@/test/browser-frames"
import { daemonFetch } from "@/test/browser-setup"
import { aSession, aSessionList, aSessionPage } from "@/test/fixtures"
import { aSnapshot } from "@/test/trajectory"
import { SessionsList } from "./sessions-list"
import { SessionsPage } from "./sessions-page"

const SESSION = aSession({ goal_id: null, task_id: null, status: "running" })

it.each([
  ["the Sessions screen", <SessionsPage key="screen" />],
  ["a panel", <SessionsList key="panel" host="local" filters={{}} onSelect={() => {}} />],
])("pins the row menu of %s while it scrolls sideways", async (_name, table) => {
  daemonFetch.mockImplementation(async (input) => {
    const url = input instanceof Request ? input.url : input
    return Response.json(new URL(url).pathname === "/v1/sessions" ? aSessionPage([SESSION]) : [])
  })
  const client = new QueryClient({ defaultOptions: { queries: { retry: false, gcTime: 0 } } })
  render(
    <QueryClientProvider client={client}>
      <TooltipProvider delay={0}>
        <MemoryRouter initialEntries={["/sessions"]}>
          <div className="bg-background" style={{ width: "320px" }}>
            {table}
          </div>
        </MemoryRouter>
      </TooltipProvider>
    </QueryClientProvider>,
  )
  const trigger = await screen.findByRole("button", { name: `Actions for ${SESSION.id}` })
  const scroller = screen.getByRole("table", { name: "Sessions" }).parentElement as HTMLElement
  const cell = trigger.closest("td") as HTMLElement
  expect(scroller.scrollWidth).toBeGreaterThan(scroller.clientWidth)

  for (const scrolled of [0, scroller.scrollWidth / 2, scroller.scrollWidth]) {
    scroller.scrollLeft = scrolled
    const edge = scroller.getBoundingClientRect().right
    expect(Math.abs(cell.getBoundingClientRect().right - edge)).toBeLessThan(1)
    const { left, top, width, height } = trigger.getBoundingClientRect()
    expect(trigger.contains(document.elementFromPoint(left + width / 2, top + height / 2))).toBe(
      true,
    )
  }

  await userEvent.setup({ delay: null }).click(trigger)
  expect(
    within(await screen.findByRole("menu"))
      .getAllByRole("menuitem")
      .map((item) => item.getAttribute("aria-label")),
  ).toEqual(["Open", "Copy session ID", "Open console", "Open web console", "Switch", "Kill"])
})

it("reads one more page each time the reader scrolls to the end of the Sessions screen", async () => {
  const sessions = Array.from({ length: 130 }, (_, index) => ({
    ...SESSION,
    id: `01JMANY${String(index).padStart(19, "0")}`,
    last_activity_at: new Date(Date.UTC(2026, 10, 10) - index * 60_000).toISOString(),
  }))
  const asked: (string | null)[] = []
  daemonFetch.mockImplementation(async (input) => {
    const url = new URL(input instanceof Request ? input.url : input)
    if (url.pathname !== "/v1/sessions") return Response.json([])
    asked.push(url.searchParams.get("cursor"))
    const start = Number(url.searchParams.get("cursor") ?? 0)
    const end = start + Number(url.searchParams.get("limit"))
    return Response.json(
      aSessionPage(sessions.slice(start, end), {
        total: sessions.length,
        next_cursor: end < sessions.length ? String(end) : null,
      }),
    )
  })
  const client = new QueryClient({ defaultOptions: { queries: { retry: false, gcTime: 0 } } })
  render(
    <QueryClientProvider client={client}>
      <TooltipProvider delay={0}>
        <MemoryRouter initialEntries={["/sessions"]}>
          <main style={{ height: "500px", overflowY: "auto" }}>
            <SessionsPage />
          </main>
        </MemoryRouter>
      </TooltipProvider>
    </QueryClientProvider>,
  )
  const main = screen.getByRole("main")
  const count = () => screen.queryByText(/ of 130 sessions$/)?.textContent

  await expect.poll(count).toBe("50 of 130 sessions")
  await frames(5)
  expect(asked).toEqual([null])

  main.scrollTop = main.scrollHeight / 3
  await frames(5)
  expect(asked).toEqual([null])

  main.scrollTop = main.scrollHeight
  await expect.poll(count).toBe("100 of 130 sessions")
  await frames(5)
  expect(asked).toEqual([null, "50"])

  main.scrollTop = main.scrollHeight
  await expect.poll(count).toBe("130 of 130 sessions")
  expect(asked).toEqual([null, "50", "100"])
})

it("mounts the rows near the window alone, and keeps the row that has the focus", async () => {
  const sessions = Array.from({ length: 600 }, (_, index) => ({
    ...SESSION,
    id: `01JMANY${String(index).padStart(19, "0")}`,
    title: `Session ${index}`,
    // The rows of the first draw are not the widest ones.
    model: index < 200 ? "a:b" : "claude-agent-acp:claude-opus-with-a-long-name",
    // Some rows are higher than others.
    attention_reason: index % 7 === 0 ? ("agent_error" as const) : null,
    last_activity_at: new Date(Date.UTC(2026, 10, 10) - index * 60_000).toISOString(),
  }))
  const pages = Array.from({ length: 12 }, (_, page) => sessions.slice(page * 50, page * 50 + 50))
  daemonFetch.mockImplementation(async () => Response.json([]))
  const client = createQueryClient()
  client.setQueryData(qk.sessions.pages("local", {}), aSessionList(600, ...pages))
  let mounted = 0
  const watch = new MutationObserver((changes) => {
    for (const { addedNodes } of changes)
      for (const node of addedNodes)
        if (node instanceof Element)
          mounted += node.matches("tr[data-table-row]")
            ? 1
            : node.querySelectorAll("tr[data-table-row]").length
  })
  watch.observe(document.body, { childList: true, subtree: true })
  render(
    <QueryClientProvider client={client}>
      <TooltipProvider delay={0}>
        <MemoryRouter initialEntries={["/sessions"]}>
          <main style={{ height: "500px", overflowY: "auto" }}>
            <SessionsPage />
          </main>
        </MemoryRouter>
      </TooltipProvider>
    </QueryClientProvider>,
  )
  const main = screen.getByRole("main")
  await screen.findByText("600 of 600 sessions")
  await frames()
  watch.disconnect()
  expect(mounted).toBeLessThan(120)
  const rows = () => [...main.querySelectorAll<HTMLElement>("tr[data-table-row]")]
  const names = () => rows().map((row) => Number(row.getAttribute("aria-label")?.split(" ")[1]))
  const first = rows()[0]
  if (!first) throw new Error("no row")
  first.focus()

  /** The sessions whose rows the reader sees: one after another, with no hole. */
  const seen = () => {
    const box = main.getBoundingClientRect()
    return rows()
      .filter((row) => {
        const { top, bottom } = row.getBoundingClientRect()
        return bottom > box.top && top < box.bottom
      })
      .map((row) => Number(row.getAttribute("aria-label")?.split(" ")[1]))
  }
  const columns = () =>
    [...main.querySelectorAll("th")].map((heading) => {
      const { left, width } = heading.getBoundingClientRect()
      return [Math.round(left), Math.round(width)]
    })
  const atFirst = columns()
  for (const place of [0.5, 1, 0.3, 0]) {
    main.scrollTop = main.scrollHeight * place
    await frames(5)
    const [from = -1, ...rest] = seen()
    expect(rest).toEqual(rest.map((_, index) => from + index + 1))
    expect(rest.length).toBeGreaterThan(4)
    expect(rows().length).toBeLessThan(70)
    expect(document.activeElement).toBe(first)
    expect(columns()).toEqual(atFirst)
  }
  expect(names()[0]).toBe(0)
  main.scrollTop = main.scrollHeight
  await frames(5)
  expect(names().at(-1)).toBe(599)
  expect(rows().at(-1)?.ariaRowIndex).toBe("601")
  expect(screen.getByRole("table", { name: "Sessions" }).ariaRowCount).toBe("601")
})

it("does the same work for an event with 1,000 and with 5,000 loaded sessions", async () => {
  daemonFetch.mockImplementation(async () => Response.json([]))
  const at = (minute: number) => new Date(Date.UTC(2026, 10, 10) + minute * 60_000).toISOString()
  let reads = 0
  const session = (index: number, minute: number): SessionRowDto => ({
    ...SESSION,
    id: `s${index}`,
    title: `Session ${index}`,
    last_activity_at: at(minute),
  })
  /** The same session, which counts how often the app looks at its id. */
  const counted = ({ id, ...row }: SessionRowDto) =>
    Object.defineProperty({ ...row, id }, "id", {
      enumerable: true,
      get: () => {
        reads += 1
        return id
      },
    })
  const firstRow = () => document.querySelector<HTMLElement>("tr[data-table-row]")
  const work = async (loaded: number) => {
    const rows = Array.from({ length: loaded }, (_, index) => counted(session(index, -index)))
    const pages = Array.from({ length: loaded / 50 }, (_, page) =>
      rows.slice(page * 50, page * 50 + 50),
    )
    const client = createQueryClient()
    const key = qk.sessions.pages("local", { status: "running" })
    client.setQueryData(key, aSessionList(10_000, ...pages))
    const { unmount } = render(
      <QueryClientProvider client={client}>
        <TooltipProvider delay={0}>
          <MemoryRouter initialEntries={["/sessions?status=running"]}>
            <main style={{ height: "500px", overflowY: "auto" }}>
              <SessionsPage />
            </main>
          </MemoryRouter>
        </TooltipProvider>
      </QueryClientProvider>,
    )
    await screen.findByText(`${loaded} of 10000 sessions`)
    const send = (row: SessionRowDto) =>
      dispatchDomainEvent(client, "local", { event: "session_updated", data: row })
    const topIs = (index: number) =>
      expect.poll(() => firstRow()?.getAttribute("aria-label")).toBe(`Session ${index}`)
    /** The reads of one event, until the table begins with the session `top`. */
    const cost = async (row: SessionRowDto, top: number) => {
      reads = 0
      send(row)
      await topIs(top)
      await frames()
      return reads
    }

    // The first event after a read goes through the list once.
    await cost(session(200, loaded + 1), 200)
    // The answer of another read, such as that of the goals, draws the page too.
    await expect.poll(() => client.isFetching()).toBe(0)
    await frames()

    const move = await cost(session(300, loaded + 2), 300)
    firstRow()?.focus()
    const leave = await cost({ ...session(300, loaded + 2), status: "exited" }, 200)
    unmount()
    return { move, leave }
  }

  const few = await work(1_000)
  const many = await work(5_000)
  expect(few.move).toBeGreaterThan(0)
  expect(few.leave).toBeGreaterThan(0)
  expect(many.move).toBeLessThan(few.move * 1.2)
  expect(many.leave).toBeLessThan(few.leave * 1.2)
})

/** The menu moves focus in an animation frame, which a busy WebKit can delay past the default second. */
const FOCUS = { timeout: 10_000 }

const ENDED = { ...SESSION, status: "exited" as const }
const SUCCESSOR = { ...SESSION, id: "01JSESSNEXT0000000000000S9" }

it.each([
  ["Open", "pointer", SESSION],
  ["Open", "keyboard", SESSION],
  ["Open web console", "pointer", SESSION],
  ["Resume", "pointer", ENDED],
  ["Switch", "pointer", SESSION],
] as const)(
  "returns focus to the row menu from a session panel opened by %s with the %s",
  async (item, input, session) => {
    daemonFetch.mockImplementation(async (input, init) => {
      const request = input instanceof Request ? input : new Request(input, init)
      const { pathname } = new URL(request.url)
      if (pathname === "/v1/sessions") return Response.json(aSessionPage([session]))
      if (pathname.endsWith("/trajectory")) return Response.json(aSnapshot([]))
      if (pathname.endsWith("/switch") || pathname.endsWith(SUCCESSOR.id))
        return Response.json(SUCCESSOR)
      if (pathname.endsWith("/resume") || pathname.endsWith(SESSION.id))
        return Response.json(SESSION)
      return Response.json([])
    })
    const client = new QueryClient({ defaultOptions: { queries: { retry: false, gcTime: 0 } } })
    render(
      <QueryClientProvider client={client}>
        <TooltipProvider delay={0}>
          <MemoryRouter initialEntries={["/sessions"]}>
            <SessionsPage />
            <DetailPanels />
          </MemoryRouter>
        </TooltipProvider>
      </QueryClientProvider>,
    )
    const user = userEvent.setup({ delay: null })
    const trigger = await screen.findByRole("button", { name: `Actions for ${session.id}` })
    if (input === "keyboard") {
      trigger.focus()
      await realInput.keyboard("{Enter}")
      const open = await screen.findByRole("menuitem", { name: item })
      await expect.poll(() => document.activeElement, FOCUS).toBe(open)
      await realInput.keyboard("{Enter}")
    } else {
      await user.click(trigger)
      const menuItem = await screen.findByRole("menuitem", { name: item })
      await expect.poll(() => menuItem.getAttribute("aria-disabled")).not.toBe("true")
      await user.click(menuItem)
    }
    if (item === "Switch") {
      const dialog = within(await screen.findByRole("dialog", { name: "Switch session" }))
      await user.click(dialog.getByRole("button", { name: "Switch" }))
    }

    const pane = () => document.querySelector('[data-slot="docked-pane"]')
    await expect.poll(() => pane()?.contains(document.activeElement), FOCUS).toBe(true)
    await user.click(await screen.findByRole("button", { name: /^Close/ }))
    await expect.poll(pane, FOCUS).toBeNull()
    await expect.poll(() => document.activeElement, FOCUS).toBe(trigger)
  },
)
