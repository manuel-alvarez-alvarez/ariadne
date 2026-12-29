/**
 * One file of a diff, in a read-only CodeMirror 6 view.
 *
 * The daemon hands over a unified diff, not the two files, so the documents
 * fed to `@codemirror/merge` are the file's hunks stitched together: the new
 * side is the editor's document, the old side is what the merge view compares
 * it against, and the deleted lines come back as its widgets. That buys real
 * syntax highlighting of the code — the alternative, colouring the raw `+`/`-`
 * text, cannot be highlighted at all — at the cost of the line numbers, which
 * the stitched document no longer implies and which are therefore carried
 * alongside it and fed to the gutters — two of them, the old file's numbers and
 * the new file's, so a line can be found in a checkout of either side.
 *
 * Everything is styled off the app's CSS variables so the viewer follows the
 * theme — the add/remove tints included, which is why nothing here spells a
 * colour out per mode.
 */

import { javascript } from "@codemirror/lang-javascript"
import { json } from "@codemirror/lang-json"
import { markdown } from "@codemirror/lang-markdown"
import { rust } from "@codemirror/lang-rust"
import { syntaxHighlighting } from "@codemirror/language"
import { getChunks, getOriginalDoc, unifiedMergeView } from "@codemirror/merge"
import { Compartment, EditorState, type Extension, Facet, RangeSetBuilder } from "@codemirror/state"
import {
  type BlockInfo,
  Decoration,
  type DecorationSet,
  EditorView,
  GutterMarker,
  gutter,
  ViewPlugin,
  type ViewUpdate,
  WidgetType,
} from "@codemirror/view"
import { useTheme } from "next-themes"
import { type ReactNode, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react"
import { createPortal } from "react-dom"

import { HIGHLIGHT_STYLES } from "@/lib/highlight-style"

import { buildDiffDocuments, type DiffDocuments, type DiffFile } from "./diff-parse"

/** Beyond this many lines a single file is left to plain text. */
export const LARGE_FILE_LINES = 3000

const LANGUAGES: Record<string, () => Extension> = {
  cjs: () => javascript(),
  js: () => javascript(),
  json: () => json(),
  jsonc: () => json(),
  jsx: () => javascript({ jsx: true }),
  markdown: () => markdown(),
  md: () => markdown(),
  mjs: () => javascript(),
  mts: () => javascript({ typescript: true }),
  rs: () => rust(),
  ts: () => javascript({ typescript: true }),
  tsx: () => javascript({ typescript: true, jsx: true }),
}

/** The syntax of a file, by its extension; nothing where it is not one of ours. */
function languageFor(path: string): Extension[] {
  const extension = path.split(".").pop()?.toLowerCase() ?? ""
  const language = LANGUAGES[extension]
  return language ? [language()] : []
}

/**
 * The order of the block widgets around one line, top to bottom. The merge
 * view draws its deleted lines at side -1, which is not ours to choose.
 */
const WIDGET_SIDE = { hunkHeader: -2, aboveLine: 0, belowLine: 1 }

/** The `@@ -1,4 +1,5 @@` line, kept out of the document and shown above its hunk. */
class HunkHeaderWidget extends WidgetType {
  readonly header: string
  readonly heading: string

  constructor(header: string, heading: string) {
    super()
    this.header = header
    this.heading = heading
  }

  override eq(other: HunkHeaderWidget): boolean {
    return other.header === this.header && other.heading === this.heading
  }

  override toDOM(): HTMLElement {
    const element = document.createElement("div")
    element.className = "cm-hunkHeader"
    const range = document.createElement("span")
    range.className = "cm-hunkRange"
    range.textContent = this.header.replace(/ @@.*$/, " @@")
    element.appendChild(range)
    if (this.heading) {
      const heading = document.createElement("span")
      heading.className = "cm-hunkHeading"
      heading.textContent = this.heading
      element.appendChild(heading)
    }
    return element
  }
}

/**
 * A block widget above the first line of every hunk. The offsets are computed
 * from the document text rather than from an `EditorState`, so the decorations
 * can be part of the state the view is created with.
 */
function hunkHeaderDecorations(docs: DiffDocuments): DecorationSet {
  const lengths = docs.doc.length === 0 ? [] : docs.doc.split("\n").map((line) => line.length)
  const offsets: number[] = []
  let offset = 0
  for (const length of lengths) {
    offsets.push(offset)
    offset += length + 1
  }

  const builder = new RangeSetBuilder<Decoration>()
  for (const hunk of docs.hunkStarts) {
    const at = offsets[hunk.line] ?? docs.doc.length
    builder.add(
      at,
      at,
      Decoration.widget({
        widget: new HunkHeaderWidget(hunk.header, hunk.heading),
        block: true,
        side: WIDGET_SIDE.hunkHeader,
      }),
    )
  }
  return builder.finish()
}

/** A block of the app's own between the lines of the diff: a step's card, a review thread. */
export interface InlineBlock {
  /** Names the block, and keeps what it holds as the diff is drawn again. */
  key: string
  /** The line it belongs to, by its number on `side`. The diff must show it (`showsLine`). */
  side: "old" | "new"
  line: number
  place: "above" | "below"
  content: ReactNode
}

/**
 * The place of an inline block in the document. The block is React's: its
 * content is drawn through a portal into `host`, an element that outlives the
 * widget, so the editor can drop the widget out of view and draw it again.
 */
class InlineBlockWidget extends WidgetType {
  readonly host: HTMLElement

  constructor(host: HTMLElement) {
    super()
    this.host = host
  }

  override eq(other: InlineBlockWidget): boolean {
    return other.host === this.host
  }

  override toDOM(): HTMLElement {
    return this.host
  }
}

/** An inline block at a deleted line, which is in a widget of the merge view. */
interface DeletedLineBlock {
  host: HTMLElement
  /** Where the widget of the deleted lines sits in the document. */
  chunk: number
  /** The line of the widget, from 0. */
  line: number
  place: InlineBlock["place"]
}

const deletedLineBlocks = Facet.define<readonly DeletedLineBlock[], readonly DeletedLineBlock[]>({
  combine: (values) => values.flat(),
})

/**
 * The document line a block's line is drawn at, and whether the line is a
 * deleted one, which the merge view draws in a widget above that line.
 */
function lineOf(
  docs: DiffDocuments,
  { side, line }: Pick<InlineBlock, "side" | "line">,
): { index: number; deleted: boolean } | undefined {
  const index = (side === "new" ? docs.lineNumbers : docs.oldLineNumbers).indexOf(line)
  if (index >= 0) return { index, deleted: false }
  if (side === "new") return undefined
  const deleted = docs.originalDocLines[docs.originalLineNumbers.indexOf(line)]
  return deleted === undefined ? undefined : { index: deleted, deleted: true }
}

/** Where each block goes: a widget of its own, or a place among the deleted lines of one. */
function inlineBlocks(
  state: EditorState,
  docs: DiffDocuments,
  blocks: readonly InlineBlock[],
  hostOf: (key: string) => HTMLElement,
): Extension {
  const chunks = getChunks(state)?.chunks ?? []
  const deleted: DeletedLineBlock[] = []
  const starts: number[] = []
  let offset = 0
  for (const line of docs.doc.split("\n")) {
    starts.push(offset)
    offset += line.length + 1
  }
  const widgets = blocks.flatMap((block) => {
    const at = lineOf(docs, block)
    if (!at) return []
    const start = starts[at.index]
    const next = starts[at.index + 1]
    const end = next === undefined ? docs.doc.length : next - 1
    const host = hostOf(block.key)
    if (at.deleted) {
      const original = getOriginalDoc(state)
      const line = docs.originalLineNumbers.indexOf(block.line) + 1
      const from = original.line(line).from
      const chunk = chunks.find(
        (one) => one.fromA < one.toA && one.fromA <= from && from <= one.endA,
      )
      if (chunk) {
        const first = original.lineAt(chunk.fromA).number
        deleted.push({ host, chunk: chunk.fromB, line: line - first, place: block.place })
        return []
      }
      // The merge view matched the line with a kept one: the block goes where git deleted it.
    }
    const [position, side] =
      at.deleted || block.place === "above"
        ? [start ?? docs.doc.length, WIDGET_SIDE.aboveLine]
        : [end, WIDGET_SIDE.belowLine]
    const widget = new InlineBlockWidget(host)
    return [Decoration.widget({ widget, block: true, side }).range(position)]
  })
  return [EditorView.decorations.of(Decoration.set(widgets, true)), deletedLineBlocks.of(deleted)]
}

/** The widgets of deleted lines that are drawn now, each with its lines. */
function deletedChunks(view: EditorView): { dom: HTMLElement; lines: HTMLElement[] }[] {
  return [...view.contentDOM.querySelectorAll<HTMLElement>(".cm-deletedChunk")].flatMap((dom) => {
    const lines = [...dom.querySelectorAll<HTMLElement>(":scope > .cm-deletedLine")]
    return lines.length > 0 ? [{ dom, lines }] : []
  })
}

/**
 * Puts the blocks of deleted lines between those lines. The merge view draws
 * the lines deleted together as one widget, where no decoration can reach, and
 * keeps the element it drew: what stands in it stays until this moves it.
 */
function placeAmongDeleted(view: EditorView) {
  const blocks = view.state.facet(deletedLineBlocks)
  let moved = false
  for (const { dom, lines } of deletedChunks(view)) {
    const chunk = view.posAtDOM(dom)
    const hostsAt = (line: number, place: InlineBlock["place"]) =>
      blocks.flatMap((block) =>
        block.chunk === chunk && block.line === line && block.place === place ? [block.host] : [],
      )
    const wanted = lines.flatMap((line, index) => [
      ...hostsAt(index, "above"),
      line,
      ...hostsAt(index, "below"),
    ])
    if (
      wanted.length === dom.children.length &&
      wanted.every((element, index) => element === dom.children[index])
    ) {
      continue
    }
    dom.replaceChildren(...wanted)
    moved = true
  }
  if (moved) view.requestMeasure()
}

/**
 * Fits the inline blocks and what is around them. A block is as wide as the
 * part of the editor that shows, beside the gutters: an unwrapped line makes
 * the content wider than that. A block among deleted lines moves the ones
 * below it, so each old number takes the height of its line and what follows.
 */
const inlineLayout = ViewPlugin.fromClass(
  class {
    constructor(view: EditorView) {
      this.measure(view)
    }

    update(update: ViewUpdate) {
      if (update.geometryChanged || update.viewportChanged) this.measure(update.view)
    }

    docViewUpdate(view: EditorView) {
      placeAmongDeleted(view)
    }

    measure(view: EditorView) {
      view.requestMeasure({
        key: this,
        read: () => {
          const gutters = view.scrollDOM.querySelector<HTMLElement>(".cm-gutters")?.offsetWidth ?? 0
          const chunks = deletedChunks(view).map(({ dom, lines }) => {
            const tops = lines.map((line) => line.getBoundingClientRect().top)
            const end = lines.at(-1)?.getBoundingClientRect().bottom ?? 0
            return {
              lead: (tops[0] ?? 0) - dom.getBoundingClientRect().top,
              heights: tops.map((top, index) => (tops[index + 1] ?? end) - top),
            }
          })
          return { gutters, width: view.scrollDOM.clientWidth - gutters, chunks }
        },
        write: ({ gutters, width, chunks }) => {
          const columns = view.dom.querySelectorAll<HTMLElement>(".cm-deletedLineNumbers")
          chunks.forEach(({ lead, heights }, at) => {
            const column = columns[at]
            if (!column) return
            column.style.paddingTop = `${lead}px`
            heights.forEach((height, index) => {
              const number = column.children[index]
              if (number instanceof HTMLElement) number.style.height = `${height}px`
            })
          })
          view.dom.style.setProperty("--inline-left", `${gutters}px`)
          view.dom.style.setProperty("--inline-width", `${width}px`)
        },
      })
    }
  },
)

/**
 * A file with one side alone is every line added, or every line deleted. Saying that with a
 * line decoration rather than a merge view avoids the empty deleted chunk the
 * merge view would otherwise draw above the first line.
 */
function wholeSideDecorations(
  docs: DiffDocuments,
  tint: "cm-addedLine" | "cm-removedLine",
): DecorationSet {
  const builder = new RangeSetBuilder<Decoration>()
  let offset = 0
  for (const line of docs.doc.split("\n")) {
    builder.add(offset, offset, Decoration.line({ class: tint }))
    offset += line.length + 1
  }
  return builder.finish()
}

/**
 * A deleted file has no new side to show, so its old lines are the document.
 * The merge view would draw them as one widget, with no place between two.
 */
function oldSideAlone(docs: DiffDocuments): DiffDocuments {
  return {
    ...docs,
    doc: docs.original,
    original: "",
    lineNumbers: [],
    oldLineNumbers: docs.originalLineNumbers,
    lineCount: docs.originalLineNumbers.length,
  }
}

/** A range of lines of a file, on the old or the new side of its diff. */
export interface DiffFocus {
  side: "old" | "new"
  start: number
  end: number
  /** The key of an inline block to bring into view, in place of the first line. */
  block?: string
}

/**
 * The lines of the document a focus names: the new side's own, or the old
 * side's context lines. A range of deleted lines is not in the document, so it
 * falls to the first line at or after it, else the last.
 */
function focusLines(docs: DiffDocuments, focus: DiffFocus): number[] {
  const numbers = focus.side === "new" ? docs.lineNumbers : docs.oldLineNumbers
  const inside = numbers.flatMap((number, index) =>
    number !== null && number >= focus.start && number <= focus.end ? [index] : [],
  )
  if (inside.length > 0) return inside
  const after = numbers.findIndex((number) => number !== null && number >= focus.start)
  const last = numbers.length - 1
  return last < 0 ? [] : [after >= 0 ? after : last]
}

function focusDecorations(docs: DiffDocuments, lines: number[]): DecorationSet {
  const offsets: number[] = []
  let offset = 0
  for (const line of docs.doc.split("\n")) {
    offsets.push(offset)
    offset += line.length + 1
  }
  const builder = new RangeSetBuilder<Decoration>()
  for (const line of lines) {
    const at = offsets[line]
    if (at !== undefined) builder.add(at, at, Decoration.line({ class: "cm-focusLine" }))
  }
  return builder.finish()
}

/** One number in a line-number column; empty where the line has none. */
class NumberMarker extends GutterMarker {
  readonly text: string

  constructor(text: string) {
    super()
    this.text = text
  }

  override eq(other: NumberMarker): boolean {
    return other.text === this.text
  }

  override toDOM(): Text {
    return document.createTextNode(this.text)
  }
}

/**
 * The old numbers of one deleted chunk, stacked beside the widget the merge
 * view draws it in.
 *
 * A gutter can only put *one* marker next to a block widget, and the widget is
 * a whole chunk of deleted lines, so the marker is the column: one line per
 * deleted line, in the same size and line height as the widget's own.
 * `inlineLayout` then gives each the height its line has, which a fold or a
 * block below the line makes taller.
 */
class DeletedNumbersMarker extends GutterMarker {
  readonly numbers: readonly number[]

  constructor(numbers: readonly number[]) {
    super()
    this.numbers = numbers
  }

  override eq(other: DeletedNumbersMarker): boolean {
    return (
      other.numbers.length === this.numbers.length &&
      other.numbers.every((number, index) => number === this.numbers[index])
    )
  }

  override toDOM(): HTMLElement {
    const element = document.createElement("div")
    element.className = "cm-deletedLineNumbers"
    for (const number of this.numbers) {
      const line = element.appendChild(document.createElement("div"))
      line.textContent = String(number)
    }
    return element
  }
}

/**
 * The old numbers a deletion widget stands for, or `null` for any other block
 * widget — the hunk headers and the inline blocks above, and the empty deletion the merge view draws
 * for a chunk that deleted nothing.
 *
 * The widget itself carries no chunk, so the chunk is the one that starts where
 * the widget sits; the lines it deleted are that chunk's range of the *old*
 * document, and `originalLineNumbers` is what turns those into the numbers the
 * old file has.
 */
function deletedNumbers(
  docs: DiffDocuments,
  view: EditorView,
  widget: WidgetType,
  block: BlockInfo,
): GutterMarker | null {
  if (widget instanceof HunkHeaderWidget || widget instanceof InlineBlockWidget) return null
  const chunk = getChunks(view.state)?.chunks.find((one) => one.fromB === block.from)
  if (!chunk || chunk.fromA >= chunk.toA) return null

  const original = getOriginalDoc(view.state)
  const from = original.lineAt(chunk.fromA).number
  const to = original.lineAt(chunk.endA).number
  const numbers = docs.originalLineNumbers.slice(from - 1, to)
  return numbers.length > 0 ? new DeletedNumbersMarker(numbers) : null
}

/**
 * The two line-number columns, old before new, in the order a unified diff is
 * read.
 *
 * Both are hand-rolled rather than `lineNumbers()`, which numbers the document
 * it is in: this document is the *new* side of the stitched hunks, so neither
 * column can be inferred from it and both are looked up in the arrays
 * `buildDiffDocuments` carries alongside. The widest number of each column is
 * its spacer, so a column keeps its width while the view is scrolled instead of
 * resizing under whatever happens to be on screen.
 */
function numberGutters(docs: DiffDocuments): Extension {
  const numberAt = (numbers: readonly (number | null)[], view: EditorView, line: BlockInfo) =>
    new NumberMarker(String(numbers[view.state.doc.lineAt(line.from).number - 1] ?? ""))
  // Folded rather than spread into `Math.max`: the array is one entry per line
  // of a file, and an argument list that long is a stack overflow rather than a
  // number.
  const spacer = (numbers: readonly (number | null)[]) =>
    new NumberMarker(
      String(numbers.reduce<number>((widest, number) => Math.max(widest, number ?? 0), 0)),
    )

  return [
    gutter({
      class: "cm-lineNumbers cm-oldLineNumbers",
      lineMarker: (view, line) => numberAt(docs.oldLineNumbers, view, line),
      widgetMarker: (view, widget, block) => deletedNumbers(docs, view, widget, block),
      initialSpacer: () => spacer(docs.originalLineNumbers),
    }),
    gutter({
      class: "cm-lineNumbers cm-newLineNumbers",
      lineMarker: (view, line) => numberAt(docs.lineNumbers, view, line),
      initialSpacer: () => spacer(docs.lineNumbers),
    }),
  ]
}

/**
 * The whole viewer's styling. Both themes share it: every colour is a token
 * that already resolves to the right value for the mode the app is in, so the
 * only thing left for the theme to say is which mode that is — `darkTheme`
 * below, which is what CodeMirror's own defaults key off.
 */
const diffTheme = EditorView.theme({
  "&": {
    backgroundColor: "transparent",
    color: "var(--foreground)",
    fontSize: "12px",
  },
  "&.cm-focused": { outline: "none" },
  ".cm-scroller": {
    fontFamily: "var(--font-mono)",
    lineHeight: "1.55",
  },
  ".cm-content": { padding: "0" },
  ".cm-line": { padding: "0 0.75rem" },
  ".cm-gutters": {
    backgroundColor: "transparent",
    borderRight: "1px solid var(--border)",
    color: "color-mix(in oklab, var(--muted-foreground) 80%, transparent)",
    userSelect: "none",
  },
  // Two columns of numbers, so each one is tighter than a lone gutter would
  // be: the pair still has to fit a panel 48rem wide.
  ".cm-lineNumbers .cm-gutterElement": {
    padding: "0 0.375rem",
    minWidth: "2ch",
    textAlign: "right",
  },
  ".cm-oldLineNumbers .cm-gutterElement": { paddingLeft: "0.75rem" },
  ".cm-newLineNumbers .cm-gutterElement": { paddingRight: "0.5rem" },
  // The stack of old numbers beside a deleted chunk: the widget's lines are
  // the content's own, so the column only has to match their tint.
  ".cm-oldLineNumbers .cm-deletedLineNumbers": { backgroundColor: "var(--diff-remove-soft)" },
  ".cm-cursor, .cm-dropCursor": { display: "none" },
  ".cm-hunkHeader": {
    display: "flex",
    gap: "0.75rem",
    padding: "0.25rem 0.75rem",
    borderTop: "1px solid var(--border)",
    backgroundColor: "color-mix(in oklab, var(--muted) 60%, transparent)",
    color: "var(--muted-foreground)",
    fontSize: "11px",
  },
  ".cm-hunkHeader:first-child": { borderTop: "none" },
  ".cm-hunkHeading": { opacity: "0.75" },
  // The merge extension's accept/reject buttons have nothing to act on here.
  ".cm-deletedChunk .cm-chunkButtons": { display: "none" },
  "&.cm-merge-b .cm-changedLine, .cm-inlineChangedLine, .cm-addedLine": {
    backgroundColor: "var(--diff-add-soft)",
  },
  "&.cm-merge-b .cm-changedText": { background: "var(--diff-add-strong)" },
  ".cm-deletedChunk": { backgroundColor: "var(--diff-remove-soft)", paddingLeft: "0" },
  ".cm-deletedChunk .cm-deletedLine": { padding: "0 0.75rem" },
  ".cm-deletedChunk .cm-deletedText": { background: "var(--diff-remove-strong)" },
  ".cm-removedLine": { backgroundColor: "var(--diff-remove-soft)" },
  ".cm-changeGutter": { display: "none" },
  // Prose between the lines of code: in view whatever the sideways scroll.
  ".cm-inlineBlock": {
    position: "sticky",
    left: "var(--inline-left, 0)",
    width: "var(--inline-width, auto)",
    boxSizing: "border-box",
    padding: "0.375rem 0.75rem",
    fontFamily: "var(--font-sans)",
    whiteSpace: "normal",
    overflowWrap: "break-word",
    cursor: "auto",
  },
  // The tint is of the deleted lines, not of what stands between two.
  ".cm-deletedChunk .cm-inlineBlock": { backgroundColor: "var(--background)" },
  ".cm-focusLine": {
    boxShadow: "inset 3px 0 0 var(--ring)",
    backgroundColor: "color-mix(in oklab, var(--ring) 18%, transparent)",
  },
})

const NO_BLOCKS: readonly InlineBlock[] = []

export function DiffEditor({
  file,
  wrap,
  focus,
  blocks = NO_BLOCKS,
}: {
  file: DiffFile
  wrap: boolean
  /** A range to mark and scroll into view once the file is drawn; a new object asks again. */
  focus?: DiffFocus
  /** What to draw between the lines; one whose line the diff does not show is left out. */
  blocks?: readonly InlineBlock[]
}) {
  const { resolvedTheme } = useTheme()
  const dark = resolvedTheme === "dark"
  const host = useRef<HTMLDivElement | null>(null)
  // By its count of lines: a side of one blank line has no text, and is there.
  const { docs, oneSide } = useMemo(() => {
    const built = buildDiffDocuments(file)
    if (built.originalLineNumbers.length === 0) return { docs: built, oneSide: "added" as const }
    if (built.lineCount > 0) return { docs: built, oneSide: undefined }
    return { docs: oldSideAlone(built), oneSide: "deleted" as const }
  }, [file])
  const path = file.newPath ?? file.oldPath ?? ""

  const [hosts] = useState(() => new Map<string, HTMLElement>())
  const hostOf = useMemo(
    () => (key: string) => {
      const held = hosts.get(key)
      if (held) return held
      const made = document.createElement("div")
      made.className = "cm-inlineBlock"
      hosts.set(key, made)
      return made
    },
    [hosts],
  )
  // The blocks change with no new editor, which would lose the reader's place.
  const [inline] = useState(() => new Compartment())
  const editor = useRef<{ view: EditorView; docs: DiffDocuments } | null>(null)
  const drawn = useRef(blocks)
  drawn.current = blocks
  const show = useMemo(
    () => (view: EditorView, shown: readonly InlineBlock[]) => {
      view.dispatch({ effects: inline.reconfigure(inlineBlocks(view.state, docs, shown, hostOf)) })
      // Blocks among deleted lines alone redraw nothing, so the editor does not say so.
      placeAmongDeleted(view)
    },
    [docs, hostOf, inline],
  )

  useEffect(() => {
    const parent = host.current
    if (!parent) return

    const focused = focus ? focusLines(docs, focus) : []

    const view = new EditorView({
      parent,
      state: EditorState.create({
        doc: docs.doc,
        extensions: [
          EditorState.readOnly.of(true),
          EditorView.editable.of(false),
          // Unwrapped, a long line scrolls the editor sideways instead of
          // folding — which is the point of the toggle on a wide diff.
          ...(wrap ? [EditorView.lineWrapping] : []),
          numberGutters(docs),
          EditorView.decorations.of(hunkHeaderDecorations(docs)),
          inline.of([]),
          inlineLayout,
          EditorView.decorations.of(focusDecorations(docs, focused)),
          diffTheme,
          EditorView.darkTheme.of(dark),
          ...HIGHLIGHT_STYLES[dark ? "dark" : "light"].map((style) => syntaxHighlighting(style)),
          ...languageFor(path),
          // Nothing to compare: the file is new, or deleted, or its hunks only add or only delete.
          oneSide
            ? EditorView.decorations.of(
                wholeSideDecorations(
                  docs,
                  oneSide === "deleted" ? "cm-removedLine" : "cm-addedLine",
                ),
              )
            : unifiedMergeView({
                original: docs.original,
                mergeControls: false,
                gutter: false,
              }),
        ],
      }),
    })
    editor.current = { view, docs }
    show(view, drawn.current)
    const key = focus?.block
    const target = drawn.current.find((block) => block.key === key)
    // A block that is not of this editor is the caller's to bring into view.
    const at = target ? lineOf(docs, target)?.index : key === undefined ? focused[0] : undefined
    const first = at === undefined ? undefined : Math.min(at, view.state.doc.lines - 1)
    let frame: number | undefined
    if (first !== undefined) {
      view.dispatch({
        effects: EditorView.scrollIntoView(view.state.doc.line(first + 1).from, {
          y: "start",
          yMargin: 48,
        }),
      })
    }
    if (target) {
      // The editor scrolls to a line in its own frame, asked for first. The
      // block is drawn by then, and it can be taller than any margin.
      frame = requestAnimationFrame(() => hostOf(target.key).scrollIntoView({ block: "start" }))
    }
    return () => {
      if (frame !== undefined) cancelAnimationFrame(frame)
      editor.current = null
      view.destroy()
    }
  }, [docs, dark, path, oneSide, wrap, focus, hostOf, inline, show])

  // Before the frame paints, and before `KeepPlace` around it looks where the lines went.
  useLayoutEffect(() => {
    // An editor of an older diff is about to go, and has other lines.
    if (editor.current?.docs === docs) show(editor.current.view, blocks)
  }, [docs, blocks, show])

  return (
    <div ref={host}>
      {blocks.map((block) => createPortal(block.content, hostOf(block.key), block.key))}
    </div>
  )
}
