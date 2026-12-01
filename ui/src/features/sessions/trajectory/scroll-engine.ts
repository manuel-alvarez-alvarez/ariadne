/**
 * The reader's place in the transcript's scroll box (spec 015, rules 96a to
 * 96g), after the terminal console's model (008, rule 46): the view follows
 * the end of the transcript, or it holds one block at its offset from the top
 * of the box.
 *
 * - In follow, the box stays at its end while output streams.
 * - In hold, the anchor block keeps its offset while content above or below
 *   it changes: older turns, a step that moves into its fold, a block that
 *   closes. The macOS webview (WKWebView) has no CSS scroll anchoring, so the
 *   engine does it, and the box sets `overflow-anchor: none` so a browser
 *   that anchors by itself does not move the box as well.
 * - A block that opens keeps its head where it is while its body fits under
 *   it in the view. Else the view moves up by the least that shows the last
 *   row of the body, and stops with the head on the first row of the view.
 *
 * Only the reader moves the view against the engine. A wheel turn or a key
 * that moves up leaves follow before the box scrolls. A box that scrolls off
 * the main thread, as WebKit's does, tells of the scroll after the next
 * resize, and a pin to the end on that resize undid the reader's move. A
 * move under 1 px, as a wheel turn at a zoom of 110%, did not count as a
 * scroll, and the next resize pinned the end too. The engine writes the
 * offset only where it is 1 px or more from where it must be: a write of the
 * same offset drops the part of a pixel that the reader moved. In follow, a
 * move up counts only after the reader's input: a wheel turn or key up, a page
 * up, a press in the box, as on its scroll bar, or the focus moving into it.
 * WebKit also moves the offset up by itself as rows are drawn, with no input,
 * and tells of that as a scroll; the engine pins the end again.
 *
 * The engine measures only when a block resizes, as its `ResizeObserver` on
 * the box, the rows and each block tells, and on the reader's scroll; never
 * on a render. A scroll reads at most six points under the top edge of the
 * box, else it finds the top-level block there by halves; never each row. Any
 * move up by the reader leaves follow; a move under one pixel is the box
 * rounding its offset, and a move up to the new end of rows that shrank is
 * the box clamping it. A spacer under the rows, outside what the observer
 * watches, gives a held block the room it needs where the rows under it are
 * too short, so the padding never loops with the observer.
 */

import { readViewState, updateViewState } from "../console/console-view-state"
import { READER_GROWTH } from "./stream-growth"

/** The blocks that can hold the place, and the attribute that names each. */
const KEYED_ATTRIBUTES = [
  "data-step-detail",
  "data-step-group",
  "data-step-id",
  "data-run-id",
  "data-turn-id",
] as const

const KEYED = KEYED_ATTRIBUTES.map((name) => `[${name}]`).join(",")

/**
 * The blocks, and each part of a turn: a turn is too tall to hold a place, as
 * its earlier messages load inside it, above the part the reader reads.
 */
const BLOCKS = `${KEYED},[data-turn-id] > *`

/**
 * The block of a head that opens, the head with its body: an item of the
 * transcript, else its turn, as for the row that reads the steps of a turn.
 */
const OPENED = "[data-item],[data-turn-id]"

/**
 * The distance from the end, in CSS pixels, that counts as the end for a move
 * down. At a zoom such as 90%, a box stops up to 1 px short of its end or
 * past it. A move up leaves follow by any whole pixel.
 */
const END_SLACK_PX = 2

/** A change of the offset under this is the box rounding it, not a scroll. */
const SAME_PX = 1

/**
 * How long after the reader's input a move up of the box is still the
 * reader's: a box that scrolls off the main thread, as WebKit's does, tells of
 * a scroll by the scroll bar after the press ends.
 */
const READER_GRACE_MS = 500

/**
 * The growth under the view, in CSS pixels, that counts as new output. A box
 * that keeps whole-pixel scroll offsets, as WebKit does, rounds by 1 px.
 */
const NEW_OUTPUT_PX = 2

/** Where a block shown in view sits, from the top of the box. */
const SHOWN_AT_PX = 8

