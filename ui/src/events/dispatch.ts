/**
 * The one place where daemon events meet the query cache.
 *
 * Two rules, applied to every event kind:
 *
 * 1. **Patch the detail.** Events are fat — they carry the whole updated DTO —
 *    so the entity's own `detail` key is written straight into the cache and an
 *    open detail screen updates without a round trip.
 * 2. **Invalidate the lists.** List responses are paginated and filtered, so
 *    they are refetched rather than patched. Only `<entity>.lists()` is
 *    invalidated, which by the key convention never disturbs detail entries.
 *    Two events patch the lists from their row instead: `task_updated` (see
 *    `patchTaskLists`) and the session events (see `patchSessionLists`).
 *
 * Screens therefore need no event handling of their own: read with the keys in
 * `src/api/query-keys.ts` and the cache stays live.
 *
 * `ai_permissions_updated` and `forge_settings_updated` have no list beside
 * their detail: each is one settings row, so the whole cache each moves is
 * `setQueryData`.
 *
 * Every host has its own stream, and an event patches the keys of the host it
 * came from (`[host, entity, …]`). `host_updated` of the settings daemon
 * patches the app's hosts in `qk.hosts.list()`, and reads the models of a host
 * whose sync ended again; that of another daemon patches only the list read
 * from it, `qk.hosts.list(host)`.
 *
 * Anything that arrives while a stream is down is lost — the daemon has no
 * replay. `invalidateEverything` is the recovery path and runs on every
 * reconnect and on every `resync`, for that stream's host.
 */

import type { Query, QueryClient, QueryKey } from "@tanstack/react-query"

import {
  type AcpAgentDto,
  cacheExplanation,
  cachePlanDocument,
  type DomainEvent,
  dropTask,
  type GoalDto,
  type Host,
  type HostDto,
  hasEnded,
  heldRow,
  hostBaseUrl,
  LOCAL_HOST,
  latestActivity,
  patchSessionPages,
  patchTaskActivity,
  patchTaskPages,
  patchWholeList,
  qk,
  rememberHosts,
  type SessionDto,
  type SessionPageFilters,
  type SessionPages,
  type SessionRowDto,
  sessionBelongs,
  sessionMatches,
  sessionTotal,
  type TaskDto,
  type TaskPages,
  type TaskRowDto,
  type TaskStatus,
  taskRow,
  taskRows,
  totalAfterRead,
} from "@/api"

/** The host list with `host` in place of its row, or added to it. */
function upsertHost(rows: HostDto[], host: HostDto): HostDto[] {
  return rows.some((row) => row.name === host.name)
    ? rows.map((row) => (row.name === host.name ? host : row))
    : [...rows, host]
}

/**
 * Apply one domain event to the query cache, under the keys of the host whose
 * stream delivered it: ids are a daemon's own, so an event only ever moves
 * its own host's entries.
 */
