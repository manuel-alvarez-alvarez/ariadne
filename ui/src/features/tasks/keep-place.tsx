/**
 * Keeps the reader's place in a file as cards arrive in it: a thread the forge
 * answers late, or a new explanation, can stand above what the reader reads.
 * The browser's own scroll anchoring does not help: the editor turns it off,
 * and WebKit has none.
 */

import { Component, type ReactNode } from "react"

/** What stands in a file, top to bottom: its lines, and the cards between and above them. */
const ROWS = ".cm-line, .cm-deletedLine, .cm-inlineBlock, [data-group], [data-line]"

interface Place {
  row: Element
  top: number
  box: Element
}

function scrollBoxOf(element: Element): Element | undefined {
  for (let at = element.parentElement; at; at = at.parentElement) {
    if (at.scrollHeight > at.clientHeight && /auto|scroll/.test(getComputedStyle(at).overflowY)) {
      return at
    }
  }
  return undefined
}

interface KeepPlaceProps {
  /** The cards of the file: a change of them is what must not move the reader. */
  cards: unknown
  /** What the reader asked to see. A new one moves the view, so no place is kept. */
  ask: unknown
  children: ReactNode
}

/** A class, for the one step React has between a render and the change of the page. */
export class KeepPlace extends Component<KeepPlaceProps> {
  private pane: HTMLDivElement | null = null

  override getSnapshotBeforeUpdate(previous: KeepPlaceProps): Place | null {
    if (previous.cards === this.props.cards || previous.ask !== this.props.ask) return null
    const box = this.pane && scrollBoxOf(this.pane)
    if (!this.pane || !box) return null
    // The tabs of the panel cover the top of the box, by its scroll padding.
    const covered = Number.parseFloat(getComputedStyle(box).scrollPaddingTop) || 0
    const edge = box.getBoundingClientRect().top + covered
    // The start of the file is in view: what arrives there is for the reader to see.
    if (this.pane.getBoundingClientRect().top >= edge) return null
    for (const row of this.pane.querySelectorAll(ROWS)) {
      const { top, bottom } = row.getBoundingClientRect()
      if (bottom > edge) return { row, top, box }
    }
    return null
  }

  override componentDidUpdate(_props: KeepPlaceProps, _state: unknown, place: Place | null) {
    if (!place?.row.isConnected) return
    place.box.scrollTop += place.row.getBoundingClientRect().top - place.top
  }

  override render() {
    return (
      <div
        ref={(pane) => {
          this.pane = pane
        }}
      >
        {this.props.children}
      </div>
    )
  }
}
