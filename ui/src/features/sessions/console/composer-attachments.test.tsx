// @vitest-environment jsdom

/**
 * What goes with a message: the `@` completion of paths, the pasted, dropped
 * and chosen images, what a refusal keeps, and what the transcript shows.
 */

import { act, cleanup, fireEvent, screen, waitFor, within } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { beforeEach, expect, it } from "vitest"

import type { TrajectorySnapshotDto } from "@/api"
import { latestSource, stubEventSource } from "@/test/event-source"
import { daemonFetch, errorResponse, jsonResponse, renderScreen } from "@/test/harness"
import { aSnapshot, aTurn } from "@/test/trajectory"

import { TrajectoryConsole } from "../trajectory/trajectory-console"
import { consoleViewKey, updateViewState } from "./console-view-state"

const SESSION_ID = "01JSESS0000000000000000009"
const posts: unknown[] = []
const queries: string[] = []
let refusal: Response | undefined
/** What holds the next answer of the input route back. */
let held: Promise<void> | undefined
/** What holds the answers of the files route back. */
let heldFiles: Promise<void> | undefined

beforeEach(() => {
  updateViewState(consoleViewKey("local", "http://127.0.0.1:7676", SESSION_ID), {
    draft: "",
    attachments: [],
    refusal: null,
    failed: [],
  })
  posts.length = 0
  queries.length = 0
  refusal = undefined
  held = undefined
  heldFiles = undefined
  stubEventSource()
  daemonFetch.mockImplementation(async (input: Request | string | URL, init?: RequestInit) => {
    const request = input instanceof Request ? input : new Request(input, init)
    const url = new URL(request.url)
    if (url.pathname.endsWith("/console/files")) {
      const query = url.searchParams.get("query") ?? ""
      queries.push(query)
      await heldFiles
      const paths = ["src/", "src/main.rs"].filter((path) => path.includes(query))
      return jsonResponse({ paths })
    }
    if (url.pathname.endsWith("/console/input")) {
      posts.push(JSON.parse(await request.text()))
      await held
      return refusal ?? new Response(null, { status: 204 })
    }
    return jsonResponse([])
  })
})

function mount(image = true, snapshot: TrajectorySnapshotDto = aSnapshot([])) {
  snapshot.session.prompt_capabilities = { image, embedded_context: true }
  renderScreen(<TrajectoryConsole host="local" sessionId={SESSION_ID} status="idle" />)
  const source = latestSource()
  act(() => {
    source.succeed()
    source.emit("snapshot", snapshot)
  })
}

const input = () =>
  screen.getByRole("textbox", { name: "Message the agent" }) as HTMLTextAreaElement
const sendButton = () => screen.getByRole("button", { name: "Send" }) as HTMLButtonElement
const attached = () =>
  within(screen.getByRole("list", { name: "Attachments" }))
    .getAllByRole("listitem")
    .map((item) => item.textContent)
const png = (name = "shot.png") => new File(["png-bytes"], name, { type: "image/png" })
const PNG = { type: "image", mime_type: "image/png", data: btoa("png-bytes") }

function type(text: string) {
  fireEvent.change(input(), { target: { value: text, selectionStart: text.length } })
}

function paste(files: File[], text = "") {
  return fireEvent.paste(input(), { clipboardData: { files, getData: () => text } })
}

it("completes an @ word to a path of the working directory and attaches it", async () => {
  mount()
  type("read @main")

  const list = await screen.findByRole("listbox", { name: "Files" })
  await within(list).findByRole("option", { name: "src/main.rs" })
  expect(queries.at(-1)).toBe("main")
  fireEvent.keyDown(input(), { key: "Enter" })

  expect(posts).toEqual([])
  expect(input().value).toBe("read @src/main.rs ")
  expect(attached()).toEqual(["src/main.rs"])
  expect(screen.queryByRole("listbox", { name: "Files" })).toBeNull()

  fireEvent.keyDown(input(), { key: "Enter" })
  await waitFor(() =>
    expect(posts).toEqual([
      { text: "read @src/main.rs ", attachments: [{ type: "file", path: "src/main.rs" }] },
    ]),
  )
  expect(input().value).toBe("")
  expect(screen.queryByRole("list", { name: "Attachments" })).toBeNull()
})

it("completes a path on a click, and says where no file matches", async () => {
  mount()
  type("@")
  fireEvent.click(await screen.findByRole("option", { name: "src/" }))
  expect(input().value).toBe("@src/ ")
  expect(attached()).toEqual(["src/"])

  type("@nothing")
  await screen.findByText("no matching file")
})

it("attaches a pasted image, and sends it without text", async () => {
  mount()
  expect(sendButton().disabled).toBe(true)

  expect(paste([png()])).toBe(false)

  await waitFor(() => expect(attached()).toEqual(["shot.png"]))
  await userEvent.setup({ delay: null }).click(sendButton())
  await waitFor(() => expect(posts).toEqual([{ text: "", attachments: [PNG] }]))
})

it("lets the text beside a pasted image paste", async () => {
  mount()

  expect(paste([png()], "cells")).toBe(true)

  await waitFor(() => expect(attached()).toEqual(["shot.png"]))
})