export function dispatchDomainEvent(
  queryClient: QueryClient,
  host: Host,
  event: DomainEvent,
): void {
  switch (event.event) {
    case "attention_changed": {
      void queryClient.invalidateQueries({ queryKey: qk.attention.lists(host) })
      break
    }
    case "pull_requests_changed": {
      // The event carries no request, so every list and detail reads the
      // daemon's newest held fetch or row read again.
      void queryClient.invalidateQueries({
        queryKey: qk.pullRequests.all(host),
        predicate: (query) => !holdsWorktreeRead(query),
      })
      // A reviewer session's own give-up, set or cleared, is a recovery
      // item's own evidence (`PullRequestRow::reviewer_given_up_at`).
      void queryClient.invalidateQueries({ queryKey: qk.attention.lists(host) })
      break
    }
    case "goal_created": {
      queryClient.setQueryData(qk.goals.detail(host, event.data.id), event.data)
      void queryClient.invalidateQueries({ queryKey: qk.goals.lists(host) })
      break
    }
    case "goal_updated": {
      queryClient.setQueryData(qk.goals.detail(host, event.data.id), event.data)
      void queryClient.invalidateQueries({ queryKey: qk.goals.lists(host) })
      // The `live` task lists leave out the tasks of an ended goal, and a task
      // row does not say that its goal ended: their pages are read again.
      if (event.data.status === "completed" || event.data.status === "cancelled") {
        void queryClient.invalidateQueries({ queryKey: qk.tasks.list(host, { live: true }) })
      }
      // The orchestrator's own confirmed-turn and give-up evidence rides on
      // this same event (`Goal::orchestrator_answered_failed_task_ids`,
      // `Goal::orchestrator_given_up_at`) — both a failed task's own item
      // and the taskless orchestrator's own item can turn on it.
      void queryClient.invalidateQueries({ queryKey: qk.attention.lists(host) })
      break
    }
    case "goal_deleted": {
      // The goal and everything under it are gone in one write, so its own
      // caches go with it; tasks and sessions are listed goal-first, so those
      // lists are refetched rather than pruned entry by entry.
      queryClient.removeQueries({ queryKey: qk.goals.detail(host, event.data.id) })
      void queryClient.invalidateQueries({ queryKey: qk.goals.lists(host) })
      void queryClient.invalidateQueries({ queryKey: qk.tasks.all(host) })
      void queryClient.invalidateQueries({ queryKey: qk.sessions.all(host) })
      // A deleted goal can take a recovery item's affected task with it.
      void queryClient.invalidateQueries({ queryKey: qk.attention.lists(host) })
      break
    }
    case "plan_document_updated": {
      cachePlanDocument(queryClient, host, event.data)
      break
    }
    case "task_created": {
      queryClient.setQueryData(qk.tasks.detail(host, event.data.id), event.data)
      void queryClient.invalidateQueries({ queryKey: qk.tasks.lists(host) })
      break
    }
    case "task_updated": {
      const { task, transition } = event.data
      const before = queryClient.getQueryData<TaskDto>(qk.tasks.detail(host, task.id))
      queryClient.setQueryData(qk.tasks.detail(host, task.id), task)
      patchTaskLists(queryClient, host, task, turnsTree(task, transition, before))
      if (task.execution_context && task.goal_id) {
        void queryClient.invalidateQueries({ queryKey: qk.goals.detail(host, task.goal_id) })
        void queryClient.invalidateQueries({ queryKey: qk.goals.lists(host) })
      }
      if (transition) {
        void queryClient.invalidateQueries({ queryKey: qk.tasks.transitions(host, task.id) })
        // Landing the task is a transition too, and the diff endpoint answers
        // for the merge commit once there is one: what it returned before the
        // status moved is no longer what it would return now. The tree and the
        // files it browses answer for the same change.
        invalidateTaskChange(queryClient, host, task.id)
      }
      // A failed task is a machine-resource recovery item's own evidence.
      void queryClient.invalidateQueries({ queryKey: qk.attention.lists(host) })
      break
    }
    case "task_deleted": {
      dropTask(queryClient, host, event.data.id)
      break
    }
    case "task_branch_updated": {
      // A commit in the author's worktree. Nothing about the task row itself
      // changed — only the change it would answer with.
      invalidateTaskChange(queryClient, host, event.data.task_id)
      break
    }
    case "session_created": {
      cacheSession(queryClient, host, event.data, { created: true })
      invalidateWatchedPullRequest(queryClient, host, event.data.pull_request_id)
      break
    }
    case "session_updated": {
      cacheSession(queryClient, host, event.data)
      // Attention items can outlive a session flag and are not derived from
      // the session cache, which may not have seen the previous flag.
      void queryClient.invalidateQueries({ queryKey: qk.attention.lists(host) })
      invalidateWatchedPullRequest(queryClient, host, event.data.pull_request_id)
      // A far session's agent events are not relayed on this stream, so its
      // activity moves with the session row. A local session still moves on
      // `agent_event` alone.
      if (event.data.id.startsWith("far~")) {
        void queryClient.invalidateQueries({
          queryKey: qk.agentEvents.list(host, { session: event.data.id }),
        })
      }
      break
    }
    case "agent_event": {
      void queryClient.invalidateQueries({ queryKey: qk.agentEvents.lists(host) })
      break
    }
    case "skill_created": {
      queryClient.setQueryData(qk.skills.detail(host, event.data.name), event.data)
      void queryClient.invalidateQueries({ queryKey: qk.skills.lists(host) })
      break
    }
    case "skill_updated": {
      queryClient.setQueryData(qk.skills.detail(host, event.data.name), event.data)
      void queryClient.invalidateQueries({ queryKey: qk.skills.lists(host) })
      break
    }
    case "skill_deleted": {
      queryClient.removeQueries({ queryKey: qk.skills.detail(host, event.data.id) })
      void queryClient.invalidateQueries({ queryKey: qk.skills.lists(host) })
      break
    }
    case "workflow_created":
    case "workflow_updated": {
      queryClient.setQueryData(qk.workflows.detail(host, event.data.name), event.data)
      void queryClient.invalidateQueries({ queryKey: qk.workflows.lists(host) })
      break
    }
    case "workflow_deleted": {
      queryClient.removeQueries({ queryKey: qk.workflows.detail(host, event.data.id) })
      void queryClient.invalidateQueries({ queryKey: qk.workflows.lists(host) })
      break
    }
    case "repository_created": {
      queryClient.setQueryData(qk.repositories.detail(host, event.data.id), event.data)
      void queryClient.invalidateQueries({ queryKey: qk.repositories.lists(host) })
      break
    }
    case "repository_updated": {
      queryClient.setQueryData(qk.repositories.detail(host, event.data.id), event.data)
      void queryClient.invalidateQueries({ queryKey: qk.repositories.lists(host) })
      // Goals reference repositories live and carry them inline as
      // `GoalDto.repository`, so an edited path or base branch is stale in every
      // goal that works in it until the goals are read again. This is the one
      // case that reaches outside its own entity, and the reason it has to.
      void queryClient.invalidateQueries({ queryKey: qk.goals.all(host) })
      // A task with no named base has the base of its repository, and its diff
      // is read against it.
      void queryClient.invalidateQueries({ queryKey: qk.tasks.all(host) })
      // A forge fetch error is a configuration recovery item's own evidence.
      void queryClient.invalidateQueries({ queryKey: qk.attention.lists(host) })
      break
    }
    case "repository_deleted": {
      queryClient.removeQueries({ queryKey: qk.repositories.detail(host, event.data.id) })
      void queryClient.invalidateQueries({ queryKey: qk.repositories.lists(host) })
      // A deleted repository can take a configuration recovery item with it.
      void queryClient.invalidateQueries({ queryKey: qk.attention.lists(host) })
      break
    }
    case "ai_permissions_updated": {
      // One row, no list: the whole cache the Permissions screen reads.
      queryClient.setQueryData(qk.permissions.ai(host), event.data)
      break
    }
    case "learned_permission_created":
    case "learned_permission_updated": {
      queryClient.setQueryData(qk.learnedPermissions.detail(host, event.data.id), event.data)
      void queryClient.invalidateQueries({ queryKey: qk.learnedPermissions.lists(host) })
      break
    }
    case "learned_permission_deleted": {
      queryClient.removeQueries({ queryKey: qk.learnedPermissions.detail(host, event.data.id) })
      void queryClient.invalidateQueries({ queryKey: qk.learnedPermissions.lists(host) })
      break
    }
    case "forge_settings_updated": {
      // One row, no list: the tunnel the settings dialog and the repositories screen read.
      queryClient.setQueryData(qk.forge.tunnel(host), event.data)
      break
    }
    case "issues_changed": {
      // Issues are read off the forge, not stored: the event carries no
      // issue, only the repository whose open issues moved, so its lists are
      // read again — both assignment filters.
      void queryClient.invalidateQueries({
        queryKey: qk.issues.ofRepository(host, event.data.repository_id),
      })
      break
    }
    case "dashboard_created":
    case "dashboard_updated": {
      queryClient.setQueryData(qk.dashboards.detail(host, event.data.name), event.data)
      void queryClient.invalidateQueries({ queryKey: qk.dashboards.lists(host) })
      break
    }
    case "dashboard_deleted": {
      // Fat like the other two dashboard events — the daemon sends the
      // whole `DashboardDto` here too, not the generic `DeletedDto` every
      // other `*_deleted` event carries, since dashboards have no id of
      // their own for one to name; only `name` is read, to drop the row.
      queryClient.removeQueries({ queryKey: qk.dashboards.detail(host, event.data.name) })
      void queryClient.invalidateQueries({ queryKey: qk.dashboards.lists(host) })
      break
    }
    case "decision_model_updated": {
      const queryKey = qk.aiGateways.defaultModel(host)
      // A read started before this write can still carry the previous pair.
      void queryClient.cancelQueries({ queryKey, exact: true })
      queryClient.setQueryData(queryKey, event.data)
      break
    }
    case "model_ranking_updated": {
      const queryKey = qk.models.ranking(host)
      // A read started before this event can still carry the older count.
      void queryClient.cancelQueries({ queryKey, exact: true })
      queryClient.setQueryData(queryKey, event.data)
      // Each answer stores a rank, so the catalog is read again with it.
      void queryClient.invalidateQueries({ queryKey: qk.models.lists(host) })
      break
    }
    case "ai_gateway_updated": {
      queryClient.setQueryData(qk.aiGateways.detail(host, event.data.name), event.data)
      void queryClient.invalidateQueries({ queryKey: qk.aiGateways.lists(host) })
      // Another address or key lists other models.
      void queryClient.invalidateQueries({ queryKey: qk.aiGateways.models(host, event.data.name) })
      // The catalog holds a row for each coding model of a gateway.
      void queryClient.invalidateQueries({ queryKey: qk.models.lists(host) })
      // The AI permission model's state is what its gateway answers now.
      void queryClient.invalidateQueries({ queryKey: qk.permissions.ai(host) })
      break
    }
    case "ai_gateway_deleted": {
      // Fat, as `dashboard_deleted`: a gateway has only its name.
      queryClient.removeQueries({ queryKey: qk.aiGateways.detail(host, event.data.name) })
      void queryClient.invalidateQueries({ queryKey: qk.aiGateways.lists(host) })
      void queryClient.invalidateQueries({ queryKey: qk.models.lists(host) })
      void queryClient.invalidateQueries({ queryKey: qk.permissions.ai(host) })
      break
    }
    case "host_deleted": {
      if (host !== LOCAL_HOST) {
        queryClient.setQueryData<HostDto[]>(qk.hosts.list(host), (rows) =>
          rows?.filter((row) => row.name !== event.data.name),
        )
        break
      }
      const rows = queryClient.setQueryData<HostDto[]>(qk.hosts.list(), (rows) =>
        rows?.filter((row) => row.name !== event.data.name),
      )
      if (rows) rememberHosts(rows)
      queryClient.removeQueries({ queryKey: qk.host(event.data.name) })
      break
    }
    case "host_updated": {
      // The app's hosts are the settings daemon's configuration. Another
      // daemon's own hosts only patch the list read from it, where one was,
      // and never move where `api(host)` points.
      if (host !== LOCAL_HOST) {
        queryClient.setQueryData<HostDto[]>(
          qk.hosts.list(host),
          (rows) => rows && upsertHost(rows, event.data),
        )
        break
      }
      const before = hostBaseUrl(event.data.name)
      const syncedBefore = queryClient
        .getQueryData<HostDto[]>(qk.hosts.list())
        ?.find((row) => row.name === event.data.name)?.sync?.last_in_sync_at
      const rows = queryClient.setQueryData<HostDto[]>(qk.hosts.list(), (rows) =>
        upsertHost(rows ?? [], event.data),
      )
      if (rows) rememberHosts(rows)
      // A host that came up, or moved, answers every read it failed before.
      const after = hostBaseUrl(event.data.name)
      if (after !== null && after !== before) {
        void queryClient.invalidateQueries({ queryKey: qk.host(event.data.name) })
      }
      // A sync that ended pushed the ranks and switches of `local`: the
      // host's catalog is read again, so no row says it still differs.
      if (event.data.sync?.last_in_sync_at !== syncedBefore) {
        void queryClient.invalidateQueries({ queryKey: qk.models.lists(event.data.name) })
      }
      break
    }
    case "fleet_updated":
      // The fleet state is for a daemon that reads it, and no screen shows
      // it yet.
      break
    case "acp_agent_updated":
      patchAcpAgent(queryClient, host, event.data)
      break
    case "explanation_updated": {
      // The whole explanation, its steps included: the walkthrough moves with no read.
      cacheExplanation(queryClient, host, event.data)
      break
    }
    default: {
      // A kind the generated types do not know about: the daemon is newer than
      // these types. Regenerate with `npm run gen:api`.
      const unknown: never = event
      console.warn("[events] unhandled domain event", unknown)
    }
  }
}

