/**
 * The outline of a workflow document while somebody types it: which list and
 * which step each line belongs to, and the keys that the step has. A YAML
 * parser refuses a half-written line, so this reads lines and columns alone.
 * It refuses nothing, and the daemon's parser says what is wrong.
 */

/** The keys whose value is a list of entries. */
type EntryList = "steps" | "subflow" | "parallel"

export interface OutlineKey {
  name: string
  line: number
  /** The text after the colon, and the column it starts in. */
  value: string
  valueColumn: number
  /** The `- ` items below the key, for a list with one line for each word. */
  items: { line: number; value: string }[]
}

/** One mapping: the top of the document, a step, a member or an include. */
export interface OutlineEntry {
  /** The list that holds it, or null for the top of the document. */
  list: OutlineList | null
  /** The column of its keys, or null before the first key. */
  indent: number | null
  keys: OutlineKey[]
}

export interface OutlineList {
  kind: EntryList
  entries: OutlineEntry[]
}

/** What one line is. */
type OutlineLine =
  /** `key: value`, with or without a `- ` before it. */
  | { kind: "key"; entry: OutlineEntry; key: OutlineKey; column: number }
  /** The start of a key that has no colon yet, or an empty line. */
  | { kind: "key-start"; entry: OutlineEntry }
  /** `- ` in a list of entries, with no key yet. */
  | { kind: "entry-start"; list: OutlineList; entry: OutlineEntry }
  /** `- word` in the list of a key such as `ranks`. */
  | { kind: "item"; entry: OutlineEntry; key: OutlineKey; column: number }
  /** A comment, or a part of a text. */
  | { kind: "text" }

const ENTRY_LISTS: readonly string[] = ["steps", "subflow", "parallel"]
const WORD_LISTS: readonly string[] = ["skills", "ranks", "gate"]
const KEY = /^([A-Za-z][\w-]*)\s*:(?:\s+|$)/

type Open = { entry: OutlineEntry } | { list: OutlineList; column: number }

/** A value without its quotes and without the comment after it. */
function plain(value: string): string {
  const text = value.replace(/(?:^|\s+)#.*$/, "").trim()
  return /^(["']).*\1$/.test(text) ? text.slice(1, -1) : text
}

export function keyOf(entry: OutlineEntry, name: string): OutlineKey | undefined {
  return entry.keys.find((key) => key.name === name)
}

/** The text of the key `name` of `entry`, or "" where it has none. */
export function textOf(entry: OutlineEntry, name: string): string {
  return plain(keyOf(entry, name)?.value ?? "")
}

/**
 * The top entry and what each line of `doc` is. The cursor is at `cursor` of
 * the line `at`: where that line is empty, the column of the cursor says which
 * entry a key there would belong to.
 */
export function outlineOf(
  doc: string,
  at: number,
  cursor: number,
): { top: OutlineEntry; lines: OutlineLine[] } {
  const top: OutlineEntry = { list: null, indent: 0, keys: [] }
  const open: Open[] = [{ entry: top }]
  const lines: OutlineLine[] = []
  /** The column of the key whose `|` or `>` text the lines belong to. */
  let literal: number | null = null

  function innermost(): Open {
    return open[open.length - 1] ?? { entry: top }
  }

  /** Close each part that a line in `column` is outside of. */
  function closeTo(column: number, dash: boolean) {
    for (;;) {
      const part = innermost()
      if (open.length === 1) return
      if ("list" in part) {
        if (dash ? part.column <= column : part.column < column) return
      } else if (part.entry.indent === null || part.entry.indent <= column) return
      open.pop()
    }
  }

  function addKey(entry: OutlineEntry, line: number, column: number, text: string): OutlineLine {
    const match = KEY.exec(text)
    if (!match) return { kind: "key-start", entry }
    const key: OutlineKey = {
      name: match[1] ?? "",
      line,
      value: text.slice(match[0].length),
      valueColumn: column + match[0].length,
      items: [],
    }
    entry.keys.push(key)
    if (/^[|>][-+\d]*\s*(?:#.*)?$/.test(key.value)) literal = column
    return { kind: "key", entry, key, column }
  }

  function readEntry(list: OutlineList, line: number, column: number, text: string): OutlineLine {
    const entry: OutlineEntry = { list, indent: null, keys: [] }
    list.entries.push(entry)
    open.push({ entry })
    if (text.startsWith("{")) {
      entry.indent = column
      for (const pair of text.matchAll(/([a-z][\w-]*):\s+(\[[^\]]*\]|[^,{}]*)/g)) {
        const [whole, name = "", value = ""] = pair
        const valueColumn = column + (pair.index ?? 0) + whole.length - value.length
        entry.keys.push({ name, line, value, valueColumn, items: [] })
      }
      return { kind: "text" }
    }
    if (!KEY.test(text)) return { kind: "entry-start", list, entry }
    entry.indent = column
    return addKey(entry, line, column, text)
  }

  function readLine(text: string, line: number): OutlineLine {
    const blank = text.trim() === ""
    if (blank && line !== at) return { kind: "text" }
    const column = blank ? cursor : text.length - text.trimStart().length
    if (literal !== null && column > literal) return { kind: "text" }
    if (!blank) literal = null
    const body = text.trimStart()
    if (body.startsWith("#")) return { kind: "text" }

    const dash = /^-(?:\s+|$)/.exec(body)
    closeTo(column, dash !== null)
    const part = innermost()
    if (dash) {
      const rest = body.slice(dash[0].length)
      const restColumn = column + dash[0].length
      if ("list" in part) {
        return part.column === column
          ? readEntry(part.list, line, restColumn, rest)
          : { kind: "text" }
      }
      const key = part.entry.keys[part.entry.keys.length - 1]
      if (!key || plain(key.value) !== "") return { kind: "text" }
      if (WORD_LISTS.includes(key.name)) {
        key.items.push({ line, value: plain(rest) })
        return { kind: "item", entry: part.entry, key, column: restColumn }
      }
      if (!ENTRY_LISTS.includes(key.name)) return { kind: "text" }
      const list: OutlineList = { kind: key.name as EntryList, entries: [] }
      open.push({ list, column })
      return readEntry(list, line, restColumn, rest)
    }
    if ("list" in part) return { kind: "text" }
    const { entry } = part
    if (entry.indent === null && entry.list) {
      if (blank) return { kind: "entry-start", list: entry.list, entry }
      entry.indent = column
    }
    if (entry.indent !== column) return { kind: "text" }
    return blank ? { kind: "key-start", entry } : addKey(entry, line, column, body)
  }

  for (const [line, text] of doc.split("\n").entries()) lines.push(readLine(text, line))
  return { top, lines }
}
