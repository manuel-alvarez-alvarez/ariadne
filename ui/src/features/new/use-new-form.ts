/**
 * The New dialog's values: what the dialog shows and what a create sends, read
 * from the edits, the saved choices and the live lists (`choices.ts`).
 *
 * A goal lives on its host, so its repository, workflows and models are that
 * host's. A session and a task are created on `local`, which owns their
 * repositories and workflows, and run on their host, which owns the models. A
 * value is null until the lists that decide it have answered.
 */

import { type UseQueryResult, useQuery } from "@tanstack/react-query"

import { type Host, LOCAL_HOST, type RepositoryDto, useHostLists, useHosts } from "@/api"
import { modelsQueryOptions } from "@/features/models/queries"
import { resolvePicks } from "@/features/repositories/pairing"
import { repositoriesQueryOptions } from "@/features/repositories/queries"
import { skillsQueryOptions } from "@/features/skills/queries"
import { NO_WORKFLOW } from "@/features/tasks/standalone-task-values"
import { stepsOf } from "@/features/workflows/entries"
import { workflowsQueryOptions } from "@/features/workflows/queries"
import { useSettingsStore } from "@/stores/settings"

import {
  agentRows,
  chosenHost,
  type Edits,
  type NewKind,
  REPOSITORY_DEFAULT,
  type RepositoryPick,
  type SavedChoices,
  usableHost,
} from "./choices"
import type { IssueStart } from "./open-new-context"

const NO_PICKS: RepositoryPick[] = []

export function useNewForm({
  open,
  kind,
  issue,
  edits,
}: {
  open: boolean
  kind: NewKind
  issue: IssueStart | undefined
  edits: Edits
}) {
  const { hosts, isPending: hostsPending } = useHosts()
  const picked = useSettingsStore((state) => state.hostFilter)
  const saved = useSettingsStore((state) => state.newChoices[kind])
  // An issue names its repository and its host: only the models are remembered.
  const filled = issue ? undefined : saved
  const goal = kind === "goal"

  // ── Workflow of a task, and the host ─────────────────────────────────────
  const taskWorkflows = useQuery({
    ...workflowsQueryOptions(LOCAL_HOST),
    enabled: open && kind === "task",
  })
  const taskWorkflow = pickWorkflow(
    taskWorkflows,
    NO_WORKFLOW,
    edits.workflow === REPOSITORY_DEFAULT ? undefined : edits.workflow,
    filled?.workflow,
  )
  const host: Host | null = hostsPending
    ? null
    : chosenHost({
        kind,
        hosts,
        picked,
        edits,
        workflow: taskWorkflow ?? NO_WORKFLOW,
        issueHost: issue?.host,
        saved: filled,
      })
  const hostRow = hosts.find((one) => one.name === host)
  const hostDown =
    host === null || (hostRow && usableHost(kind, hostRow))
      ? null
      : hostRow
        ? (hostRow.unreachable ?? hostRow.error ?? "it is not ready")
        : "it is no longer listed"

  // ── Repositories ─────────────────────────────────────────────────────────
  /** The host whose checkouts the form offers. */
  const owner = goal ? host : LOCAL_HOST
  const repositories = useQuery({
    ...repositoriesQueryOptions(owner ?? LOCAL_HOST),
    enabled: open && owner !== null,
  })
  const issued = issue && [{ host: issue.host, id: issue.repository_id }]
  const moved = goal ? edits.moved : undefined
  const firm = edits.repositories ?? moved ?? issued
  // Older saved goals can hold several picks. Use the first saved pick.
  const picks = (firm ?? filled?.repositories ?? NO_PICKS).slice(0, 1)
  const otherHosts = [...new Set(picks.map((pick) => pick.host))].filter((one) => one !== owner)
  // The lists of the hosts other picks were made on say what those picks are.
  const others = useHostLists(open && owner !== null ? otherHosts : [], repositoriesQueryOptions)
  const settled =
    owner !== null && repositories.data && (otherHosts.length === 0 || others.isSettled)
  const resolved = settled ? resolveKnown(picks, owner, repositories.data, others.rows) : null
  const repositoryId = resolved?.[0]?.id ?? null
  // A saved pick that is gone is left out. One the user made, or saw before a
  // change of host, is named.
  const missing = firm
    ? (resolved ?? [])
        .filter((one) => one.id === null)
        .map(({ pick }) => ({
          pick,
          row: others.rows.find((row) => row.host === pick.host && row.id === pick.id),
        }))
    : []

  /** The picks on screen, with the hosts they were made on. */
  const shownPicks = [...picks].filter(
    (_, index) => firm || !resolved || resolved[index]?.id !== null,
  )

  // ── Workflow of a goal ───────────────────────────────────────────────────
  const goalWorkflows = useQuery({
    ...workflowsQueryOptions(host ?? LOCAL_HOST),
    enabled: open && goal && host !== null,
  })
  const repository = repositories.data?.find((one) => one.id === repositoryId)
  const goalWorkflow = resolved
    ? pickWorkflow(
        goalWorkflows,
        REPOSITORY_DEFAULT,
        edits.workflow === NO_WORKFLOW ? undefined : edits.workflow,
        moved ? undefined : filled?.workflow,
        repository?.default_workflow ?? undefined,
      )
    : null
  const workflows = goal ? goalWorkflows : taskWorkflows
  const workflow = kind === "session" ? NO_WORKFLOW : goal ? goalWorkflow : taskWorkflow

  // ── Agents ───────────────────────────────────────────────────────────────
  const models = useQuery({
    ...modelsQueryOptions(host ?? LOCAL_HOST),
    enabled: open && host !== null && hostDown === null,
  })
  const skills = useQuery({ ...skillsQueryOptions(), enabled: open && kind === "task" })
  const skillNames = (skills.data ?? [])
    .filter((skill) => skill.seat === "task")
    .map((skill) => skill.name)
  const catalogRow =
    kind === "task" ? taskWorkflows.data?.find((one) => one.name === taskWorkflow) : undefined
  const steps = catalogRow ? stepsOf(catalogRow.steps) : null
  const agentsLoading =
    host === null ||
    (hostDown === null && models.isPending) ||
    (kind === "task" && (taskWorkflows.isPending || skills.isPending))
  const agents =
    agentsLoading || host === null
      ? null
      : agentRows({
          workflow: taskWorkflow ?? NO_WORKFLOW,
          steps,
          host,
          edits,
          saved: saved?.agents,
          models: models.data,
          skills: kind === "task" ? skillNames : null,
        })

  const problems: string[] = []
  if (resolved && repositoryId === null && missing.length === 0) problems.push("Pick a repository.")
  if (
    workflow !== null &&
    workflow !== NO_WORKFLOW &&
    workflow !== REPOSITORY_DEFAULT &&
    workflows.data?.every((one) => one.name !== workflow)
  )
    problems.push(`There is no workflow ${workflow}. Pick another.`)
  const unstaffed = (agents ?? []).filter((row) => row.model === "")
  if (unstaffed.length > 0) {
    const titles = unstaffed.flatMap(
      (row) => steps?.find((step) => step.id === row.step)?.title ?? [],
    )
    problems.push(titles.length > 0 ? `Choose a model for ${list(titles)}.` : "Choose a model.")
  }

  return {
    hosts,
    host,
    hostDown,
    owner,
    repositories,
    resolved,
    repositoryId,
    /** The base branch of the picked repository, which work with no named base uses. */
    repositoryBase: repository?.base_branch,
    missing,
    shownPicks,
    workflows,
    workflow,
    steps,
    models,
    skillNames,
    agents,
    /** What stops the create, each as a sentence. */
    problems,
    /** Every value is known and none stops the create. */
    ready:
      host !== null &&
      hostDown === null &&
      resolved !== null &&
      missing.length === 0 &&
      workflow !== null &&
      agents !== null &&
      problems.length === 0,
    /** The lists that did not load, each with the way to read it again. */
    failed: [
      failure("repositories", owner, repositories),
      kind === "session" ? null : failure("workflows", owner, workflows),
      failure("models", host, models),
    ].flatMap((one) => (one && !(hostDown !== null && one.host === host) ? one : [])),
  }
}

