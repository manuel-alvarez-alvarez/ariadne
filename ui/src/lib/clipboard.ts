/**
 * What there is to copy about a goal, a task or a session, and how it gets on
 * the clipboard.
 *
 * An id is almost never wanted for its own sake: it is on its way into a
 * terminal, as the argument of one of a handful of `ariadne` commands. Those
 * command lines are spelled out here, once, so that the goal panel, the task
 * panel and both places a session id shows up offer the same entries — and so
 * that a change to the CLI's surface is a change to one file. Only commands
 * that take *this* id are listed; `ariadne attach` is the one that takes all
 * three kinds, which is why the console actions appear in every list.
 *
 * Getting the text there has two routes. `navigator.clipboard` is the modern
 * one and the only one worth using in a browser tab, but it exists solely in a
 * secure context: the daemon is often reached over plain http on a LAN address,
 * and inside the Tauri webview the API is either missing or rejects outright. A
 * hidden textarea driven by the deprecated `execCommand("copy")` stands behind
 * it — it is what every webview still honours, as long as it runs inside the
 * click that asked for it, which is why nothing is awaited before the fallback.
 */

/** True when the text made it to the clipboard, by either route. */
export async function copyText(text: string): Promise<boolean> {
  if (typeof navigator !== "undefined" && navigator.clipboard) {
    try {
      await navigator.clipboard.writeText(text)
      return true
    } catch {
      // Denied, or no secure context. The textarea below is the second chance.
    }
  }
  return copyViaTextarea(text)
}

function copyViaTextarea(text: string): boolean {
  if (typeof document === "undefined") return false

  const textarea = document.createElement("textarea")
  textarea.value = text
  // `execCommand` copies the document's selection, so the node has to be in
  // the page and selectable — but invisible, and fixed so selecting it cannot
  // scroll whatever the user was looking at.
  textarea.setAttribute("readonly", "")
  textarea.setAttribute("aria-hidden", "true")
  textarea.style.position = "fixed"
  textarea.style.top = "0"
  textarea.style.left = "0"
  textarea.style.opacity = "0"
  document.body.append(textarea)

  try {
    textarea.select()
    return document.execCommand("copy")
  } catch {
    return false
  } finally {
    textarea.remove()
  }
}

import { invoke, isTauri } from "@tauri-apps/api/core"
import { toast } from "sonner"

import { LOCAL_HOST } from "@/api/client"

/**
 * One line of an id menu: what it says, and what it does. Most copy something;
 * the console ones open a terminal, so the menu runs an action and not only a
 * piece of text.
 */
export type MenuEntry = {
  /** What the menu item reads, imperatively: "Copy session ID". */
  label: string
  /** What a pick does. */
  run: () => void | Promise<void>
  /** Greyed out, for an action with nothing to act on. */
  disabled?: boolean
}

/**
 * The toast quotes the text: it is the only thing left that can say what
 * landed. The command palette and the menus share this one gesture.
 */
export async function copyToast(text: string) {
  const ok = await copyText(text)
  if (ok) toast.success("Copied", { description: text })
  else toast.error("Could not copy", { description: text })
}

/** A menu entry that puts `text` on the clipboard. */
export function copyEntry(label: string, text: string): MenuEntry {
  return { label, run: () => copyToast(text) }
}

/**
 * `ariadne attach <id>` — the one command that takes a goal, a task or a
 * session id. The desktop app runs it in a terminal; a browser tab cannot, so
 * it hands the line over.
 */
export function attachCommand(id: string, host: string = LOCAL_HOST): string {
  return withHost(`ariadne attach ${id}`, host)
}

/**
 * "Open console": the desktop app's `open_console` command opens a terminal
 * on `ariadne attach <id>`, and shows its error, if it has one, in a toast. A
 * browser tab has no terminal to open, so the line is copied and the toast says
 * where to paste it.
 */
export async function openConsole(id: string, host: string = LOCAL_HOST): Promise<void> {
  if (isTauri()) {
    try {
      await invoke("open_console", { id, host: host === LOCAL_HOST ? null : host })
    } catch (error) {
      toast.error(error instanceof Error ? error.message : String(error))
    }
    return
  }
  const command = attachCommand(id, host)
  const ok = await copyText(command)
  if (ok)
    toast.success("Copied the attach command", {
      description: `Paste it in a terminal: ${command}`,
    })
  else toast.error("Could not copy", { description: `Paste it in a terminal: ${command}` })
}

/** The command line, aimed at a named host with the CLI's global `--host`. */
function withHost(command: string, host: string): string {
  return host === LOCAL_HOST ? command : `${command} --host ${host}`
}

/** What "Open web console" does, or null where there is no session to open. */
export type WebConsole = { open: () => void } | null

function consoleEntries(id: string, host: string, web: WebConsole): MenuEntry[] {
  return [
    { label: "Open console", run: () => openConsole(id, host) },
    { label: "Open web console", run: () => web?.open(), disabled: web === null },
  ]
}

export function goalMenuEntries(
  goalId: string,
  host: string = LOCAL_HOST,
  web: WebConsole = null,
): MenuEntry[] {
  return [copyEntry("Copy goal ID", goalId), ...consoleEntries(goalId, host, web)]
}

export function taskMenuEntries(
  taskId: string,
  host: string = LOCAL_HOST,
  web: WebConsole = null,
): MenuEntry[] {
  return [
    copyEntry("Copy task ID", taskId),
    ...consoleEntries(taskId, host, web),
    copyEntry("Copy diff command", withHost(`ariadne task diff ${taskId}`, host)),
  ]
}

export function sessionMenuEntries(
  sessionId: string,
  host: string = LOCAL_HOST,
  web: WebConsole = null,
): MenuEntry[] {
  return [copyEntry("Copy session ID", sessionId), ...consoleEntries(sessionId, host, web)]
}
