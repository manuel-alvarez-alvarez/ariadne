/**
 * The reader's place in the transcript's scroll box. The box moves only when
 * the reader moves it, or when the reader follows the newest output.
 *
 * While the reader follows, each change pins the box to the end. Else the
 * place is one row, the anchor, and its offset from the top of the box: after
 * each change the box scrolls so the row keeps that offset. Content that loads
 * above the view, a step that moves into its fold and a block that opens or
 * closes thus leave the rows in view where they were. The macOS webview
 * (WKWebView) has no CSS scroll anchoring, so the box does it in script.
 *
 * Where a block closes near the end, the box can be too short to keep the
 * anchor's offset: more padding under the rows takes up the difference, and
 * it goes once it is out of view. The box sets `overflow-anchor: none`, so a
 * browser that anchors by itself does not move the box as well.
 */

/** The rows that can hold the reader's place, and the attribute that names each. */
const ANCHOR_ATTRIBUTES = [
  "data-step-detail",
  "data-step-group",
  "data-step-id",
  "data-run-id",
  "data-turn-id",
] as const

const KEYED = ANCHOR_ATTRIBUTES.map((name) => `[${name}]`).join(",")

/**
 * The rows, and each part of a turn: a turn is too tall to hold a place, as
 * its earlier messages load inside it, above the part the reader reads.
 */
const ANCHORS = `${KEYED},[data-turn-id] > *`

/** The distance from the end, in pixels, that still counts as the end: a rounding error. */
const END_SLACK_PX = 1

/**
 * The row that holds the place and its offset, and the named row at or
 * around it, with its own offset, for a pane mounted again.
 */
type Anchor = {
  node: Element
  offset: number
  key?: string
  named?: Element
  keyOffset: number
  /**
   * The share of a restored row above the box. It is put back at each change
   * while the new box lays the rows out, and goes at the first output of the
   * stream: from then on the row keeps its offset while its content grows.
   */
  share?: number
}

/**
 * The kept place of a box: its row's key and offset, and the scroll offset
 * behind them. A row whose top is above the box keeps the share of it above,
 * so a box of another width shows the same part of the row.
 */
export type KeptPlace = {
  scrollTop: number
  anchor?: { key: string; offset: number; share?: number }
}

/** The key of a row, by the first attribute that names it. */
function keyOf(node: Element): string | undefined {
  for (const name of ANCHOR_ATTRIBUTES) {
    const value = node.getAttribute(name)
    if (value !== null) return `${name}=${value}`
  }
  return undefined
}

function find(box: HTMLElement, key: string): Element | null {
  const at = key.indexOf("=")
  return box.querySelector(`[${key.slice(0, at)}="${CSS.escape(key.slice(at + 1))}"]`)
}

export class ReaderPlace {
  /** True while the reader follows the newest output. */
  following = true
  /** A block's head row was held by an open or close, and no scroll has moved it since. */
  private held = false
  private box: HTMLElement | null = null
  /** The padding added under the rows, in pixels. */
  private extra = 0
  private basePadding = ""
  /** The height and the offset of the box before older turns go above. */
  private above: { height: number; top: number } | null = null
  private anchor: Anchor | null = null
  /** The scroll offset the box last had, by the reader or by this place. */
  private top = 0
  /** The height of the rows under the view, after the last change. */
  private under = 0
  /** A kept place whose row is not drawn yet: it is taken once the row shows. */
  private pending: KeptPlace["anchor"] | null = null

  attach(box: HTMLElement | null) {
    if (box === this.box) return
    this.box = box
    this.extra = 0
    if (box) this.top = box.scrollTop
  }

  /** Older turns are about to go above the rows: the box keeps its offset from the end. */
  keepAbove() {
    const box = this.box
    if (box) this.above = { height: box.scrollHeight - this.extra, top: box.scrollTop }
  }

  /** The reader's scroll event. True where the reader moved the box. */
  scrolled(): boolean {
    const box = this.box
    if (!box || Math.abs(box.scrollTop - this.top) < 0.5) return false
    this.readerMoved()
    return true
  }

  /** The wheel turned up: the reader leaves the end before the box moves. */
  wheeled(deltaY: number) {
    if (deltaY < 0 && this.following) {
      this.following = false
      this.mark()
    }
  }

  /** A block is about to open or close by its head row: the head keeps its place. */
  hold(head: Element) {
    const box = this.box
    if (!box) return
    this.following = false
    this.held = true
    this.pending = null
    this.anchor = this.anchorAt(head)
  }

