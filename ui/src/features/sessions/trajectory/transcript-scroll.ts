/**
 * The scroll of one transcript box (desktop-app, "Pages of older
 * turns", "One writer of the transcript scroll offset" to "Open step detail at the
 * end of its step", and "First open of a console"). It
 * is the only code that writes the offset of the box, and the only owner of
 * the follow state.
 *
 * - Follow: the view stays at the end, and each change of the rows puts it
 *   back there at once, before the frame paints.
 * - Hold: the block at the top edge of the view keeps its offset. WKWebView
 *   has no CSS scroll anchoring, so the hold is made here, in script, on each
 *   change of the rows (a `MutationObserver`) and each resize (a
 *   `ResizeObserver`). The box sets `overflow-anchor: none`, so a browser
 *   that anchors does not move it a second time.
 *
 * Each change of the follow state has one named cause (`Stop`, `Resume`).
 * Only the reader leaves the follow: a wheel turn or a key up leaves it
 * before the box moves, as the wheel listener is not passive. A move up of
 * the box with no input of the reader is the box's own, as WebKit makes when
 * a form takes the focus, and the view goes back to the end.
 *
 * The place of each transcript key stays in `console-view-state.ts`, in
 * memory, so a new pane or a tab that shows again gets it back.
 */

import { readViewState, updateViewState } from "../console/console-view-state"

/** The causes that stop the follow (desktop-app, "Scroll up that stops the follow"). */
type Stop = "reader scroll up" | "open" | "close" | "reveal" | "select"

/**
 * The causes that start the follow again (desktop-app, "Causes that resume the follow",
 * "Send of a prompt moves the view to the end", "Head of a block that opens or closes").
 */
type Resume =
  | "reader scroll to the end"
  | "jump to latest"
  | "end key"
  | "send"
  | "answer"
  | "too short"

/** The blocks that hold a place, and the attribute that names each. */
const KEYED_ATTRIBUTES = [
  "data-item",
  "data-step-detail",
  "data-step-group",
  "data-step-id",
  "data-run-id",
  "data-turn-id",
] as const

const KEYED = KEYED_ATTRIBUTES.map((name) => `[${name}]`).join(",")

/** A question or a permission: a card that shrinks or goes when it gets an answer. */
const REQUEST = '[data-item^="question:"],[data-item^="permission:"]'

/** The elements that use the arrow keys themselves: a key in them does not scroll the box. */
const OWN_KEYS = "input, textarea, select, [contenteditable], [data-form-question]"

/**
 * A scroll down that ends this near the end, in CSS pixels, starts the follow (desktop-app,
 * "Causes that resume the follow").
 */
const END_PX = 2

/** A change of the offset under this is the box rounding it, not a move. */
const SAME_PX = 1

/**
 * How far a press may move and still be a click, in CSS pixels (desktop-app,
 * "Selection of transcript text").
 */
const DRAG_PX = 4

/** How long after the reader's input a move up of the box is still the reader's. */
const READER_MS = 500

/** Where a reveal puts a block, from the top of the box. */
const SHOWN_AT_PX = 8

/** The part of a page that a page move keeps in view. */
const PAGE_OVERLAP_PX = 40

/** The keys that scroll a box with the focus, and whether each moves it up. */
const SCROLL_KEYS: Record<string, boolean> = {
  ArrowUp: true,
  PageUp: true,
  Home: true,
  ArrowDown: false,
  PageDown: false,
  End: false,
}

/** What the pane draws: `Jump to latest` while the view does not follow, and its mark. */
type ScrollState = { following: boolean; newOutput: boolean }

/** How a reveal shows its block. */
type Reveal = {
  /** Show the block by the least move. */
  near?: boolean
  /** How far under the top of the block the part to show starts, in a box of this height. */
  into?: (node: Element, view: number) => number
  /** Called with the block once it is drawn. */
  shown?: (node: Element) => void
}

type Anchor = {
  /** The block at the top edge, while it is drawn. */
  node: Element | null
  /** Its top, from the top of the box. */
  offset: number
  /** The key of the nearest block with a key around it, and that block's top. */
  key?: string
  keyOffset: number
}