/** The height of a page that a move keeps in view, from the page before. */
const PAGE_OVERLAP_PX = 40

/** How many points under the top edge a scroll reads for the block at the top. */
const PROBES = 6
const PROBE_STEP_PX = 8

/**
 * The place a transcript keeps while its pane is off screen: whether it
 * follows, the anchor's key and offset, and the scroll offset behind them. An
 * anchor whose top is above the box keeps the share of it above, so a box of
 * another width shows the same part of the block.
 */
export type ScrollPlace = {
  following: boolean
  scrollTop: number
  anchor?: { key: string; offset: number; share?: number }
}

/** What the pane draws from the engine. */
type ScrollState = {
  /** True while the view follows the end. */
  following: boolean
  /** True once new output arrived under a held view. */
  newOutput: boolean
}

type Anchor = {
  /** The block that holds the place, while it is drawn. */
  node: Element | null
  /** The key of the block, or of the nearest block with a key around it. */
  key?: string
  /** The top of `node`, from the top of the box. */
  offset: number
  /** The top of the block that `key` names, which takes the place of `node` once that is gone. */
  keyOffset: number
  /** The share of the block above the box, put back while a restored box lays out. */
  share?: number
}

/** The key of a block, by the first attribute that names it. */
function keyOf(node: Element): string | undefined {
  for (const name of KEYED_ATTRIBUTES) {
    const value = node.getAttribute(name)
    if (value !== null) return `${name}=${value}`
  }
  return undefined
}

/** The block a key names in `root`. */
function find(root: Element, key: string): Element | null {
  const at = key.indexOf("=")
  return root.querySelector(`[${key.slice(0, at)}="${CSS.escape(key.slice(at + 1))}"]`)
}

/** The top of `box` in the window, and the window pixels in one pixel of its offset. */
function frameOf(box: HTMLElement, rect: DOMRect): { top: number; scale: number } {
  return { top: rect.top, scale: box.offsetHeight > 0 ? rect.height / box.offsetHeight : 1 }
}

export class ScrollEngine {
  private box: HTMLElement | null = null
  private content: HTMLElement | null = null
  private spacer: HTMLElement | null = null
  private observer: ResizeObserver | null = null
  /** Watches the rows for blocks that come and go, and for the block to reveal. */
  private rowsWatch: MutationObserver | null = null
  /** The blocks the resize observer watches. */
  private watched = new Set<Element>()
  private key: string
  private current: ScrollState
  private listeners = new Set<() => void>()
  private anchor: Anchor | null = null
  /** The scroll offset the box last had, by the reader or by the engine. */
  private top = 0
  /** The scroll height of the box at that offset: rows that shrank under it clamp the offset. */
  private height = 0
  /** The height of the spacer under the rows. */
  private room = 0
  /**
   * The top of the box in the window, and the window pixels in one pixel of
   * the box's offset, while one measure runs. A CSS zoom around the box makes
   * the two pixels differ in Chromium.
   */
  private frame: { top: number; scale: number } | null = null
  /** The height of the rows under the view after the last measure. */
  private under = 0
  /** The next resize comes from the stream, and can be new output. */
  private streamed = false
  /** The parts a read of the reader drew in within the last frames, by note (`noteReader`). */
  private readers = new Map<Element, number>()
  private readerNotes = 0
  /** The last size the observer reported for each watched element. */
  private sizes = new WeakMap<Element, number>()
  /** The growth of the reader's parts that the observer reported since the last measure. */
  private readerGrowth = 0
  /** Counts the stream's notes, so that only the newest one expires its flag. */
  private notes = 0
  /** A held head waits for the rows its block loads: a box that fits does not follow. */
  private headHeld = false
  /** The held head is of a block that opened: the view shows as much of its body as it can. */
  private opening = false
  /** The reader moved while a kept place waited: the reader's place wins over it. */
  private readerFirst = false
  /** A press of the reader in the box is down: the scroll bar, a touch, or a drag. */
  private pressed = false
  /** Until this time (`performance.now()`), a move up of the box can be the reader's. */
  private readerUntil = 0
  /** Ends a press of the reader wherever the pointer is released. */
  private release = () => {
    if (!this.pressed) return
    this.pressed = false
    this.readerUntil = performance.now() + READER_GRACE_MS
  }
  /**
   * A kept place waits for the pane to load back to it (`restore`): until
   * then a measure and a scroll leave the place alone.
   */
  private waiting: boolean
  /** A block to show once it is drawn, and what to do then. */
  private revealing: {
    key: string
    shown?: (node: Element) => void
    near?: boolean
  } | null = null
  /** Called after each measure, with whether the rows fit the box. */
  onMeasure: ((fits: boolean) => void) | null = null