/**
 * Write a changed agent into the host's agent list, in place. Download
 * progress sends one event each second, so the list is not read again. A list
 * that is still being read is, as `patchSessionLists` says why.
 *
 * An agent that is not installed and has no version of the index left it, so
 * the daemon lists it no more, and it goes from the list.
 *
 * With no operation, the change is over: an install, an upgrade or an
 * uninstall can move the agent's flags and models, so both are read again.
 */
function patchAcpAgent(queryClient: QueryClient, host: Host, agent: AcpAgentDto): void {
  const queryKey = qk.acpAgents.list(host)
  if (queryClient.getQueryState(queryKey)?.fetchStatus === "fetching") {
    void queryClient.invalidateQueries({ queryKey, exact: true })
  } else {
    queryClient.setQueryData<AcpAgentDto[]>(queryKey, (rows) => {
      if (!rows) return rows
      if (agent.status === "not_installed" && agent.index_version == null) {
        return rows.filter((row) => row.id !== agent.id)
      }
      return rows.some((row) => row.id === agent.id)
        ? rows.map((row) => (row.id === agent.id ? agent : row))
        : [...rows, agent]
    })
  }
  if (!agent.operation) {
    void queryClient.invalidateQueries({ queryKey: qk.agents.lists(host) })
    void queryClient.invalidateQueries({ queryKey: qk.models.lists(host) })
  }
}