function keyOf(node: Element): string | undefined {
  for (const name of KEYED_ATTRIBUTES) {
    const value = node.getAttribute(name)
    if (value !== null) return `${name}=${value}`
  }
  return undefined
}

function find(root: Element, key: string): Element | null {
  const at = key.indexOf("=")
  return root.querySelector(`[${key.slice(0, at)}="${CSS.escape(key.slice(at + 1))}"]`)
}

/** The first child whose bottom is under `line`, found by halves. */
function firstUnder(children: HTMLCollection, line: number): Element | null {
  let low = 0
  let high = children.length - 1
  let found: Element | null = null
  while (low <= high) {
    const middle = (low + high) >> 1
    const child = children[middle] as Element
    if (child.getBoundingClientRect().bottom <= line) low = middle + 1
    else {
      found = child
      high = middle - 1
    }
  }
  return found
}

/** The first block after `node` in the rows, or its first block with a key. */
function blockAfter(node: Element, rows: Element): Element | null {
  for (let at: Element | null = node; at && at !== rows; at = at.parentElement)
    for (let next = at.nextElementSibling; next; next = next.nextElementSibling)
      if (next.getBoundingClientRect().height > 0)
        return next.matches(KEYED) ? next : (next.querySelector(KEYED) ?? next)
  return null
}

export class TranscriptScroll {
  private key: string
  private box: HTMLElement | null = null
  private rows: HTMLElement | null = null
  private mutations: MutationObserver | null = null
  private sizes: ResizeObserver | null = null
  /** Ends the listeners of the box. */
  private wiring: AbortController | null = null
  private current: ScrollState = { following: true, newOutput: false }
  private listeners = new Set<() => void>()
  private anchor: Anchor | null = null
  /** The offset to hold where no block holds the place. */
  private rest = 0
  /** The offset of the box at the last read or write, and its scroll height then. */
  private top = 0
  private height = 0
  /** The hold is of a close: where the rows are too short to hold the head, the view follows. */
  private closing = false
  /** A block to show once it is drawn. */
  private revealing: ({ key: string; near: boolean } & Pick<Reveal, "into" | "shown">) | null = null
  /** A press of the reader in the box, from its start, and whether the box moved under it. */
  private press: { x: number; y: number; scrolled: boolean } | null = null
  /**
   * Until these times (`performance.now()`), a move of the box up, or down,
   * is the reader's. A wheel turn or a key grants its own direction only.
   */
  private readerUntil = { up: 0, down: 0 }
  /**
   * A touch of the reader on the box, from its start, and whether it moved
   * or the box moved under it: the browser scrolls the box natively.
   */
  private touch: { x: number; y: number; moved: boolean } | null = null
  /** When the reader last pressed Tab: a focus that moves into the box then is the reader's. */
  private tabAt = Number.NEGATIVE_INFINITY
  /** Told when the reader's scroll comes within one view height of the top, or the rows fit the view. */
  onTop: (() => void) | null = null

  constructor(key: string) {
    this.key = key
    this.load()
  }

  // ── The pane's wiring ───────────────────────────────────────────────────

  /** Own a box and the rows in it; `null` lets the box go, as a tab that hides. */
  attach(box: HTMLElement | null, rows: HTMLElement | null) {
    if (box === this.box && rows === this.rows) return
    this.mutations?.disconnect()
    this.sizes?.disconnect()
    this.wiring?.abort()
    this.mutations = null
    this.sizes = null
    this.wiring = null
    this.press = null
    this.box = box
    this.rows = rows
    if (!box || !rows) return
    this.top = box.scrollTop
    this.height = box.scrollHeight
    this.listen(box)
    if (typeof MutationObserver !== "undefined") {
      this.mutations = new MutationObserver(this.measure)
      this.mutations.observe(rows, {
        childList: true,
        subtree: true,
        characterData: true,
        attributes: true,
      })
    }
    if (typeof ResizeObserver !== "undefined") {
      this.sizes = new ResizeObserver(this.measure)
      this.sizes.observe(box)
      this.sizes.observe(rows)
    }
    this.measure()
  }