  constructor(key: string) {
    this.key = key
    const following = readViewState(key).following
    this.waiting = !following
    this.current = { following, newOutput: false }
  }

  // ── The pane's wiring ───────────────────────────────────────────────────

  /** Watch a scroll box, the rows in it and the spacer under them; `null` stops the watch. */
  attach(box: HTMLElement | null, content: HTMLElement | null, spacer: HTMLElement | null) {
    if (box === this.box && content === this.content && spacer === this.spacer) return
    this.observer?.disconnect()
    this.observer = null
    this.rowsWatch?.disconnect()
    this.rowsWatch = null
    this.watched.clear()
    if (this.box) {
      window.removeEventListener("pointerup", this.release, true)
      window.removeEventListener("pointercancel", this.release, true)
    }
    this.pressed = false
    this.box = box
    this.content = content
    this.spacer = spacer
    this.room = 0
    if (spacer) spacer.style.height = "0px"
    if (!box || !content) return
    this.top = box.scrollTop
    this.height = box.scrollHeight
    window.addEventListener("pointerup", this.release, true)
    window.addEventListener("pointercancel", this.release, true)
    if (typeof ResizeObserver === "undefined") return
    // The box, the rows as a whole, and each block: a block above the anchor
    // that shrinks while one under it grows leaves the rows as tall as they
    // were, and still moves the anchor.
    this.observer = new ResizeObserver((entries) => {
      this.noteSizes(entries)
      this.measure()
    })
    this.observer.observe(box)
    this.observer.observe(content)
    this.watchBlocks(content)
    if (typeof MutationObserver === "undefined") return
    this.rowsWatch = new MutationObserver((records) => {
      let removed = false
      for (const record of records) {
        for (const node of record.addedNodes) this.watchBlocks(node)
        removed ||= record.removedNodes.length > 0
      }
      if (removed) this.unwatchRemoved()
      // A block asked for that is drawn now shows, whether or not the rows
      // change their height.
      const revealing = this.revealing
      if (revealing && find(box, revealing.key)) this.measure()
    })
    this.rowsWatch.observe(content, { childList: true, subtree: true })
  }

  /** The transcript this engine keeps the place of. A new key starts on its kept place. */
  setKey(key: string) {
    if (key === this.key) return
    this.key = key
    this.anchor = null
    this.revealing = null
    this.headHeld = false
    this.opening = false
    this.readerFirst = false
    const following = readViewState(key).following
    this.waiting = !following
    this.set({ following, newOutput: false })
  }

  /**
   * The stream changed the rows that are drawn now: growth under a held view
   * that the next frame lays out is new output. Call it when the change is
   * drawn. A note that no growth follows expires a frame later, so the
   * reader's own change after it is not new output.
   */
  noteStream() {
    this.streamed = true
    const note = ++this.notes
    if (typeof requestAnimationFrame === "undefined") return
    requestAnimationFrame(() =>
      requestAnimationFrame(() => {
        if (note === this.notes) this.streamed = false
      }),
    )
  }

  /**
   * A read the reader asked for drew now in `part`, an element marked with
   * `READER_GROWTH`, as Raw that opens. For the next frames the growth of
   * that part is the reader's: it is taken off the growth under the view, so
   * it adds no `New output` mark. Growth of the stream in any other part in
   * the same frames still marks it.
   */
  noteReader = (part: Element | null) => {
    if (!part) return
    const note = ++this.readerNotes
    this.readers.set(part, note)
    if (typeof requestAnimationFrame === "undefined") return
    requestAnimationFrame(() =>
      requestAnimationFrame(() => {
        if (this.readers.get(part) === note) this.readers.delete(part)
      }),
    )
  }