/**
 * The change of a task moved: its branch diff, narrowed or whole, and the tree
 * and the files the worktree browser reads off the same head.
 */
function invalidateTaskChange(queryClient: QueryClient, host: Host, taskId: string): void {
  void queryClient.invalidateQueries({ queryKey: qk.tasks.diff(host, taskId) })
  void queryClient.invalidateQueries({ queryKey: qk.tasks.tree(host, taskId) })
  void queryClient.invalidateQueries({ queryKey: qk.tasks.file(host, taskId) })
}

/**
 * A tree, stat, diff or file of a pull request that has its answer. No event
 * reads it again: the Changes tab does, when the head or the base moves. A
 * read that failed is not one, so a session that starts ends its `409`.
 */
function holdsWorktreeRead({ queryKey, state }: Query): boolean {
  const [, , scope, , part] = queryKey
  return (
    scope === "detail" &&
    (part === "tree" || part === "diff" || part === "file") &&
    state.status === "success"
  )
}

/**
 * A pull request session that starts or moves: the request names its newest
 * session (`PullRequestDto.session_id`), so its detail and every list holding
 * it are read again. Nothing for any other session.
 */
function invalidateWatchedPullRequest(
  queryClient: QueryClient,
  host: Host,
  pullRequestId: string | null | undefined,
): void {
  if (!pullRequestId) return
  void queryClient.invalidateQueries({
    queryKey: qk.pullRequests.detail(host, pullRequestId),
    predicate: (query) => !holdsWorktreeRead(query),
  })
  void queryClient.invalidateQueries({ queryKey: qk.pullRequests.lists(host) })
}