export type NewForm = ReturnType<typeof useNewForm>

/** What the next create of the kind starts from. */
export function choicesOf(form: NewForm): SavedChoices {
  const host = form.host ?? LOCAL_HOST
  return {
    host,
    repositories: form.repositoryId
      ? [{ host: form.owner ?? LOCAL_HOST, id: form.repositoryId }]
      : [],
    workflow: form.workflow ?? NO_WORKFLOW,
    agents: Object.fromEntries(
      (form.agents ?? []).map((row) => [
        row.key,
        {
          pin: { host, model: row.model, effort: row.effort },
          skills: row.skills === row.ownSkills ? null : row.skills,
        },
      ]),
    ),
  }
}

/**
 * The workflow the form is on, or null until the catalog answers: the user's
 * pick as it is, else the first of `rest` the catalog has, else `none`. A
 * catalog that did not load has none of them.
 */
function pickWorkflow(
  { data, isError }: { data: readonly { name: string }[] | undefined; isError: boolean },
  none: string,
  edited: string | undefined,
  ...rest: (string | undefined)[]
): string | null {
  if (!data && !isError) return null
  if (edited !== undefined) return edited
  return (
    rest.find((name) => name === none || data?.some((workflow) => workflow.name === name)) ?? none
  )
}

/** `resolvePicks`, where an id its own host no longer lists is a checkout it lacks. */
function resolveKnown(
  picks: readonly RepositoryPick[],
  host: Host,
  there: readonly RepositoryDto[],
  known: Parameters<typeof resolvePicks>[3],
) {
  return resolvePicks(picks, host, there, known).map((one) => ({
    ...one,
    id: there.some((row) => row.id === one.id) ? one.id : null,
  }))
}

function failure(
  what: string,
  host: Host | null,
  query: Pick<UseQueryResult, "error" | "data" | "refetch">,
) {
  if (!query.error || query.data !== undefined || host === null) return null
  return { what, host, error: query.error, retry: () => void query.refetch() }
}

/** "A", "A and B", "A, B and C". */
function list(names: string[]): string {
  const last = names.at(-1) ?? ""
  return names.length > 1 ? `${names.slice(0, -1).join(", ")} and ${last}` : last
}
