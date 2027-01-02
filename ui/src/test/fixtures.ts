/**
 * The daemon's rows, as a test needs one of them.
 *
 * A `TaskDto` is fifteen fields and a test cares about two, so every test file
 * was writing out the other thirteen — and picking its own ids, its own
 * timestamps and its own defaults doing it. Each builder here answers a
 * complete, valid row, and takes an overlay of whatever the test is actually
 * about: `aTask({ status: "approved" })`.
 *
 * One timestamp for everything, because a test that cares about time says so by
 * overriding it, and one id per kind, because a test that needs two rows apart
 * says that by overriding the id too.
 */

import type {
  AgentConfigDto,
  AgentEventDto,
  AiPermissionsStatusDto,
  components,
  DashboardDto,
  EffortDto,
  ForgeDto,
  GoalDto,
  LearnedPermissionDto,
  ModelDto,
  PlanDocumentDto,
  RepositoryDto,
  SessionDto,
  SessionEntryDto,
  SessionRowDto,
  SkillDto,
  TaskDto,
  TaskPageDto,
  TaskRowDto,
  TokenUsage,
  WorkflowDto,
  WorkflowStepDto,
} from "@/api"
import { type SessionPages, sessionOrder } from "@/api/session-rows"
import { type TaskPages, taskPage, taskRow } from "@/api/task-rows"

type SessionPageDto = components["schemas"]["SessionPageDto"]

/** The instant everything the daemon holds was created and last touched. */
const STAMP = "2026-01-01T00:00:00Z"

export const GOAL_ID = "01JGOAL0000000000000000001"
const TASK_ID = "01JTASK0000000000000000001"
const SESSION_ID = "01JSESS0000000000000000001"
const AUTHOR_ID = "01JAGENT0000000000000AUTH"
const REVIEWER_ID = "01JAGENT0000000000000REVW"
const REPO_ID = "01JREPO0000000000000000001"
const LEARNED_ID = "01JLEARNED000000000000001"

/** One agent step, with no skill, no rank and no gate but for the overrides. */
export function aStep(overrides: Partial<WorkflowStepDto> = {}): WorkflowStepDto {
  return {
    form: "agent",
    id: "develop",
    title: "Develop",
    description: "",
    skills: [],
    ranks: [],
    session: null,
    gates: [],
    subflow: null,
    members: null,
    ...overrides,
  }
}

/** A parallel step whose members are `titles`, each with its title in kebab case as its id. */
export function aParallelStep(
  titles: readonly string[],
  overrides: Partial<WorkflowStepDto> = {},
): WorkflowStepDto {
  const members = titles.map((title) => ({
    id: title.toLowerCase().replaceAll(" ", "-"),
    title,
    description: "",
    skills: ["code-review"],
    ranks: [],
  }))
  return aStep({ form: "parallel", id: "checks", title: "Checks", members, ...overrides })
}

export function aWorkflow(overrides: Partial<WorkflowDto> = {}): WorkflowDto {
  return {
    name: "develop-review-land",
    document:
      "name: develop-review-land\nsteps:\n  - id: develop\n    title: Develop\n    description: Build the task.",
    builtin: true,
    steps: [
      aStep({
        description: "Build the task.",
        skills: ["coding"],
        ranks: ["balanced"],
        gates: ["committed"],
      }),
    ],
    created_at: STAMP,
    updated_at: STAMP,
    ...overrides,
  }
}

/** What a row has spent: no tokens and no cost, but for the overrides. */
export function aTokenUsage(overrides: Partial<TokenUsage> = {}): TokenUsage {
  return {
    input_tokens: 0,
    cached_input_tokens: 0,
    cache_write_input_tokens: 0,
    output_tokens: 0,
    cost_usd: null,
    cost_estimated: false,
    ...overrides,
  }
}

/** A row nobody has reported tokens for, which is how every fixture starts. */
const NO_TOKENS = aTokenUsage()

export function aGoal(overrides: Partial<GoalDto> = {}): GoalDto {
  return {
    id: GOAL_ID,
    title: "Ship the board",
    description: "",
    issue_url: null,
    model: "claude-agent-acp:claude-sonnet-5",
    orchestrated: true,
    workflow: "build-test",
    repository: aRepository(),
    base_branch: "main",
    steps: [],
    status: "active",
    usage: {
      agents: [],
      total: NO_TOKENS,
      orchestrator: NO_TOKENS,
    },
    created_at: STAMP,
    updated_at: STAMP,
    ...overrides,
  }
}

