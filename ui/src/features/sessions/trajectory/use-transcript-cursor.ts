/**
 * The cursor of the transcript zone (008, rules 45 and 52): which item the
 * keys act on, and what they do to it. It is the key of one item, drawn as
 * `data-cursor` on that item, and it works on the items of the tab that shows.
 *
 * - Up, Down, `j` and `k` move it, and a move shows its item in view.
 * - Enter and Right open the item, Left closes it or goes to its run.
 * - Home and End go to the first and the newest item; End follows too.
 * - `r` shows the raw view of a call, `y` copies the item.
 *
 * Each of them clicks the item's own control, so the transcript holds the
 * head in place and the console keeps the fold as it does for a click.
 */

import { type RefObject, useCallback, useEffect, useLayoutEffect, useRef, useState } from "react"

import type { ScrollEngine } from "./scroll-engine"
import {
  CURSOR_ATTRIBUTE,
  drawnText,
  itemElement,
  itemKeys,
  nearestKey,
  parentKey,
  rawControlOf,
  toggleOf,
} from "./transcript-cursor"

type CursorMove = "up" | "down" | "first" | "last"

export function useTranscriptCursor({
  root,
  tab,
  engine,
  textOf,
  onCursor,
}: {
  root: RefObject<HTMLElement | null>
  /** The tab that shows: the cursor starts again on another. */
  tab: string | null
  /** The engine of the tab that shows. */
  engine: () => ScrollEngine
  /** The source text of an item, where the console has one; else its drawn text. */
  textOf: (key: string) => string | undefined
  /** Told of each item the cursor lands on: a request it lands on becomes live. */
  onCursor: (key: string) => void
}) {
  const [cursor, setCursor] = useState<string | null>(null)
  const current = useRef(cursor)
  current.current = cursor
  // The pane's own functions change on each drawing: the cursor keeps the latest.
  const latest = useRef({ engine, textOf, onCursor })
  latest.current = { engine, textOf, onCursor }
  /** The items as they were drawn last, so a gone item finds its neighbour. */
  const drawn = useRef<string[]>([])
  /** A call that `r` opened and whose Raw control is still to draw. */
  const rawFor = useRef<string | null>(null)

  const box = useCallback(
    () => root.current?.querySelector<HTMLElement>('[role="log"][data-active]') ?? null,
    [root],
  )

  /** Put the mark on the item of the cursor, and follow it where its item is gone. */
  const sync = useCallback(() => {
    const log = box()
    if (!log) return
    const keys = itemKeys(log)
    const set = new Set(keys)
    let at = current.current
    if (at !== null && !set.has(at)) {
      const next = nearestKey(at, drawn.current, set) ?? null
      current.current = next
      setCursor(next)
      at = next
      // The item the cursor moves to in place of a gone one is an item it lands on.
      if (next !== null) latest.current.onCursor(next)
    }
    drawn.current = keys
    for (const old of log.querySelectorAll(`[${CURSOR_ATTRIBUTE}]`))
      if (old.getAttribute("data-item") !== at) old.removeAttribute(CURSOR_ATTRIBUTE)
    if (at !== null) itemElement(log, at)?.setAttribute(CURSOR_ATTRIBUTE, "true")
    // A call that `r` opened shows its raw view once its Raw control draws.
    const wanted = rawFor.current
    if (wanted !== null) {
      const element = itemElement(log, wanted)
      const control = element ? rawControlOf(element) : null
      if (control) {
        rawFor.current = null
        if (control.getAttribute("aria-pressed") !== "true") control.click()
      }
    }
  }, [box])

  // Each drawing, and each change of the rows, keeps the mark on its item.
  useLayoutEffect(() => sync())
  // biome-ignore lint/correctness/useExhaustiveDependencies: a new tab starts the cursor again
  useEffect(() => {
    current.current = null
    setCursor(null)
    drawn.current = []
    rawFor.current = null
  }, [tab])
  useEffect(() => {
    const element = root.current
    if (!element || typeof MutationObserver === "undefined") return
    const watch = new MutationObserver(() => sync())
    watch.observe(element, { childList: true, subtree: true })
    return () => watch.disconnect()
  }, [root, sync])

  /** Show an item in view, with the least move. */
  const show = useCallback(
    (key: string) => {
      const log = box()
      const element = log ? itemElement(log, key) : null
      if (!log || !element) return
      const view = log.getBoundingClientRect()
      const at = element.getBoundingClientRect()
      const top = view.top + latest.current.engine().inset()
      const fits = at.top >= top && at.bottom <= view.bottom
      const tall = at.height > view.height - latest.current.engine().inset()
      // An item in view stays; a tall one is in view where its top is.
      if (fits || (tall && at.top >= top && at.top < view.bottom)) return
      latest.current.engine().reveal(`data-item=${key}`, undefined, true)
    },
    [box],
  )

  /** Put the cursor on an item, show it, and tell the console. */
  const land = useCallback(
    (key: string) => {
      current.current = key
      setCursor(key)
      const log = box()
      if (log) {
        for (const old of log.querySelectorAll(`[${CURSOR_ATTRIBUTE}]`))
          old.removeAttribute(CURSOR_ATTRIBUTE)
        itemElement(log, key)?.setAttribute(CURSOR_ATTRIBUTE, "true")
      }
      show(key)
      latest.current.onCursor(key)
    },
    [box, show],
  )

  const move = useCallback(
    (how: CursorMove) => {
      const log = box()
      if (!log) return
      const keys = itemKeys(log)
      if (keys.length === 0) return
      const at = current.current === null ? -1 : keys.indexOf(current.current)
      let next: string | undefined
      if (how === "first") next = keys[0]
      else if (how === "last") next = keys[keys.length - 1]
      else if (at === -1) next = keys[keys.length - 1]
      else next = keys[Math.min(Math.max(at + (how === "down" ? 1 : -1), 0), keys.length - 1)]
      if (next === undefined) return
      land(next)
      // End also returns the view to the newest line.
      if (how === "last") latest.current.engine().follow()
    },
    [box, land],
  )

  /** The cursor on its item, or on the newest item where it has none. */
  const ensure = useCallback(() => {
    const log = box()
    if (!log) return
    const keys = itemKeys(log)
    if (current.current !== null && keys.includes(current.current)) return
    const last = keys[keys.length - 1]
    if (last === undefined) return
    current.current = last
    setCursor(last)
    // The item the cursor starts on is an item it lands on: a request there becomes live.
    latest.current.onCursor(last)
  }, [box])

  const element = useCallback(() => {
    const log = box()
    return log && current.current !== null ? itemElement(log, current.current) : null
  }, [box])

  const open = useCallback(() => {
    const item = element()
    if (item) toggleOf(item, false)?.click()
  }, [element])

  const close = useCallback(() => {
    const item = element()
    if (!item) return
    const control = toggleOf(item, true)
    if (control) {
      control.click()
      return
    }
    // A step goes to its run, a group to its run: an item that is drawn.
    const up = parentKey(item)
    if (up !== undefined) land(up)
  }, [element, land])

  /** `r`: the raw view of the call at the cursor, opening the call first where it is closed. */
  const raw = useCallback(() => {
    const item = element()
    const key = current.current
    if (!item || key === null || !key.startsWith("step:")) return
    const control = rawControlOf(item)
    if (control) {
      control.click()
      return
    }
    const opening = toggleOf(item, false)
    if (!opening) return
    rawFor.current = key
    opening.click()
  }, [element])

  /** The text `y` copies for the item at the cursor. */
  const text = useCallback((): string | undefined => {
    const key = current.current
    const item = element()
    if (key === null || !item) return undefined
    return latest.current.textOf(key) ?? drawnText(item)
  }, [element])

  /** The item whose head, body or message a click landed in. */
  const select = useCallback(
    (target: Element) => {
      const log = box()
      const key = target.closest<HTMLElement>("[data-item]")?.dataset.item
      if (!log || !key || !log.contains(target) || !itemKeys(log).includes(key)) return
      current.current = key
      setCursor(key)
      sync()
      latest.current.onCursor(key)
    },
    [box, sync],
  )

  return { cursor, move, ensure, open, close, raw, text, select }
}