  /**
   * Keep the size of each watched element that the observer reports, and add
   * up the growth of a reader's part in or under the view.
   */
  private noteSizes(entries: readonly ResizeObserverEntry[]) {
    for (const entry of entries) {
      const height = entry.borderBoxSize?.[0]?.blockSize ?? entry.contentRect.height
      const was = this.sizes.get(entry.target)
      this.sizes.set(entry.target, height)
      if (was === undefined || !this.readers.has(entry.target)) continue
      // A part above the view grows above it, not under it.
      if (this.offsetOf(entry.target) + height <= 0) continue
      this.readerGrowth += height - was
    }
  }

  subscribe = (listener: () => void) => {
    this.listeners.add(listener)
    return () => this.listeners.delete(listener)
  }

  /** The state and the new-output flag. */
  state = (): ScrollState => this.current

  // ── The operations ──────────────────────────────────────────────────────

  /** Return to follow: the view goes to the end and stays there. */
  follow() {
    this.waiting = false
    this.readerFirst = false
    this.streamed = false
    this.anchor = null
    this.revealing = null
    this.headHeld = false
    this.opening = false
    this.set({ following: true, newOutput: false })
    this.pin()
    this.under = this.measureUnder()
    this.keep()
  }

  /**
   * Hold a block where it shows now, by its element or its key, as the
   * reader closes it: its head keeps its place while it changes.
   */
  hold(block: Element | string) {
    this.holdHead(block, false)
  }

  /**
   * Hold the head of a block that the reader opens: the head keeps its place
   * while the body fits under it in the view. A body that does not fit moves
   * the view up until its last row shows, or until the head is on the first
   * row of the view. A body that loads later does the same, until the reader
   * moves the view.
   */
  open(head: Element) {
    this.holdHead(head, true)
  }

  /**
   * The reader's own input on the box, before the box scrolls it: a wheel
   * turn or a key, `up` where it moves the view up. A move up leaves follow
   * at once. Any input ends a wait for a kept place: the reader's place wins.
   */
  input(up: boolean) {
    this.frame = null
    // Only an input that moves up can move the box up.
    if (up) this.readerUntil = performance.now() + READER_GRACE_MS
    const box = this.box
    if (!box || box.clientHeight === 0) return
    if (this.waiting) {
      this.waiting = false
      this.readerFirst = true
    }
    this.headHeld = false
    this.opening = false
    this.revealing = null
    if (!up || !this.current.following || box.scrollTop <= 0) return
    this.set({ ...this.current, following: false })
    this.pickAnchor()
    this.under = this.measureUnder()
    this.keep()
  }

  /**
   * The reader pressed in the box: on the scroll bar, with a touch, or to
   * drag over the text. Until the press ends, and a moment after, a move up
   * of the box is the reader's and leaves follow.
   */
  press() {
    this.pressed = true
  }

  /**
   * The keyboard moved to a part of the box, as with Tab: the box scrolls it
   * into view, and a move up of that scroll is the reader's.
   */
  focused() {
    this.readerUntil = performance.now() + READER_GRACE_MS
  }

  /** True while a move up of the box can be the reader's own. */
  private readerActive(): boolean {
    return this.pressed || performance.now() < this.readerUntil
  }

  private holdHead(block: Element | string, opening: boolean) {
    this.frame = null
    const box = this.box
    if (!box) return
    const node = typeof block === "string" ? find(box, block) : block
    if (!node) return
    this.waiting = false
    this.streamed = false
    this.revealing = null
    this.headHeld = true
    this.opening = opening
    this.anchor = this.anchorAt(node)
    if (this.current.following) this.under = this.measureUnder()
    this.set({ ...this.current, following: false })
    this.keep()
  }

