/**
 * The autocomplete and hover-help logic for the workflow document: a column's
 * key line (`skills:`, `ranks:`, `session:`, `gate:`), a rank, gate or session
 * value, and a skill name. Both read the whole document, so they see the
 * header, the earlier columns and the keys the current column already has,
 * as the parser in `ariadne-core` does. Kept pure and independent of CodeMirror so each rule is a function on
 * plain text, provable without a browser; `workflow-help-extensions.ts` is
 * the thin adapter that wires these into the editor.
 */

export interface SkillOption {
  name: string
  summary: string
}

interface WorkflowCompletionOption {
  label: string
  detail?: string
}

interface WorkflowCompletionMatch {
  from: number
  to: number
  options: WorkflowCompletionOption[]
}

interface WorkflowHoverMatch {
  from: number
  to: number
  text: string
}

const KEYS = ["skills", "ranks", "session", "gate"] as const
const RANK_VALUES = ["fast", "balanced", "frontier", "flagship", "local"] as const
const GATE_VALUES = ["committed", "pushed", "merged", "request-merged"] as const

/**
 * None of them staffs a task agent, so a save refuses them in `skills:` (workflows,
 * "Skills that a column can name").
 */
const FORBIDDEN_SKILLS = new Set(["orchestration", "pr-reviewer", "explainer"])

const KEY_HELP: Record<(typeof KEYS)[number], string> = {
  skills: "Names the skills this column's agent loads, comma-separated, from the skill catalog.",
  ranks:
    "Names the capability band for this column: fast, balanced, frontier, flagship and local, comma-separated and unordered.",
  session:
    "Names the earlier column; this column runs in the session of that column. That column has no session: key of its own, and this column has no ranks: key.",
  gate: "Names the work state required before this column completes: committed, pushed, merged or request-merged.",
}

const RANK_HELP: Record<(typeof RANK_VALUES)[number], string> = {
  flagship:
    "Flagship means the vendor's most capable and most costly model, for the hardest work only.",
  frontier: "Frontier means a highly capable model, for hard work.",
  balanced: "Balanced means the default for most tasks.",
  fast: "Fast means the cheapest model that still earns a task.",
  local: "Local means off the ladder, staffed only where a task names it.",
}

const GATE_HELP: Record<(typeof GATE_VALUES)[number], string> = {
  committed: "Committed means at least one commit past the base, with a clean worktree.",
  pushed: "Pushed means the remote holds the branch tip.",
  merged:
    "Merged means the supplied merge commit and the task branch are ancestors of the base branch.",
  "request-merged": "Request-merged means a fresh forge read says the task's request merged.",
}

function isRankValue(value: string): value is (typeof RANK_VALUES)[number] {
  return (RANK_VALUES as readonly string[]).includes(value)
}

function isGateValue(value: string): value is (typeof GATE_VALUES)[number] {
  return (GATE_VALUES as readonly string[]).includes(value)
}

function trailingWord(text: string): string {
  return /[a-z0-9-]*$/i.exec(text)?.[0] ?? ""
}

function leadingWord(text: string): string {
  return /^[a-z0-9-]*/i.exec(text)?.[0] ?? ""
}

/**
 * Every value named on a comma-separated line's value text (`skills:` or
 * `ranks:`), except the one in the segment the cursor sits in — that segment
 * is being typed, not finished, so it is a candidate rather than something
 * already claimed.
 */
function namedElsewhere(value: string, cursor: number): Set<string> {
  const names = new Set<string>()
  let start = 0
  for (let i = 0; i <= value.length; i++) {
    if (i === value.length || value[i] === ",") {
      if (!(start <= cursor && cursor <= i)) {
        const name = value.slice(start, i).trim()
        if (name) names.add(name)
      }
      start = i + 1
    }
  }
  return names
}

interface DocLine {
  text: string
  from: number
}

interface ColumnInfo {
  id: string
  title: string
  keys: Set<string>
  first: number
  last: number
}

/** The lines of a document with their offsets. */
function docLines(doc: string): DocLine[] {
  const lines: DocLine[] = []
  let from = 0
  for (;;) {
    const nl = doc.indexOf("\n", from)
    if (nl === -1) {
      lines.push({ text: doc.slice(from), from })
      return lines
    }
    lines.push({ text: doc.slice(from, nl), from })
    from = nl + 1
  }
}

function lineIndexAt(lines: DocLine[], offset: number): number {
  let index = 0
  for (let i = 0; i < lines.length; i++) {
    if ((lines[i]?.from ?? 0) <= offset) index = i
  }
  return index
}

