import { beforeEach, describe, expect, it, vi } from "vitest"

import {
  copyText,
  goalMenuEntries,
  openConsole,
  sessionMenuEntries,
  taskMenuEntries,
} from "./clipboard"

const native = vi.hoisted(() => ({ tauri: false, invoke: vi.fn() }))
vi.mock("@tauri-apps/api/core", () => ({ isTauri: () => native.tauri, invoke: native.invoke }))
const toasts = vi.hoisted(() => ({ success: vi.fn(), error: vi.fn() }))
vi.mock("sonner", () => ({ toast: toasts }))

beforeEach(() => {
  native.tauri = false
  native.invoke.mockReset()
  toasts.success.mockReset()
  toasts.error.mockReset()
})

/**
 * The tests run in node, where neither API exists, so both routes are stubbed:
 * what matters is which one is taken, and that a refusal of the first is not
 * the end of it — that is the whole point of the fallback in the Tauri webview.
 */

interface Stubs {
  writeText?: (text: string) => Promise<void>
  execCommand?: () => boolean
}

function stub({ writeText, execCommand }: Stubs) {
  const textarea = { value: "", setAttribute: vi.fn(), style: {}, select: vi.fn(), remove: vi.fn() }
  vi.stubGlobal("navigator", writeText ? { clipboard: { writeText } } : {})
  vi.stubGlobal("document", {
    createElement: () => textarea,
    body: { append: vi.fn() },
    execCommand: execCommand ?? (() => false),
  })
  return textarea
}

describe("copyText", () => {
  it("uses the clipboard API when it is there", async () => {
    const writeText = vi.fn().mockResolvedValue(undefined)
    const textarea = stub({ writeText })

    await expect(copyText("01ARZ3NDEK")).resolves.toBe(true)
    expect(writeText).toHaveBeenCalledWith("01ARZ3NDEK")
    expect(textarea.select).not.toHaveBeenCalled()
  })

  it("falls back to a textarea when the clipboard API is missing", async () => {
    const textarea = stub({ execCommand: () => true })

    await expect(copyText("01ARZ3NDEK")).resolves.toBe(true)
    expect(textarea.value).toBe("01ARZ3NDEK")
    expect(textarea.select).toHaveBeenCalled()
    expect(textarea.remove).toHaveBeenCalled()
  })

  it("falls back to a textarea when the clipboard API rejects", async () => {
    const writeText = vi.fn().mockRejectedValue(new Error("NotAllowedError"))
    const textarea = stub({ writeText, execCommand: () => true })

    await expect(copyText("01ARZ3NDEK")).resolves.toBe(true)
    expect(textarea.select).toHaveBeenCalled()
  })

  it("reports failure when neither route works", async () => {
    const textarea = stub({ execCommand: () => false })

    await expect(copyText("01ARZ3NDEK")).resolves.toBe(false)
    expect(textarea.remove).toHaveBeenCalled()
  })
})

/**
 * What each menu offers, in order, and what a pick does. The ids are the
 * 26-character ULID in full — the menu is reached from a display that may have
 * shortened it.
 */

const ID = "01ARZ3NDEKTSV4RRFFQ69G5FAV"
const WEB = { open: vi.fn() }

describe("the id menus", () => {
  it("offers the goal's id and both consoles", () => {
    expect(goalMenuEntries(ID, "local", WEB).map((e) => e.label)).toEqual([
      "Copy goal ID",
      "Open console",
      "Open web console",
    ])
  })

  it("offers the task's id, both consoles and the diff command, and no logs command", () => {
    expect(taskMenuEntries(ID, "local", WEB).map((e) => e.label)).toEqual([
      "Copy task ID",
      "Open console",
      "Open web console",
      "Copy diff command",
    ])
  })

  it("offers the session's id and both consoles", () => {
    expect(sessionMenuEntries(ID, "local", WEB).map((e) => e.label)).toEqual([
      "Copy session ID",
      "Open console",
      "Open web console",
    ])
  })

  it("disables the web console where there is no session to open", () => {
    const entry = goalMenuEntries(ID).find((e) => e.label === "Open web console")
    expect(entry?.disabled).toBe(true)
    expect(
      goalMenuEntries(ID, "local", WEB).find((e) => e.label === "Open web console")?.disabled,
    ).toBe(false)
  })

  it("runs the web console of the entry", async () => {
    const open = vi.fn()
    const entry = sessionMenuEntries(ID, "local", { open }).find(
      (e) => e.label === "Open web console",
    )
    await entry?.run()
    expect(open).toHaveBeenCalledOnce()
  })

  it("copies the full diff command, aimed at the host", async () => {
    const writeText = vi.fn().mockResolvedValue(undefined)
    stub({ writeText })
    const entry = taskMenuEntries(ID, "box").find((e) => e.label === "Copy diff command")
    await entry?.run()
    expect(writeText).toHaveBeenCalledWith(`ariadne task diff ${ID} --host box`)
  })
})

describe("openConsole", () => {
  it("asks the desktop app to open the console, with a null host for local", async () => {
    native.tauri = true
    await openConsole(ID)
    expect(native.invoke).toHaveBeenCalledWith("open_console", { id: ID, host: null })
  })

  it("names the host of a named host", async () => {
    native.tauri = true
    await openConsole(ID, "box")
    expect(native.invoke).toHaveBeenCalledWith("open_console", { id: ID, host: "box" })
  })

  it("shows the error of the desktop app in a toast", async () => {
    native.tauri = true
    native.invoke.mockRejectedValue("no terminal found")
    await openConsole(ID)
    expect(toasts.error).toHaveBeenCalledWith("no terminal found")
  })

  it("copies the attach command in a browser and says where to paste it", async () => {
    const writeText = vi.fn().mockResolvedValue(undefined)
    stub({ writeText })
    await openConsole(ID, "box")
    expect(native.invoke).not.toHaveBeenCalled()
    expect(writeText).toHaveBeenCalledWith(`ariadne attach ${ID} --host box`)
    expect(toasts.success).toHaveBeenCalledWith(
      expect.any(String),
      expect.objectContaining({ description: expect.stringContaining("Paste it in a terminal") }),
    )
  })
})