  /**
   * Show a block in view, by its key, near the top of the box. With `near`, a block already in view stays, and one out of view
   * moves the least that shows it: to the top edge from above, to the bottom
   * edge from under. A block not drawn yet, as a row whose fold opens and
   * loads, shows once it is drawn; `shown` is then called with it.
   */
  reveal(key: string, shown?: (node: Element) => void, near = false) {
    this.waiting = false
    this.opening = false
    this.revealing = { key, shown, near }
    this.set({ ...this.current, following: false })
    this.measure()
  }

  /** Where `reveal` puts a block, from the top of the box. */
  landing(): number {
    return SHOWN_AT_PX
  }

  /** Move by one view height, up or down. A move to the end follows. */
  page(down: boolean) {
    const box = this.box
    if (!box) return
    const step = Math.max(box.clientHeight - PAGE_OVERLAP_PX, box.clientHeight / 2)
    if (!down) this.readerUntil = performance.now() + READER_GRACE_MS
    box.scrollTop += down ? step : -step
    this.scrolled()
  }

  /** The place to keep for this transcript while its pane is off screen. */
  private place(): ScrollPlace {
    const scrollTop = this.box?.scrollTop ?? this.top
    if (this.current.following) return { following: true, scrollTop, anchor: undefined }
    const anchor = this.anchor
    if (!anchor?.key) return { following: false, scrollTop, anchor: undefined }
    // A restored share stays as it was kept, so a round trip through boxes
    // that round their offsets does not move the place.
    if (anchor.share !== undefined)
      return {
        following: false,
        scrollTop,
        anchor: { key: anchor.key, offset: anchor.keyOffset, share: anchor.share },
      }
    const named = anchor.node?.isConnected ? this.named(anchor.node) : null
    if (!named)
      return { following: false, scrollTop, anchor: { key: anchor.key, offset: anchor.keyOffset } }
    const rect = named.getBoundingClientRect()
    const offset = this.toBox(rect.top - this.boxFrame().top)
    const height = this.toBox(rect.height)
    const share = offset < 0 && height > 0 ? Math.min(1, -offset / height) : undefined
    return { following: false, scrollTop, anchor: { key: anchor.key, offset, share } }
  }

  /**
   * Put a kept place back: its block where it shows, else its scroll offset
   * until the block shows. A block asked to show before, which is not drawn
   * yet, still shows once it is: the reader's request comes after the place.
   */
  restore(place: ScrollPlace) {
    // The reader moved while the place waited: the reader's place stays.
    if (this.readerFirst) {
      this.readerFirst = false
      return
    }
    const asked = this.revealing
    if (asked) {
      this.revealing = null
      this.restore(place)
      this.reveal(asked.key, asked.shown, asked.near)
      return
    }
    if (place.following) {
      this.follow()
      return
    }
    const box = this.box
    this.waiting = false
    this.streamed = false
    this.headHeld = false
    this.opening = false
    this.revealing = null
    this.set({ following: false, newOutput: false })
    if (box) this.scrollTo(place.scrollTop)
    this.anchor = place.anchor
      ? {
          node: null,
          key: place.anchor.key,
          offset: place.anchor.offset,
          keyOffset: place.anchor.offset,
          share: place.anchor.share,
        }
      : null
    if (!this.anchor) this.pickAnchor()
    this.measure()
    this.under = this.measureUnder()
  }

  // ── The two measures: a scroll, and a resize ────────────────────────────

  /** The box's scroll event: the reader's scroll moves the place, the engine's own does not. */
  scrolled() {
    const box = this.box
    if (!box || box.clientHeight === 0 || this.waiting) return
    const top = box.scrollTop
    if (Math.abs(top - this.top) < SAME_PX) return
    // A box whose rows shrank under its offset was clamped: the reader did
    // not move, and the observer puts the place back.
    if (this.clamped(top)) {
      this.top = top
      this.height = box.scrollHeight
      return
    }
    // In follow, a move up that no input of the reader made is the box's own:
    // the end goes back to where the view follows.
    if (this.boxMovedUp(top)) {
      this.top = top
      this.pin()
      this.keep()
      return
    }
    // Any move up leaves follow, a whole pixel included. A move under one
    // pixel is the box rounding its offset, and returned before this.
    this.readerMoved(top < this.top)
  }