/** The daemon-side filters a task list key carries (`TaskListFilters`). */
interface TaskListKeyFilters {
  goal?: string
  status?: string
  live?: true
  parent?: string
  tree?: string
  top?: true
}

/** What the cache holds of a task: the whole task, or its row in a list. */
type KnownTask = Pick<TaskRowDto, "id" | "parent_id" | "status">

/** What the cache holds of a task: its detail, else its row in a cached list. */
function knownTask(queryClient: QueryClient, host: Host, id: string): KnownTask | undefined {
  const whole = queryClient.getQueryData<TaskDto>(qk.tasks.detail(host, id))
  if (whole) return whole
  const lists = queryClient.getQueriesData<TaskPages>({ queryKey: qk.tasks.lists(host) })
  for (const [, list] of lists) {
    for (const page of list?.pages ?? []) {
      const row = page.tasks.find((one) => one.id === id)
      if (row) return row
    }
  }
  return undefined
}

/** The tasks above a task in its tree. */
interface Lineage {
  /** Their ids, the parent first, as far as the cache knows the way up. */
  ids: string[]
  /** The task with no parent. Undefined where the cache does not hold a task on the way to it. */
  top: KnownTask | undefined
}

/**
 * The tree of a task, from its `parent_id` and that of each task above it. The
 * parent of a subtask gets an event at each change of the subtask, so the
 * cache holds it but for a short time.
 */
function lineage(queryClient: QueryClient, host: Host, task: TaskDto): Lineage {
  const ids: string[] = []
  let at: KnownTask | undefined = task
  while (at?.parent_id && !ids.includes(at.parent_id)) {
    ids.push(at.parent_id)
    at = knownTask(queryClient, host, at.parent_id)
  }
  return { ids, top: at && !at.parent_id ? at : undefined }
}

/**
 * Whether the daemon's `live` list holds a task. Undefined where the cache
 * cannot say: the list then keeps the task that it has, and takes no other.
 *
 * A subtask is live while the task with no parent of its tree is, ended
 * subtasks too. The row of a task does not say whether its goal ended, so the
 * cached goal says it: the tasks of a cancelled goal still move after the
 * event of the goal. A task of a goal that is not in the cache counts as live.
 */
function isLive(
  queryClient: QueryClient,
  host: Host,
  task: TaskDto,
  top: KnownTask | undefined,
): boolean | undefined {
  if (task.parent_id) return top && !hasEnded(top.status)
  if (!task.goal_id) return !hasEnded(task.status)
  const goal = queryClient.getQueryData<GoalDto>(qk.goals.detail(host, task.goal_id))
  return goal?.status !== "completed" && goal?.status !== "cancelled"
}

/**
 * Whether an event ends the tree of a task with no parent, or starts a tree
 * with subtasks again (a retry). The `live` lists leave out an ended task with
 * each subtask of it, and no row of a subtask says that its tree ended. So
 * those lists are read again.
 *
 * The transition of the event says what the task was. With none, the cache
 * says it, and a task that the cache does not hold counts as not ended.
 */
function turnsTree(
  task: TaskDto,
  transition: { from_status: string } | null | undefined,
  before: TaskDto | undefined,
): boolean {
  if (task.parent_id) return false
  const was = transition ? (transition.from_status as TaskStatus) : before?.status
  const wasEnded = was !== undefined && hasEnded(was)
  if (hasEnded(task.status)) return !wasEnded
  return wasEnded && task.subtasks.some((count) => count.all > 0)
}