  /** Show another transcript in the same box: it starts on the place kept for its key. */
  setKey(key: string) {
    if (key === this.key) return
    this.key = key
    this.load()
    // The reader's input on the last transcript does not move this one.
    this.press = null
    this.readerUntil = { up: 0, down: 0 }
    this.touch = null
    this.tabAt = Number.NEGATIVE_INFINITY
    if (this.box) {
      this.top = this.box.scrollTop
      this.height = this.box.scrollHeight
    }
    this.notify()
    this.measure()
  }

  subscribe = (listener: () => void) => {
    this.listeners.add(listener)
    return () => this.listeners.delete(listener)
  }

  state = (): ScrollState => this.current

  // ── The operations ──────────────────────────────────────────────────────

  /**
   * Go to the end and follow it (desktop-app, "Causes that resume the follow",
   * "Send of a prompt moves the view to the end").
   */
  follow(_cause: Resume) {
    this.anchor = null
    this.revealing = null
    this.closing = false
    this.set({ following: true, newOutput: false })
    this.pin()
    this.keep()
  }

  /**
   * The reader clicked the head of a block that opens or closes: the head
   * keeps its place, and the view makes no move to show the body (desktop-app,
   * "Head of a block that opens or closes").
   */
  hold(head: Element, cause: "open" | "close") {
    if (!this.box) return
    this.revealing = null
    this.closing = cause === "close"
    this.stop(cause)
    this.anchor = this.anchorAt(head)
    this.keep()
  }

  /**
   * Show a block by its key near the top of the view, or the part of it that
   * `into` names, or with `near` by the least move. A block not drawn yet
   * shows once it is drawn, and `shown` is called with it. A reveal stops the
   * follow (desktop-app, "Scroll up that stops the follow").
   */
  reveal(key: string, options: Reveal = {}) {
    this.closing = false
    this.stop("reveal")
    this.revealing = { key, near: false, ...options }
    this.measure()
  }

  /** Where a reveal puts a block, from the top of the box. */
  landing(): number {
    return SHOWN_AT_PX
  }

  /** Move by one view height, as the reader's scroll: PgUp and PgDn. */
  page(down: boolean) {
    const box = this.box
    if (!box) return
    const step = Math.max(box.clientHeight - PAGE_OVERLAP_PX, box.clientHeight / 2)
    box.scrollTop += down ? step : -step
    const was = this.height - box.clientHeight - box.scrollTop
    this.top = box.scrollTop
    this.height = box.scrollHeight
    this.readerMoved(!down, was)
  }

  /**
   * The agent wrote output (a stream update of the lane of this box). It
   * marks `New output` while the view does not follow (desktop-app,
   * "Jump to latest").
   */
  noteOutput() {
    this.closing = false
    if (this.current.following || this.current.newOutput) return
    this.set({ following: false, newOutput: true })
    this.keep()
  }

  // ── The reader's input ──────────────────────────────────────────────────

  private listen(box: HTMLElement) {
    this.wiring = new AbortController()
    const signal = this.wiring.signal
    box.addEventListener("scroll", this.scrolled, { signal })
    // Not passive: WebKit then sends the turn here before it scrolls the box.
    box.addEventListener("wheel", this.wheel, { signal, passive: false })
    box.addEventListener("keydown", this.keyDown, { signal })
    box.addEventListener("pointerdown", this.pressed, { signal })
    box.addEventListener("pointermove", this.dragged, { signal })
    box.addEventListener("focusin", this.focused, { signal })
    box.addEventListener("touchstart", this.touched, { signal, passive: true })
    window.addEventListener("touchmove", this.swiped, { signal, passive: true, capture: true })
    window.addEventListener("touchend", this.untouched, { signal, capture: true })
    window.addEventListener("touchcancel", this.untouched, { signal, capture: true })
    window.addEventListener("pointerup", this.released, { signal, capture: true })
    window.addEventListener("pointercancel", this.released, { signal, capture: true })
    window.addEventListener("keydown", this.tab, { signal, capture: true })
  }

  private wheel = (event: WheelEvent) => {
    // A pinch is a zoom, not a scroll.
    if (event.deltaY === 0 || event.ctrlKey) return
    this.grant(event.deltaY < 0 ? "up" : "down")
    if (event.deltaY < 0) this.leaveUp()
  }

