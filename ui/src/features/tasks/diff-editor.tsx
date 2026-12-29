/**
 * One file of a diff, in a read-only CodeMirror 6 view.
 *
 * The daemon hands over a unified diff, not the two files, so the document is
 * the new side of the file's hunks stitched together, and each deleted line is
 * a widget between two of its lines. That buys real syntax highlighting of the
 * code — the alternative, colouring the raw `+`/`-` text, cannot be highlighted
 * at all — at the cost of the line numbers, which the stitched document no
 * longer implies and which are therefore carried alongside it and fed to the
 * gutters — two of them, the old file's numbers and the new file's, so a line
 * can be found in a checkout of either side.
 *
 * The rows are the ones git wrote. `unifiedMergeView` is not used: it compares
 * the two sides again, and among repeated lines it can delete another line than
 * git did, so a card at a line would have no row to stand at.
 *
 * Everything is styled off the app's CSS variables so the viewer follows the
 * theme — the add/remove tints included, which is why nothing here spells a
 * colour out per mode.
 */

import { javascript } from "@codemirror/lang-javascript"
import { json } from "@codemirror/lang-json"
import { markdown } from "@codemirror/lang-markdown"
import { rust } from "@codemirror/lang-rust"
import { type LanguageSupport, syntaxHighlighting } from "@codemirror/language"
import { presentableDiff } from "@codemirror/merge"
import {
  Compartment,
  EditorState,
  type Extension,
  type Range,
  RangeSetBuilder,
} from "@codemirror/state"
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

import { highlight } from "@/lib/highlight"
import { HIGHLIGHT_STYLES } from "@/lib/highlight-style"

import {
  buildDiffDocuments,
  type DiffDocuments,
  type DiffFile,
  type DiffInsert,
} from "./diff-parse"

/** Beyond this many lines a single file is left to plain text. */
export const LARGE_FILE_LINES = 3000

