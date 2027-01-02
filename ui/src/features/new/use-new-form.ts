/**
 * The New dialog's values: what the dialog shows and what a create sends, read
 * from the edits, the saved choices and the live lists (`choices.ts`).
 *
 * A task is created on `local`, which owns its repository and its workflow, and
 * runs on its host, which owns the models. A value is null until the lists that
 * decide it have answered.
 */

import { type UseQueryResult, useQuery } from "@tanstack/react-query"

import { type Host, LOCAL_HOST, useHosts } from "@/api"
import { modelsQueryOptions } from "@/features/models/queries"
import { repositoriesQueryOptions } from "@/features/repositories/queries"
import { skillsQueryOptions } from "@/features/skills/queries"
import { stepTitle } from "@/features/tasks/steps"
import { expandedSteps } from "@/features/workflows/entries"
import { workflowsQueryOptions } from "@/features/workflows/queries"
import { useSettingsStore } from "@/stores/settings"

import { agentRows, chosenHost, type Edits, list, type SavedChoices, usableHost } from "./choices"
import type { IssueStart } from "./open-new-context"

export function useNewForm({
  open,
  issue,
  edits,
}: {
  open: boolean
  issue: IssueStart | undefined
  edits: Edits
}) {
  const { hosts, isPending: hostsPending } = useHosts()
  const picked = useSettingsStore((state) => state.hostFilter)
  const saved = useSettingsStore((state) => state.newChoices)

  // ── Host ─────────────────────────────────────────────────────────────────
  const host: Host | null = hostsPending
    ? null
    : chosenHost({ hosts, picked, edits, issueHost: issue?.host, saved })
  const hostRow = hosts.find((one) => one.name === host)
  const hostDown =
    host === null || (hostRow && usableHost(hostRow))
      ? null
      : hostRow
        ? (hostRow.unreachable ?? hostRow.error ?? "it is not ready")
        : "it is no longer listed"

  // ── Repository ───────────────────────────────────────────────────────────
  const repositories = useQuery({ ...repositoriesQueryOptions(LOCAL_HOST), enabled: open })
  const wanted = edits.repository ?? issue?.repository_id ?? saved?.repository
  // One that is gone is no pick: the dialog asks for another.
  const repository = repositories.data?.find((one) => one.id === wanted)

  // ── Workflow ─────────────────────────────────────────────────────────────
  const workflows = useQuery({ ...workflowsQueryOptions(LOCAL_HOST), enabled: open })
  /** Its name, `""` for none, or null while the lists that decide it load. */
  const workflow =
    workflows.isPending || (edits.workflow === undefined && repositories.isPending)
      ? null
      : (edits.workflow ?? repository?.default_workflow ?? "")
  const catalogRow = workflows.data?.find((one) => one.name === workflow)
  const steps =
    catalogRow && !catalogRow.invalid ? expandedSteps(catalogRow, workflows.data ?? []) : []

  // ── Agents ───────────────────────────────────────────────────────────────
  const models = useQuery({
    ...modelsQueryOptions(host ?? LOCAL_HOST),
    enabled: open && host !== null && hostDown === null,
  })
  const skills = useQuery({ ...skillsQueryOptions(), enabled: open })
  const agents =
    host === null ||
    workflow === null ||
    skills.isPending ||
    (hostDown === null && models.isPending)
      ? null
      : agentRows({
          workflow,
          steps,
          host,
          edits,
          // An issue takes the models of the saved choices, and not the skills.
          saved: issue ? withoutSkills(saved?.agents ?? {}) : (saved?.agents ?? {}),
          models: models.data,
          skills: skills.data ?? [],
        })

  const problems: string[] = []
  if (repositories.data && !repository) problems.push("Pick a repository.")
  if (workflows.data && workflow) {
    if (!catalogRow) problems.push(`There is no workflow ${workflow}. Pick another.`)
    else if (catalogRow.invalid)
      problems.push(`The document of ${workflow} is not valid. Pick another workflow.`)
  }
  // With no repository, its pick can still bring the workflow.
  if (workflow === "" && repository) problems.push("Pick a workflow.")
  const unstaffed = (agents ?? []).filter((row) => row.model === "")
  if (unstaffed.length > 0)
    problems.push(`Choose a model for ${list(unstaffed.map((row) => stepTitle(steps, row.step)))}.`)

  return {
    hosts,
    host,
    hostDown,
    repositories,
    repository,
    workflows,
    workflow,
    steps,
    models,
    agents,
    /** What stops the create, each as a sentence. */
    problems,
    /** Every value is known and none stops the create. */
    ready:
      host !== null &&
      hostDown === null &&
      repository !== undefined &&
      catalogRow !== undefined &&
      agents !== null &&
      problems.length === 0,
    /** The lists that did not load, each with the way to read it again. */
    failed: [
      failure("repositories", LOCAL_HOST, repositories),
      failure("workflows", LOCAL_HOST, workflows),
      failure("skills", LOCAL_HOST, skills),
      hostDown === null ? failure("models", host, models) : null,
    ].flatMap((one) => one ?? []),
  }
}

export type NewForm = ReturnType<typeof useNewForm>

/** What the next create starts from. */
export function choicesOf(
  host: Host,
  repository: string,
  agents: NonNullable<NewForm["agents"]>,
): SavedChoices {
  return {
    host,
    repository,
    agents: Object.fromEntries(
      agents.map((row) => [
        row.key,
        {
          pin: { host, model: row.model, effort: row.effort },
          skills: row.skills === row.ownSkills ? null : row.skills,
        },
      ]),
    ),
  }
}

function withoutSkills(agents: SavedChoices["agents"]): SavedChoices["agents"] {
  return Object.fromEntries(
    Object.entries(agents).map(([key, { pin }]) => [key, { pin, skills: null }]),
  )
}

function failure(
  what: string,
  host: Host | null,
  query: Pick<UseQueryResult, "error" | "data" | "refetch">,
) {
  if (!query.error || query.data !== undefined || host === null) return null
  return { what, host, error: query.error, retry: () => void query.refetch() }
}