  /** A block resized, or the box did: put the place back. */
  private measure() {
    this.frame = null
    const box = this.box
    if (!box) return
    // A block asked for is marked once it is drawn, as a box out of view.
    if (!this.current.following) this.showRevealed()
    if (box.clientHeight === 0) return
    if (this.waiting) {
      this.onMeasure?.(box.scrollHeight <= box.clientHeight)
      return
    }
    // A reader's scroll the box has not told of yet comes first.
    // A move up as the rows resize can be the box that rounds its end again:
    // it leaves follow only away from the end.
    // In follow, a move up that no input of the reader made is the box's own,
    // and the pin under this puts the end back.
    const top = box.scrollTop
    if (Math.abs(top - this.top) >= SAME_PX && !this.clamped(top)) {
      if (this.boxMovedUp(top)) this.top = top
      else this.readerMoved(top < this.top && this.gap() >= END_SLACK_PX)
    }
    const streamed = this.streamed
    this.streamed = false
    if (this.current.following) {
      this.pin()
    } else {
      const anchor = this.anchor
      if (anchor && !anchor.node?.isConnected) {
        anchor.node = anchor.key ? find(box, anchor.key) : null
        anchor.offset = anchor.keyOffset
      }
      if (anchor?.node) {
        if (streamed) anchor.share = undefined
        if (anchor.share !== undefined) {
          anchor.offset = -anchor.share * this.toBox(anchor.node.getBoundingClientRect().height)
          anchor.keyOffset = anchor.offset
        }
        if (this.opening) anchor.offset = this.openedAt(anchor.node, anchor.offset)
        const want = box.scrollTop + this.offsetOf(anchor.node) - anchor.offset
        const end = box.scrollHeight - this.room - box.clientHeight
        this.setRoom(Math.max(0, Math.ceil(want - end)))
        this.scrollTo(want)
      }
      // Rows that fit the box leave nothing to scroll: the view is at the
      // end, and follows, unless a held head waits for its block's rows.
      if (!this.headHeld && this.room === 0 && box.scrollHeight <= box.clientHeight) {
        this.anchor = null
        this.set({ following: true, newOutput: false })
      }
    }
    const under = this.measureUnder()
    // The reader's own growth is not output of the stream.
    const own = this.readerGrowth
    this.readerGrowth = 0
    if (
      !this.current.following &&
      streamed &&
      under - own > this.under + NEW_OUTPUT_PX &&
      !this.current.newOutput
    )
      this.set({ ...this.current, newOutput: true })
    this.under = under
    this.keep()
    this.onMeasure?.(box.scrollHeight - this.room <= box.clientHeight)
  }

  // ── Inside ──────────────────────────────────────────────────────────────

  /** The reader moved the box, `up` where the move leaves follow. */
  private readerMoved(up: boolean) {
    this.frame = null
    const box = this.box
    if (!box) return
    // The end the reader scrolled to: rows that the stream grew in the same
    // frame, as a running tool's output, move the end of the box past it.
    const was = this.height - box.clientHeight - box.scrollTop
    this.top = box.scrollTop
    this.height = box.scrollHeight
    this.headHeld = false
    this.opening = false
    this.revealing = null
    // A move down that ends near the end follows: the end of a box can round
    // to a whole pixel on either side of it.
    const end = this.gap() < END_SLACK_PX || Math.abs(was) < END_SLACK_PX
    if (!up && end) {
      this.anchor = null
      this.set({ following: true, newOutput: false })
      this.pin()
    } else {
      this.set({ ...this.current, following: false })
      // A spacer out of view has done its work.
      if (box.scrollTop + box.clientHeight <= box.scrollHeight - this.room) this.setRoom(0)
      this.height = box.scrollHeight
      this.pickAnchor()
    }
    // What is under the view now is what the reader scrolled to, not output.
    this.under = this.measureUnder()
    this.keep()
  }