/** The parser's header line: the first line that is not blank. */
function headerIndex(lines: DocLine[]): number {
  return lines.findIndex((line) => line.text.trim() !== "")
}

/** A column line, `<id>[<Title>]`, matched as the parser does. */
function columnHeader(text: string): { id: string; title: string } | null {
  const line = text.trim()
  const open = line.indexOf("[")
  if (open <= 0 || !line.endsWith("]") || open + 1 >= line.length - 1) return null
  return { id: line.slice(0, open), title: line.slice(open + 1, -1) }
}

function keyOf(text: string): (typeof KEYS)[number] | null {
  const match = /^(skills|ranks|session|gate):/.exec(text.trim())
  return (match?.[1] as (typeof KEYS)[number] | undefined) ?? null
}

/**
 * The columns after the header and the one that holds line `at`, whose keys
 * leave out line `at` itself, the line being typed. Null where `at` is the
 * header, before it, before the first column, or a column line.
 */
function columnAt(lines: DocLine[], at: number): ColumnContext | null {
  const header = headerIndex(lines)
  if (header === -1 || at <= header) return null
  const columns: ColumnInfo[] = []
  for (let i = header + 1; i < lines.length; i++) {
    const text = lines[i]?.text ?? ""
    const column = columnHeader(text)
    if (column) {
      if (i === at) return null
      columns.push({ ...column, keys: new Set(), first: i, last: i })
      continue
    }
    const open = columns[columns.length - 1]
    if (!open) continue
    open.last = i
    const key = i === at ? null : keyOf(text)
    if (key) open.keys.add(key)
  }
  const index = columns.findIndex((column) => column.first < at && at <= column.last)
  const current = columns[index]
  if (!current) return null
  return { earlier: columns.slice(0, index), current }
}

type ColumnContext = { earlier: ColumnInfo[]; current: ColumnInfo }

/** Kebab-case, as the parser requires of a column id. */
const KEBAB_CASE = /^[a-z0-9]+(?:-[a-z0-9]+)*$/

/** The earlier columns a `session:` may name: kebab-case, once each, with no `session:` of their own. */
function sessionTargets(columns: ColumnContext): ColumnInfo[] {
  const seen = new Set<string>()
  return columns.earlier.filter((column) => {
    if (!KEBAB_CASE.test(column.id) || seen.has(column.id)) return false
    seen.add(column.id)
    return !column.keys.has("session")
  })
}

/** Whether the parser accepts one more `key:` line in the column, for a key or its value. */
function canUseKey(key: (typeof KEYS)[number], columns: ColumnContext): boolean {
  const { keys } = columns.current
  if (keys.has(key)) return false
  if (key === "ranks") return !keys.has("session")
  if (key === "session") return !keys.has("ranks") && sessionTargets(columns).length > 0
  return true
}

/**
 * The completions the workflow editor offers at a character offset into the
 * whole document. The document says where the cursor is: after the header, in
 * which column, and which keys that column has, which columns come before it,
 * and which of them have a `session:` of their own. The line's text past the
 * cursor matters too: a skill named later on the same line, as when a new
 * entry is inserted before or between existing ones, must not be offered
 * again, and a cursor that sits inside an existing token — not only at its
 * end — replaces that token whole, through `to`, rather than inserting in
 * front of what follows it. `from` and `to` are offsets into the document.
 */
