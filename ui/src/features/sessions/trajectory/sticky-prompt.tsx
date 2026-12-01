/**
 * The sticky prompt: the prompt of the turn in view stays at the top of the
 * transcript while its turn scrolls (015, rule 125). It shows one line of
 * the prompt of the turn under the top edge of the view, once that turn's
 * own prompt row has scrolled above the top. A click on it shows the start of
 * its turn.
 *
 * The bar covers the top of the box, so the scroll engine takes its height
 * as the box's inset: its anchor and every block it shows sit under the bar
 * (`scroll-engine.ts`), and a covered block never holds the place. The turn
 * comes from the engine's bounded search for the block at the top, and the
 * prompt text from the prompt's own row, so no state of the pane is read.
 */

import { type RefObject, useCallback, useLayoutEffect, useRef, useState } from "react"

import { cn } from "@/lib/format"

import type { ScrollEngine } from "./scroll-engine"

type Shown = { turn: string; text: string; actor: string }

/** The first line of a prompt that has one. */
function firstLine(text: string): string {
  return (
    text
      .split("\n")
      .find((line) => line.trim().length > 0)
      ?.trim() ?? ""
  )
}

export function StickyPrompt({
  engine,
  active,
  box,
  rows,
}: {
  engine: ScrollEngine
  /** True while this tab shows. */
  active: boolean
  box: RefObject<HTMLElement | null>
  /** The rows of the box: a change of their size is a change of the turn in view. */
  rows: RefObject<HTMLElement | null>
}) {
  const bar = useRef<HTMLDivElement>(null)
  const [shown, setShown] = useState<Shown | null>(null)

  const refresh = useCallback(() => {
    const log = box.current
    if (!log) return
    const turn = engine.blockAtTop("[data-turn-id]")
    const prompt = turn?.querySelector<HTMLElement>('[data-item^="prompt:"]')
    const turnId = turn?.getAttribute("data-turn-id")
    // The prompt row shows at the top itself: the bar says nothing new.
    if (!turn || !prompt || !turnId || engine.topOf(prompt) >= 0) {
      setShown((now) => (now === null ? now : null))
      return
    }
    const body = prompt.querySelector<HTMLElement>("[data-message-body]") ?? prompt
    // innerText keeps the line breaks of the drawn prompt, which textContent loses.
    // biome-ignore lint/performance/useDomNodeTextContent: the first line is wanted
    const text = firstLine(body.innerText ?? body.textContent ?? "")
    const actor = prompt.querySelector("[data-actor]")?.getAttribute("data-actor") ?? "User"
    setShown((now) =>
      now && now.turn === turnId && now.text === text && now.actor === actor
        ? now
        : { turn: turnId, text, actor },
    )
    // The bar stops short of the scroll bar.
    if (bar.current) bar.current.style.right = `${log.offsetWidth - log.clientWidth}px`
  }, [engine, box])

  // Once a frame at most: a scroll and a resize can both come in one.
  const frame = useRef(0)
  const soon = useCallback(() => {
    if (typeof requestAnimationFrame !== "function") return refresh()
    cancelAnimationFrame(frame.current)
    frame.current = requestAnimationFrame(refresh)
  }, [refresh])

  useLayoutEffect(() => {
    const log = box.current
    if (!active || !log) {
      setShown(null)
      return
    }
    engine.inset = () => bar.current?.offsetHeight ?? 0
    log.addEventListener("scroll", soon, { passive: true })
    const observer = typeof ResizeObserver === "undefined" ? null : new ResizeObserver(() => soon())
    if (rows.current) observer?.observe(rows.current)
    observer?.observe(log)
    soon()
    return () => {
      engine.inset = () => 0
      log.removeEventListener("scroll", soon)
      observer?.disconnect()
      if (typeof cancelAnimationFrame === "function") cancelAnimationFrame(frame.current)
    }
  }, [active, engine, box, rows, soon])

  // A bar that shows covers the top: a block a reveal showed there moves under it.
  const turnShown = shown?.turn
  useLayoutEffect(() => {
    if (turnShown) engine.covered(bar.current?.offsetHeight ?? 0)
  }, [engine, turnShown])

  if (!active || !shown) return null
  return (
    <div
      ref={bar}
      data-sticky-prompt={shown.turn}
      className="absolute inset-x-0 top-0 z-10 border-b bg-background/95 backdrop-blur-sm"
    >
      <button
        type="button"
        aria-label={`Show the start of the turn: ${shown.text}`}
        onClick={() => engine.reveal(`data-turn-id=${shown.turn}`)}
        className={cn(
          "flex w-full min-w-0 cursor-pointer items-center gap-2 border-l-2 px-3 py-1 text-left font-mono text-xs outline-none hover:bg-muted/60 focus-visible:ring-3 focus-visible:ring-ring/50",
          shown.actor === "Developer" ? "border-status-active" : "border-primary",
        )}
      >
        <span className="min-w-0 flex-1 truncate">{shown.text || "(no text)"}</span>
      </button>
    </div>
  )
}
