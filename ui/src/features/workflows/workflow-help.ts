/**
 * The autocomplete and hover-help logic for the workflow document: a column's
 * key line (`skills:`, `ranks:`, `session:`, `gate:`), a rank or gate value, and a skill
 * name. Kept pure and independent of CodeMirror so each rule is a function on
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
const RANK_VALUES = ["fast", "balanced", "frontier", "local"] as const
const GATE_VALUES = ["committed", "pushed", "merged", "request-merged"] as const

/** Neither staffs a task agent, so a save refuses them in `skills:` (030 rule 3). */
const FORBIDDEN_SKILLS = new Set(["orchestration", "pr-reviewer"])

const KEY_HELP: Record<(typeof KEYS)[number], string> = {
  skills: "Names the skills this column's agent loads, comma-separated, from the skill catalog.",
  ranks:
    "Names the capability band for this column: fast, balanced, frontier and local, comma-separated and unordered.",
  session:
    "Names the earlier column whose session this column is meant to run in. It records the intent and changes no run yet. That column has no session: key of its own, and this column has no ranks: key.",
  gate: "Names the work state required before this column completes: committed, pushed, merged or request-merged.",
}

const RANK_HELP: Record<(typeof RANK_VALUES)[number], string> = {
  frontier: "Frontier means the strongest model, when a task earns it.",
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

/**
 * The completions the workflow editor offers at the cursor, given the whole
 * line's text, the cursor's offset into it, and whether the line is the
 * document's first line (the `workflow <name>` line, where none of this
 * applies). The line's text past the cursor matters too: a skill named later
 * on the same line, as when a new entry is inserted before or between
 * existing ones, must not be offered again, and a cursor that sits inside an
 * existing token — not only at its end — replaces that token whole, through
 * `to`, rather than inserting in front of what follows it.
 */
export function workflowCompletionsAt(
  lineText: string,
  cursor: number,
  firstLine: boolean,
  skills: SkillOption[],
): WorkflowCompletionMatch | null {
  if (firstLine) return null
  const before = lineText.slice(0, cursor)
  const partial = trailingWord(before).toLowerCase()
  const from = before.length - partial.length
  const prefix = before.slice(0, from)
  const to = cursor + leadingWord(lineText.slice(cursor)).length

  if (/^\s*$/.test(prefix)) {
    const options = KEYS.filter((key) => key.startsWith(partial)).map((key) => ({
      label: `${key}:`,
    }))
    return options.length ? { from, to, options } : null
  }

  const ranksList = /^\s*ranks:\s*((?:[a-z][a-z0-9-]*\s*,\s*)*)$/i.exec(prefix)
  if (ranksList) {
    const valueStart = /^\s*ranks:\s*/i.exec(lineText)?.[0].length ?? 0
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

  const skillsList = /^\s*skills:\s*((?:[a-z][a-z0-9-]*\s*,\s*)*)$/i.exec(prefix)
  if (skillsList) {
    const valueStart = /^\s*skills:\s*/i.exec(lineText)?.[0].length ?? 0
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
 * The hover help at a character offset in a line's text, given whether that
 * line is the document's first line (where none of this applies).
 */
export function workflowHoverAt(
  lineText: string,
  ch: number,
  firstLine: boolean,
  skills: SkillOption[],
): WorkflowHoverMatch | null {
  if (firstLine) return null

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