/** A saved revision of the plan document of {@link aGoal}. */
export function aPlanDocument(overrides: Partial<PlanDocumentDto> = {}): PlanDocumentDto {
  return {
    goal_id: GOAL_ID,
    revision: 1,
    author: "orchestrator",
    text: "# Plan: Ship it\n\n## Summary\nOne task.\n\n## Decisions\n",
    problems: [],
    approved_revision: null,
    other_author_revision: null,
    review: null,
    ...overrides,
  }
}

export function aTask(overrides: Partial<TaskDto> = {}): TaskDto {
  return {
    id: TASK_ID,
    goal_id: GOAL_ID,
    parent_id: null,
    parent_step: null,
    subtasks: [],
    title: "Wire the sessions screen",
    description: "",
    status: "in_progress",
    branch: "wire-the-sessions-screen-000001",
    base_branch: "main",
    landing: "merge",
    issue_url: null,
    wait: null,
    members: [],
    repo_id: REPO_ID,
    stalled: false,
    agents: [
      {
        id: AUTHOR_ID,
        step: "build",
        skills: ["coding"],
        model: "claude-agent-acp:claude-sonnet-5",
      },
      {
        id: REVIEWER_ID,
        step: "test",
        skills: ["code-review"],
        model: "claude-agent-acp:claude-sonnet-5",
      },
    ],
    depends_on: [],
    usage: { total: NO_TOKENS, agents: [] },
    tree_usage: NO_TOKENS,
    created_at: STAMP,
    updated_at: STAMP,
    ...overrides,
  }
}

/** The list row of `aTask` under the same overlay. */
export function aTaskRow(overrides: Partial<TaskDto> = {}): TaskRowDto {
  return taskRow(aTask(overrides))
}

/** One page of `GET /v1/tasks` over whole tasks: their short rows, newest first. */
export function aTaskPage(tasks: TaskDto[], page: Partial<TaskPageDto> = {}): TaskPageDto {
  return { ...taskPage(tasks), daemon_id: "00000000000000000000000001", ...page }
}

/** The cache entry of a task list: what an infinite query over the pages holds. */
export function aTaskList(...pages: TaskPageDto[]): TaskPages {
  return { pages, pageParams: pages.map((_, index) => pages[index - 1]?.next_cursor ?? null) }
}

export function aSession(overrides: Partial<SessionDto> = {}): SessionDto {
  const id = overrides.id ?? SESSION_ID
  return {
    id,
    goal_id: GOAL_ID,
    task_id: TASK_ID,
    seat: "agent",
    task_agent_id: AUTHOR_ID,
    model: "claude-agent-acp:claude-sonnet-5",
    internal_session_id: null,
    worktree_path: null,
    status: "running",
    attention_reason: null,
    attention_since: null,
    last_activity_at: STAMP,
    usage: NO_TOKENS,
    context_used: null,
    context_size: null,
    created_at: STAMP,
    ended_at: null,
    pull_request_id: null,
    ...overrides,
  }
}

/**
 * One page of `GET /v1/sessions` holding these sessions, as the daemon
 * answers it.
 */
export function aSessionPage(
  sessions: SessionRowDto[],
  page: Partial<SessionPageDto> = {},
): SessionPageDto {
  return aPage(
    sessions.map(
      ({ worktree_path, ...session }): SessionEntryDto => ({
        ...session,
        agent_id: session.model.split(":")[0] ?? "",
        working_directory: worktree_path,
      }),
    ),
    page,
  )
}

/**
 * The cache entry of a paged sessions list. More pages follow the last one
 * where `total` is over the rows it holds.
 */
export function aSessionList(total: number, ...pages: SessionRowDto[][]): SessionPages {
  const more = total > pages.flat().length
  return {
    pages: pages.map((sessions, index) => {
      const last = sessions.at(-1)
      const cursor = more || index < pages.length - 1 ? `after-${index}` : null
      return {
        sessions,
        total,
        next_cursor: cursor,
        end: cursor && last ? sessionOrder(last) : null,
      }
    }),
    pageParams: pages.map((_, index) => (index === 0 ? null : `after-${index - 1}`)),
  }
}

function aPage(sessions: SessionEntryDto[], page: Partial<SessionPageDto>): SessionPageDto {
  return {
    sessions,
    next_cursor: null,
    total: sessions.length,
    ...page,
  }
}

type StoredSubagent = { id: string; title?: string | null }
type StoredAgentEventDto = AgentEventDto & { subagent?: StoredSubagent | null }

export function anAgentEvent(overrides: Partial<StoredAgentEventDto> = {}): StoredAgentEventDto {
  return {
    id: "01JEVENT000000000000000001",
    session_id: SESSION_ID,
    task_id: TASK_ID,
    kind: "post_tool_use",
    summary: "Read AGENTS.md.",
    payload: { tool_name: "Read", cwd: "/Users/me/dev/ariadne" },
    created_at: STAMP,
    ...overrides,
  }
}

