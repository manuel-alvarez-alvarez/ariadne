import { StreamLanguage, type StreamParser } from "@codemirror/language"

interface WorkflowState {
  /** The key whose value the text belongs to, or null before the first one. */
  key: string | null
  /** The column of that key. */
  indent: number
  /** Whether its value is a `|` or a `>` text, where `#` starts no comment. */
  literal: boolean
  /** How many `[` and `{` are open. */
  depth: number
}

/** The keys whose value is one line of text and not one word. */
const TEXT_KEYS = new Set(["description", "title"])

const KEY = /[A-Za-z][\w-]*(?=\s*:(?:\s|$))/

/** The kind of text that the value of `key` is. */
function kindOf(key: string | null): string {
  if (key === "name" || key === "include") return "variableName"
  if (key === "id" || key === "session") return "propertyName"
  return key !== null && TEXT_KEYS.has(key) ? "content" : "string"
}

const parser: StreamParser<WorkflowState> = {
  startState: () => ({ key: null, indent: 0, literal: false, depth: 0 }),
  token(stream, state) {
    if (stream.sol() && state.literal) {
      // A `|` or `>` text ends at the first line that is not deeper than its key.
      if (!/^\s*$/.test(stream.string) && stream.indentation() <= state.indent)
        state.literal = false
    }
    if (stream.eatSpace()) return null
    if (state.literal) {
      stream.skipToEnd()
      return "content"
    }
    const before = stream.string[stream.pos - 1]
    if (stream.peek() === "#" && (before === undefined || /\s/.test(before))) {
      stream.skipToEnd()
      return "comment"
    }
    const text = stream.string.slice(0, stream.pos)
    const startsEntry = /^\s*(?:-\s+)*$/.test(text)
    if (startsEntry && state.depth === 0 && stream.match(/-(?=\s|$)/)) return "punctuation"
    if (stream.match(/[[\]{}]/)) {
      const open = stream.current() === "[" || stream.current() === "{"
      state.depth = Math.max(0, state.depth + (open ? 1 : -1))
      return "bracket"
    }
    const continues = state.key !== null && TEXT_KEYS.has(state.key) && text.length > state.indent
    const opensKey = state.depth === 0 ? startsEntry : /[{,]\s*$/.test(text)
    if (opensKey && !(startsEntry && continues)) {
      const column = stream.column()
      if (stream.match(KEY)) {
        state.key = stream.current()
        state.indent = column
        return "keyword"
      }
    }
    if (stream.match(/[:,]/)) return "punctuation"
    if (stream.match(/[|>][-+\d]*\s*$/)) {
      state.literal = true
      return "punctuation"
    }
    if (stream.match(/"(?:[^"\\]|\\.)*"|'(?:[^']|'')*'/)) return kindOf(state.key)
    const value =
      state.depth > 0 ? /(?:[^\s,[\]{}]|\s+(?![#\s,[\]{}]|$))+/ : /(?:\S|\s+(?![#\s]|$))+/
    if (stream.match(value)) return kindOf(state.key)
    stream.next()
    return null
  },
}

/** The YAML of a workflow document, as the workflow editor shows it. */
export const workflowLanguage = StreamLanguage.define(parser)
