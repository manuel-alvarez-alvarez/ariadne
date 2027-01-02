/**
 * The settings of the New dialog, and where each value comes from.
 *
 * A setting is what the user changed in the open dialog ({@link Edits}), else
 * what the last create saved ({@link SavedChoices}), else its usual default.
 * The three stay apart on purpose. A filled setting is never an edit, and a
 * saved choice is checked against the live lists each time it is read, so one
 * that is gone never reaches a create.
 */

import type { Host, HostView, ModelDto, SkillDto, WorkflowStepDto } from "@/api"
import { LOCAL_HOST } from "@/api"
import { stepSkills } from "@/features/skills/step-skills"
import { staffingRows } from "@/features/tasks/standalone-task-values"
import { agentSteps, stepTitle } from "@/features/tasks/steps"

/** A model with its effort, and the host whose catalog has it. */
interface HostPin {
  host: Host
  model: string
  effort: string
}

/** What one create leaves for the next one. */
export interface SavedChoices {
  host: Host
  /** The id of the repository on `local`, which owns every new task. */
  repository: string
  /**
   * One per agent row, by {@link rowKey}, of each workflow a task was created
   * on. `skills` is null for the skills of the step.
   */
  agents: Record<string, { pin: HostPin; skills: string | null }>
}

/** What the user changed since the dialog opened. */
export interface Edits {
  host?: Host
  repository?: string
  workflow?: string
  /** The text of `Base branch`, never saved; left out while it is empty. */
  base?: string
  agents: Record<string, { pin?: HostPin; skills?: string }>
}

/** Where the row of one step of one workflow is kept. */
function rowKey(workflow: string, step: string): string {
  return `${workflow}/${step}`
}

/** Whether a new task can run on `host`. */
export function usableHost(host: HostView): boolean {
  return host.status === "ready"
}

/**
 * The host the dialog is on. An edited model holds the host whose catalog it
 * is from. The issue's host comes next, then the host pick, then the saved
 * host. A picked or saved host that cannot be used gives way to `local`, and
 * an edited one does not: a create must not move to another host by itself.
 */
export function chosenHost({
  hosts,
  picked,
  edits,
  issueHost,
  saved,
}: {
  hosts: readonly HostView[]
  /** The host pick, `""` for All. */
  picked: Host | ""
  edits: Edits
  issueHost: Host | undefined
  saved: SavedChoices | null
}): Host {
  const held = edits.host ?? Object.values(edits.agents).find((row) => row.pin)?.pin?.host
  if (held !== undefined) return held
  if (issueHost !== undefined) return issueHost
  const usable = (name: Host | undefined) =>
    hosts.some((host) => host.name === name && usableHost(host))
  if (picked !== "" && hosts.some((host) => host.name === picked))
    return usable(picked) ? picked : LOCAL_HOST
  return saved && usable(saved.host) ? saved.host : LOCAL_HOST
}

/** A saved model that `models`, the catalog of `host`, still offers, or null. */
function savedPin(
  pin: HostPin | undefined,
  host: Host,
  models: readonly ModelDto[] | undefined,
): HostPin | null {
  if (!pin || pin.host !== host) return null
  const entry = models?.find((model) => model.id === pin.model && model.enabled)
  if (!entry) return null
  const effort = entry.efforts.some((one) => one.id === pin.effort) ? pin.effort : ""
  return { host, model: entry.id, effort }
}

/** Saved skills the catalog still has, or null for the row's own. */
function savedSkills(skills: string | null | undefined, known: readonly string[]): string | null {
  if (skills == null) return null
  if (skills === "") return ""
  const left = skills
    .split(",")
    .map((name) => name.trim())
    .filter((name) => known.includes(name))
  return left.length > 0 ? left.join(", ") : null
}

/** One agent row as the dialog shows it. */
export interface AgentRow {
  key: string
  step: string
  model: string
  effort: string
  skills: string
  /** The skills the row starts on: those of its step. */
  ownSkills: string
  /** The names of the skills the row's agent can have. */
  knownSkills: string[]
}

/** The agent rows of `steps`, the steps of `workflow`. */
export function agentRows({
  workflow,
  steps,
  host,
  edits,
  saved,
  models,
  skills,
}: {
  workflow: string
  steps: readonly WorkflowStepDto[]
  host: Host
  edits: Edits
  saved: SavedChoices["agents"]
  models: readonly ModelDto[] | undefined
  /** The skills of the catalog. */
  skills: readonly SkillDto[]
}): AgentRow[] {
  return staffingRows(steps).map((row) => {
    const key = rowKey(workflow, row.step)
    const edit = edits.agents[key]
    const known = stepSkills(skills, steps.find((step) => step.id === row.step) ?? null)
    const pin =
      edit?.pin?.host === host ? edit.pin : (savedPin(saved[key]?.pin, host, models) ?? row)
    return {
      key,
      step: row.step,
      model: pin.model,
      effort: pin.effort,
      skills: edit?.skills ?? savedSkills(saved[key]?.skills, known) ?? row.skills,
      ownSkills: row.skills,
      knownSkills: known,
    }
  })
}

/**
 * The pin of `from` on each other row whose step permits the rank of its
 * model, and the titles of the steps that do not. A step with no ranks permits
 * every model.
 */
export function pinForAll({
  from,
  rows,
  steps,
  host,
  models,
}: {
  from: AgentRow
  rows: readonly AgentRow[]
  steps: readonly WorkflowStepDto[]
  host: Host
  models: readonly ModelDto[] | undefined
}): { agents: Edits["agents"]; refused: string[] } {
  const rank = models?.find((model) => model.id === from.model)?.rank ?? null
  const ranks = new Map(agentSteps(steps).map((step) => [step.id, step.ranks]))
  const permits = ({ step }: AgentRow) => {
    const allowed = ranks.get(step) ?? []
    return allowed.length === 0 || (rank !== null && allowed.includes(rank))
  }
  const others = rows.filter((row) => row.key !== from.key)
  const pin = { host, model: from.model, effort: from.effort }
  return {
    agents: Object.fromEntries(others.filter(permits).map((row) => [row.key, { pin }])),
    refused: others.filter((row) => !permits(row)).map((row) => stepTitle(steps, row.step)),
  }
}

/** `edits` with `agents` laid over its rows. */
export function withRows(edits: Edits, agents: Edits["agents"]): Edits {
  const changed = Object.entries(agents).map(([key, row]) => [
    key,
    { ...edits.agents[key], ...row },
  ])
  return { ...edits, agents: { ...edits.agents, ...Object.fromEntries(changed) } }
}

/** The edits after a pick of another host: a model is one host's own. */
export function withHost(edits: Edits, host: Host): Edits {
  const agents = Object.fromEntries(
    Object.entries(edits.agents).map(([key, { pin: _, ...row }]) => [key, row]),
  )
  return { ...edits, host, agents }
}

/** Whether the user changed a setting. */
export function isEdited(edits: Edits): boolean {
  return (
    edits.host !== undefined ||
    edits.repository !== undefined ||
    edits.workflow !== undefined ||
    edits.base !== undefined ||
    Object.keys(edits.agents).length > 0
  )
}

/** "A", "A and B", "A, B and C". */
export function list(names: readonly string[]): string {
  const last = names.at(-1) ?? ""
  return names.length > 1 ? `${names.slice(0, -1).join(", ")} and ${last}` : last
}