  /** Take the block at the top edge of the box: the deepest block that crosses it. */
  private pickAnchor() {
    const box = this.box
    const content = this.content
    if (!box || !content) return
    const rect = box.getBoundingClientRect()
    this.frame = frameOf(box, rect)
    const line = rect.top
    const x = rect.left + rect.width / 2
    const probes = typeof document.elementFromPoint === "function" ? PROBES : 0
    for (let probe = 0; probe < probes; probe += 1) {
      const y = line + 1 + probe * PROBE_STEP_PX
      const hit = document.elementFromPoint(x, y)
      const block = hit && content.contains(hit) ? hit.closest(BLOCKS) : null
      if (block && content.contains(block)) {
        this.anchor = this.anchorAt(block)
        return
      }
    }
    // The box is out of the window, or the point hit no block: keep the one
    // block of the top level that crosses the line, found by halves.
    const found = this.crossing(line)
    this.anchor = found ? this.anchorAt(found) : null
  }

  private anchorAt(node: Element): Anchor {
    const named = this.named(node)
    const offset = this.offsetOf(node)
    return {
      node,
      key: named ? keyOf(named) : undefined,
      offset,
      keyOffset: named && named !== node ? this.offsetOf(named) : offset,
    }
  }

  /** The block with a key at or around `node`. */
  private named(node: Element): Element | null {
    const named = node.closest(KEYED)
    return named && this.box?.contains(named) ? named : null
  }

  /** Show the block the reader asked for, once it is drawn. */
  private showRevealed() {
    const box = this.box
    const revealing = this.revealing
    if (!box || !revealing) return
    const node = find(box, revealing.key)
    if (!node) return
    this.revealing = null
    this.headHeld = true
    const offset = revealing.near ? this.nearOffset(node) : SHOWN_AT_PX
    this.anchor = { node, key: revealing.key, offset, keyOffset: offset }
    revealing.shown?.(node)
  }

  /** Where a block shows with the least move: where it is, or at the edge it is out of view past. */
  private nearOffset(node: Element): number {
    const box = this.box
    if (!box) return SHOWN_AT_PX
    this.frame = null
    const rect = node.getBoundingClientRect()
    const top = this.toBox(rect.top - this.boxFrame().top)
    const view = box.clientHeight
    const height = this.toBox(rect.height)
    const tall = height > view - 2 * SHOWN_AT_PX
    if (top >= 0 && top < view && (top + height <= view || tall)) return top
    if (top < 0 || tall) return SHOWN_AT_PX
    return view - height - SHOWN_AT_PX
  }

  /** The top-level block that crosses `line`, found by halves. */
  private crossing(line: number): Element | null {
    const content = this.content
    if (!content) return null
    const blocks = content.children
    let low = 0
    let high = blocks.length - 1
    let found: Element | null = null
    while (low <= high) {
      const middle = (low + high) >> 1
      const block = blocks[middle]
      if (!block) break
      if (block.getBoundingClientRect().bottom <= line) low = middle + 1
      else {
        found = block
        high = middle - 1
      }
    }
    return found
  }

  /** Watch the size of `node` where it is a block, and of each block in it. */
  private watchBlocks(node: Node) {
    const observer = this.observer
    if (!observer || !(node instanceof Element)) return
    const watch = `${BLOCKS},[${READER_GROWTH}]`
    const blocks = Array.from(node.querySelectorAll(watch))
    if (node.matches(watch)) blocks.push(node)
    for (const block of blocks) {
      if (this.watched.has(block)) continue
      this.watched.add(block)
      observer.observe(block)
    }
  }

  /** Stop watching the blocks that left the rows. */
  private unwatchRemoved() {
    for (const block of this.watched) {
      if (block.isConnected) continue
      this.watched.delete(block)
      this.observer?.unobserve(block)
    }
  }

  private offsetOf(node: Element): number {
    return this.toBox(node.getBoundingClientRect().top - this.boxFrame().top)
  }