export function workflowCompletionsAt(
  doc: string,
  offset: number,
  skills: SkillOption[],
): WorkflowCompletionMatch | null {
  const lines = docLines(doc)
  const at = lineIndexAt(lines, offset)
  const columns = columnAt(lines, at)
  if (!columns) return null
  const line = lines[at] ?? { text: "", from: 0 }
  const lineText = line.text
  const cursor = offset - line.from
  const before = lineText.slice(0, cursor)
  const word = trailingWord(before)
  const partial = word.toLowerCase()
  const from = line.from + before.length - word.length
  const prefix = before.slice(0, before.length - word.length)
  const to = offset + leadingWord(lineText.slice(cursor)).length

  if (/^\s*$/.test(prefix)) {
    const options = KEYS.filter((key) => key.startsWith(word))
      .filter((key) => canUseKey(key, columns))
      .map((key) => ({ label: `${key}:` }))
    return options.length ? { from, to, options } : null
  }

  const lineKey = keyOf(prefix)
  if (lineKey && !canUseKey(lineKey, columns)) return null

  const ranksList = /^\s*ranks:\s*((?:[a-z][a-z0-9-]*\s*,\s*)*)$/.exec(prefix)
  if (ranksList) {
    const valueStart = /^\s*ranks:\s*/.exec(lineText)?.[0].length ?? 0
    const already = namedElsewhere(lineText.slice(valueStart), cursor - valueStart)
    const options = RANK_VALUES.filter((value) => !already.has(value))
      .filter((value) => value.startsWith(partial))
      .map((value) => ({ label: value }))
    return options.length ? { from, to, options } : null
  }

  if (/^\s*gate:\s*$/.test(prefix)) {
    const options = GATE_VALUES.filter((value) => value.startsWith(partial)).map((value) => ({
      label: value,
    }))
    return options.length ? { from, to, options } : null
  }

  if (/^\s*session:\s*$/.test(prefix)) {
    const options = sessionTargets(columns)
      .filter((column) => column.id.startsWith(partial))
      .map((column) => ({ label: column.id, detail: column.title }))
    return options.length ? { from, to, options } : null
  }

  const skillsList = /^\s*skills:\s*((?:[a-z][a-z0-9-]*\s*,\s*)*)$/.exec(prefix)
  if (skillsList) {
    const valueStart = /^\s*skills:\s*/.exec(lineText)?.[0].length ?? 0
    const already = namedElsewhere(lineText.slice(valueStart), cursor - valueStart)
    const options = skills
      .filter((skill) => !FORBIDDEN_SKILLS.has(skill.name))
      .filter((skill) => !already.has(skill.name))
      .filter((skill) => skill.name.toLowerCase().startsWith(partial))
      .map((skill) => ({ label: skill.name, detail: skill.summary }))
    return options.length ? { from, to, options } : null
  }

  return null
}

/**
 * The hover help at a character offset in the whole document. Nothing shows
 * on the header line or before it. `from` and `to` are offsets into the
 * document.
 */
export function workflowHoverAt(
  doc: string,
  offset: number,
  skills: SkillOption[],
): WorkflowHoverMatch | null {
  const lines = docLines(doc)
  const at = lineIndexAt(lines, offset)
  if (at <= headerIndex(lines)) return null
  const line = lines[at] ?? { text: "", from: 0 }
  const hover = lineHoverAt(line.text, offset - line.from, skills)
  return hover && { ...hover, from: hover.from + line.from, to: hover.to + line.from }
}

function lineHoverAt(
  lineText: string,
  ch: number,
  skills: SkillOption[],
): WorkflowHoverMatch | null {
  const keyMatch = /^(\s*)(skills|ranks|session|gate):/.exec(lineText)
  if (keyMatch) {
    const indent = keyMatch[1] ?? ""
    const key = (keyMatch[2] ?? "") as (typeof KEYS)[number]
    const from = indent.length
    const to = from + key.length + 1
    if (ch >= from && ch < to) {
      return { from, to, text: KEY_HELP[key] }
    }
  }

  const ranksLine = /^\s*ranks:\s*/.exec(lineText)
  if (ranksLine) {
    const listStart = ranksLine[0].length
    for (const token of lineText.slice(listStart).matchAll(/[a-z][a-z0-9-]*/gi)) {
      const from = listStart + (token.index ?? 0)
      const to = from + token[0].length
      if (ch >= from && ch <= to && isRankValue(token[0])) {
        return { from, to, text: RANK_HELP[token[0]] }
      }
    }
  }

  const gateMatch = /^\s*gate:\s*/.exec(lineText)
  if (gateMatch) {
    const from = gateMatch[0].length
    const value = /^[a-z-]*/i.exec(lineText.slice(from))?.[0] ?? ""
    const to = from + value.length
    if (ch >= from && ch <= to && isGateValue(value)) {
      return { from, to, text: GATE_HELP[value] }
    }
  }

  const skillsLine = /^\s*skills:\s*/.exec(lineText)
  if (skillsLine) {
    const listStart = skillsLine[0].length
    for (const token of lineText.slice(listStart).matchAll(/[a-z][a-z0-9-]*/gi)) {
      const from = listStart + (token.index ?? 0)
      const to = from + token[0].length
      if (ch >= from && ch <= to) {
        const skill = skills.find((candidate) => candidate.name === token[0])
        return { from, to, text: skill ? skill.summary : `No skill is called ${token[0]}` }
      }
    }
  }

  return null
}
