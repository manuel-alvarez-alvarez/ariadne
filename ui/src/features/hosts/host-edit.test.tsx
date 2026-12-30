// @vitest-environment jsdom

/**
 * Adding a host through "Add machine" and its "Connect to a daemon that
 * already runs" method, and editing and removing a host on the Hosts screen,
 * over the settings daemon's `POST`, `PATCH` and `DELETE /v1/hosts`.
 */

import { act, cleanup, fireEvent, screen, waitFor, within } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { afterEach, beforeEach, expect, it } from "vitest"
import type { HostDto } from "@/api"
import { Toaster } from "@/components/ui/sonner"
import { dispatchDomainEvent } from "@/events/dispatch"
import { HOST_COLORS } from "@/lib/host-colors"
import { useSettingsStore } from "@/stores/settings"
import { errorResponse, jsonResponse, renderScreen } from "@/test/harness"
import { BOX, forgetHosts, LOCAL, LOCAL_ORIGIN, stubHosts } from "@/test/hosts"
import { openRowMenu } from "@/test/row-menu"
import { HostsPage } from "./hosts-page"

const NEW_BOX = { ...BOX, name: "new-box", endpoint: "ssh://me@new-box", kind: "ssh" as const }
const SSH_BOX = { ...BOX, name: "far", endpoint: "ssh://me@far", remote: "/run/far.sock" }

beforeEach(() => {
  localStorage.clear()
  useSettingsStore.setState({ hostFilter: "" })
})

afterEach(() => {
  cleanup()
  forgetHosts()
})

function mount() {
  return renderScreen(
    <>
      <Toaster />
      <HostsPage />
    </>,
  )
}

/** `/v1/hosts`: the list on GET, and `onPost` for the POST. */
function hostsRoute(hosts: HostDto[], onPost: () => Response | Promise<Response>) {
  return (_url: URL, request: Request) =>
    request.method === "POST" ? (onPost() as Response) : jsonResponse(hosts)
}

function bodies(seen: { method: string; body: string }[], method: string): unknown[] {
  return seen.filter((one) => one.method === method).map((one) => JSON.parse(one.body))
}

function type(label: string, value: string) {
  fireEvent.change(screen.getByLabelText(label), { target: { value } })
}

/**
 * Opens "Add machine" at the connect method, and returns the dialog. These
 * steps come before the claim of each test, so they go by `fireEvent`.
 */
async function openConnect(): Promise<HTMLElement> {
  fireEvent.click(await screen.findByRole("button", { name: "Add machine" }))
  const dialog = await screen.findByRole("dialog")
  fireEvent.click(
    within(dialog).getByRole("radio", { name: "Connect to a daemon that already runs" }),
  )
  fireEvent.click(within(dialog).getByRole("button", { name: "Next" }))
  await within(dialog).findByLabelText("Address")
  return dialog
}

it("adds a host with name, address, colour and an Advanced remote socket, and shows its row through host_updated", async () => {
  const user = userEvent.setup({ delay: null })
  const hosts = [LOCAL, BOX]
  const seen = stubHosts(
    {
      local: {
        "/v1/host-setups": [],
        "/v1/hosts": hostsRoute(hosts, () => jsonResponse({ ...NEW_BOX, color: "pink" }, 201)),
      },
    },
    hosts,
  )
  const { queryClient } = mount()
  await waitFor(() => expect(screen.getAllByRole("row")).toHaveLength(3))

  const dialog = await openConnect()
  type("Name", "new-box")
  type("Address", "ssh://me@new-box")
  await user.click(within(dialog).getByText("Advanced"))
  type("Remote socket", "/run/new.sock")
  await user.click(within(dialog).getByRole("radio", { name: "Pink" }))
  fireEvent.click(within(dialog).getByRole("button", { name: "Icon Default" }))
  type("Search icons", "cloud")
  await user.click(await screen.findByRole("button", { name: "cloud" }))
  await user.click(within(dialog).getByRole("button", { name: "Add machine" }))

  await waitFor(() => expect(bodies(seen, "POST")).toHaveLength(1))
  expect(bodies(seen, "POST")[0]).toEqual({
    name: "new-box",
    endpoint: "ssh://me@new-box",
    remote: "/run/new.sock",
    color: "pink",
    icon: "cloud",
  })
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull())
  act(() => {
    dispatchDomainEvent(queryClient, "local", { event: "host_updated", data: NEW_BOX })
  })
  await waitFor(() => expect(screen.getAllByRole("row")).toHaveLength(4))
})