/**
 * Write a changed task into every cached task list, in place.
 *
 * Tasks move often while agents work, and a read of a list reads each of its
 * loaded pages again. The event carries the whole task, and a list is narrowed
 * only by fields on it. So its short row goes into each list whose filter holds
 * it, in the daemon's order (newest first), and leaves each list whose filter
 * it left. A task on a page that is not loaded changes nothing.
 *
 * A `tree` list and a `live` list hold a subtask by the tasks above it. Where
 * the cache does not hold one of them, the list keeps the subtask that it has
 * and takes no other.
 *
 * `turned` says that the event ended the tree of the task, or started it
 * again: each `live` list takes the patch and is then read again, for the
 * subtasks of the task.
 *
 * Two lists are read again, not patched:
 *
 * - A list in a read, because that read can land after the patch with the
 *   older row. A read that a screen waits for lands, and one more read follows
 *   it for all the events that arrived in it. A cancel on each event could keep
 *   it from ever landing, and the daemon still answers each cancelled read.
 * - A list marked stale (a gap in the stream, a failed read), because a patch
 *   would clear the mark and keep what the list misses.
 */
function patchTaskLists(
  queryClient: QueryClient,
  host: Host,
  task: TaskDto,
  turned: boolean,
): void {
  let above: Lineage | undefined
  const tree = () => {
    above ??= lineage(queryClient, host, task)
    return above
  }
  for (const query of queryClient.getQueryCache().findAll({ queryKey: qk.tasks.lists(host) })) {
    const { fetchStatus, isInvalidated } = query.state
    const list = query.state.data as TaskPages | undefined
    const key = { queryKey: query.queryKey, exact: true }
    if (fetchStatus === "fetching" && query.isActive()) {
      void queryClient
        .invalidateQueries(key, { cancelRefetch: false })
        .then(() => queryClient.invalidateQueries(key, { cancelRefetch: false }))
      continue
    }
    if (fetchStatus === "fetching" || isInvalidated) {
      // The cancel stops a read that no screen waits for. Such a read would
      // land after the mark and clear it.
      void queryClient
        .cancelQueries(key)
        .then(() => queryClient.invalidateQueries(key, { cancelRefetch: false }))
      continue
    }
    if (!list) continue
    const filters = (query.queryKey[3] ?? {}) as TaskListKeyFilters
    const held = list.pages.some((page) => page.tasks.some((one) => one.id === task.id))
    const inTree = (id: string) =>
      task.id === id || tree().ids.includes(id) || (tree().top ? false : held)
    const belongs =
      (!filters.goal || task.goal_id === filters.goal) &&
      (!filters.status || task.status === filters.status) &&
      (!filters.parent || task.parent_id === filters.parent) &&
      (!filters.top || !task.parent_id) &&
      (!filters.tree || inTree(filters.tree)) &&
      (!filters.live || (isLive(queryClient, host, task, tree().top) ?? held))
    const next = patchTaskPages(list, taskRow(task), belongs)
    if (next !== list) queryClient.setQueryData(query.queryKey, next)
    if (turned && filters.live) void queryClient.invalidateQueries(key)
  }
}

/**
 * Write a session that the daemon just gave into its detail and into every
 * cached sessions list. `created` says that no list can have it yet, and
 * `before` what it was, where the caller knows better than the cache.
 *
 * The session events do this, and so does an action on a session with its
 * answer. A new read of the lists would give the same rows, and would take a
 * reader deep in the Sessions screen back to its first page.
 */
export function cacheSession(
  queryClient: QueryClient,
  host: Host,
  session: SessionDto,
  known: { created?: boolean; before?: SessionDto } = {},
): void {
  patchSessionLists(queryClient, host, session, known)
  patchTaskActivityLists(queryClient, host, session)
  queryClient.setQueryData(qk.sessions.detail(host, session.id), session)
}

const activityDuringRead = new WeakMap<Query, Map<string, string>>()

