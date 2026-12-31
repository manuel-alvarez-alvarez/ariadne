// @vitest-environment jsdom

/**
 * A host's load and hold on screen (desktop-app, "Meters of the Load column"): the Hosts table's
 * Load column and Held pill, and the host picker's dot and summary line.
 * The values are the daemon's `HostDto.stats`, `pressure` and `held`, live
 * through `host_updated`.
 */

import { act, cleanup, screen, waitFor, within } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { afterEach, beforeEach, expect, it } from "vitest"
import type { HostDto } from "@/api"
import { HostPicker } from "@/components/host-picker"
import { dispatchDomainEvent } from "@/events/dispatch"
import { useSettingsStore } from "@/stores/settings"
import { renderScreen } from "@/test/harness"
import { hostRow } from "@/test/host-row"
import { BOX, forgetHosts, LOCAL, loadedBox, PRESSURE_OK, STATS, stubHosts } from "@/test/hosts"
import { HostsPage } from "./hosts-page"

const loaded = loadedBox
const OK = PRESSURE_OK

beforeEach(() => {
  localStorage.clear()
  useSettingsStore.setState({ hostFilter: "" })
})

afterEach(() => {
  cleanup()
  forgetHosts()
})

function stub(hosts: HostDto[]) {
  stubHosts({ local: { "/v1/host-setups": [] } }, hosts)
}

/** The Hosts table's row of one host. */
async function rowOf(name: string): Promise<HTMLElement> {
  const table = await screen.findByRole("table")
  await waitFor(() => expect(within(table).getAllByRole("row").length).toBeGreaterThan(2))
  return hostRow(name)
}

/** The three meters of a Load cell, as [metric, level]. */
function meters(row: HTMLElement): [string | null, string | null][] {
  return [...row.querySelectorAll("[data-meter]")].map((meter) => [
    meter.getAttribute("data-meter"),
    meter.getAttribute("data-level"),
  ])
}

it("shows CPU, Memory and Disk used as three labelled meters in the Load column", async () => {
  stub([LOCAL, loaded()])
  renderScreen(<HostsPage />)

  expect(await screen.findByRole("columnheader", { name: "Load" })).toBeTruthy()
  const row = await rowOf("box")
  expect(meters(row).map(([metric]) => metric)).toEqual(["CPU", "Memory", "Disk used"])
  const labels = [...row.querySelectorAll("[data-meter]")].map(
    (meter) => meter.previousElementSibling?.textContent,
  )
  expect(labels).toEqual(["CPU", "Mem", "Disk"])
  const fills = [...row.querySelectorAll("[data-meter] > span")].map(
    (fill) => (fill as HTMLElement).style.width,
  )
  // Disk used is 380 of 500 GiB.
  expect(fills).toEqual(["40%", "72%", "76%"])
})

it("colours each meter by its metric while ok, and amber at warn and red at hold", async () => {
  stub([
    LOCAL,
    loaded({ pressure: { ...OK, level: "hold", cpu: "ok", memory: "warn", disk: "hold" } }),
  ])
  renderScreen(<HostsPage />)

  const row = await rowOf("box")
  expect(meters(row)).toEqual([
    ["CPU", "ok"],
    ["Memory", "warn"],
    ["Disk used", "hold"],
  ])
  const fillClasses = [...row.querySelectorAll("[data-meter] > span")].map((fill) => fill.className)
  expect(fillClasses[0]).toContain("bg-status-active")
  expect(fillClasses[1]).toContain("bg-status-warn")
  expect(fillClasses[2]).toContain("bg-status-danger")
})

it("gives CPU, Memory and Disk used three different colours while each is ok", async () => {
  stub([LOCAL, loaded()])
  renderScreen(<HostsPage />)

  const row = await rowOf("box")
  const fillClasses = [...row.querySelectorAll("[data-meter] > span")].map((fill) => fill.className)
  expect(fillClasses[0]).toContain("bg-status-active")
  expect(fillClasses[1]).toContain("bg-status-review")
  expect(fillClasses[2]).toContain("bg-status-ready")
})

it("shows the values of a sample with at most one decimal and the full byte counts in a hover card", async () => {
  const user = userEvent.setup({ delay: null })
  const sample = {
    ...STATS,
    cpu_percent: 37.46123456789012,
    load_per_core: 0.3333333333333333,
    memory_used_percent: 72.34567890123456,
    memory_total_bytes: 17_179_869_184,
    memory_available_bytes: 4_748_906_897,
    swap_used_bytes: 2_147_483_649,
    disk_free_bytes: 128_849_018_881,
    disk_total_bytes: 499_963_174_912,
  }
  stub([LOCAL, loaded({ stats: sample })])
  renderScreen(<HostsPage />)

  const row = await rowOf("box")
  await user.hover(
    within(row).getByRole("button", { name: /^CPU 37% · Mem 72% · Disk 120 GB free$/ }),
  )

  const card = await screen.findByText("Load per core")
  const details = card.closest("dl") as HTMLElement
  const value = (name: string) => within(details).getByText(name).nextElementSibling?.textContent
  expect(value("CPU")).toBe("37.5%")
  expect(value("Load per core")).toBe("0.3 (8 cores)")
  expect(value("Memory used")).toBe("72.3% · 11.6 GB (12,430,962,287 B)")
  expect(value("Memory total")).toBe("16 GB (17,179,869,184 B)")
  expect(value("Swap used")).toBe("2 GB (2,147,483,649 B)")
  expect(value("Disk free")).toBe("120 GB (128,849,018,881 B)")
  expect(value("Disk total")).toBe("466 GB (499,963,174,912 B)")
  expect(value("Sampled")).toMatch(/2026|Nov/)
})