export function aSkill(overrides: Partial<SkillDto> = {}): SkillDto {
  return {
    name: "coding",
    seat: "task",
    scope: "produce",
    summary: "Implement a task from its specification.",
    document: "---\nname: coding\ndescription: Implement a task from its specification.\n---\n",
    document_is_default: true,
    builtin: true,
    created_at: STAMP,
    updated_at: STAMP,
    ...overrides,
  }
}

export function aDashboard(overrides: Partial<DashboardDto> = {}): DashboardDto {
  return {
    name: "default",
    builtin: true,
    document_is_default: true,
    document: { kind: "Dashboard", metadata: { name: "default" }, spec: {} },
    created_at: STAMP,
    updated_at: STAMP,
    ...overrides,
  }
}

export function aRepository(overrides: Partial<RepositoryDto> = {}): RepositoryDto {
  return {
    auto_merge: false,
    id: REPO_ID,
    path: "/home/me/dev/ariadne",
    base_branch: "main",
    description: "The orchestrator itself.",
    permission_mode: "auto",
    default_workflow: "build-test",
    landing: "merge",
    specification: "openspec",
    forge: null,
    created_at: STAMP,
    updated_at: STAMP,
    ...overrides,
  }
}

export function aForge(overrides: Partial<ForgeDto> = {}): ForgeDto {
  return {
    webhook: {
      state: "polling",
      url: null,
      error: null,
      last_delivery_at: null,
      fetch_error: null,
    },
    kind: "github",
    host: "github.com",
    owner: "acme",
    name: "widgets",
    remote: "origin",
    enabled: false,
    login: null,
    webhook_enabled: true,
    poll_interval_minutes: null,
    ...overrides,
  }
}

export function anAgentConfig(overrides: Partial<AgentConfigDto> = {}): AgentConfigDto {
  return {
    agent_id: "claude-agent-acp",
    extra_flags: [],
    default_flags: [],
    ...overrides,
  }
}

type AcpAgentDto = components["schemas"]["AcpAgentDto"]

export function anAcpAgent(overrides: Partial<AcpAgentDto> = {}): AcpAgentDto {
  return {
    id: "claude-agent-acp",
    command: ["claude-agent-acp"],
    source: "registry",
    status: "ready",
    capabilities: {
      stdio: true,
      protocol_v1: true,
      session_new: true,
      model: true,
      thought_level: true,
      session_load: true,
    },
    degraded: [],
    rejection_reason: null,
    icon: null,
    ...overrides,
  }
}

/** One reasoning effort a `GET /v1/models` entry can be run at. */
export function anEffort(overrides: Partial<EffortDto> = {}): EffortDto {
  return {
    id: "medium",
    description: null,
    default: false,
    ...overrides,
  }
}

/** One entry of the model catalog `GET /v1/models` serves. */
export function aModel(overrides: Partial<ModelDto> = {}): ModelDto {
  return {
    id: "claude-agent-acp:claude-sonnet-5",
    agent_id: "claude-agent-acp",
    description: null,
    efforts: [],
    enabled: true,
    rank: null,
    ...overrides,
  }
}

/** The AI permission settings row `GET /v1/permissions/ai` answers with, off by default. */
export function anAiPermissionsStatus(
  overrides: Partial<AiPermissionsStatusDto> = {},
): AiPermissionsStatusDto {
  return {
    enabled: false,
    allow_threshold: 0.2,
    deny_threshold: 0.8,
    gateway: null,
    model: null,
    in_use: null,
    state: "disabled",
    unavailable_reason: null,
    ...overrides,
  }
}

/** A row `GET /v1/permissions/learned` answers with, one user choice or denial. */
export function aLearnedPermission(
  overrides: Partial<LearnedPermissionDto> = {},
): LearnedPermissionDto {
  return {
    id: LEARNED_ID,
    repository_id: REPO_ID,
    tool_name: "Bash",
    key: '{"command":"ls"}',
    level: "command",
    family: "ls",
    risk_tags: [],
    scope: "repository",
    tool_call: { title: "Bash", kind: "execute", rawInput: { command: "ls" } },
    options: [
      { optionId: "yes", name: "Allow", kind: "allow_once" },
      { optionId: "no", name: "Reject", kind: "reject_once" },
    ],
    selected_option: "yes",
    target: "learn",
    output: null,
    created_at: STAMP,
    updated_at: STAMP,
    ...overrides,
  }
}