/** Keep each loaded task row current, including a page that is still in flight. */
function patchTaskActivityLists(queryClient: QueryClient, host: Host, session: SessionDto): void {
  const { task_id: id, last_activity_at: at } = session
  if (!id || !at) return
  const cache = queryClient.getQueryCache()
  if (session.id.startsWith("far~")) {
    // The source daemon cannot supply this stamp again after a task list read.
    const clock = cache.build<string>(queryClient, {
      queryKey: qk.tasks.farActivity(host, id),
      gcTime: Number.POSITIVE_INFINITY,
    })
    clock.setData(latestActivity(clock.state.data, at) ?? at, { manual: true })
  }
  const activity = new Map([[id, at]])
  for (const query of cache.findAll({ queryKey: qk.tasks.lists(host) })) {
    const apply = (updates: ReadonlyMap<string, string>) => {
      const list = query.state.data as TaskPages | undefined
      if (!list) return
      const next = patchTaskActivity(list, updates)
      if (next !== list) query.setState({ data: next })
    }
    if (query.state.fetchStatus === "fetching") {
      let pending = activityDuringRead.get(query)
      if (!pending) {
        const updates = new Map<string, string>()
        pending = updates
        activityDuringRead.set(query, updates)
        const stop = cache.subscribe((event) => {
          if (event.query !== query) return
          if (event.type !== "removed" && query.state.fetchStatus === "fetching") return
          stop()
          activityDuringRead.delete(query)
          if (event.type !== "removed") apply(updates)
        })
      }
      pending.set(id, latestActivity(pending.get(id), at) ?? at)
    }
    apply(activity)
  }
}

/** A session that an event started or moved, and what was known of it before. */
interface SessionChange {
  session: SessionRowDto
  created: boolean
  before: SessionRowDto | undefined
}

/**
 * Write a started or moved session into every cached sessions list, in place.
 *
 * Sessions move several times a second while agents work, so a list is never
 * read again for an event. The event carries the whole row, and a list is
 * narrowed only by fields on that row and by the title, which the cache mostly
 * holds. So the patch is exact. The row goes where the daemon would put it:
 * newest activity first.
 *
 * A list in a read takes the event once that read ends (see
 * {@link afterSessionRead}).
 */
function patchSessionLists(
  queryClient: QueryClient,
  host: Host,
  event: SessionDto,
  known: { created?: boolean; before?: SessionDto },
): void {
  const queries = queryClient.getQueryCache().findAll({ queryKey: qk.sessions.lists(host) })
  if (queries.length === 0) return
  const title = cachedRow(queries, event.id)?.title ?? workTitle(queryClient, host, event)
  const { created = false, before = knownSession(queryClient, host, event.id) } = known
  const change = titled({ session: event, created, before }, title)
  for (const query of queries) {
    if (query.state.fetchStatus === "fetching") afterSessionRead(queryClient, host, query, change)
    else patchSessionList(query, change)
  }
}

/** What the cache holds of a session: its detail, else its row in a list. */
export function knownSession(
  queryClient: QueryClient,
  host: Host,
  id: string,
): SessionDto | undefined {
  return (
    queryClient.getQueryData<SessionDto>(qk.sessions.detail(host, id)) ??
    cachedRow(queryClient.getQueryCache().findAll({ queryKey: qk.sessions.lists(host) }), id)
  )
}

function titled(change: SessionChange, title: string | null | undefined): SessionChange {
  const { session, before } = change
  return {
    ...change,
    session: { ...session, title },
    before: before && { ...before, title },
  }
}

type SessionList = SessionRowDto[] | SessionPages | undefined

/** Whether the total of a list has the session of a change already. `held`: a loaded page has it. */
function isCounted(
  list: SessionPages,
  held: boolean,
  { session, created, before }: SessionChange,
  filters: SessionPageFilters,
): boolean {
  if (held) return true
  // With no page left, the total has the loaded sessions alone.
  if (created || !list.pages.at(-1)?.next_cursor) return false
  // A session that nothing knew was in the list if it is now.
  return sessionBelongs(before ?? session, filters)
}

/**
 * Patch one list. `setState` writes the data alone: a list that is stale or
 * failed to read a page stays so, and says so on the screen.
 */
function patchSessionList(query: Query, change: SessionChange, total?: number): void {
  const list = query.state.data as SessionList
  if (!list) return
  const { session } = change
  const filters = (query.queryKey[3] ?? {}) as SessionPageFilters
  let next: SessionList
  if (Array.isArray(list)) {
    // The board also reads the far sessions of a whole list from their events.
    next = patchWholeList(list, session, sessionMatches(session, filters))
  } else {
    const belongs = sessionBelongs(session, filters)
    const counted = isCounted(list, !!heldRow(list, session.id), change, filters)
    next = patchSessionPages(list, session, {
      belongs,
      total: total ?? sessionTotal(list) + Number(belongs) - Number(counted),
    })
  }
  if (next !== list) query.setState({ data: next })
}

/** The changes that wait for the end of a list's read, the newest of each session. */
const waiting = new WeakMap<Query, Map<string, SessionChange>>()