const LANGUAGES: Record<string, () => LanguageSupport> = {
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
function languageFor(path: string): LanguageSupport | undefined {
  const extension = path.split(".").pop()?.toLowerCase() ?? ""
  return LANGUAGES[extension]?.()
}

/**
 * The order of the block widgets around one line, top to bottom. What stands
 * between two lines is in the order of the diff, all on one side. After the
 * last line of the document it goes below that line and the blocks of it.
 */
const WIDGET_SIDE = { between: -1, aboveLine: 0, belowLine: 1, afterLast: 2 }

/** A deleted block longer than this is not parsed for its colours. */
const HIGHLIGHT_DELETED_CHARS = 3000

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

/** Where each line of the document starts. */
function lineStarts(docs: DiffDocuments): number[] {
  const starts: number[] = []
  let offset = 0
  for (const line of docs.doc.split("\n")) {
    starts.push(offset)
    offset += line.length + 1
  }
  return starts
}

/** A run of text of a deleted line, with its classes. */
interface Span {
  text: string
  className: string
}

/** A range of characters, the end left out. */
interface TextRange {
  from: number
  to: number
}

/**
 * The deleted lines of one change as spans: the colours of its language, and a
 * mark on the ranges that changed.
 */
function deletedSpans(
  text: string,
  changed: readonly TextRange[],
  language: LanguageSupport | undefined,
  dark: boolean,
): Span[][] {
  const tokens =
    language && text.length <= HIGHLIGHT_DELETED_CHARS
      ? highlight(text, language, HIGHLIGHT_STYLES[dark ? "dark" : "light"])
      : [{ text, className: undefined }]
  let line: Span[] = []
  const lines = [line]
  let start = 0
  let next = 0
  for (const token of tokens) {
    const end = start + token.text.length
    for (let at = start; at < end; ) {
      if (text[at] === "\n") {
        line = []
        lines.push(line)
        at += 1
        continue
      }
      while ((changed[next]?.to ?? Number.POSITIVE_INFINITY) <= at) next += 1
      const range = changed[next]
      const marked = range !== undefined && range.from <= at
      const newline = text.indexOf("\n", at)
      const stop = Math.min(
        end,
        newline < 0 ? end : newline,
        (marked ? range.to : range?.from) ?? end,
      )
      const className = [token.className, marked && "cm-deletedText"].filter(Boolean).join(" ")
      line.push({ text: text.slice(at, stop), className })
      at = stop
    }
    start = end
  }
  return lines
}

/** One deleted line, which the document does not hold. */
class DeletedLineWidget extends WidgetType {
  readonly number: number
  /** The spans of the line, worked out when it is first drawn. */
  readonly spans: () => readonly Span[]

  constructor(number: number, spans: () => readonly Span[]) {
    super()
    this.number = number
    this.spans = spans
  }

  override toDOM(): HTMLElement {
    const element = document.createElement("div")
    element.className = "cm-deletedLine"
    const text = element.appendChild(document.createElement("del"))
    for (const { text: part, className } of this.spans()) {
      const span = text.appendChild(document.createElement("span"))
      span.className = className
      span.textContent = part
    }
    // A blank line has the height of one.
    if (!text.firstChild) text.appendChild(document.createElement("br"))
    return element
  }
}

/** A widget between two lines of the document, above line `line`. */
interface Between {
  line: number
  widget: HunkHeaderWidget | DeletedLineWidget
}

/** What an editor draws of a file beside its document and the inline blocks. */
interface DrawnRows {
  between: Between[]
  /** The tint of the added lines, and the mark on what changed in them. */
  added: DecorationSet
}

function drawRows(docs: DiffDocuments, path: string, dark: boolean): DrawnRows {
  const starts = lineStarts(docs)
  const language = languageFor(path)
  const added: Range<Decoration>[] = []
  const drawChange = (change: Extract<DiffInsert, { kind: "change" }>): Between[] => {
    const start = starts[change.line] ?? docs.doc.length
    const next = starts[change.line + change.added]
    const end = next === undefined ? docs.doc.length : next - 1
    const before = change.deleted.map((line) => line.text).join("\n")
    const after = change.added > 0 ? docs.doc.slice(start, end) : ""
    const changes = presentableDiff(before, after, { scanLimit: 500 })
    for (let line = change.line; line < change.line + change.added; line += 1) {
      added.push(Decoration.line({ class: "cm-changedLine" }).range(starts[line] ?? 0))
    }
    for (const { fromB, toB } of changes) {
      if (fromB < toB) {
        added.push(Decoration.mark({ class: "cm-changedText" }).range(start + fromB, start + toB))
      }
    }
    let lines: Span[][] | undefined
    const spansOf = (index: number) => {
      lines ??= deletedSpans(
        before,
        changes.flatMap(({ fromA, toA }) => (fromA < toA ? [{ from: fromA, to: toA }] : [])),
        language,
        dark,
      )
      return lines[index] ?? []
    }
    return change.deleted.map((line, index) => ({
      line: change.line,
      widget: new DeletedLineWidget(line.number, () => spansOf(index)),
    }))
  }
  const between = docs.inserts.flatMap((insert) =>
    insert.kind === "change"
      ? drawChange(insert)
      : [{ line: insert.line, widget: new HunkHeaderWidget(insert.header, insert.heading) }],
  )
  return { between, added: Decoration.set(added, true) }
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

/** The document line a block's line is, or stands above where it is a deleted one. */
function lineOf(
  docs: DiffDocuments,
  { side, line }: Pick<InlineBlock, "side" | "line">,
): number | undefined {
  const index = (side === "new" ? docs.lineNumbers : docs.oldLineNumbers).indexOf(line)
  if (index >= 0) return index
  if (side === "new") return undefined
  return docs.inserts.find(
    (insert) =>
      insert.kind === "change" && insert.deleted.some((deleted) => deleted.number === line),
  )?.line
}

/**
 * The hunk headers, the deleted lines and the inline blocks, each at its row.
 * They are one set, so a block of a deleted line can stand between two.
 */
function rowDecorations(
  docs: DiffDocuments,
  between: readonly Between[],
  blocks: readonly InlineBlock[],
  hostOf: (key: string) => HTMLElement,
): Extension {
  const starts = lineStarts(docs)
  const drawn = (widget: WidgetType, position: number, side: number) =>
    Decoration.widget({ widget, block: true, side }).range(position)
  const deleted = new Set(
    between.flatMap(({ widget }) => (widget instanceof DeletedLineWidget ? [widget.number] : [])),
  )
  const atDeleted = blocks.filter((block) => block.side === "old" && deleted.has(block.line))

  const rows = between.flatMap(({ line, widget }) => {
    const beside = (place: InlineBlock["place"]) =>
      widget instanceof DeletedLineWidget
        ? atDeleted
            .filter((block) => block.place === place && block.line === widget.number)
            .map((block) => new InlineBlockWidget(hostOf(block.key)))
        : []
    const last = line >= docs.lineCount
    const position = last ? docs.doc.length : (starts[line] ?? docs.doc.length)
    return [...beside("above"), widget, ...beside("below")].map((each) =>
      drawn(each, position, last ? WIDGET_SIDE.afterLast : WIDGET_SIDE.between),
    )
  })
  const cards = blocks.flatMap((block) => {
    const index = atDeleted.includes(block) ? undefined : lineOf(docs, block)
    if (index === undefined) return []
    const next = starts[index + 1]
    const widget = new InlineBlockWidget(hostOf(block.key))
    return block.place === "above"
      ? [drawn(widget, starts[index] ?? docs.doc.length, WIDGET_SIDE.aboveLine)]
      : [drawn(widget, next === undefined ? docs.doc.length : next - 1, WIDGET_SIDE.belowLine)]
  })
  // The sort keeps the order of the ones at one place.
  return EditorView.decorations.of(Decoration.set([...rows, ...cards], true))
}

/**
 * Fits the inline blocks. A block is as wide as the part of the editor that
 * shows, beside the gutters: an unwrapped line makes the content wider than that.
 */
const inlineLayout = ViewPlugin.fromClass(
  class {
    constructor(view: EditorView) {
      this.measure(view)
    }

    update(update: ViewUpdate) {
      if (update.geometryChanged || update.viewportChanged) this.measure(update.view)
    }

    measure(view: EditorView) {
      view.requestMeasure({
        key: this,
        read: () => {
          const gutters = view.scrollDOM.querySelector<HTMLElement>(".cm-gutters")?.offsetWidth ?? 0
          return { gutters, width: view.scrollDOM.clientWidth - gutters }
        },
        write: ({ gutters, width }) => {
          view.dom.style.setProperty("--inline-left", `${gutters}px`)
          view.dom.style.setProperty("--inline-width", `${width}px`)
        },
      })
    }
  },
)

/**
 * A file with one side alone is every line added, or every line deleted: a tint
 * on each, with no mark on what changed in it, which is all of it.
 */
function wholeSideDecorations(
  docs: DiffDocuments,
  tint: "cm-addedLine" | "cm-removedLine",
): DecorationSet {
  return Decoration.set(
    lineStarts(docs).map((start) => Decoration.line({ class: tint }).range(start)),
  )
}

/**
 * A file with no line on the new side has its old lines as the document, not
 * as widgets between the lines of an empty one.
 */
function oldSideAlone(docs: DiffDocuments): DiffDocuments {
  const lines: { number: number; text: string }[] = []
  const inserts: DiffInsert[] = []
  for (const insert of docs.inserts) {
    if (insert.kind === "hunk") inserts.push({ ...insert, line: lines.length })
    else lines.push(...insert.deleted)
  }
  return {
    ...docs,
    doc: lines.map((line) => line.text).join("\n"),
    lineNumbers: [],
    oldLineNumbers: lines.map((line) => line.number),
    inserts,
    lineCount: lines.length,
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
  const offsets = lineStarts(docs)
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

/** The old number of a deleted line, beside its widget and with its tint. */
class DeletedNumberMarker extends NumberMarker {
  override elementClass = "cm-deletedLineNumber"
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
      widgetMarker: (_view, widget) =>
        widget instanceof DeletedLineWidget ? new DeletedNumberMarker(String(widget.number)) : null,
      initialSpacer: () => new NumberMarker(String(docs.lastOldLine)),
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
  ".cm-oldLineNumbers .cm-deletedLineNumber": { backgroundColor: "var(--diff-remove-soft)" },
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
  ".cm-changedLine, .cm-addedLine": { backgroundColor: "var(--diff-add-soft)" },
  ".cm-changedText": { background: "var(--diff-add-strong)" },
  ".cm-deletedLine": { padding: "0 0.75rem", backgroundColor: "var(--diff-remove-soft)" },
  ".cm-deletedLine del": { textDecoration: "none" },
  ".cm-deletedText": { background: "var(--diff-remove-strong)" },
  ".cm-removedLine": { backgroundColor: "var(--diff-remove-soft)" },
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
    if (built.lastOldLine === 0) return { docs: built, oneSide: "added" as const }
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
  const editor = useRef<{ view: EditorView; docs: DiffDocuments; between: Between[] } | null>(null)
  const drawn = useRef(blocks)
  drawn.current = blocks

  useEffect(() => {
    const parent = host.current
    if (!parent) return

    const focused = focus ? focusLines(docs, focus) : []
    const { between, added } = drawRows(docs, path, dark)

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
          inline.of(rowDecorations(docs, between, drawn.current, hostOf)),
          inlineLayout,
          EditorView.decorations.of(focusDecorations(docs, focused)),
          diffTheme,
          EditorView.darkTheme.of(dark),
          ...HIGHLIGHT_STYLES[dark ? "dark" : "light"].map((style) => syntaxHighlighting(style)),
          languageFor(path) ?? [],
          // One side alone: the file is new, or deleted, or its hunks only add or only delete.
          EditorView.decorations.of(
            oneSide
              ? wholeSideDecorations(
                  docs,
                  oneSide === "deleted" ? "cm-removedLine" : "cm-addedLine",
                )
              : added,
          ),
        ],
      }),
    })
    editor.current = { view, docs, between }
    const key = focus?.block
    const target = drawn.current.find((block) => block.key === key)
    // A block that is not of this editor is the caller's to bring into view.
    const at = target ? lineOf(docs, target) : key === undefined ? focused[0] : undefined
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
  }, [docs, dark, path, oneSide, wrap, focus, hostOf, inline])

  // Before the frame paints, and before `KeepPlace` around it looks where the lines went.
  useLayoutEffect(() => {
    // An editor of an older diff is about to go, and has other lines.
    if (editor.current?.docs !== docs) return
    const { view, between } = editor.current
    view.dispatch({
      effects: inline.reconfigure(rowDecorations(docs, between, blocks, hostOf)),
    })
  }, [docs, blocks, hostOf, inline])

  return (
    <div ref={host}>
      {blocks.map((block) => createPortal(block.content, hostOf(block.key), block.key))}
    </div>
  )
}