  /**
   * Put the place back after a change, `fromStream` where the stream brought
   * it. Returns how much the rows under the view grew, in pixels.
   */
  settle(fromStream = false): number {
    const box = this.box
    if (!box) return 0
    // A reader's scroll the box has not told of yet comes first. A box that
    // shrank to under the old offset was clamped, and the reader did not move.
    const clamped = box.scrollTop < this.top && box.scrollTop >= this.maxTop() - 0.5
    if (Math.abs(box.scrollTop - this.top) >= 0.5 && !clamped) this.readerMoved()
    const above = this.above
    this.above = null
    if (this.following) this.pin()
    else {
      if (above) this.scrollTo(above.top + box.scrollHeight - this.extra - above.height)
      this.adopt()
      const anchor = this.anchor
      if (anchor && !anchor.node.isConnected && anchor.key) {
        const again = find(box, anchor.key)
        if (again) {
          anchor.node = again
          anchor.named = again
          anchor.offset = anchor.keyOffset
        }
      }
      if (anchor?.node.isConnected) {
        if (fromStream) anchor.share = undefined
        if (anchor.share !== undefined) {
          anchor.offset = -anchor.share * anchor.node.getBoundingClientRect().height
          anchor.keyOffset = anchor.offset
        }
        const want = box.scrollTop + (this.offsetOf(anchor.node) - anchor.offset)
        const end = box.scrollHeight - this.extra - box.clientHeight
        this.setExtra(Math.max(0, Math.ceil(want - end)))
        this.scrollTo(want)
      }
      // A box with nothing to scroll is at the end, and follows, unless a held
      // head row waits for the steps its block loads.
      if (
        !this.held &&
        this.extra === 0 &&
        box.clientHeight > 0 &&
        box.scrollHeight <= box.clientHeight
      ) {
        this.following = true
        this.anchor = null
      }
    }
    const before = this.under
    this.under = this.measureUnder()
    return this.under - before
  }

  /** Follow the newest output again. */
  follow() {
    this.following = true
    this.held = false
    this.anchor = null
    this.pending = null
    this.pin()
    this.under = this.measureUnder()
  }

  /** The place to keep while the pane is off screen. */
  kept(): KeptPlace {
    const anchor = this.anchor
    const scrollTop = this.box?.scrollTop ?? 0
    if (!anchor?.key) return { scrollTop }
    const named = anchor.named?.isConnected ? anchor.named : undefined
    const offset = named ? this.offsetOf(named) : anchor.keyOffset
    const height = named?.getBoundingClientRect().height ?? 0
    const share = offset < 0 && height > 0 ? Math.min(1, -offset / height) : undefined
    return { scrollTop, anchor: { key: anchor.key, offset, share } }
  }

  /** Put a kept place back: its row where it shows, else its offset until the row shows. */
  restore(place: KeptPlace) {
    const box = this.box
    if (!box) return
    this.following = false
    this.held = false
    this.scrollTo(place.scrollTop)
    this.mark()
    this.pending = place.anchor ?? null
    this.settle()
  }

  private readerMoved() {
    const box = this.box
    if (!box) return
    this.top = box.scrollTop
    this.held = false
    this.pending = null
    const end = box.scrollHeight - box.clientHeight
    this.following = end - box.scrollTop < END_SLACK_PX
    if (this.following) this.anchor = null
    else {
      // Padding out of view has done its work.
      if (box.scrollTop + box.clientHeight <= box.scrollHeight - this.extra) this.setExtra(0)
      this.mark()
    }
    // What is under the view now is what the reader scrolled to, not output.
    this.under = this.measureUnder()
  }

  /** Take a kept row once it shows. */
  private adopt() {
    const box = this.box
    const pending = this.pending
    if (!box || !pending) return
    const node = find(box, pending.key)
    if (!node) return
    this.pending = null
    const offset =
      pending.share === undefined
        ? pending.offset
        : -pending.share * node.getBoundingClientRect().height
    this.anchor = {
      node,
      key: pending.key,
      named: node,
      offset,
      keyOffset: offset,
      share: pending.share,
    }
  }

  /** Mark the row at the top of the view: the deepest row that crosses the top edge, else the first under it. */
  private mark() {
    const box = this.box
    if (!box) return
    const edge = box.getBoundingClientRect().top
    let crossing: Element | null = null
    let under: Element | null = null
    for (const node of Array.from(box.querySelectorAll(ANCHORS))) {
      const rect = node.getBoundingClientRect()
      if (rect.top > edge) {
        under = node
        break
      }
      if (rect.bottom > edge) crossing = node
    }
    const node = crossing ?? under
    this.anchor = node ? this.anchorAt(node) : null
  }

  private anchorAt(node: Element): Anchor {
    const named = node.closest(KEYED)
    const offset = this.offsetOf(node)
    return named
      ? {
          node,
          offset,
          key: keyOf(named),
          named,
          keyOffset: named === node ? offset : this.offsetOf(named),
        }
      : { node, offset, keyOffset: offset }
  }

  private offsetOf(node: Element): number {
    const box = this.box
    if (!box) return 0
    return node.getBoundingClientRect().top - box.getBoundingClientRect().top
  }

  private maxTop(): number {
    const box = this.box
    return box ? Math.max(0, box.scrollHeight - box.clientHeight) : 0
  }

  private pin() {
    const box = this.box
    if (!box) return
    this.setExtra(0)
    this.scrollTo(box.scrollHeight)
  }

  private scrollTo(top: number) {
    const box = this.box
    if (!box) return
    box.scrollTop = top
    this.top = box.scrollTop
  }

  private setExtra(height: number) {
    const box = this.box
    if (!box || height === this.extra) return
    if (this.extra === 0) this.basePadding = getComputedStyle(box).paddingBottom || "0px"
    this.extra = height
    box.style.paddingBottom = height > 0 ? `calc(${this.basePadding} + ${height}px)` : ""
  }

  private measureUnder(): number {
    const box = this.box
    if (!box) return 0
    return box.scrollHeight - this.extra - box.scrollTop - box.clientHeight
  }
}