/**
 * Keep a change until the read of its list ends, then patch what is there. The
 * read can answer from before the event, and would put the older row back. A
 * new read for each event would start without end while agents work.
 *
 * A read that answers from after the event loses nothing: the newest event of
 * a session is its newest row, and it is applied last. The title is the one of
 * the answer, else the one that was known at the event.
 */
function afterSessionRead(
  queryClient: QueryClient,
  host: Host,
  query: Query,
  change: SessionChange,
): void {
  const { id } = change.session
  const held = waiting.get(query)
  if (held) {
    const first = held.get(id)
    const title = change.session.title ?? first?.session.title
    held.set(id, titled(first ? { ...first, session: change.session } : change, title))
    return
  }
  const changes = new Map([[id, change]])
  waiting.set(query, changes)
  const loaded = query.state.data as SessionList
  const stop = queryClient.getQueryCache().subscribe((event) => {
    if (event.query !== query) return
    if (event.type !== "removed" && query.state.fetchStatus === "fetching") return
    stop()
    waiting.delete(query)
    if (event.type === "removed") return
    const list = query.state.data as SessionList
    // Asked before the list with the new page takes the index of its rows over.
    const held = new Set([...changes.keys()].filter((id) => loaded && heldRow(loaded, id)))
    const events = [...changes.values()].map((one) =>
      titled(
        one,
        cachedRow([query], one.session.id)?.title ??
          one.session.title ??
          workTitle(queryClient, host, one.session),
      ),
    )
    if (!list || Array.isArray(list)) {
      for (const one of events) patchSessionList(query, one)
      return
    }
    // Pages that were there before the read stay when it adds one to them or
    // fails. The events are then counted on from the total before them.
    const kept = loaded && !Array.isArray(loaded) && list.pages[0] === loaded.pages[0]
    const total = kept
      ? totalAfterRead(sessionTotal(loaded), sessionTotal(list), moved(query, loaded, held, events))
      : undefined
    for (const one of events) patchSessionList(query, kept ? one : reread(query, one), total)
  })
}

/**
 * How many sessions the events added to a list of pages, and took out of it.
 * `held` are those that its loaded pages had.
 */
function moved(
  query: Query,
  list: SessionPages,
  held: ReadonlySet<string>,
  events: SessionChange[],
) {
  const filters = (query.queryKey[3] ?? {}) as SessionPageFilters
  const count = { joined: 0, left: 0 }
  for (const one of events) {
    const belongs = sessionBelongs(one.session, filters)
    const counted = isCounted(list, held.has(one.session.id), one, filters)
    if (belongs && !counted) count.joined += 1
    if (!belongs && counted) count.left += 1
  }
  return count
}

/**
 * A change for a list that was read again whole. A session that the event takes
 * out, and that the first page does not have, can be out of the total already.
 */
function reread(query: Query, change: SessionChange): SessionChange {
  const filters = (query.queryKey[3] ?? {}) as SessionPageFilters
  return sessionBelongs(change.session, filters) ? change : { ...change, before: change.session }
}

/** The row that the cached lists hold for a session: one with a title where there is one. */
function cachedRow(queries: Query[], id: string): SessionRowDto | undefined {
  let found: SessionRowDto | undefined
  for (const { state } of queries) {
    const list = state.data as SessionList
    const row = list && heldRow(list, id)
    if (row?.title) return row
    found ??= row
  }
  return found
}

/**
 * The title that `GET /v1/sessions` gives a session that no list holds: that of
 * its task, goal or pull request, where the cache holds it.
 */
function workTitle(queryClient: QueryClient, host: Host, session: SessionDto): string | undefined {
  type Titled = { id: string; title: string }
  const titleIn = (detail: QueryKey, lists: QueryKey, id: string): string | undefined =>
    queryClient.getQueryData<Titled>(detail)?.title ??
    queryClient
      .getQueriesData<Titled[] | TaskPages>({ queryKey: lists })
      .flatMap(([, list]) => (Array.isArray(list) ? list : (taskRows(list) as Titled[])))
      .find((row) => row.id === id)?.title
  const { task_id: task, goal_id: goal, pull_request_id: pull } = session
  if (task) return titleIn(qk.tasks.detail(host, task), qk.tasks.lists(host), task)
  if (goal) return titleIn(qk.goals.detail(host, goal), qk.goals.lists(host), goal)
  return pull
    ? queryClient.getQueryData<Titled>(qk.pullRequests.detail(host, pull))?.title
    : undefined
}

/**
 * Drop every assumption about one host's state: used after a gap in that
 * host's stream (reconnect, `resync`) where arbitrary events may have been
 * missed. Every other host's stream is still live, so its entries stay.
 */
export function invalidateEverything(queryClient: QueryClient, host: Host): void {
  void queryClient.invalidateQueries({ queryKey: qk.host(host) })
}