it("shows no meters and a muted No data for a host with null stats", async () => {
  stub([LOCAL, { ...BOX, stats: null, pressure: null }])
  renderScreen(<HostsPage />)

  const row = await rowOf("box")
  expect(meters(row)).toEqual([])
  const none = within(row).getByText("No data")
  expect(none.className).toContain("text-muted-foreground")
})

it("shows a red Held pill with the reason of a held host in its name and its hint, and none otherwise", async () => {
  stub([
    LOCAL,
    loaded({
      held: true,
      held_reason: "memory 92 %",
      pressure: { ...OK, level: "hold", memory: "hold" },
    }),
  ])
  renderScreen(<HostsPage />)

  const row = await rowOf("box")
  const pill = within(row).getByRole("group", { name: "Hold: Held, memory 92 %" })
  expect(pill.textContent).toBe("Held")
  expect(pill.className).toContain("bg-status-danger-soft")
  act(() => pill.focus())
  expect(await screen.findByText("Hold: Held, memory 92 %")).toBeTruthy()
  expect(within(await rowOf("local")).queryByText(/Held/)).toBeNull()
})

it("repaints the meters and the Held pill from host_updated, with no new read", async () => {
  stub([LOCAL, loaded()])
  const { queryClient } = renderScreen(<HostsPage />)
  const row = await rowOf("box")
  expect(meters(row)[1]).toEqual(["Memory", "ok"])
  expect(within(row).queryByText(/Held/)).toBeNull()

  act(() => {
    dispatchDomainEvent(queryClient, "local", {
      event: "host_updated",
      data: loaded({
        stats: { ...STATS, memory_used_percent: 92 },
        pressure: { ...OK, level: "hold", memory: "hold" },
        held: true,
        held_reason: "memory 92 %",
      }),
    })
  })

  await waitFor(() => expect(meters(row)[1]).toEqual(["Memory", "hold"]))
  expect(within(row).getByRole("group", { name: "Hold: Held, memory 92 %" })).toBeTruthy()
  expect((row.querySelectorAll("[data-meter] > span")[1] as HTMLElement).style.width).toBe("92%")
})

it("draws one pressure dot of the worst level and the summary line of each host in the host picker", async () => {
  const user = userEvent.setup({ delay: null })
  stub([
    LOCAL,
    loaded({ pressure: { ...OK, level: "warn", memory: "warn" } }),
    {
      ...BOX,
      name: "far",
      endpoint: "http://far.test:7676",
      stats: null,
      pressure: null,
    },
  ])
  renderScreen(<HostPicker />)

  await user.click(await screen.findByRole("button", { name: "Host" }))
  const options = await screen.findAllByRole("menuitemradio")
  const box = options.find((option) => option.textContent?.startsWith("box")) as HTMLElement
  expect(within(box).getAllByRole("img", { name: /^Load / })).toHaveLength(1)
  expect(within(box).getByRole("img", { name: "Load warning" }).className).toContain(
    "bg-status-warn",
  )
  expect(within(box).getByText("CPU 40% · Mem 72% · Disk 120 GB free")).toBeTruthy()

  const far = options.find((option) => option.textContent?.startsWith("far")) as HTMLElement
  expect(within(far).queryByRole("img", { name: /^Load / })).toBeNull()
  expect(within(far).queryByText(/CPU/)).toBeNull()
})

it("keeps a held host selectable in the host picker, with the note that new work waits", async () => {
  const user = userEvent.setup({ delay: null })
  stub([
    LOCAL,
    loaded({
      held: true,
      held_reason: "memory 92 %",
      pressure: { ...OK, level: "hold", memory: "hold" },
    }),
  ])
  renderScreen(<HostPicker />)

  await user.click(await screen.findByRole("button", { name: "Host" }))
  const box = (await screen.findAllByRole("menuitemradio")).find((option) =>
    option.textContent?.startsWith("box"),
  ) as HTMLElement
  expect(within(box).getByText("Held")).toBeTruthy()
  expect(within(box).getByText("New work waits: memory 92 %")).toBeTruthy()
  expect(within(box).getByRole("img", { name: "Load over limit" }).className).toContain(
    "bg-status-danger",
  )
  expect(box.getAttribute("aria-disabled")).not.toBe("true")
  await user.click(box)
  expect(useSettingsStore.getState().hostFilter).toBe("box")
})