  private keyDown = (event: KeyboardEvent) => {
    const up = event.key === " " ? event.shiftKey : SCROLL_KEYS[event.key]
    const target = event.target as Element
    if (up === undefined || target.closest(OWN_KEYS)) return
    this.grant(up ? "up" : "down")
    if (up) this.leaveUp()
  }

  private tab = (event: KeyboardEvent) => {
    if (event.key === "Tab") this.tabAt = performance.now()
  }

  /**
   * Tab moved the focus into the box, and the box scrolls the focused row
   * into view: the reader's move. A focus that a script gives is not.
   */
  private focused = () => {
    if (performance.now() - this.tabAt < READER_MS) this.grant("both")
  }

  private pressed = (event: PointerEvent) => {
    this.press = { x: event.clientX, y: event.clientY, scrolled: false }
  }

  private dragged = (event: PointerEvent) => {
    if (this.selects(event)) this.stop("select")
  }

  private released = (event: PointerEvent) => {
    const press = this.press
    if (!press) return
    if (this.selects(event)) this.stop("select")
    this.press = null
    // A press that moved the box, as on the scroll bar, can tell of its last
    // move after the release. A plain click moved nothing, and grants nothing.
    if (press.scrolled) this.grant("both")
  }

  /**
   * A touch on the box: a native touch scroll takes the gesture over and
   * cancels the pointer before the box moves, so the touch itself is the
   * reader's while it lasts. Its fling after it ends is the reader's only
   * where the touch moved more than 4 px or the box moved under it: a tap
   * grants nothing, as a click does not.
   */
  private touched = (event: TouchEvent) => {
    const point = event.touches[0]
    if (point) this.touch = { x: point.clientX, y: point.clientY, moved: false }
  }

  private swiped = (event: TouchEvent) => {
    const touch = this.touch
    const point = event.touches[0]
    if (touch && point && Math.hypot(point.clientX - touch.x, point.clientY - touch.y) > DRAG_PX)
      touch.moved = true
  }

  private untouched = () => {
    const touch = this.touch
    if (!touch) return
    this.touch = null
    if (touch.moved) this.grant("both")
  }

  /** The reader's input moves the box in `way` for a moment from now. */
  private grant(way: "up" | "down" | "both") {
    const until = performance.now() + READER_MS
    if (way !== "down") this.readerUntil.up = until
    if (way !== "up") this.readerUntil.down = until
  }

  /**
   * True where a press moved more than 4 px and selected text in the box (desktop-app,
   * "Selection of transcript text").
   */
  private selects(event: PointerEvent): boolean {
    const from = this.press
    if (!from || Math.hypot(event.clientX - from.x, event.clientY - from.y) <= DRAG_PX) return false
    const selection = window.getSelection()
    return (
      selection !== null &&
      selection.toString().length > 0 &&
      this.box?.contains(selection.anchorNode) === true
    )
  }

  /** A wheel turn or a key up leaves the follow before the box moves, where it can move up. */
  private leaveUp() {
    const box = this.box
    if (!box || !this.current.following || box.scrollTop < SAME_PX) return
    this.stop("reader scroll up")
  }

  /** True where a move of the box up, or down, is the reader's. */
  private readerActive(up: boolean): boolean {
    if (this.press !== null || this.touch !== null) return true
    return performance.now() < (up ? this.readerUntil.up : this.readerUntil.down)
  }

  // ── The measures ────────────────────────────────────────────────────────

  private scrolled = () => {
    const box = this.box
    if (box && box.clientHeight > 0) this.sync(false)
  }

  /** A change of the rows or a resize: follow the end, or hold the block at the top. */
  private measure = () => {
    const box = this.box
    if (!box) return
    // A block asked for shows once it is drawn, also in a box out of view.
    if (this.revealing) this.showRevealed()
    if (box.clientHeight === 0) return
    this.sync(true)
    if (this.current.following) this.pin()
    else this.holdAnchor()
    // The end as the rows stand now: a later scroll to the old end is not at the end.
    this.height = box.scrollHeight
    if (box.scrollHeight <= box.clientHeight) this.onTop?.()
  }