it("offers Default and the eight colours as swatches", async () => {
  stubHosts({ local: { "/v1/host-setups": [] } }, [LOCAL, BOX])
  mount()
  const dialog = await openConnect()
  const labels = within(dialog)
    .getAllByRole("radio")
    .map((radio) => radio.closest("label")?.textContent)
  expect(labels).toEqual(["Default", ...HOST_COLORS.map((color) => color.label)])
  expect(dialog.querySelectorAll("[data-host-color]")).toHaveLength(8)
})

it("sends only the changed fields of a named host, an emptied remote as null and Default as null", async () => {
  const user = userEvent.setup({ delay: null })
  const seen = stubHosts(
    {
      local: {
        "/v1/host-setups": [],
        "/v1/hosts/far": () => jsonResponse({ ...SSH_BOX, remote: null }),
      },
    },
    [LOCAL, { ...SSH_BOX, color: "teal" }],
  )
  mount()
  await user.click((await openRowMenu("far")).getByRole("menuitem", { name: "Edit" }))
  const dialog = await screen.findByRole("dialog")
  expect((screen.getByLabelText("Name") as HTMLInputElement).readOnly).toBe(true)

  // Nothing changed yet: the colour alone moves, to Default.
  await user.click(within(dialog).getByRole("radio", { name: "Default" }))
  await user.click(within(dialog).getByRole("button", { name: "Save changes" }))
  await waitFor(() => expect(bodies(seen, "PATCH")).toHaveLength(1))
  expect(bodies(seen, "PATCH")[0]).toEqual({ color: null })

  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull())
  await user.click((await openRowMenu("far")).getByRole("menuitem", { name: "Edit" }))
  const again = await screen.findByRole("dialog")
  type("Remote", "")
  type("Endpoint", "ssh://me@elsewhere")
  await user.click(within(again).getByRole("button", { name: "Save changes" }))
  await waitFor(() => expect(bodies(seen, "PATCH")).toHaveLength(2))
  expect(bodies(seen, "PATCH")[1]).toEqual({ endpoint: "ssh://me@elsewhere", remote: null })
})

it("edits the colour and clears the icon of local", async () => {
  const user = userEvent.setup({ delay: null })
  const seen = stubHosts(
    {
      local: {
        "/v1/host-setups": [],
        "/v1/hosts/local": () => jsonResponse({ ...LOCAL, color: "blue" }),
      },
    },
    [{ ...LOCAL, icon: "cloud" }, BOX],
  )
  mount()
  await user.click((await openRowMenu("local")).getByRole("menuitem", { name: "Edit" }))
  const dialog = await screen.findByRole("dialog")
  expect(screen.queryByLabelText("Name")).toBeNull()
  expect(screen.queryByLabelText("Endpoint")).toBeNull()
  expect(screen.queryByLabelText("Remote")).toBeNull()
  await user.click(within(dialog).getByRole("radio", { name: "Blue" }))
  fireEvent.click(within(dialog).getByRole("button", { name: "Icon cloud" }))
  await user.click(screen.getByRole("button", { name: "Use default icon" }))
  await user.click(within(dialog).getByRole("button", { name: "Save changes" }))
  await waitFor(() => expect(bodies(seen, "PATCH")).toEqual([{ color: "blue", icon: null }]))
  expect(seen.find((one) => one.method === "PATCH")?.url.pathname).toBe("/v1/hosts/local")
})

it("shows a refusal at the field it names, and any other in the dialog", async () => {
  const user = userEvent.setup({ delay: null })
  let answer = errorResponse(
    400,
    "bad_request",
    "hosts.x.endpoint must be ssh://[user@]host[:port]",
  )
  stubHosts({ local: { "/v1/host-setups": [], "/v1/hosts": hostsRoute([LOCAL], () => answer) } }, [
    LOCAL,
  ])
  mount()
  const dialog = await openConnect()
  type("Name", "x")
  type("Address", "nope")
  await user.click(within(dialog).getByRole("button", { name: "Add machine" }))
  const endpointField = screen.getByLabelText("Address")
  await waitFor(() => expect(endpointField.getAttribute("aria-invalid")).toBe("true"))
  expect(within(dialog).getByText(/must be ssh/)).toBeTruthy()

  answer = errorResponse(409, "conflict", "host name exists")
  await user.click(within(dialog).getByRole("button", { name: "Add machine" }))
  await waitFor(() =>
    expect(screen.getByLabelText("Name").getAttribute("aria-invalid")).toBe("true"),
  )
  expect(within(dialog).getByText(/host name exists/)).toBeTruthy()

  type("Name", "icon!")
  answer = errorResponse(
    400,
    "bad_request",
    "hosts.icon!: a host name has only letters, digits, - and _",
  )
  await user.click(within(dialog).getByRole("button", { name: "Add machine" }))
  expect(await within(dialog).findByText(/a host name has only letters/)).toBeTruthy()
  expect(screen.getByLabelText("Name").getAttribute("aria-invalid")).toBe("true")

  answer = errorResponse(409, "conflict", "the hosts file changed")
  await user.click(within(dialog).getByRole("button", { name: "Add machine" }))
  expect(await within(dialog).findByText(/the hosts file changed/)).toBeTruthy()
  expect(screen.getByLabelText("Name").getAttribute("aria-invalid")).toBeNull()

  answer = errorResponse(500, "internal", "the database is locked")
  await user.click(within(dialog).getByRole("button", { name: "Add machine" }))
  expect(await within(dialog).findByText(/the database is locked/)).toBeTruthy()
  expect(screen.getByLabelText("Name").getAttribute("aria-invalid")).toBeNull()
})