it("attaches a dropped image, and says why it takes no other file", async () => {
  mount()
  const notes = new File(["a"], "notes.txt", { type: "text/plain" })
  type("look")

  fireEvent.drop(input(), { dataTransfer: { files: [png(), notes], types: ["Files"] } })

  await waitFor(() => expect(attached()).toEqual(["shot.png"]))
  screen.getByText("Only images attach here. Type @ to attach a file.")
  expect(input().value).toBe("look")
})

it("attaches the images chosen in the file dialog, and removes one", async () => {
  const user = userEvent.setup({ delay: null })
  mount()

  await user.upload(screen.getByLabelText("Image files"), [png("one.png"), png("two.png")])
  await waitFor(() => expect(attached()).toEqual(["one.png", "two.png"]))

  await user.click(screen.getByRole("button", { name: "Remove one.png" }))

  expect(attached()).toEqual(["two.png"])
})

it("disables the image control with a reason where the agent takes no image", () => {
  mount(false)

  const button = screen.getByRole("button", { name: "Attach image" }) as HTMLButtonElement
  expect(button.disabled).toBe(true)
  expect(button.parentElement?.title).toBe("This agent takes no images.")
  paste([png()])

  expect(screen.getByRole("alert").textContent).toBe("This agent takes no images.")
  expect(screen.queryByRole("list", { name: "Attachments" })).toBeNull()
})

it("keeps the draft and its attachments when the input is refused, and shows the reason", async () => {
  refusal = errorResponse(400, "invalid_request", "the image is over 1 MiB")
  mount()
  type("look")
  paste([png()])
  await waitFor(() => expect(attached()).toEqual(["shot.png"]))

  fireEvent.keyDown(input(), { key: "Enter" })

  await waitFor(() =>
    expect(screen.getByRole("alert").textContent).toContain("the image is over 1 MiB"),
  )
  expect(input().value).toBe("look")
  expect(attached()).toEqual(["shot.png"])
})

it("shows the attachments of a sent message in the transcript", () => {
  const turn = aTurn()
  turn.prompt = {
    ...(turn.prompt as NonNullable<typeof turn.prompt>),
    source: "console",
    content: [
      { type: "text", text: "look" },
      { type: "image", blob: "/v1/blob/1", mime_type: "image/png" },
      { type: "resource_link", uri: "file:///work/src/", name: "src/" },
    ],
  }
  mount(true, aSnapshot([turn]))

  const message = screen.getByRole("region", { name: "User message" })
  within(message).getByRole("img", { name: "Image" })
  expect(message.querySelector('[data-content-row="Resource link"]')?.textContent).toContain("src/")
})

it("picks no path of an older query while the new one is read", async () => {
  mount()
  type("@s")
  await screen.findByRole("option", { name: "src/main.rs" })

  heldFiles = new Promise(() => {})
  type("@zzz")
  await waitFor(() => expect(queries.at(-1)).toBe("zzz"))
  fireEvent.keyDown(input(), { key: "Enter" })

  expect(input().value).toBe("@zzz")
  expect(screen.queryByRole("list", { name: "Attachments" })).toBeNull()
  expect(posts).toEqual([])
})

it("says why a chosen file that is no image is refused", async () => {
  mount()
  const notes = new File(["a"], "notes.txt", { type: "text/plain" })

  await userEvent
    .setup({ delay: null, applyAccept: false })
    .upload(screen.getByLabelText("Image files"), [notes])

  expect(screen.getByRole("alert").textContent).toBe(
    "Only images attach here. Type @ to attach a file.",
  )
  expect(screen.queryByRole("list", { name: "Attachments" })).toBeNull()
})

it("keeps the attachments of the draft when the console is mounted again", async () => {
  mount()
  type("look")
  paste([png()])
  await waitFor(() => expect(attached()).toEqual(["shot.png"]))

  cleanup()
  mount()

  expect(input().value).toBe("look")
  expect(attached()).toEqual(["shot.png"])
})

it("puts a refused message in front of the newer draft, with each path once", async () => {
  let answer = () => {}
  held = new Promise((resolve) => {
    answer = resolve
  })
  refusal = errorResponse(409, "session_not_live", "not live")
  mount()
  const pickMain = async (text: string) => {
    type(text)
    fireEvent.click(await screen.findByRole("option", { name: "src/main.rs" }))
  }
  await pickMain("first @main")
  fireEvent.keyDown(input(), { key: "Enter" })
  await pickMain("second @main")
  paste([png("newer.png")])
  await waitFor(() => expect(attached()).toEqual(["src/main.rs", "newer.png"]))

  act(() => answer())

  await screen.findByRole("alert")
  expect(input().value).toBe("first @src/main.rs \nsecond @src/main.rs ")
  expect(attached()).toEqual(["src/main.rs", "newer.png"])
})

it("names a queued message of attachments alone", () => {
  const snapshot = aSnapshot([aTurn({ state: "running", ended_at: null })])
  snapshot.session.queued = [{ id: "01JQUEUED0000000000000000", text: "" }]
  mount(true, snapshot)

  screen.getByRole("listitem", { name: "Queued message: (attachments only)" })
})