  /**
   * Read a move of the box since the last read or write. `layout` is true
   * where a change of the rows or a resize found the move, not a scroll event.
   */
  private sync(layout: boolean) {
    const box = this.box
    if (!box) return
    const top = box.scrollTop
    const up = top < this.top
    const reader = this.readerActive(up)
    // A move under 1 px with no input of the reader is the box rounding its
    // offset. The reader's move counts at any size (desktop-app,
    // "Scroll up that stops the follow").
    if (top === this.top || (!reader && Math.abs(top - this.top) < SAME_PX)) return
    if (this.press) this.press.scrolled = true
    if (this.touch) this.touch.moved = true
    // The end the reader scrolled to, by the rows of the last measure: rows
    // that grew in the same frame moved the end past it.
    const was = this.height - box.clientHeight - top
    const shrank = box.scrollHeight < this.height
    this.top = top
    this.height = box.scrollHeight
    // Rows that shrank under the offset clamp it: nobody moved the view.
    if (up && shrank && this.gap() < SAME_PX) return
    if (!reader) {
      // A move with no input of the reader changes no follow state (desktop-app,
      // "Causes that stop the follow", "Causes that resume the follow"). In follow, the end comes
      // back. In hold, the measure puts back the block that the rows moved; a scroll event keeps the
      // place where the box went, so the view never fights a scroll whose
      // input it could not see.
      if (this.current.following) {
        if (up) this.pin()
      } else if (!layout) {
        this.pick()
        this.keep()
      }
      return
    }
    this.readerMoved(up, was)
  }

  /**
   * The reader moved the view. `was` is the distance from the end that the
   * reader scrolled to, by the scroll height before the move.
   */
  private readerMoved(up: boolean, was: number) {
    const box = this.box
    if (!box) return
    this.revealing = null
    this.closing = false
    // The end of a box can round to a whole pixel on either side of it.
    if (!up && (this.gap() < END_PX || Math.abs(was) < END_PX)) {
      if (!this.current.following) this.follow("reader scroll to the end")
      return
    }
    if (this.current.following) {
      if (!up) return
      this.stop("reader scroll up")
    } else {
      this.pick()
      this.keep()
    }
    if (box.scrollTop < box.clientHeight) this.onTop?.()
  }

  // ── Inside ──────────────────────────────────────────────────────────────

  /**
   * Leave the follow, and hold the block at the top edge where the view is
   * now: a measure can come before the move that stopped it.
   */
  private stop(_cause: Stop) {
    if (!this.current.following) return
    this.set({ following: false, newOutput: false })
    this.pick()
    this.keep()
  }

  /** Put the view at the end. */
  private pin() {
    const box = this.box
    if (box && this.gap() >= SAME_PX) this.write(box.scrollHeight)
  }

  /** Put the anchor back at its offset; with no anchor drawn, keep the offset of the box. */
  private holdAnchor() {
    const box = this.box
    const rows = this.rows
    if (!box || !rows) return
    const anchor = this.anchor
    if (anchor && !anchor.node?.isConnected) {
      anchor.node = anchor.key ? find(rows, anchor.key) : null
      anchor.offset = anchor.keyOffset
    }
    if (!anchor?.node) {
      this.write(this.rest)
      return
    }
    const frame = box.getBoundingClientRect()
    const scale = box.offsetHeight > 0 ? frame.height / box.offsetHeight : 1
    const rect = anchor.node.getBoundingClientRect()
    // A block shorter than its offset above the box keeps its last row in view.
    const offset = Math.max(anchor.offset, SAME_PX - rect.height / scale)
    const want = box.scrollTop + (rect.top - frame.top) / scale - offset
    this.write(want)
    this.rest = box.scrollTop
    if (this.closing && want - (box.scrollHeight - box.clientHeight) >= SAME_PX)
      this.follow("too short")
  }

  /** Take the deepest block with a key at the top edge of the view. */
  private pick() {
    const box = this.box
    const rows = this.rows
    if (!box || !rows) return
    const line = box.getBoundingClientRect().top
    let parent: Element = rows
    let found: Element | null = null
    for (let child = firstUnder(parent.children, line); child; ) {
      if (child.matches(KEYED)) found = child
      parent = child
      child = firstUnder(parent.children, line)
    }
    // A request card at the top edge shrinks or goes on its answer: the block
    // under it, which the reader reads on, holds the place.
    const card = found?.closest(REQUEST)
    if (card && rows.contains(card)) found = blockAfter(card, rows) ?? found
    this.anchor = found ? this.anchorAt(found) : null
    this.rest = box.scrollTop
  }