it("disables the submit button while its request runs", async () => {
  const user = userEvent.setup({ delay: null })
  const seen = stubHosts(
    {
      local: {
        "/v1/host-setups": [],
        "/v1/hosts": hostsRoute([LOCAL], () => new Promise<Response>(() => {})),
      },
    },
    [LOCAL],
  )
  mount()
  const dialog = await openConnect()
  type("Name", "x")
  type("Address", "http://x:1")
  const submit = within(dialog).getByRole("button", { name: "Add machine" }) as HTMLButtonElement
  await user.click(submit)
  await waitFor(() => expect(submit.disabled).toBe(true))
  expect(seen.filter((one) => one.method === "POST")).toHaveLength(1)
})

it("removes a named host after a confirmation that says the far daemon keeps running", async () => {
  const user = userEvent.setup({ delay: null })
  const seen = stubHosts(
    {
      local: { "/v1/host-setups": [], "/v1/hosts/box": () => new Response(null, { status: 204 }) },
    },
    [LOCAL, BOX],
  )
  const { queryClient } = mount()
  await waitFor(() => expect(screen.getAllByRole("row")).toHaveLength(3))
  const local = await openRowMenu("local")
  expect(local.queryByRole("menuitem", { name: "Remove" })).toBeNull()
  await user.keyboard("{Escape}")

  await user.click((await openRowMenu("box")).getByRole("menuitem", { name: "Remove" }))
  const dialog = await screen.findByRole("dialog")
  const title = within(dialog).getByRole("heading", { name: /^Remove box\s*\?$/ })
  expect(within(title).getByRole("img", { name: "box" }).textContent).toBe("")
  expect(within(dialog).getByText(/daemon on it keeps running/)).toBeTruthy()
  expect(seen.some((one) => one.method === "DELETE")).toBe(false)
  await user.click(within(dialog).getByRole("button", { name: "Remove host" }))

  await waitFor(() => expect(seen.filter((one) => one.method === "DELETE")).toHaveLength(1))
  expect(seen.find((one) => one.method === "DELETE")?.origin).toBe(LOCAL_ORIGIN)
  act(() => {
    dispatchDomainEvent(queryClient, "local", { event: "host_deleted", data: BOX })
  })
  await waitFor(() => expect(screen.getAllByRole("row")).toHaveLength(2))
  expect(screen.queryByRole("dialog")).toBeNull()
})

it("shows the error of a failed removal in a toast", async () => {
  const user = userEvent.setup({ delay: null })
  stubHosts(
    {
      local: {
        "/v1/host-setups": [],
        "/v1/hosts/box": () => errorResponse(404, "unknown_host", "unknown host"),
      },
    },
    [LOCAL, BOX],
  )
  mount()
  await user.click((await openRowMenu("box")).getByRole("menuitem", { name: "Remove" }))
  const dialog = await screen.findByRole("dialog")
  await user.click(within(dialog).getByRole("button", { name: "Remove host" }))
  expect(await screen.findByText("Could not remove box")).toBeTruthy()
})

it("sends color null when a new host keeps the Default colour", async () => {
  const user = userEvent.setup({ delay: null })
  const seen = stubHosts(
    {
      local: {
        "/v1/host-setups": [],
        "/v1/hosts": hostsRoute([LOCAL], () => jsonResponse(NEW_BOX, 201)),
      },
    },
    [LOCAL],
  )
  mount()
  const dialog = await openConnect()
  type("Name", "new-box")
  type("Address", "ssh://me@new-box")
  await user.click(within(dialog).getByRole("button", { name: "Add machine" }))
  await waitFor(() => expect(bodies(seen, "POST")).toHaveLength(1))
  expect(bodies(seen, "POST")[0]).toEqual({
    name: "new-box",
    endpoint: "ssh://me@new-box",
    color: null,
    icon: null,
  })
})