  /** A length in window pixels, in pixels of the box's offset. */
  private toBox(length: number): number {
    return length / this.boxFrame().scale
  }

  /**
   * The top of the box in the window and its scale, read once for each
   * measure: a scroll of the box moves its rows, not the box.
   */
  private boxFrame(): { top: number; scale: number } {
    if (this.frame === null) {
      const box = this.box
      this.frame = box ? frameOf(box, box.getBoundingClientRect()) : { top: 0, scale: 1 }
    }
    return this.frame
  }

  /**
   * True where the box moved its offset up to its new end because its rows
   * shrank. An offset above that end is the reader's own, rows that shrank or
   * not.
   */
  private clamped(top: number): boolean {
    const box = this.box
    if (!box || top >= this.top || box.scrollHeight >= this.height) return false
    return this.gap() < SAME_PX
  }

  /**
   * True where the view follows and the box moved up to `top` with no input
   * of the reader: no wheel turn, scroll key, page or press. WebKit moves the
   * offset of a box up by itself as rows are drawn, and tells of it as a
   * scroll, also where the rows grow in the same frame.
   */
  private boxMovedUp(top: number): boolean {
    return this.current.following && top < this.top && !this.readerActive()
  }

  /** The distance from the end of the box, which rounding can make negative. */
  private gap(): number {
    const box = this.box
    return box ? box.scrollHeight - box.clientHeight - box.scrollTop : 0
  }

  /**
   * The offset of the head of a block that opened, from `at`, where it was:
   * the least move up that shows the last row of the block, and never above
   * the first row of the view.
   */
  private openedAt(head: Element, at: number): number {
    const box = this.box
    const block = head.closest("[data-section]") === head ? head : head.closest(OPENED)
    if (!box || !block || !box.contains(block)) return at
    const tall = this.toBox(block.getBoundingClientRect().bottom - head.getBoundingClientRect().top)
    return Math.min(at, Math.max(0, box.clientHeight - tall))
  }

  /** The height of the spacer that shows in the view: the rest of it is out of view. */
  private roomInView(): number {
    const box = this.box
    if (!box) return 0
    const rows = box.scrollHeight - this.room
    return Math.min(this.room, Math.max(0, Math.ceil(box.scrollTop + box.clientHeight - rows)))
  }

  /**
   * Go to the end. A spacer in view stays, so the view does not move back:
   * the next output fills it first.
   */
  private pin() {
    const box = this.box
    if (!box) return
    this.setRoom(this.roomInView())
    if (this.gap() >= SAME_PX) this.scrollTo(box.scrollHeight)
    else this.height = box.scrollHeight
  }

  /**
   * Move the box to `top`, where it is 1 px or more from it. A smaller move
   * is the box rounding its offset: a write would only drop the part of a
   * pixel that the reader moved, and the kept offset stays, so the reader's
   * moves add up to a scroll.
   */
  private scrollTo(top: number) {
    const box = this.box
    if (!box) return
    this.height = box.scrollHeight
    if (Math.abs(top - box.scrollTop) < SAME_PX) return
    box.scrollTop = top
    this.top = box.scrollTop
    this.height = box.scrollHeight
  }

  private setRoom(height: number) {
    const spacer = this.spacer
    if (!spacer || height === this.room) return
    this.room = height
    spacer.style.height = `${height}px`
  }

  private measureUnder(): number {
    const box = this.box
    if (!box) return 0
    return box.scrollHeight - this.room - box.scrollTop - box.clientHeight
  }

  private set(next: ScrollState) {
    if (next.following === this.current.following && next.newOutput === this.current.newOutput)
      return
    this.current = next
    for (const listener of this.listeners) listener()
  }

  /** Keep the place for a pane mounted again. */
  private keep() {
    const kept = readViewState(this.key)
    if (this.current.following && kept.following) return
    const place = this.place()
    if (
      kept.following === place.following &&
      kept.scrollTop === place.scrollTop &&
      kept.anchor?.key === place.anchor?.key &&
      kept.anchor?.offset === place.anchor?.offset
    )
      return
    updateViewState(this.key, place)
  }
}
