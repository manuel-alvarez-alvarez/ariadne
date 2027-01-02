/**
 * The autocomplete and hover-help logic for the workflow document: the keys of
 * each form of a step, a rank, gate or session value, a skill name and an
 * included workflow. Both read the whole document (`workflow-outline.ts`), so
 * they see the list and the keys of the current step, as the parser in
 * `ariadne-core` does. Kept pure and independent of CodeMirror so each rule is
 * a function on plain text, provable without a browser;
 * `workflow-help-extensions.ts` is the thin adapter that wires these into the
 * editor.
 */

import {
  keyOf,
  type OutlineEntry,
  type OutlineKey,
  type OutlineList,
  outlineOf,
  textOf,
} from "./workflow-outline"

interface SkillOption {
  name: string
  summary: string
}

interface IncludeOption {
  name: string
  description?: string | null
}

/** What the catalogs offer: the skills and the workflows that a document can name. */
export interface WorkflowCatalogs {
  skills: readonly SkillOption[]
  workflows: readonly IncludeOption[]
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

const TOP_KEYS = ["name", "description", "steps"]
const STEP_KEYS = [
  "title",
  "description",
  "skills",
  "ranks",
  "session",
  "gate",
  "subflow",
  "parallel",
]
const PARALLEL_STEP_KEYS = ["title", "description"]
const MEMBER_KEYS = ["title", "description", "skills", "ranks"]
/** What an agent step takes and a parallel step does not. */
const AGENT_KEYS = ["skills", "ranks", "session", "gate", "subflow"]

const RANK_VALUES = ["fast", "balanced", "frontier", "flagship", "local"]
const GATE_VALUES = ["committed", "pushed", "merged", "request-merged", "landed", "approved"]
/** The gates that wait for a landing, which a fan-out step does not take. */
const LANDING_GATES = ["merged", "request-merged", "landed"]

/**
 * No step can name them, so a save refuses them in `skills:` (workflows,
 * "Skills that a column can name").
 */
const FORBIDDEN_SKILLS = ["pr-reviewer", "explainer"]
/** Only a step with a `subflow` can name it. */
const FAN_OUT_SKILL = "orchestration"

const KEY_HELP: Record<string, string> = {
  name: "Names the workflow, in lowercase words with hyphens.",
  steps: "Lists the steps, in the order that a task walks them.",
  id: "Names the step in its own list, in lowercase words with hyphens.",
  include: "Puts the steps of another workflow in this place of the list.",
  title: "Shows as the name of the step on the board.",
  description: "Tells the agent of this step what to do.",
  skills: "Names the skills that the agent of this step loads, as a list from the skill catalog.",
  ranks:
    "Names the capability band of this step, as a list with no order: fast, balanced, frontier, flagship and local.",
  session:
    "Names an earlier step of the same list; this step runs in the session of that step. That step has no session key of its own, and this step has no ranks key.",
  gate: "Names what must be true before the next step starts: committed, pushed, merged, request-merged, landed or approved.",
  subflow: "Lists the steps that each subtask of this step runs.",
  parallel: "Lists the members of this step; one agent works each member, all at the same time.",
}
const TOP_DESCRIPTION_HELP = "Says what the workflow is for, in the lists that show it."

const RANK_HELP: Record<string, string> = {
  flagship:
    "Flagship means the vendor's most capable and most costly model, for the hardest work only.",
  frontier: "Frontier means a highly capable model, for hard work.",
  balanced: "Balanced means the default for most tasks.",
  fast: "Fast means the cheapest model that still earns a task.",
  local: "Local means off the ladder, staffed only where a task names it.",
}

const GATE_HELP: Record<string, string> = {
  committed: "Committed means at least one commit past the base, with a clean worktree.",
  pushed: "Pushed means the remote holds the branch tip.",
  merged:
    "Merged means the supplied merge commit and the task branch are ancestors of the base branch.",
  "request-merged": "Request-merged means a fresh forge read says the task's request merged.",
  landed: "Landed means the task landed in the way that its repository asks for.",
  approved: "Approved means the task waits until the user approves the step.",
}

/** Kebab-case, as the parser requires of an id. */
const KEBAB_CASE = /^[a-z0-9]+(?:-[a-z0-9]+)*$/
/** The part of a `[a, b]` list up to the word that the cursor is in. */
const FLOW_LIST = /^\[\s*(?:[\w-]+\s*,\s*)*$/

function has(entry: OutlineEntry, name: string, except: number): boolean {
  return entry.keys.some((key) => key.name === name && key.line !== except)
}

/** The steps above `entry` that its `session` can name, each id one time. */
function sessionTargets(entry: OutlineEntry, list: OutlineList): WorkflowCompletionOption[] {
  const targets = new Map<string, WorkflowCompletionOption>()
  for (const earlier of list.entries.slice(0, list.entries.indexOf(entry))) {
    const id = textOf(earlier, "id")
    if (!KEBAB_CASE.test(id) || targets.has(id)) continue
    if (keyOf(earlier, "session") || keyOf(earlier, "parallel")) continue
    targets.set(id, { label: id, detail: textOf(earlier, "title") || undefined })
  }
  return [...targets.values()]
}

/** The keys that `entry` can still take, when the one on line `at` is left out. */
function freeKeys(entry: OutlineEntry, at: number): string[] {
  const { list } = entry
  const taken = (name: string) => has(entry, name, at)
  if (!list) return TOP_KEYS.filter((key) => !taken(key))
  if (list.kind === "parallel") return MEMBER_KEYS.filter((key) => !taken(key))
  if (taken("include")) return []
  if (taken("parallel")) return PARALLEL_STEP_KEYS.filter((key) => !taken(key))
  return STEP_KEYS.filter((key) => {
    if (taken(key)) return false
    if (key === "ranks") return !taken("session")
    if (key === "session") return !taken("ranks") && sessionTargets(entry, list).length > 0
    if (key === "parallel") return !AGENT_KEYS.some(taken)
    return true
  })
}

/** The keys that open an entry of `list`. */
function openingKeys(list: OutlineList): string[] {
  return list.kind === "parallel" ? ["id"] : ["id", "include"]
}

/** The words of the list of `key` but the one that the cursor is in. */
function otherWords(key: OutlineKey, at: number, cursor: number): string[] {
  const words: string[] = []
  for (const word of key.value.replace(/\s#.*$/, "").matchAll(/[\w-]+/g)) {
    const from = key.valueColumn + word.index
    const typed = key.line === at && from <= cursor && cursor <= from + word[0].length
    if (!typed) words.push(word[0])
  }
  return words.concat(key.items.filter((item) => item.line !== at).map((item) => item.value))
}

/** The gates that can stand in `entry` beside `others`. */
function gatesBeside(entry: OutlineEntry, others: string[]): string[] {
  const fanOut = keyOf(entry, "subflow") !== undefined
  const gates = GATE_VALUES.filter((gate) => !(fanOut && LANDING_GATES.includes(gate)))
  const [other, ...more] = others
  if (other === undefined) return gates
  if (more.length > 0) return []
  if (other === "approved") return ["committed", "pushed"]
  return other === "committed" || other === "pushed" ? ["approved"] : []
}

/** What the value of `key` can be, where `others` are the other words of its list. */
function valuesOf(
  entry: OutlineEntry,
  key: OutlineKey,
  others: string[],
  top: OutlineEntry,
  catalogs: WorkflowCatalogs,
): WorkflowCompletionOption[] {
  const words = (names: string[]) =>
    names.filter((name) => !others.includes(name)).map((label) => ({ label }))
  switch (key.name) {
    case "ranks":
      return words(RANK_VALUES)
    case "gate":
      return words(gatesBeside(entry, others))
    case "session":
      return entry.list ? sessionTargets(entry, entry.list) : []
    case "skills":
      return catalogs.skills
        .filter(({ name }) => !FORBIDDEN_SKILLS.includes(name) && !others.includes(name))
        .filter(({ name }) => name !== FAN_OUT_SKILL || keyOf(entry, "subflow") !== undefined)
        .map(({ name, summary }) => ({ label: name, detail: summary }))
    case "include":
      return catalogs.workflows
        .filter(({ name }) => name !== textOf(top, "name"))
        .map(({ name, description }) => ({ label: name, detail: description ?? undefined }))
    default:
      return []
  }
}

/** Whether `entry` takes the value of `key`: a value of a refused key is refused too. */
function takesValue(entry: OutlineEntry, key: OutlineKey): boolean {
  if (key.name === "include")
    return entry.list !== null && entry.list.kind !== "parallel" && entry.keys.length === 1
  return freeKeys(entry, key.line).includes(key.name)
}

interface DocLine {
  index: number
  text: string
  from: number
}

function lineAt(doc: string, offset: number): DocLine {
  const from = offset === 0 ? 0 : doc.lastIndexOf("\n", offset - 1) + 1
  const end = doc.indexOf("\n", offset)
  return {
    index: doc.slice(0, from).split("\n").length - 1,
    text: doc.slice(from, end === -1 ? doc.length : end),
    from,
  }
}

/**
 * The completions the workflow editor offers at a character offset into the
 * whole document. A cursor that sits inside an existing word — not only at its
 * end — replaces that word whole, through `to`, rather than inserting in front
 * of what follows it. `from` and `to` are offsets into the document.
 */
export function workflowCompletionsAt(
  doc: string,
  offset: number,
  catalogs: WorkflowCatalogs,
): WorkflowCompletionMatch | null {
  const line = lineAt(doc, offset)
  const cursor = offset - line.from
  const { top, lines } = outlineOf(doc, line.index, cursor)
  const role = lines[line.index]
  if (!role || role.kind === "text") return null

  const before = line.text.slice(0, cursor)
  const word = /[\w-]*$/.exec(before)?.[0] ?? ""
  const prefix = before.slice(0, before.length - word.length)
  const rest = /^[\w-]*/.exec(line.text.slice(cursor))?.[0] ?? ""
  const match = (options: WorkflowCompletionOption[], to: number) => {
    const offered = options.filter((option) => option.label.startsWith(word))
    return offered.length > 0 ? { from: offset - word.length, to, options: offered } : null
  }

  if (/^\s*(?:-\s+)?$/.test(prefix) && role.kind !== "item") {
    const opens = prefix.includes("-") || role.kind === "entry-start"
    const list = role.entry.list
    const keys = opens && list ? openingKeys(list) : freeKeys(role.entry, line.index)
    const colon = line.text[cursor + rest.length] === ":" ? 1 : 0
    return match(
      keys.map((key) => ({ label: `${key}:` })),
      offset + rest.length + colon,
    )
  }
  if (role.kind !== "key" && role.kind !== "item") return null

  const { entry, key } = role
  const typed = prefix.slice(role.kind === "item" ? role.column : key.valueColumn)
  if (role.kind === "key" && cursor < key.valueColumn) return null
  const inList = role.kind === "item" ? typed === "" : FLOW_LIST.test(typed)
  const takesList = key.name === "ranks" || key.name === "skills"
  const takesWord = !takesList && typed === ""
  if (!(inList && (takesList || key.name === "gate")) && !takesWord) return null
  if (!takesValue(entry, key)) return null
  const others = inList ? otherWords(key, line.index, cursor) : []
  return match(valuesOf(entry, key, others, top, catalogs), offset + rest.length)
}

/**
 * The hover help at a character offset in the whole document: a key, or a
 * rank, a gate or a skill of a list. `from` and `to` are offsets into the
 * document.
 */
export function workflowHoverAt(
  doc: string,
  offset: number,
  catalogs: WorkflowCatalogs,
): WorkflowHoverMatch | null {
  const line = lineAt(doc, offset)
  const cursor = offset - line.from
  const role = outlineOf(doc, line.index, cursor).lines[line.index]
  if (role?.kind !== "key" && role?.kind !== "item") return null
  const { key, entry, column } = role
  const match = (from: number, length: number, text: string | undefined) =>
    text ? { from: line.from + from, to: line.from + from + length, text } : null

  if (role.kind === "key" && cursor >= column && cursor <= column + key.name.length) {
    const top = entry.list === null && key.name === "description"
    return match(column, key.name.length, top ? TOP_DESCRIPTION_HELP : KEY_HELP[key.name])
  }
  const start = role.kind === "item" ? column : key.valueColumn
  for (const word of line.text
    .slice(start)
    .replace(/(?:^|\s)#.*$/, "")
    .matchAll(/[\w-]+/g)) {
    const from = start + word.index
    if (cursor < from || cursor > from + word[0].length) continue
    return match(from, word[0].length, meaningOf(key.name, word[0], catalogs))
  }
  return null
}

function meaningOf(key: string, word: string, catalogs: WorkflowCatalogs): string | undefined {
  if (key === "ranks") return RANK_HELP[word]
  if (key === "gate") return GATE_HELP[word]
  if (key !== "skills") return undefined
  const skill = catalogs.skills.find(({ name }) => name === word)
  return skill ? skill.summary : `No skill is called ${word}`
}