  private anchorAt(node: Element): Anchor {
    const named = node.closest(KEYED)
    const key = named && this.rows?.contains(named) ? keyOf(named) : undefined
    const keyed = key && this.rows ? find(this.rows, key) : null
    return {
      node,
      offset: this.offsetOf(node),
      key,
      keyOffset: keyed ? this.offsetOf(keyed) : 0,
    }
  }

  private showRevealed() {
    const rows = this.rows
    const revealing = this.revealing
    if (!rows || !revealing) return
    const node = find(rows, revealing.key)
    if (!node) return
    this.revealing = null
    const into = revealing.into?.(node, this.box?.clientHeight ?? 0) ?? 0
    const offset = revealing.near ? this.nearOffset(node) : SHOWN_AT_PX - into
    this.anchor = { node, offset, key: revealing.key, keyOffset: offset }
    revealing.shown?.(node)
    // A part under the top of a block: move there now, and hold the block at
    // the top edge as after a scroll of the reader, so a card that folds on
    // its answer does not make the view jump.
    if (into > 0 && this.box && this.box.clientHeight > 0) {
      this.holdAnchor()
      this.pick()
    }
    this.keep()
  }

  /** Where a block shows with the least move: where it is, or at the edge it is out of view past. */
  private nearOffset(node: Element): number {
    const box = this.box
    if (!box) return SHOWN_AT_PX
    const top = this.offsetOf(node)
    const view = box.clientHeight
    const height = node.getBoundingClientRect().height
    const tall = height > view - 2 * SHOWN_AT_PX
    if (top >= 0 && top < view && (top + height <= view || tall)) return top
    if (top < 0 || tall) return SHOWN_AT_PX
    return view - height - SHOWN_AT_PX
  }

  private offsetOf(node: Element): number {
    const box = this.box
    if (!box) return 0
    const frame = box.getBoundingClientRect()
    const scale = box.offsetHeight > 0 ? frame.height / box.offsetHeight : 1
    return (node.getBoundingClientRect().top - frame.top) / scale
  }

  /** The distance from the end of the box, which rounding can make negative. */
  private gap(): number {
    const box = this.box
    return box ? box.scrollHeight - box.clientHeight - box.scrollTop : 0
  }

  /**
   * Move the box to `top` where it is 1 px or more from it. A smaller write
   * would drop the part of a pixel that the reader moved.
   */
  private write(top: number) {
    const box = this.box
    if (!box || Math.abs(top - box.scrollTop) < SAME_PX) return
    box.scrollTop = top
    this.top = box.scrollTop
    this.height = box.scrollHeight
  }

  /**
   * Start on the place kept for the key; a key with none follows (desktop-app,
   * "First open of a console").
   */
  private load() {
    const kept = readViewState(this.key)
    this.current = {
      following: kept.following,
      newOutput: !kept.following && kept.newOutput === true,
    }
    this.anchor =
      !kept.following && kept.anchor
        ? {
            node: null,
            offset: kept.anchor.offset,
            key: kept.anchor.key,
            keyOffset: kept.anchor.offset,
          }
        : null
    this.rest = kept.scrollTop
    this.revealing = null
    this.closing = false
  }

  /** Keep the place for a new pane, a tab that shows again and a return to the session. */
  private keep() {
    const anchor = this.anchor
    updateViewState(this.key, {
      following: this.current.following,
      newOutput: this.current.newOutput,
      scrollTop: this.box?.scrollTop ?? this.rest,
      anchor: anchor?.key ? { key: anchor.key, offset: anchor.keyOffset } : undefined,
    })
  }

  private set(next: ScrollState) {
    if (next.following === this.current.following && next.newOutput === this.current.newOutput)
      return
    this.current = next
    this.notify()
  }

  private notify() {
    for (const listener of this.listeners) listener()
  }
}
