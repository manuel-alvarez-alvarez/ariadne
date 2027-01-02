/**
 * The settings of the New dialog, and where each value comes from.
 *
 * A setting is what the user changed in the open dialog ({@link Edits}), else
 * what the last create of the kind saved ({@link SavedChoices}), else its
 * usual default. The three stay apart on purpose. A filled setting is never an
 * edit, a change of kind reads the same edits against another kind's saved
 * choices, and a saved choice is checked against the live lists each time it
 * is read, so one that is gone never reaches a create.
 */

import type { Host, HostView, ModelDto, SkillDto, WorkflowStepDto } from "@/api"
import { LOCAL_HOST } from "@/api"
import { stepSkills } from "@/features/skills/step-skills"
import { NO_WORKFLOW, staffingRows } from "@/features/tasks/standalone-task-values"

export type NewKind = "session" | "task" | "goal"

/** Leave the workflow of a goal to its repository. No workflow can have this name. */
export const REPOSITORY_DEFAULT = "repository default"

/** A model with its effort, and the host whose catalog has it. */
interface HostPin {
  host: Host
  model: string
  effort: string
}

/** One repository: its id, and the host that id belongs to. */
export interface RepositoryPick {
  host: Host
  id: string
}

/** What one create leaves for the next one of its kind. */
export interface SavedChoices {
  host: Host
  repositories: RepositoryPick[]
  workflow: string
  /** One per agent row, by {@link rowKey}; `skills` is null for the row's own. */
  agents: Record<string, { pin: HostPin; skills: string | null }>
}

/** What the user changed since the dialog opened. */
export interface Edits {
  host?: Host
  repositories?: RepositoryPick[]
  workflow?: string
  /** The text of `Base branch`, never saved; left out while it is empty. */
  base?: string
  /**
   * The repositories a goal showed when its host changed. They stay picked on
   * the new host, and the saved workflow does not come back there. It is no
   * edit of the repositories, so another kind does not read it.
   */
  moved?: RepositoryPick[]
  agents: Record<string, { pin?: HostPin; skills?: string }>
}

/** Where the row of one column of one workflow is kept. */
function rowKey(workflow: string, step: string): string {
  return `${workflow}/${step}`
}

/**
 * The row of the one agent: a session's, a goal's orchestrator, and a task's
 * with no workflow. One key, so its model stays through a change of kind.
 */
const SOLO_ROW = rowKey(NO_WORKFLOW, "")

/** Whether a goal can live on `host`, or a task can run there. */
export function usableHost(kind: NewKind, host: HostView): boolean {
  return kind === "goal" ? host.url !== null : host.status === "ready"
}

/**
 * The host the dialog is on. An edited model holds the host whose catalog it
 * is from. The issue's host comes next, then the host pick, then the saved
 * host. A picked or saved host that cannot be used gives way to `local`, and
 * an edited one does not: a create must not move to another host by itself.
 */
export function chosenHost({
  kind,
  hosts,
  picked,
  edits,
  workflow,
  issueHost,
  saved,
}: {
  kind: NewKind
  hosts: readonly HostView[]
  /** The host pick, `""` for All. */
  picked: Host | ""
  edits: Edits
  /** The workflow of a task, whose rows are the ones on screen. */
  workflow: string
  issueHost: Host | undefined
  saved: SavedChoices | undefined
}): Host {
  if (edits.host !== undefined) return edits.host
  const rows = kind === "task" ? rowKey(workflow, "") : SOLO_ROW
  const held = Object.entries(edits.agents).find(([key, row]) => key.startsWith(rows) && row.pin)
  if (held?.[1].pin) return held[1].pin.host
  if (issueHost !== undefined) return issueHost
  const usable = (name: Host | undefined) =>
    hosts.some((host) => host.name === name && usableHost(kind, host))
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
  /** The skills the row starts on: its column's, or none. */
  ownSkills: string
  /** The names of the skills the row's agent can have. */
  knownSkills: string[]
}

/** The agent rows of `steps`, or the one agent's row for null. */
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
  steps: readonly WorkflowStepDto[] | null
  host: Host
  edits: Edits
  saved: SavedChoices["agents"] | undefined
  models: readonly ModelDto[] | undefined
  /**
   * The skills of the catalog, or null for a kind that shows no skills: the row
   * then has its own, whatever a task on the same row has.
   */
  skills: readonly SkillDto[] | null
}): AgentRow[] {
  return staffingRows(steps).map((row) => {
    const key = steps ? rowKey(workflow, row.step) : SOLO_ROW
    const edit = edits.agents[key]
    const known = stepSkills(skills ?? [], steps?.find((step) => step.id === row.step) ?? null)
    const pin =
      edit?.pin?.host === host ? edit.pin : (savedPin(saved?.[key]?.pin, host, models) ?? row)
    return {
      key,
      step: row.step,
      model: pin.model,
      effort: pin.effort,
      skills: (skills && (edit?.skills ?? savedSkills(saved?.[key]?.skills, known))) ?? row.skills,
      ownSkills: row.skills,
      knownSkills: known,
    }
  })
}

/**
 * The edits after a pick of another host: a model is one host's own. `shown`
 * holds the repositories on screen, which a goal keeps.
 */
export function withHost(edits: Edits, kind: NewKind, host: Host, shown: RepositoryPick[]): Edits {
  const agents = Object.fromEntries(
    Object.entries(edits.agents).map(([key, { pin: _, ...row }]) => [key, row]),
  )
  // A goal's workflows are its host's too. A task's are `local`'s.
  return kind === "goal"
    ? { ...edits, host, agents, workflow: undefined, moved: edits.moved ?? shown }
    : { ...edits, host, agents }
}

/** Whether the user changed a setting. */
export function isEdited(edits: Edits): boolean {
  return (
    edits.host !== undefined ||
    edits.repositories !== undefined ||
    edits.workflow !== undefined ||
    edits.base !== undefined ||
    Object.keys(edits.agents).length > 0
  )
}
