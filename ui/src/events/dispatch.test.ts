/**
 * What the repository, goal-deletion and task events do to the query cache.
 *
 * This is what keeps a second window live: nothing on these screens polls, and
 * nothing on them handles events itself, so a repository registered, edited or
 * removed anywhere — another window, the CLI — only shows up because these
 * cases reach the keys the screen reads.
 *
 * Two of them reach outside their own entity, which is why they are asserted
 * twice over. `repository_updated`: a goal carries its repositories inline and
 * references them live, so an edited path is wrong in every goal that works in
 * it until the goals are read again. `goal_deleted`: the goal takes its tasks
 * and their sessions with it, and those are listed goal-first rather than
 * pruned entry by entry.
 *
 * `task_branch_updated` is the odd one the other way round: it is the only
 * event that says nothing about a row, so the assertions are as much about what
 * it leaves alone as about the diff it refetches.
 *
 * The recovery path is asserted against the client the app actually ships
 * ({@link createQueryClient}), because that is where it could go wrong: nothing
 * in it goes stale on its own any more, so a reconnect that only marked entries
 * stale would leave the screen showing what the daemon said before the gap.
 */

import {
  InfiniteQueryObserver,
  QueryClient,
  type QueryKey,
  QueryObserver,
} from "@tanstack/react-query"
import { describe, expect, it, vi } from "vitest"

import {
  createQueryClient,
  type DomainEvent,
  type GoalDto,
  qk,
  type RepositoryDto,
  rememberHosts,
  type SessionDto,
  type SessionPageFilters,
  type SessionPages,
  type SessionRowDto,
  type SessionRowPage,
  type TaskDto,
  type TaskPages,
  type TaskStatus,
} from "@/api"
import { taskListQueryOptions } from "@/features/tasks/queries"
import {
  aDashboard,
  aGoal,
  aLearnedPermission,
  anAiPermissionsStatus,
  aPlanDocument,
  aRepository,
  aSession,
  aSessionList,
  aTask,
  aTaskList,
  aTaskPage,
  aWorkflow,
} from "@/test/fixtures"
import { daemonFetch, jsonResponse } from "@/test/harness"
import { BOX, forgetHosts, LOCAL } from "@/test/hosts"
import { dispatchDomainEvent, invalidateEverything } from "./dispatch"

const REPOSITORY: RepositoryDto = aRepository({
  id: "01JREPO00000000000000ARI",
  description: null,
})

const GOAL: GoalDto = aGoal({
  status: "completed",
})

const TASK: TaskDto = aTask()

/** A client with a list and a detail already in it, as an open screen has. */
function seeded(): QueryClient {
  const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } })
  queryClient.setQueryData(qk.repositories.list("local"), [REPOSITORY])
  queryClient.setQueryData(qk.repositories.detail("local", REPOSITORY.id), REPOSITORY)
  queryClient.setQueryData(qk.goals.list("local"), [])
  return queryClient
}

/** Whether the entry under `key` was marked for refetching. */
function stale(queryClient: QueryClient, key: readonly unknown[]): boolean {
  return queryClient.getQueryState(key)?.isInvalidated === true
}

function dispatch(queryClient: QueryClient, event: DomainEvent): void {
  dispatchDomainEvent(queryClient, "local", event)
}

describe("repository events", () => {
  it("writes a created repository into its detail and refetches the list", () => {
    const queryClient = new QueryClient()
    queryClient.setQueryData(qk.repositories.list("local"), [])

    dispatch(queryClient, { event: "repository_created", data: REPOSITORY })

    expect(queryClient.getQueryData(qk.repositories.detail("local", REPOSITORY.id))).toEqual(
      REPOSITORY,
    )
    expect(stale(queryClient, qk.repositories.list("local"))).toBe(true)
  })

  it("patches an edited repository in place", () => {
    const queryClient = seeded()
    const moved = { ...REPOSITORY, path: "/srv/ariadne", base_branch: "trunk" }

    dispatch(queryClient, { event: "repository_updated", data: moved })

    expect(queryClient.getQueryData(qk.repositories.detail("local", REPOSITORY.id))).toEqual(moved)
    expect(stale(queryClient, qk.repositories.list("local"))).toBe(true)
  })

  it("refetches the goals too, because they carry the repository they reference", () => {
    const queryClient = seeded()

    dispatch(queryClient, {
      event: "repository_updated",
      data: { ...REPOSITORY, path: "/srv/ariadne" },
    })

    expect(stale(queryClient, qk.goals.list("local"))).toBe(true)
  })

  it("reads the tasks again when a repository changes", () => {
    const queryClient = seeded()
    queryClient.setQueryData(qk.tasks.detail("local", TASK.id), TASK)

    dispatch(queryClient, {
      event: "repository_updated",
      data: { ...REPOSITORY, base_branch: "trunk" },
    })

    expect(stale(queryClient, qk.tasks.detail("local", TASK.id))).toBe(true)
    expect(stale(queryClient, qk.goals.list("local"))).toBe(true)
  })

  it("drops a removed repository rather than leaving it in the cache", () => {
    const queryClient = seeded()

    dispatch(queryClient, { event: "repository_deleted", data: { id: REPOSITORY.id } })

    expect(queryClient.getQueryData(qk.repositories.detail("local", REPOSITORY.id))).toBeUndefined()
    expect(stale(queryClient, qk.repositories.list("local"))).toBe(true)
  })
})

describe("goal events", () => {
  it("drops a deleted goal, and refetches everything that hung off it", () => {
    const queryClient = seeded()
    queryClient.setQueryData(qk.goals.list("local"), [GOAL])
    queryClient.setQueryData(qk.goals.detail("local", GOAL.id), GOAL)
    queryClient.setQueryData(qk.tasks.list("local", { goal: GOAL.id }), aTaskList(aTaskPage([])))
    queryClient.setQueryData(qk.sessions.list("local", { goal: GOAL.id }), [])

    dispatch(queryClient, { event: "goal_deleted", data: { id: GOAL.id } })

    // The board is what has to lose the row, without anyone touching it.
    expect(stale(queryClient, qk.goals.list("local"))).toBe(true)
    // Nothing of the goal is left to be read back out of the cache.
    expect(queryClient.getQueryData(qk.goals.detail("local", GOAL.id))).toBeUndefined()
    // Its tasks and their sessions were deleted with it.
    expect(stale(queryClient, qk.tasks.list("local", { goal: GOAL.id }))).toBe(true)
    expect(stale(queryClient, qk.sessions.list("local", { goal: GOAL.id }))).toBe(true)
  })
})

describe("a deleted task", () => {
  it("leaves the cache, and the lists that held it are read again", () => {
    const queryClient = seeded()
    queryClient.setQueryData(qk.tasks.detail("local", TASK.id), TASK)
    queryClient.setQueryData(qk.tasks.list("local"), aTaskList(aTaskPage([TASK])))
    queryClient.setQueryData(qk.sessions.list("local"), [])
    queryClient.setQueryData(qk.attention.list("local"), { items: [], complete: true })

    dispatch(queryClient, { event: "task_deleted", data: { id: TASK.id, parent_id: null } })

    expect(queryClient.getQueryData(qk.tasks.detail("local", TASK.id))).toBeUndefined()
    expect(stale(queryClient, qk.tasks.list("local"))).toBe(true)
    expect(stale(queryClient, qk.sessions.list("local"))).toBe(true)
    expect(stale(queryClient, qk.attention.list("local"))).toBe(true)
  })
})

describe("task events", () => {
  /** A client showing the diff tab of a task, next to everything else. */
  function withDiff(): QueryClient {
    const queryClient = seeded()
    queryClient.setQueryData(qk.tasks.list("local"), aTaskList(aTaskPage([TASK])))
    queryClient.setQueryData(qk.tasks.detail("local", TASK.id), TASK)
    queryClient.setQueryData(qk.tasks.diff("local", TASK.id), "diff --git a/one b/one\n")
    queryClient.setQueryData(qk.tasks.diff("local", TASK.id, "one"), "diff --git a/one b/one\n")
    queryClient.setQueryData(qk.tasks.stat("local", TASK.id), " one | 1 +\n")
    queryClient.setQueryData(qk.tasks.tree("local", TASK.id), { entries: [] })
    queryClient.setQueryData(qk.tasks.file("local", TASK.id, "one"), { text: "one" })
    queryClient.setQueryData(qk.sessions.list("local"), [])
    return queryClient
  }

  it("refetches the diff when the task branch's head moves", () => {
    const queryClient = withDiff()

    dispatch(queryClient, {
      event: "task_branch_updated",
      data: {
        task_id: TASK.id,
        goal_id: TASK.goal_id,
        branch: TASK.branch,
        head: "1ea7fca11ab1e0000000000000000000000000de",
      },
    })

    expect(stale(queryClient, qk.tasks.diff("local", TASK.id))).toBe(true)
  })

  it("refetches the diff of one file, the tree and each file read when the head moves", () => {
    const queryClient = withDiff()

    dispatch(queryClient, {
      event: "task_branch_updated",
      data: {
        task_id: TASK.id,
        goal_id: TASK.goal_id,
        branch: TASK.branch,
        head: "1ea7fca11ab1e0000000000000000000000000de",
      },
    })

    expect(stale(queryClient, qk.tasks.diff("local", TASK.id, "one"))).toBe(true)
    expect(stale(queryClient, qk.tasks.stat("local", TASK.id))).toBe(true)
    expect(stale(queryClient, qk.tasks.tree("local", TASK.id))).toBe(true)
    expect(stale(queryClient, qk.tasks.file("local", TASK.id, "one"))).toBe(true)
  })

  it("leaves every row alone: a commit changes the diff and nothing else", () => {
    const queryClient = withDiff()

    dispatch(queryClient, {
      event: "task_branch_updated",
      data: {
        task_id: TASK.id,
        goal_id: TASK.goal_id,
        branch: TASK.branch,
        head: "1ea7fca11ab1e0000000000000000000000000de",
      },
    })

    expect(queryClient.getQueryData(qk.tasks.detail("local", TASK.id))).toEqual(TASK)
    expect(stale(queryClient, qk.tasks.list("local"))).toBe(false)
    expect(stale(queryClient, qk.goals.list("local"))).toBe(false)
    expect(stale(queryClient, qk.sessions.list("local"))).toBe(false)
    expect(stale(queryClient, qk.repositories.list("local"))).toBe(false)
    expect(stale(queryClient, qk.repositories.detail("local", REPOSITORY.id))).toBe(false)
  })

  it("refetches the diff when the task lands, because it then diffs the merge commit", () => {
    const queryClient = withDiff()

    dispatch(queryClient, {
      event: "task_updated",
      data: {
        task: {
          ...TASK,
          status: "finished",
          merge_commit: "abc1230000000000000000000000000000000000",
        },
        transition: {
          id: "01JTRAN0000000000000000001",
          actor: "daemon",
          from_status: "approved",
          to_status: "finished",
          created_at: TASK.updated_at,
        },
      },
    })

    expect(stale(queryClient, qk.tasks.diff("local", TASK.id))).toBe(true)
    expect(stale(queryClient, qk.tasks.tree("local", TASK.id))).toBe(true)
    expect(stale(queryClient, qk.tasks.file("local", TASK.id, "one"))).toBe(true)
  })

  it("holds on to the diff for an update that is not a transition", () => {
    const queryClient = withDiff()

    dispatch(queryClient, {
      event: "task_updated",
      data: { task: { ...TASK, title: "Renamed" }, transition: null },
    })

    expect(stale(queryClient, qk.tasks.diff("local", TASK.id))).toBe(false)
    expect(stale(queryClient, qk.tasks.tree("local", TASK.id))).toBe(false)
  })
})

describe("task lists", () => {
  type Filters = {
    goal?: string
    status?: TaskStatus
    live?: true
    parent?: string
    tree?: string
    top?: true
  }

  /** A task list with every task on its one page. */
  function list(...tasks: TaskDto[]): TaskPages {
    return aTaskList(aTaskPage(tasks))
  }

  function moved(client: QueryClient, task: TaskDto): void {
    dispatch(client, { event: "task_updated", data: { task, transition: null } })
  }

  function pages(client: QueryClient, filters: Filters = {}): TaskPages | undefined {
    return client.getQueryData<TaskPages>(qk.tasks.list("local", filters))
  }

  function rows(client: QueryClient, filters: Filters = {}) {
    return pages(client, filters)?.pages.flatMap((page) => page.tasks) ?? []
  }

  /** The ids a cached task list holds, in order. */
  function ids(client: QueryClient, filters: Filters = {}): string[] {
    return rows(client, filters).map((row) => row.id)
  }

  /** A task list on a screen, answered by `queryFn`. */
  function show(client: QueryClient, queryFn: () => Promise<TaskPages>): void {
    const options = { queryKey: qk.tasks.list("local"), queryFn, retry: false }
    new QueryObserver(client, options).subscribe(() => {})
  }

  /** A read of the daemon that the test answers. */
  function held() {
    let answer: (list: TaskPages) => void = () => {}
    const promise = new Promise<TaskPages>((resolve) => {
      answer = resolve
    })
    return { promise, answer }
  }

  it("starts no read of /v1/tasks for a task_updated when the lists are in the cache", async () => {
    daemonFetch.mockImplementation(() => Promise.resolve(jsonResponse(aTaskPage([TASK]))))
    const client = createQueryClient()
    const lists: Filters[] = [{}, { goal: TASK.goal_id as string }, { status: TASK.status }]
    for (const filters of lists) {
      new InfiniteQueryObserver(client, taskListQueryOptions("local", filters)).subscribe(() => {})
    }
    await vi.waitFor(() => expect(client.isFetching()).toBe(0))
    expect(daemonFetch).toHaveBeenCalledTimes(lists.length)
    daemonFetch.mockClear()

    moved(client, { ...TASK, title: "Renamed" })

    expect(client.isFetching()).toBe(0)
    expect(daemonFetch).not.toHaveBeenCalled()
    for (const filters of lists) {
      expect(rows(client, filters).map((row) => row.title)).toEqual(["Renamed"])
    }
    client.clear()
  })

  it("takes a task out of the lists whose filter it left, and adds it to the others by id", () => {
    const client = new QueryClient()
    const first = aTask({ id: "01A", goal_id: "old", status: "ready" })
    const task = aTask({ id: "01B", goal_id: "old", status: "ready" })
    const last = aTask({ id: "01C", goal_id: "new", status: "in_progress" })
    client.setQueryData(qk.tasks.list("local", {}), list(first, task, last))
    client.setQueryData(qk.tasks.list("local", { goal: "old" }), list(first, task))
    client.setQueryData(qk.tasks.list("local", { status: "ready" }), list(first, task))
    client.setQueryData(qk.tasks.list("local", { goal: "new" }), list(last))
    client.setQueryData(qk.tasks.list("local", { status: "in_progress" }), list(last))
    const elsewhere = list(aTask({ id: "01D", goal_id: "other" }))
    client.setQueryData(qk.tasks.list("local", { goal: "other" }), elsewhere)

    moved(client, { ...task, goal_id: "new", status: "in_progress" })

    expect(ids(client)).toEqual(["01C", "01B", "01A"])
    expect(ids(client, { goal: "old" })).toEqual(["01A"])
    expect(ids(client, { status: "ready" })).toEqual(["01A"])
    expect(ids(client, { goal: "new" })).toEqual(["01C", "01B"])
    expect(ids(client, { status: "in_progress" })).toEqual(["01C", "01B"])
    expect(client.getQueryData(qk.tasks.list("local", { goal: "other" }))).toBe(elsewhere)
  })

  it("keeps an ended task of a goal in the live list, and takes out one with no goal", () => {
    const alone = aTask({ id: "01A", goal_id: null, status: "in_progress" })
    const ofGoal = aTask({ id: "01B", goal_id: "goal", status: "in_progress" })
    const live = qk.tasks.list("local", { live: true })
    /** The live list after the events, each on the list as the one before left it. */
    function liveAfter(...events: TaskDto[]): string[] {
      const client = new QueryClient()
      client.setQueryData(live, list(alone, ofGoal))
      for (const task of events) {
        moved(client, task)
        // The end of a task marks the list for a read. The next event finds
        // the list as that read gives it: here, as the patch left it.
        client.setQueryData(live, pages(client, { live: true }))
      }
      return ids(client, { live: true })
    }

    expect(liveAfter({ ...ofGoal, status: "finished" })).toEqual(["01B", "01A"])
    expect(liveAfter({ ...ofGoal, status: "failed" })).toEqual(["01B", "01A"])
    expect(liveAfter({ ...alone, status: "failed" })).toEqual(["01B"])
    expect(liveAfter({ ...alone, status: "failed" }, { ...alone, status: "ready" })).toEqual([
      "01B",
      "01A",
    ])
    expect(liveAfter({ ...alone, status: "cancelled" })).toEqual(["01B"])
    expect(liveAfter({ ...alone, status: "cancelled" }, { ...alone, status: "ready" })).toEqual([
      "01B",
      "01A",
    ])
  })

  /** A task with no goal and no parent, on its fan-out step `plan`, with one subtask. */
  const PARENT = aTask({
    id: "01A",
    goal_id: null,
    status: "in_progress",
    step: "plan",
    wait: "subtasks",
    subtasks: [{ step: "plan", all: 1, done: 0, failed: 0 }],
  })
  const SUBTASK = aTask({
    id: "01B",
    goal_id: null,
    parent_id: PARENT.id,
    parent_step: "plan",
    status: "in_progress",
  })

  /** The `live` list and the list of every task on a screen, as the daemon lists `tasks`. */
  async function shown(client: QueryClient, tasks: () => TaskDto[]): Promise<void> {
    daemonFetch.mockImplementation((input: Request | string | URL) => {
      const url = new URL(input instanceof Request ? input.url : String(input))
      const live = url.searchParams.get("live") === "true"
      const ended = (id: string) =>
        tasks().some((task) => task.id === id && task.status !== "in_progress")
      const listed = tasks().filter((task) => !live || !ended(task.parent_id ?? task.id))
      return Promise.resolve(jsonResponse(aTaskPage(listed)))
    })
    for (const filters of [{ live: true }, {}] as const) {
      new InfiniteQueryObserver(client, taskListQueryOptions("local", filters)).subscribe(() => {})
    }
    await vi.waitFor(() => expect(client.isFetching()).toBe(0))
    daemonFetch.mockClear()
  }

  /** The `live` param of each read of `/v1/tasks` since the lists showed. */
  function reads(): (string | null)[] {
    return daemonFetch.mock.calls.map(([input]) =>
      new URL(input instanceof Request ? input.url : String(input)).searchParams.get("live"),
    )
  }

  it("reads the live list when a tree ends", async () => {
    const client = createQueryClient()
    let tasks = [PARENT, SUBTASK]
    await shown(client, () => tasks)
    expect(ids(client, { live: true })).toEqual(["01B", "01A"])

    tasks = [{ ...PARENT, status: "finished", wait: null }, SUBTASK]
    moved(client, tasks[0] as TaskDto)

    // The read gives the list with no subtask of the ended task.
    await vi.waitFor(() => expect(ids(client, { live: true })).toEqual([]))
    await vi.waitFor(() => expect(client.isFetching()).toBe(0))
    expect(reads()).toEqual(["true"])
    expect(ids(client)).toEqual(["01B", "01A"])
    client.clear()
  })

  it.each(["finished", "cancelled", "failed"] as const)(
    "marks the live lists alone for a read when a task with no parent is %s",
    (status) => {
      const client = new QueryClient()
      const live = qk.tasks.list("local", { live: true })
      client.setQueryData(live, list(PARENT, SUBTASK))
      client.setQueryData(qk.tasks.list("local"), list(PARENT, SUBTASK))

      moved(client, { ...PARENT, title: "Renamed" })
      expect(stale(client, live)).toBe(false)

      moved(client, { ...PARENT, status })
      expect(stale(client, live)).toBe(true)
      expect(stale(client, qk.tasks.list("local"))).toBe(false)
    },
  )

  it("reads the live list once for an ended task, and not for each later event of it", () => {
    const client = new QueryClient()
    const live = qk.tasks.list("local", { live: true })
    const ended = { ...PARENT, status: "cancelled" as const }
    client.setQueryData(qk.tasks.detail("local", ended.id), ended)
    client.setQueryData(live, list(aTask({ id: "01Z", goal_id: null })))

    moved(client, { ...ended, title: "Renamed" })

    expect(stale(client, live)).toBe(false)
  })

  it("reads the live list again when a failed task with subtasks starts again", () => {
    const client = new QueryClient()
    const live = qk.tasks.list("local", { live: true })
    client.setQueryData(live, list())
    const transition = {
      id: "01T",
      from_status: "failed",
      to_status: "ready",
      actor: "user",
      created_at: PARENT.created_at,
    }

    dispatch(client, {
      event: "task_updated",
      data: { task: { ...PARENT, status: "ready", step: null, wait: null }, transition },
    })

    expect(ids(client, { live: true })).toEqual(["01A"])
    expect(stale(client, live)).toBe(true)
  })

  it("keeps a subtask of a live tree", async () => {
    const client = createQueryClient()
    let tasks = [PARENT, SUBTASK]
    await shown(client, () => tasks)

    tasks = [PARENT, { ...SUBTASK, status: "finished" }]
    moved(client, tasks[1] as TaskDto)

    expect(client.isFetching()).toBe(0)
    expect(reads()).toEqual([])
    expect(rows(client, { live: true }).map((row) => [row.id, row.status])).toEqual([
      ["01B", "finished"],
      ["01A", "in_progress"],
    ])
    client.clear()
  })

  it("keeps a subtask of an ended task out of the live list when it moves after it", () => {
    const client = new QueryClient()
    const other = aTask({ id: "01Z", goal_id: null })
    const before = list(other)
    client.setQueryData(qk.tasks.list("local", { live: true }), before)
    // The event of the cancel of the parent came first, and the list was read after it.
    client.setQueryData(qk.tasks.detail("local", PARENT.id), { ...PARENT, status: "cancelled" })

    moved(client, { ...SUBTASK, status: "cancelled" })

    expect(pages(client, { live: true })).toBe(before)
    expect(pages(client, { live: true })?.pages[0]?.total).toBe(1)
  })

  it("keeps a subtask of a subtask in the live list by the task with no parent", () => {
    const client = new QueryClient()
    const deep = aTask({ id: "01C", goal_id: null, parent_id: SUBTASK.id, parent_step: "build" })
    client.setQueryData(qk.tasks.list("local", { live: true }), list(PARENT, SUBTASK))

    moved(client, deep)
    expect(ids(client, { live: true })).toEqual(["01C", "01B", "01A"])

    // The cache then holds the ended task with no parent.
    client.setQueryData(qk.tasks.detail("local", PARENT.id), { ...PARENT, status: "failed" })
    client.setQueryData(qk.tasks.list("local", { live: true }), list())
    moved(client, { ...deep, status: "failed" })
    expect(ids(client, { live: true })).toEqual([])
  })

  it("leaves a live list as it is for a subtask whose parent the cache does not hold", () => {
    const client = new QueryClient()
    const orphan = aTask({ id: "01D", goal_id: null, parent_id: "gone", parent_step: "plan" })
    const known = aTask({ id: "01E", goal_id: null, parent_id: "gone", parent_step: "plan" })
    client.setQueryData(qk.tasks.list("local", { live: true }), list(known))

    moved(client, orphan)
    moved(client, { ...known, status: "finished" })

    expect(rows(client, { live: true }).map((row) => [row.id, row.status])).toEqual([
      ["01E", "finished"],
    ])
  })

  it("writes a subtask into the list of its parent and of its tree, and into no list of the tasks with no parent", () => {
    const client = new QueryClient()
    const deep = aTask({ id: "01C", goal_id: null, parent_id: SUBTASK.id, parent_step: "build" })
    const elsewhere = list(aTask({ id: "01Y", goal_id: null, parent_id: "other" }))
    client.setQueryData(qk.tasks.list("local", { parent: PARENT.id }), list(SUBTASK))
    client.setQueryData(qk.tasks.list("local", { parent: SUBTASK.id }), list())
    client.setQueryData(qk.tasks.list("local", { parent: "other" }), elsewhere)
    client.setQueryData(qk.tasks.list("local", { tree: PARENT.id }), list(PARENT, SUBTASK))
    client.setQueryData(qk.tasks.list("local", { tree: "other" }), elsewhere)
    client.setQueryData(qk.tasks.list("local", { top: true }), list(PARENT))

    moved(client, deep)
    moved(client, { ...PARENT, title: "Renamed" })

    expect(ids(client, { parent: PARENT.id })).toEqual(["01B"])
    expect(ids(client, { parent: SUBTASK.id })).toEqual(["01C"])
    expect(pages(client, { parent: "other" })).toBe(elsewhere)
    expect(ids(client, { tree: PARENT.id })).toEqual(["01C", "01B", "01A"])
    expect(pages(client, { tree: "other" })).toBe(elsewhere)
    expect(rows(client, { top: true }).map((row) => row.title)).toEqual(["Renamed"])
  })

  it.each(["completed", "cancelled"] as const)(
    "keeps the tasks of a goal that is %s out of the live list when they move after it",
    (status) => {
      const client = new QueryClient()
      const other = aTask({ id: "01A", goal_id: "other" })
      const late = aTask({ id: "01B", goal_id: GOAL.id, status: "cancelled" })
      dispatch(client, { event: "goal_updated", data: { ...GOAL, status } })
      client.setQueryData(qk.tasks.list("local", { live: true }), list(other))

      moved(client, late)

      expect(ids(client, { live: true })).toEqual(["01A"])
      expect(pages(client, { live: true })?.pages[0]?.total).toBe(1)
    },
  )

  it.each(["completed", "cancelled"] as const)(
    "reads the live lists alone again when a goal is %s, and none while a goal goes on",
    (status) => {
      const client = new QueryClient()
      const live = qk.tasks.list("local", { live: true })
      client.setQueryData(live, list(TASK))
      client.setQueryData(qk.tasks.list("local"), list(TASK))
      const stale = (key: readonly unknown[]) => client.getQueryState(key)?.isInvalidated

      dispatch(client, { event: "goal_updated", data: { ...GOAL, status: "active" } })
      expect(stale(live)).toBe(false)

      dispatch(client, { event: "goal_updated", data: { ...GOAL, status } })
      expect(stale(live)).toBe(true)
      expect(stale(qk.tasks.list("local"))).toBe(false)
    },
  )

  /** A list of two pages, "05" and "04" then "03" and "02", with more behind them. */
  function twoPages(): TaskPages {
    const page = (ids: string[], next_cursor: string) =>
      aTaskPage(
        ids.map((id) => aTask({ id })),
        { next_cursor, total: 9 },
      )
    return aTaskList(page(["05", "04"], "after-04"), page(["03", "02"], "after-02"))
  }

  it.each([
    [
      "05",
      [
        ["05", "04"],
        ["03", "02"],
      ],
      9,
    ],
    [
      "02",
      [
        ["05", "04"],
        ["03", "02"],
      ],
      9,
    ],
    [
      "06",
      [
        ["06", "05", "04"],
        ["03", "02"],
      ],
      10,
    ],
    [
      "035",
      [
        ["05", "04"],
        ["035", "03", "02"],
      ],
      10,
    ],
  ])("puts task %s on its loaded page, in the daemon's order", (id, expected, total) => {
    const client = new QueryClient()
    client.setQueryData(qk.tasks.list("local"), twoPages())

    moved(client, aTask({ id, title: "Renamed" }))

    const list = pages(client)
    expect(list?.pages.map((page) => page.tasks.map((row) => row.id))).toEqual(expected)
    expect(rows(client).find((row) => row.id === id)?.title).toBe("Renamed")
    expect(list?.pages.map((page) => page.total)).toEqual([total, total])
    expect(list?.pages.map((page) => page.next_cursor)).toEqual(["after-04", "after-02"])
  })

  it("leaves the pages alone for a task on a page that is not loaded", () => {
    const client = new QueryClient()
    const loaded = twoPages()
    client.setQueryData(qk.tasks.list("local"), loaded)

    moved(client, aTask({ id: "01" }))

    expect(pages(client)).toBe(loaded)
  })

  it("adds the oldest task to the last page when no page is left", () => {
    const client = new QueryClient()
    client.setQueryData(qk.tasks.list("local"), list(aTask({ id: "02" })))

    moved(client, aTask({ id: "01" }))

    expect(ids(client)).toEqual(["02", "01"])
  })

  it("writes the short row of the task, with no part of the whole one", () => {
    const client = new QueryClient()
    client.setQueryData(qk.tasks.list("local"), list(TASK))

    moved(client, { ...TASK, description: "A long text", stalled: true })

    const [row] = rows(client)
    expect(row?.stalled).toBe(true)
    expect(row).not.toHaveProperty("description")
    expect(row).not.toHaveProperty("agents")
    expect(row?.usage).toEqual(TASK.usage.total)
  })

  it("names the model of a task with no workflow in its row, as the daemon does, and of no other", () => {
    const client = new QueryClient()
    client.setQueryData(qk.tasks.list("local"), list(TASK))
    const agent = { id: "a1", step: "", skills: ["coding"], model: "codex-acp:o3", effort: "high" }

    moved(client, { ...TASK, goal_id: null, agents: [agent] })
    expect(rows(client)[0]?.agent).toEqual({ model: "codex-acp:o3", effort: "high" })

    moved(client, { ...TASK, agents: [{ ...agent, step: "develop" }] })
    expect(rows(client)[0]?.agent).toBeUndefined()
  })

  /** Runs every pending promise step, as the gap between two events does. */
  async function betweenEvents(): Promise<void> {
    for (let step = 0; step < 20; step++) await Promise.resolve()
  }

  it.each(["first read", "read again", "retry of a failed read"])(
    "reads again a task list in its %s",
    async (read) => {
      const client = createQueryClient()
      const key = qk.tasks.list("local")
      if (read !== "first read") client.setQueryData(key, list(TASK))
      const older = held()
      const queryFn = vi.fn<() => Promise<TaskPages>>()
      if (read === "retry of a failed read") queryFn.mockRejectedValueOnce(new Error("down"))
      queryFn
        .mockReturnValueOnce(older.promise)
        .mockResolvedValue(list({ ...TASK, title: "Renamed" }))
      show(client, queryFn)
      if (read === "read again") void client.invalidateQueries({ queryKey: key })
      if (read === "retry of a failed read") {
        await client.invalidateQueries({ queryKey: key })
        queryFn.mockClear()
      }

      for (let event = 0; event < 5; event++) {
        moved(client, { ...TASK, title: "Renamed" })
        await betweenEvents()
      }
      // No event cancels the read under way, so it can land.
      expect(queryFn).toHaveBeenCalledTimes(1)
      older.answer(list(TASK))

      await vi.waitFor(() => {
        expect(rows(client).map((row) => row.title)).toEqual(["Renamed"])
        expect(client.isFetching()).toBe(0)
      })
      // One more read follows it for all the events together.
      expect(queryFn).toHaveBeenCalledTimes(2)
      client.clear()
    },
  )

  it("keeps activity received during the first task page read without reading it again", async () => {
    const client = createQueryClient()
    const older = held()
    const read = vi.fn(() => older.promise)
    show(client, read)
    const at = "2026-03-01T10:04:00Z"
    dispatch(client, {
      event: "session_updated",
      data: aSession({ task_id: TASK.id, last_activity_at: at }),
    })
    dispatch(client, {
      event: "session_updated",
      data: aSession({ task_id: TASK.id, last_activity_at: "2026-03-01T10:02:00Z" }),
    })
    older.answer(list(TASK))

    await vi.waitFor(() => expect(rows(client)[0]?.last_activity_at).toBe(at))
    expect(read).toHaveBeenCalledTimes(1)
    client.clear()
  })

  it("keeps a far task's activity when its list is read again after five minutes", async () => {
    vi.useFakeTimers()
    const client = createQueryClient()
    client.setDefaultOptions({
      queries: { ...client.getDefaultOptions().queries, gcTime: 5 * 60_000 },
    })
    const far = { ...TASK, host: "box" }
    const at = "2026-03-01T10:04:00Z"
    daemonFetch.mockImplementation(async () => jsonResponse(aTaskPage([far])))
    const options = taskListQueryOptions("local")
    let unsubscribe: (() => void) | undefined
    try {
      await client.fetchInfiniteQuery(options)
      const observer = new InfiniteQueryObserver(client, options)
      unsubscribe = observer.subscribe(() => {})
      dispatch(client, {
        event: "session_updated",
        data: aSession({
          id: `far~${far.id}~session`,
          task_id: far.id,
          host: "box",
          last_activity_at: at,
        }),
      })
      expect(rows(client)[0]?.last_activity_at).toBe(at)

      await vi.advanceTimersByTimeAsync(5 * 60_000 + 1)
      dispatch(client, { event: "task_created", data: aTask({ id: "another" }) })
      await vi.advanceTimersByTimeAsync(0)
      expect(daemonFetch).toHaveBeenCalledTimes(2)
      expect(observer.getCurrentResult().isFetching).toBe(false)
      expect(rows(client)[0]?.last_activity_at).toBe(at)
    } finally {
      unsubscribe?.()
      client.clear()
      vi.useRealTimers()
    }
  })

  it("leaves a read that no screen waits for marked, so the older row does not stay", async () => {
    const client = createQueryClient()
    const older = held()
    const key = qk.tasks.list("local")
    client.setQueryData(key, list(TASK))
    const reading = client.fetchQuery({ queryKey: key, queryFn: () => older.promise, staleTime: 0 })

    moved(client, { ...TASK, title: "Renamed" })
    await vi.waitFor(() => expect(stale(client, key)).toBe(true))
    older.answer(list(TASK))
    await reading.catch(() => {})
    await vi.waitFor(() => expect(client.isFetching()).toBe(0))

    expect(stale(client, key)).toBe(true)
    client.clear()
  })

  it("leaves a stale list that no screen shows marked for its next read", async () => {
    const client = createQueryClient()
    client.setQueryData(qk.tasks.list("local"), list(TASK))
    // As after a gap in the stream: the list misses what happened in it.
    await client.invalidateQueries({ queryKey: qk.tasks.lists("local") })

    moved(client, { ...TASK, title: "Renamed" })

    expect(stale(client, qk.tasks.list("local"))).toBe(true)
  })
})

describe("invalidateEverything", () => {
  it("refetches what is on screen after a gap in the stream", async () => {
    const queryClient = createQueryClient()
    const list = vi.fn().mockResolvedValue([REPOSITORY])
    const observer = new QueryObserver(queryClient, {
      queryKey: qk.repositories.list("local"),
      queryFn: list,
    })
    const unsubscribe = observer.subscribe(() => {})
    await vi.waitFor(() =>
      expect(queryClient.getQueryData(qk.repositories.list("local"))).toBeDefined(),
    )

    invalidateEverything(queryClient, "local")

    await vi.waitFor(() => expect(list).toHaveBeenCalledTimes(2))
    unsubscribe()
  })

  it("retries a daemon identity lookup that failed while the host was down", async () => {
    const queryClient = createQueryClient()
    const lookup = vi
      .fn()
      .mockRejectedValueOnce(new Error("down"))
      .mockResolvedValue({ protocol: "remote-tasks-v1", daemon_id: "d1" })
    const key = qk.remoteTaskProtocol("box", "")
    const observer = new QueryObserver(queryClient, {
      queryKey: key,
      queryFn: lookup,
      retry: false,
    })
    const unsubscribe = observer.subscribe(() => {})
    await vi.waitFor(() => expect(observer.getCurrentResult().isError).toBe(true))

    invalidateEverything(queryClient, "box")

    await vi.waitFor(() => expect(observer.getCurrentResult().data).toBeDefined())
    expect(lookup).toHaveBeenCalledTimes(2)
    unsubscribe()
  })

  it("marks what is off screen stale, so it is read again when it is next shown", () => {
    const queryClient = createQueryClient()
    queryClient.setQueryData(qk.goals.list("local"), [GOAL])

    invalidateEverything(queryClient, "local")

    expect(stale(queryClient, qk.goals.list("local"))).toBe(true)
  })
})

describe("pull request session events", () => {
  /** A client holding a pull request list, its detail and the reads below it, as its panel does. */
  function withPullRequest(): QueryClient {
    const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } })
    queryClient.setQueryData(qk.pullRequests.list("local"), [])
    queryClient.setQueryData(qk.pullRequests.detail("local", "pull-42"), {})
    queryClient.setQueryData(qk.pullRequests.explanation("local", "pull-42"), null)
    for (const key of worktreeReads()) queryClient.setQueryData(key, "")
    return queryClient
  }

  /** The reads of the request's worktree, which only its head and base move. */
  function worktreeReads() {
    return [
      qk.pullRequests.tree("local", "pull-42"),
      qk.pullRequests.stat("local", "pull-42"),
      qk.pullRequests.diff("local", "pull-42"),
      qk.pullRequests.diff("local", "pull-42", "a.ts"),
      qk.pullRequests.file("local", "pull-42", "a.ts"),
    ]
  }

  const invalidated = (queryClient: QueryClient) =>
    worktreeReads().filter((key) => stale(queryClient, key))

  it.each(["session_created", "session_updated"] as const)(
    "reads the request and the lists again on %s, and not its worktree",
    (event) => {
      const queryClient = withPullRequest()

      dispatch(queryClient, { event, data: aSession({ pull_request_id: "pull-42" }) })

      expect(stale(queryClient, qk.pullRequests.list("local"))).toBe(true)
      expect(stale(queryClient, qk.pullRequests.detail("local", "pull-42"))).toBe(true)
      expect(stale(queryClient, qk.pullRequests.explanation("local", "pull-42"))).toBe(true)
      expect(invalidated(queryClient)).toEqual([])
    },
  )

  it("reads every request again on pull_requests_changed, and no worktree", () => {
    const queryClient = withPullRequest()
    queryClient.setQueryData(qk.pullRequests.detail("local", "repo:42"), {})

    dispatch(queryClient, { event: "pull_requests_changed", data: { repository_id: "repo" } })

    expect(stale(queryClient, qk.pullRequests.list("local"))).toBe(true)
    expect(stale(queryClient, qk.pullRequests.detail("local", "pull-42"))).toBe(true)
    expect(stale(queryClient, qk.pullRequests.detail("local", "repo:42"))).toBe(true)
    expect(stale(queryClient, qk.pullRequests.explanation("local", "pull-42"))).toBe(true)
    expect(invalidated(queryClient)).toEqual([])
  })

  // The daemon answers `409` while no session holds a worktree: a session that starts ends it.
  it("reads again a worktree read that failed", async () => {
    const watched = aSession({ pull_request_id: "pull-42" })
    const events: DomainEvent[] = [
      { event: "session_created", data: watched },
      { event: "session_updated", data: watched },
      { event: "pull_requests_changed", data: { repository_id: "repo" } },
    ]
    for (const event of events) {
      const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } })
      const read = vi.fn(() => Promise.reject(new Error("no worktree")))
      // As the Changes tab holds it: only an active read is fetched again.
      const observer = new QueryObserver(queryClient, {
        queryKey: qk.pullRequests.tree("local", "pull-42"),
        queryFn: read,
      })
      const unsubscribe = observer.subscribe(() => {})
      await vi.waitFor(() => expect(observer.getCurrentResult().isError).toBe(true))

      dispatch(queryClient, event)

      expect(read, event.event).toHaveBeenCalledTimes(2)
      unsubscribe()
    }
  })

  it("reads the forge comments again on pull_requests_changed, and not for each move of a session", () => {
    const queryClient = withPullRequest()
    const comments = qk.pullRequests.comments("local", "pull-42")
    queryClient.setQueryData(comments, [])

    dispatch(queryClient, {
      event: "session_updated",
      data: aSession({ pull_request_id: "pull-42" }),
    })
    expect(stale(queryClient, comments)).toBe(false)

    dispatch(queryClient, { event: "pull_requests_changed", data: { repository_id: "repo" } })
    expect(stale(queryClient, comments)).toBe(true)
  })

  it("leaves the pull requests alone for a session that watches none", () => {
    for (const event of ["session_created", "session_updated"] as const) {
      const queryClient = withPullRequest()

      dispatch(queryClient, { event, data: aSession() })

      expect(stale(queryClient, qk.pullRequests.list("local"))).toBe(false)
      expect(stale(queryClient, qk.pullRequests.detail("local", "pull-42"))).toBe(false)
    }
  })
})

describe("session events", () => {
  const OLDER = "2026-11-21T10:00:00Z"
  const NEWER = "2026-11-21T11:00:00Z"
  const NEWEST = "2026-11-21T12:00:00Z"

  /** The ids a cached sessions list holds, in order. */
  function ids(queryClient: QueryClient, filters: Record<string, unknown> = {}): string[] {
    const rows = queryClient.getQueryData<SessionDto[]>(qk.sessions.list("local", filters))
    return (rows ?? []).map((row) => row.id)
  }

  it("patches a moved session into every cached list and refetches none of them", () => {
    const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } })
    const a = aSession({ id: "a", task_id: "task", last_activity_at: NEWER })
    const b = aSession({ id: "b", task_id: "task", last_activity_at: OLDER })
    queryClient.setQueryData(qk.sessions.list("local", {}), [a, b])
    queryClient.setQueryData(qk.sessions.list("local", { task: "task" }), [a, b])

    dispatch(queryClient, {
      event: "session_updated",
      data: { ...b, status: "idle", last_activity_at: NEWEST },
    })

    for (const filters of [{}, { task: "task" }]) {
      expect(stale(queryClient, qk.sessions.list("local", filters))).toBe(false)
      expect(ids(queryClient, filters)).toEqual(["b", "a"])
    }
    const rows = queryClient.getQueryData<SessionDto[]>(qk.sessions.list("local", {}))
    expect(rows?.[0]?.status).toBe("idle")
  })

  it("moves a session between status lists and leaves another goal's list alone", () => {
    const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } })
    const session = aSession({ id: "a", status: "running" })
    const other = [aSession({ id: "z", goal_id: "another-goal" })]
    queryClient.setQueryData(qk.sessions.list("local", { status: "running" }), [session])
    queryClient.setQueryData(qk.sessions.list("local", { status: "exited" }), [])
    queryClient.setQueryData(qk.sessions.list("local", { goal: "another-goal" }), other)

    dispatch(queryClient, { event: "session_updated", data: { ...session, status: "exited" } })

    expect(ids(queryClient, { status: "running" })).toEqual([])
    expect(ids(queryClient, { status: "exited" })).toEqual(["a"])
    expect(queryClient.getQueryData(qk.sessions.list("local", { goal: "another-goal" }))).toBe(
      other,
    )
  })

  it("adds a new session to the lists it belongs in", () => {
    const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } })
    const old = aSession({ id: "a", last_activity_at: OLDER })
    queryClient.setQueryData(qk.sessions.list("local", {}), [old])

    dispatch(queryClient, {
      event: "session_created",
      data: aSession({ id: "b", last_activity_at: NEWEST }),
    })

    expect(stale(queryClient, qk.sessions.list("local", {}))).toBe(false)
    expect(ids(queryClient)).toEqual(["b", "a"])
  })

  /** A read of a list that the test answers by hand. */
  function heldRead<T>(queryClient: QueryClient, queryKey: QueryKey) {
    let answer: (data: T) => void = () => {}
    const queryFn = vi.fn(
      () =>
        new Promise<T>((resolve) => {
          answer = resolve
        }),
    )
    const reading = queryClient.fetchQuery({ queryKey, queryFn })
    return {
      queryFn,
      answer: (data: T) => {
        answer(data)
        return reading
      },
    }
  }

  it("refreshes attention when a task session clears its flag during the first filtered read", async () => {
    const client = createQueryClient()
    const sessions = heldRead<SessionRowDto[]>(
      client,
      qk.sessions.list("local", { attention: true }),
    )
    const attention = qk.attention.list("local")
    client.setQueryData(attention, { items: [{ id: "permission" }], complete: true })
    const read = vi.fn(async () => ({ items: [], complete: true }))
    const observer = new QueryObserver(client, { queryKey: attention, queryFn: read })
    const unsubscribe = observer.subscribe(() => {})
    const session = aSession({ task_id: TASK.id, attention_reason: null })

    try {
      dispatch(client, { event: "session_updated", data: session })
      await vi.waitFor(() =>
        expect(client.getQueryData(attention)).toEqual({ items: [], complete: true }),
      )
    } finally {
      await sessions.answer([{ ...session, attention_reason: "waiting_permission" }])
      unsubscribe()
      client.clear()
    }
  })

  it("goes through a whole list for its first event alone", () => {
    const queryClient = new QueryClient()
    let reads = 0
    const rows = Array.from({ length: 500 }, (_, index) => {
      const row = aSession({
        id: `s${String(index).padStart(3, "0")}`,
        last_activity_at: new Date(Date.UTC(2026, 10, 10) - index * 60_000).toISOString(),
      })
      const { id } = row
      return Object.defineProperty(row, "id", {
        enumerable: true,
        get: () => {
          reads += 1
          return id
        },
      })
    })
    queryClient.setQueryData(qk.sessions.list("local", {}), rows)
    const move = (index: number, at: string) =>
      dispatch(queryClient, {
        event: "session_updated",
        data: aSession({ id: `s${index}`, last_activity_at: at }),
      })

    move(300, "2026-11-11T00:00:00Z")
    reads = 0
    move(400, "2026-11-12T00:00:00Z")
    move(300, "2026-11-13T00:00:00Z")

    expect(reads).toBeLessThan(50)
    expect(ids(queryClient, {})?.slice(0, 3)).toEqual(["s300", "s400", "s000"])
    expect(ids(queryClient, {})).toHaveLength(500)
  })

  it("patches a list once its read ends, and starts no other read for the events in it", async () => {
    const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } })
    const key = qk.sessions.list("local", {})
    const read = heldRead<SessionDto[]>(queryClient, key)
    const session = aSession({ id: "a", status: "running" })

    dispatch(queryClient, { event: "session_updated", data: { ...session, status: "idle" } })
    dispatch(queryClient, { event: "session_updated", data: { ...session, status: "exited" } })
    await read.answer([session])

    const rows = queryClient.getQueryData<SessionDto[]>(key)
    expect(rows?.map((row) => [row.id, row.status])).toEqual([["a", "exited"]])
    expect(stale(queryClient, key)).toBe(false)
    expect(read.queryFn).toHaveBeenCalledTimes(1)
  })

  describe("in a paged list", () => {
    const hour = (value: number) => `2026-11-21T${String(value).padStart(2, "0")}:00:00Z`
    const row = (
      id: string,
      at: number,
      overrides: Partial<SessionRowDto> = {},
    ): SessionRowDto => ({
      ...aSession({ id, last_activity_at: hour(at) }),
      ...overrides,
    })

    function client(filters: SessionPageFilters, list: SessionPages): QueryClient {
      const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } })
      queryClient.setQueryData(qk.sessions.pages("local", filters), list)
      return queryClient
    }

    /** The ids of each loaded page, and the total. */
    function shown(queryClient: QueryClient, filters: SessionPageFilters = {}) {
      const list = queryClient.getQueryData<SessionPages>(qk.sessions.pages("local", filters))
      return {
        pages: list?.pages.map((page) => page.sessions.map(({ id }) => id)),
        total: list?.pages.at(-1)?.total,
      }
    }

    const update = (data: SessionRowDto): DomainEvent => ({ event: "session_updated", data })

    it("moves a loaded session to its place, and keeps every other row the same object", () => {
      const list = aSessionList(9, [row("a", 20), row("b", 18)], [row("c", 16), row("d", 14)])
      const queryClient = client({}, list)

      dispatch(queryClient, update(row("d", 19)))

      expect(shown(queryClient)).toEqual({ pages: [["a", "d", "b"], ["c"]], total: 9 })
      const after = queryClient.getQueryData<SessionPages>(qk.sessions.pages("local", {}))
      expect(after?.pages[0]?.sessions[2]).toBe(list.pages[0]?.sessions[1])
      expect(after?.pages[1]?.sessions[0]).toBe(list.pages[1]?.sessions[0])
      expect(stale(queryClient, qk.sessions.pages("local", {}))).toBe(false)
    })

    it("puts a session of a page that is not read at the top, and does not count it twice", () => {
      const queryClient = client({}, aSessionList(9, [row("a", 20), row("b", 18)]))

      dispatch(queryClient, update(row("old", 21)))

      expect(shown(queryClient)).toEqual({ pages: [["old", "a", "b"]], total: 9 })
    })

    it("leaves a session that is older than the loaded pages to its own page", () => {
      const queryClient = client({}, aSessionList(9, [row("a", 20), row("b", 18)]))

      dispatch(queryClient, update(row("old", 10)))

      expect(shown(queryClient)).toEqual({ pages: [["a", "b"]], total: 9 })
    })

    it("places by where the next page starts, also after the last row moved up", () => {
      const queryClient = client({}, aSessionList(9, [row("a", 20), row("b", 18)]))

      dispatch(queryClient, update(row("b", 21)))
      // Between the last loaded row and the start of the next page.
      dispatch(queryClient, update(row("c", 19)))

      expect(shown(queryClient)).toEqual({ pages: [["b", "a", "c"]], total: 9 })
    })

    it("orders equal times by agent and then id, and reads times below a millisecond", () => {
      const at = (id: string, model: string, last_activity_at: string) =>
        row(id, 0, { model, last_activity_at })
      const queryClient = client(
        {},
        aSessionList(3, [
          at("z", "alpha:m", "2026-11-21T10:00:00.1234Z"),
          at("b", "beta:m", "2026-11-21T10:00:00.1234Z"),
          at("c", "alpha:m", "2026-11-21T10:00:00.1232Z"),
        ]),
      )

      dispatch(queryClient, update(at("a", "beta:m", "2026-11-21T10:00:00.1234Z")))
      dispatch(queryClient, update(at("d", "zeta:m", "2026-11-21T10:00:00.1233Z")))

      expect(shown(queryClient).pages).toEqual([["z", "a", "b", "d", "c"]])
    })

    it("counts a new session, and one that leaves", () => {
      const filters = { status: "running" } as const
      const queryClient = client(filters, aSessionList(9, [row("a", 20), row("b", 18)]))

      dispatch(queryClient, { event: "session_created", data: row("new", 21) })
      expect(shown(queryClient, filters)).toEqual({ pages: [["new", "a", "b"]], total: 10 })

      dispatch(queryClient, update(row("a", 22, { status: "exited" })))
      expect(shown(queryClient, filters)).toEqual({ pages: [["new", "b"]], total: 9 })
    })

    it("counts by the row before the event a session that no loaded page holds", () => {
      const filters = { status: "running" } as const
      const queryClient = client(filters, aSessionList(9, [row("a", 20), row("b", 18)]))
      const known = (id: string, status: SessionDto["status"]) =>
        queryClient.setQueryData(qk.sessions.detail("local", id), row(id, 1, { status }))
      known("enters", "exited")
      known("leaves", "running")

      dispatch(queryClient, update(row("enters", 21)))
      expect(shown(queryClient, filters)).toEqual({ pages: [["enters", "a", "b"]], total: 10 })

      dispatch(queryClient, update(row("leaves", 22, { status: "exited" })))
      expect(shown(queryClient, filters)).toEqual({ pages: [["enters", "a", "b"]], total: 9 })
    })

    const SUBJECT = row("s", 12, {
      goal_id: "g",
      task_id: "t",
      seat: "agent",
      model: "codex-acp:gpt",
      status: "idle",
      attention_reason: "agent_error",
      worktree_path: "/work/alpha/build",
      title: "Build the Parser",
    })

    it.each<[SessionPageFilters, SessionPageFilters]>([
      [{ goal: "g" }, { goal: "other" }],
      [{ task: "t" }, { task: "other" }],
      [{ status: "idle" }, { status: "running" }],
      [{ live: true }, { live: true, status: "exited" }],
      [{ attention: true }, { attention: true, goal: "other" }],
      [{ seat: "agent" }, { seat: "orchestrator" }],
      [{ agent: "codex-acp" }, { agent: "codex" }],
      [{ dir: "/work/alpha/" }, { dir: "/work/al" }],
      [{ since: hour(12) }, { since: hour(13) }],
      [{ until: hour(12) }, { until: "2026-11-21T11:59:59.999999999Z" }],
      [{ q: "parser" }, { q: "docs" }],
    ])("adds a session to the list of %o and not to that of %o", (holds, misses) => {
      const queryClient = client(holds, aSessionList(0, []))
      queryClient.setQueryData(qk.sessions.pages("local", misses), aSessionList(0, []))
      queryClient.setQueryData(
        qk.tasks.detail("local", "t"),
        aTask({ id: "t", title: SUBJECT.title ?? "" }),
      )
      const { title: _title, ...event } = SUBJECT

      dispatch(queryClient, { event: "session_created", data: event })

      expect(shown(queryClient, holds)).toEqual({ pages: [["s"]], total: 1 })
      expect(shown(queryClient, misses)).toEqual({ pages: [[]], total: 0 })
    })

    it("puts a far session in the list of its goal, and not in the list of every session", () => {
      const queryClient = client({}, aSessionList(0, []))
      queryClient.setQueryData(qk.sessions.pages("local", { goal: "g" }), aSessionList(0, []))

      dispatch(queryClient, {
        event: "session_created",
        data: row("far~t~s", 12, { goal_id: "g", task_id: "t" }),
      })

      expect(shown(queryClient, { goal: "g" })).toEqual({ pages: [["far~t~s"]], total: 1 })
      expect(shown(queryClient)).toEqual({ pages: [[]], total: 0 })
    })

    it("does not take a session out of the total of a read that left it out already", async () => {
      const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } })
      const filters = { status: "running" } as const
      const read = heldRead<SessionPages>(queryClient, qk.sessions.pages("local", filters))
      queryClient.setQueryData(qk.sessions.detail("local", "ended"), row("ended", 10))

      dispatch(queryClient, update(row("ended", 10, { status: "exited" })))
      await read.answer(aSessionList(8, [row("a", 20)]))

      expect(shown(queryClient, filters)).toEqual({ pages: [["a"]], total: 8 })
    })

    it("takes the title of a searched session from the answer of the read", async () => {
      const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } })
      const filters = { q: "parser" }
      const read = heldRead<SessionPages>(queryClient, qk.sessions.pages("local", filters))
      const { title: _title, ...event } = SUBJECT

      dispatch(queryClient, { event: "session_updated", data: { ...event, status: "exited" } })
      await read.answer(aSessionList(1, [SUBJECT]))

      const list = queryClient.getQueryData<SessionPages>(qk.sessions.pages("local", filters))
      expect(list?.pages[0]?.sessions).toEqual([{ ...SUBJECT, status: "exited" }])
      expect(list?.pages[0]?.total).toBe(1)
    })

    it("keeps the title that was known at the event, where the answer has no such row", async () => {
      const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } })
      const filters = { status: "running", q: "parser" } as const
      queryClient.setQueryData(qk.sessions.list("local", {}), [{ ...SUBJECT, status: "exited" }])
      const read = heldRead<SessionPages>(queryClient, qk.sessions.pages("local", filters))
      const { title: _title, ...event } = SUBJECT

      dispatch(queryClient, { event: "session_updated", data: { ...event, status: "running" } })
      // The whole list goes before the read ends.
      queryClient.removeQueries({ queryKey: qk.sessions.list("local", {}), exact: true })
      await read.answer(aSessionList(0, []))

      expect(shown(queryClient, filters)).toEqual({ pages: [["s"]], total: 1 })
      expect(read.queryFn).toHaveBeenCalledTimes(1)
    })

    it.each([1_000, 5_000])("goes through %i loaded rows for the first event alone", (loaded) => {
      let reads = 0
      const at = (index: number) => new Date(Date.UTC(2026, 10, 10) - index * 60_000).toISOString()
      const rows = Array.from({ length: loaded }, (_, index) => {
        const id = `s${index}`
        return Object.defineProperty(aSession({ id, last_activity_at: at(index) }), "id", {
          enumerable: true,
          get: () => {
            reads += 1
            return id
          },
        })
      })
      const pages = Array.from({ length: loaded / 50 }, (_, page) =>
        rows.slice(page * 50, page * 50 + 50),
      )
      const queryClient = client({}, aSessionList(10_000, ...pages))
      const move = (index: number, minutes: number) =>
        dispatch(queryClient, update(aSession({ id: `s${index}`, last_activity_at: at(-minutes) })))

      move(300, 1)
      const before = queryClient.getQueryData<SessionPages>(qk.sessions.pages("local", {}))
      reads = 0
      move(700, 2)
      move(300, 3)

      expect(reads).toBeLessThan(20)
      const after = queryClient.getQueryData<SessionPages>(qk.sessions.pages("local", {}))
      expect(after?.pages[0]?.sessions.slice(0, 3).map(({ id }) => id)).toEqual([
        "s300",
        "s700",
        "s0",
      ])
      expect(after?.pages.flatMap(({ sessions }) => sessions)).toHaveLength(loaded)
      // Two pages have a changed row, and the last page has the total.
      expect(after?.pages.filter((page, index) => page !== before?.pages[index])).toHaveLength(3)
    })

    it.each([1_000, 5_000])(
      "looks at few of the pages of %i loaded rows for one event",
      (loaded) => {
        let looks = 0
        const at = (index: number) =>
          new Date(Date.UTC(2026, 10, 10) - index * 60_000).toISOString()
        const rows = Array.from({ length: loaded }, (_, index) =>
          aSession({ id: `s${index}`, last_activity_at: at(index) }),
        )
        const list = aSessionList(
          10_000,
          ...Array.from({ length: loaded / 50 }, (_, page) =>
            rows.slice(page * 50, page * 50 + 50),
          ),
        )
        for (const page of list.pages) {
          const { sessions } = page
          Object.defineProperty(page, "sessions", {
            enumerable: true,
            get: () => {
              looks += 1
              return sessions
            },
          })
        }
        const queryClient = client({}, list)
        const event = (index: number) =>
          dispatch(
            queryClient,
            update(aSession({ id: `s${index}`, last_activity_at: at(index), status: "idle" })),
          )

        event(0)
        looks = 0
        // Its page is the last but two, and it stays there.
        event(loaded - 125)

        expect(looks).toBeLessThan(30)
        const after = queryClient.getQueryData<SessionPages>(qk.sessions.pages("local", {}))
        expect(after?.pages.at(-3)?.sessions[25]).toMatchObject({
          id: `s${loaded - 125}`,
          status: "idle",
        })
      },
    )

    it("keeps each page short while events move every session to the top", () => {
      const at = (minute: number) =>
        new Date(Date.UTC(2026, 10, 10) + minute * 60_000).toISOString()
      const rows = Array.from({ length: 1_000 }, (_, index) =>
        aSession({ id: `s${index}`, last_activity_at: at(-index) }),
      )
      const list = aSessionList(
        2_000,
        ...Array.from({ length: 20 }, (_, page) => rows.slice(page * 50, page * 50 + 50)),
      )
      const queryClient = client({}, list)

      // From the last one up, but for the last page: the next page starts after it.
      for (let index = 949; index >= 0; index -= 1)
        dispatch(
          queryClient,
          update(aSession({ id: `s${index}`, last_activity_at: at(950 - index) })),
        )

      const after = queryClient.getQueryData<SessionPages>(qk.sessions.pages("local", {}))
      const { pages = [], pageParams } = after ?? {}
      expect(pages.flatMap(({ sessions }) => sessions.map(({ id }) => id))).toEqual(
        rows.map(({ id }) => id),
      )
      expect(Math.max(...pages.map(({ sessions }) => sessions.length))).toBeLessThanOrEqual(100)
      expect(pages.length).toBeLessThan(30)
      expect(pages.at(-1)).toMatchObject({ next_cursor: "after-19", total: 2_000 })
      expect(pages.at(-1)?.end).toEqual(list.pages.at(-1)?.end)
      expect(pageParams).toEqual(list.pageParams)
    })

    const RUNNING = { status: "running" } as const
    const created: DomainEvent = { event: "session_created", data: row("new", 24) }
    const active = update(row("b", 22))
    const ended = update(row("a", 23, { status: "exited" }))
    it.each<[string, DomainEvent[], number, number]>([
      ["keeps an answer that has more, for an event that changes no membership", [active], 5, 5],
      ["keeps an answer that has fewer, for an event that changes no membership", [active], 3, 3],
      ["adds a new session that the answer does not have", [created, active], 4, 5],
      ["does not add a new session that the answer has", [created, active], 5, 5],
      ["takes out an ended session that the answer still has", [ended, active], 4, 3],
      ["does not take out an ended session that the answer left out", [ended, active], 3, 3],
      ["keeps an answer that has more than the events tell", [created], 7, 7],
      ["counts one that came and one that went", [created, ended], 5, 4],
    ])("after a next page, %s", async (_name, events, answered, total) => {
      const [first, second] = aSessionList(
        4,
        [row("a", 20), row("b", 18)],
        [row("c", 16), row("d", 14)],
      ).pages
      if (!first || !second) throw new Error("no pages")
      const queryClient = client(RUNNING, { pages: [first], pageParams: [null] })
      let answer: (page: SessionRowPage) => void = () => {}
      const observer = new InfiniteQueryObserver<
        SessionRowPage,
        Error,
        SessionPages,
        QueryKey,
        string | null
      >(queryClient, {
        queryKey: qk.sessions.pages("local", RUNNING),
        queryFn: () => new Promise<SessionRowPage>((resolve) => (answer = resolve)),
        initialPageParam: null,
        getNextPageParam: (page) => page.next_cursor,
        staleTime: Number.POSITIVE_INFINITY,
      })
      const stop = observer.subscribe(() => {})

      const next = observer.fetchNextPage()
      for (const event of events) dispatch(queryClient, event)
      answer({ ...second, next_cursor: "more", total: answered })
      await next

      expect(shown(queryClient, RUNNING).total).toBe(total)
      stop()
    })

    it.each([1_000, 5_000])(
      "goes through the page that lands on %i loaded rows, and not through those rows",
      async (loaded) => {
        let reads = 0
        const at = (index: number) =>
          new Date(Date.UTC(2026, 10, 10) - index * 60_000).toISOString()
        const rows = Array.from({ length: loaded + 50 }, (_, index) => {
          const id = `s${index}`
          return Object.defineProperty(aSession({ id, last_activity_at: at(index) }), "id", {
            enumerable: true,
            get: () => {
              reads += 1
              return id
            },
          })
        })
        const list = aSessionList(
          10_000,
          ...Array.from({ length: loaded / 50 + 1 }, (_, page) =>
            rows.slice(page * 50, page * 50 + 50),
          ),
        )
        const landing = list.pages.pop()
        list.pageParams.pop()
        if (!landing) throw new Error("no page")
        const queryClient = client({}, list)
        const move = (index: number, minutes: number) =>
          dispatch(
            queryClient,
            update(aSession({ id: `s${index}`, last_activity_at: at(-minutes) })),
          )
        let answer: (page: SessionRowPage) => void = () => {}
        const observer = new InfiniteQueryObserver<
          SessionRowPage,
          Error,
          SessionPages,
          QueryKey,
          string | null
        >(queryClient, {
          queryKey: qk.sessions.pages("local", {}),
          queryFn: () => new Promise<SessionRowPage>((resolve) => (answer = resolve)),
          initialPageParam: null,
          getNextPageParam: (page) => page.next_cursor,
          staleTime: Number.POSITIVE_INFINITY,
        })
        const stop = observer.subscribe(() => {})
        move(300, 1)

        const next = observer.fetchNextPage()
        reads = 0
        move(700, 2)
        answer(landing)
        await next
        // A row of the page that landed is found by the next event.
        move(loaded + 10, 3)

        expect(reads).toBeLessThan(150)
        const after = queryClient.getQueryData<SessionPages>(qk.sessions.pages("local", {}))
        const ids = after?.pages.flatMap(({ sessions }) => sessions.map(({ id }) => id)) ?? []
        expect(ids.slice(0, 4)).toEqual([`s${loaded + 10}`, "s700", "s300", "s0"])
        expect(new Set(ids).size).toBe(loaded + 50)
        expect(ids).toHaveLength(loaded + 50)
        expect(after?.pages.at(-1)?.total).toBe(10_000)
        stop()
      },
    )

    it("keeps the order past a page that events emptied before the next one landed", () => {
      const list = aSessionList(
        10,
        [row("a", 20), row("b", 18)],
        [row("c", 16), row("d", 14)],
        [row("e", 12), row("f", 10)],
        [row("g", 8), row("h", 6)],
      )
      const emptied = list.pages[1]
      if (!emptied) throw new Error("no page")
      list.pages[1] = { ...emptied, sessions: [] }
      const queryClient = client({}, list)

      dispatch(queryClient, update(row("f", 11)))
      dispatch(queryClient, update(row("late", 15)))
      dispatch(queryClient, update(row("h", 7)))

      expect(shown(queryClient).pages?.flat()).toEqual(["a", "b", "late", "e", "f", "g", "h"])
    })

    it("keeps the pages of a list whose next page is read, and reads that page once", async () => {
      const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } })
      const answers: ((page: SessionRowPage) => void)[] = []
      const queryFn = vi.fn(() => new Promise<SessionRowPage>((resolve) => answers.push(resolve)))
      const observer = new InfiniteQueryObserver<
        SessionRowPage,
        Error,
        SessionPages,
        QueryKey,
        string | null
      >(queryClient, {
        queryKey: qk.sessions.pages("local", {}),
        queryFn,
        initialPageParam: null,
        getNextPageParam: (page) => page.next_cursor,
        staleTime: Number.POSITIVE_INFINITY,
      })
      const stop = observer.subscribe(() => {})
      const [first, second] = aSessionList(
        4,
        [row("a", 20), row("b", 18)],
        [row("c", 16), row("d", 14)],
      ).pages
      if (!first || !second) throw new Error("no pages")
      answers[0]?.(first)
      await vi.waitFor(() => expect(observer.getCurrentResult().hasNextPage).toBe(true))

      const next = observer.fetchNextPage()
      for (const at of [21, 22, 23]) dispatch(queryClient, update(row("b", at)))
      dispatch(queryClient, { event: "session_created", data: row("new", 24) })
      // The page is read after the new session, so its total has it already.
      answers[1]?.({ ...second, next_cursor: null, end: null, total: 5 })
      await next

      const { pages, total } = shown(queryClient)
      expect(pages?.flat()).toEqual(["new", "b", "a", "c", "d"])
      expect(total).toBe(5)
      expect(queryFn).toHaveBeenCalledTimes(2)
      expect(observer.getCurrentResult().isFetching).toBe(false)
      stop()
    })
  })
})

describe("ai permissions events", () => {
  it("replaces the cached status whole, so a card that read unavailable reads ready", () => {
    const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } })
    queryClient.setQueryData(
      qk.permissions.ai("local"),
      anAiPermissionsStatus({ state: "unavailable" }),
    )

    dispatch(queryClient, {
      event: "ai_permissions_updated",
      data: anAiPermissionsStatus({ state: "ready", model: "d3" }),
    })

    expect(queryClient.getQueryData(qk.permissions.ai("local"))).toEqual(
      anAiPermissionsStatus({ state: "ready", model: "d3" }),
    )
  })
})

describe("forge settings events", () => {
  it("replaces the cached tunnel whole, so a screen that read up reads off", () => {
    const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } })
    const up = {
      enabled: true,
      state: "up" as const,
      url: "https://smee.io/Tl13s4JZbHs6Ww60eXq7Ab",
      listen: "127.0.0.1:49152",
      since: "2026-10-08T10:00:00.000Z",
      error: null,
    }
    queryClient.setQueryData(qk.forge.tunnel("local"), up)
    const off = { ...up, enabled: false, state: "off" as const, url: null }

    dispatch(queryClient, { event: "forge_settings_updated", data: off })

    expect(queryClient.getQueryData(qk.forge.tunnel("local"))).toEqual(off)
  })
})

describe("issue events", () => {
  it("refetches both assignment filters of the repository whose issues moved, and no other", () => {
    const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } })
    for (const key of [
      qk.issues.list("local", "repo-1", "me"),
      qk.issues.list("local", "repo-1", "all"),
      qk.issues.list("local", "repo-2", "me"),
    ]) {
      queryClient.setQueryData(key, [])
    }

    dispatch(queryClient, { event: "issues_changed", data: { repository_id: "repo-1" } })

    expect(stale(queryClient, qk.issues.list("local", "repo-1", "me"))).toBe(true)
    expect(stale(queryClient, qk.issues.list("local", "repo-1", "all"))).toBe(true)
    expect(stale(queryClient, qk.issues.list("local", "repo-2", "me"))).toBe(false)
  })
})

describe("learned permission events", () => {
  const learned = aLearnedPermission({
    repository_id: REPOSITORY.id,
  })

  it("patches created and updated details and refetches lists", () => {
    const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } })
    const list = qk.learnedPermissions.list("local", { repository: REPOSITORY.id })
    queryClient.setQueryData(list, { items: [] })
    dispatch(queryClient, { event: "learned_permission_created", data: learned })
    expect(queryClient.getQueryData(qk.learnedPermissions.detail("local", learned.id))).toEqual(
      learned,
    )
    expect(stale(queryClient, list)).toBe(true)

    const updated = { ...learned, tool_name: "Shell" }
    dispatch(queryClient, { event: "learned_permission_updated", data: updated })
    expect(queryClient.getQueryData(qk.learnedPermissions.detail("local", learned.id))).toEqual(
      updated,
    )
    expect(stale(queryClient, list)).toBe(true)
  })

  it("removes a deleted detail and refetches lists", () => {
    const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } })
    const list = qk.learnedPermissions.list("local", {})
    queryClient.setQueryData(list, { items: [learned] })
    queryClient.setQueryData(qk.learnedPermissions.detail("local", learned.id), learned)
    dispatch(queryClient, { event: "learned_permission_deleted", data: learned })
    expect(
      queryClient.getQueryData(qk.learnedPermissions.detail("local", learned.id)),
    ).toBeUndefined()
    expect(stale(queryClient, list)).toBe(true)
  })
})

describe("agent events", () => {
  it("refetches the session activity lists, since the frame carries no payload to apply", () => {
    const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } })
    const activity = qk.agentEvents.list("local", { session: "01JSESSION0000000000000ARI" })
    queryClient.setQueryData(activity, [])

    dispatch(queryClient, {
      event: "agent_event",
      data: {
        id: "01JEVENT000000000000000001",
        session_id: "01JSESSION0000000000000ARI",
        task_id: TASK.id,
        kind: "post_tool_use",
        summary: "Read AGENTS.md",
        created_at: "2026-09-20T00:00:00.000Z",
      },
    })

    expect(stale(queryClient, activity)).toBe(true)
  })

  it("refetches a far session's activity when its session moves, read from the source daemon", () => {
    const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } })
    const far = "far~01JTASK00000000000000000FA~01JWORKER0000000000000FAR"
    const activity = qk.agentEvents.list("local", { session: far })
    const other = qk.agentEvents.list("local", { session: "01JSESSION0000000000000ARI" })
    queryClient.setQueryData(activity, [])
    queryClient.setQueryData(other, [])

    dispatch(queryClient, {
      event: "session_updated",
      data: aSession({ id: far, task_id: "01JTASK00000000000000000FA" }),
    })

    expect(stale(queryClient, activity)).toBe(true)
    expect(stale(queryClient, other)).toBe(false)
  })

  it("leaves a local session's activity alone on its session_updated, which only agent_event moves", () => {
    const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } })
    const local = "01JSESSION0000000000000ARI"
    const activity = qk.agentEvents.list("local", { session: local })
    queryClient.setQueryData(activity, [])

    dispatch(queryClient, { event: "session_updated", data: aSession({ id: local }) })

    expect(stale(queryClient, activity)).toBe(false)
  })
})

describe("recovery attention", () => {
  it("refetches the attention list on a goal's own confirmed-turn or give-up evidence", () => {
    const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } })
    queryClient.setQueryData(qk.attention.list("local"), { items: [], complete: true })

    dispatch(queryClient, { event: "goal_updated", data: GOAL })

    expect(stale(queryClient, qk.attention.list("local"))).toBe(true)
  })

  it("refetches the attention list on a reviewer session's own give-up evidence", () => {
    const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } })
    queryClient.setQueryData(qk.attention.list("local"), { items: [], complete: true })

    dispatch(queryClient, {
      event: "pull_requests_changed",
      data: { repository_id: "repo" },
    })

    expect(stale(queryClient, qk.attention.list("local"))).toBe(true)
  })
})

describe("workflow events", () => {
  it("patches created and updated workflows, then drops a deleted workflow", () => {
    const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } })
    const workflow = aWorkflow()
    queryClient.setQueryData(qk.workflows.list("local"), [workflow])

    dispatch(queryClient, { event: "workflow_created", data: workflow })
    expect(queryClient.getQueryData(qk.workflows.detail("local", workflow.name))).toEqual(workflow)
    expect(stale(queryClient, qk.workflows.list("local"))).toBe(true)

    const updated = { ...workflow, document: `${workflow.document}\n  done[Done]` }
    dispatch(queryClient, { event: "workflow_updated", data: updated })
    expect(queryClient.getQueryData(qk.workflows.detail("local", workflow.name))).toEqual(updated)

    dispatch(queryClient, { event: "workflow_deleted", data: { id: workflow.name } })
    expect(queryClient.getQueryData(qk.workflows.detail("local", workflow.name))).toBeUndefined()
  })
})

describe("dashboard events", () => {
  it("patches created and updated dashboards, then drops a deleted dashboard", () => {
    const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } })
    const dashboard = aDashboard()
    queryClient.setQueryData(qk.dashboards.list("local"), [dashboard])

    dispatch(queryClient, { event: "dashboard_created", data: dashboard })
    expect(queryClient.getQueryData(qk.dashboards.detail("local", dashboard.name))).toEqual(
      dashboard,
    )
    expect(stale(queryClient, qk.dashboards.list("local"))).toBe(true)

    const updated = { ...dashboard, document_is_default: false }
    dispatch(queryClient, { event: "dashboard_updated", data: updated })
    expect(queryClient.getQueryData(qk.dashboards.detail("local", dashboard.name))).toEqual(updated)

    dispatch(queryClient, { event: "dashboard_deleted", data: updated })
    expect(queryClient.getQueryData(qk.dashboards.detail("local", dashboard.name))).toBeUndefined()
  })
})

describe("AI gateway events", () => {
  it("patches an updated gateway and rereads its models, then drops a deleted one", () => {
    const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } })
    const gateway = {
      name: "omlx",
      base_url: "http://127.0.0.1:8000/v1",
      api_key_set: true,
      coding_models: [],
      created_at: "2026-12-28T00:00:00Z",
      updated_at: "2026-12-28T00:00:00Z",
    }
    queryClient.setQueryData(qk.aiGateways.list("local"), [])
    queryClient.setQueryData(qk.aiGateways.models("local", "omlx"), [])

    queryClient.setQueryData(qk.permissions.ai("local"), anAiPermissionsStatus())
    queryClient.setQueryData(qk.models.list("local"), [])

    dispatch(queryClient, { event: "ai_gateway_updated", data: gateway })
    expect(stale(queryClient, qk.models.list("local"))).toBe(true)
    expect(stale(queryClient, qk.permissions.ai("local"))).toBe(true)
    expect(queryClient.getQueryData(qk.aiGateways.detail("local", "omlx"))).toEqual(gateway)
    expect(stale(queryClient, qk.aiGateways.list("local"))).toBe(true)
    expect(stale(queryClient, qk.aiGateways.models("local", "omlx"))).toBe(true)

    queryClient.setQueryData(qk.aiGateways.list("local"), [gateway])
    queryClient.setQueryData(qk.permissions.ai("local"), anAiPermissionsStatus())
    queryClient.setQueryData(qk.models.list("local"), [])
    dispatch(queryClient, { event: "ai_gateway_deleted", data: gateway })
    expect(stale(queryClient, qk.models.list("local"))).toBe(true)
    expect(stale(queryClient, qk.permissions.ai("local"))).toBe(true)
    expect(queryClient.getQueryData(qk.aiGateways.detail("local", "omlx"))).toBeUndefined()
    expect(queryClient.getQueryData(qk.aiGateways.models("local", "omlx"))).toBeUndefined()
    expect(stale(queryClient, qk.aiGateways.list("local"))).toBe(true)
  })
})

it("invalidates shared attention when another client dismisses an item", () => {
  const queryClient = new QueryClient()
  queryClient.setQueryData(qk.attention.list("local"), { items: [], complete: true })
  dispatch(queryClient, { event: "attention_changed", data: {} })
  expect(stale(queryClient, qk.attention.list("local"))).toBe(true)
})

describe("hosts", () => {
  it("patches and invalidates the keys of the host the event came from, and no other", () => {
    const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } })
    for (const host of ["local", "box"]) {
      queryClient.setQueryData(qk.goals.detail(host, GOAL.id), GOAL)
      queryClient.setQueryData(qk.goals.list(host), [GOAL])
    }
    const renamed = { ...GOAL, title: "Renamed on box" }

    dispatchDomainEvent(queryClient, "box", { event: "goal_updated", data: renamed })

    expect(queryClient.getQueryData(qk.goals.detail("box", GOAL.id))).toEqual(renamed)
    expect(stale(queryClient, qk.goals.list("box"))).toBe(true)
    expect(queryClient.getQueryData(qk.goals.detail("local", GOAL.id))).toEqual(GOAL)
    expect(stale(queryClient, qk.goals.list("local"))).toBe(false)
  })

  it("refetches only the host whose stream had a gap", () => {
    const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } })
    queryClient.setQueryData(qk.goals.list("local"), [])
    queryClient.setQueryData(qk.goals.list("box"), [])

    invalidateEverything(queryClient, "box")

    expect(stale(queryClient, qk.goals.list("box"))).toBe(true)
    expect(stale(queryClient, qk.goals.list("local"))).toBe(false)
  })

  it("patches the host's row on host_updated, and reads a host that came up again", () => {
    const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } })
    const down = { ...BOX, status: "down" as const, error: "connection refused" }
    queryClient.setQueryData(qk.hosts.list(), [LOCAL, down])
    rememberHosts([LOCAL, down])
    queryClient.setQueryData(qk.goals.list("box"), [])

    dispatch(queryClient, { event: "host_updated", data: BOX })

    expect(queryClient.getQueryData(qk.hosts.list())).toEqual([LOCAL, BOX])
    expect(stale(queryClient, qk.goals.list("box"))).toBe(true)
    forgetHosts()
  })

  it("reads a host's models again when host_updated says its sync ended", () => {
    const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } })
    const synced = (at: string) => ({ ...BOX, sync: { ...BOX.sync, last_in_sync_at: at } })
    queryClient.setQueryData(qk.hosts.list(), [LOCAL, synced("2026-12-29T14:00:00Z")])
    rememberHosts([LOCAL, synced("2026-12-29T14:00:00Z")])
    queryClient.setQueryData(qk.models.list("box"), [])
    queryClient.setQueryData(qk.models.list("local"), [])

    // The same sync, with other load figures: nothing was pushed.
    dispatch(queryClient, { event: "host_updated", data: synced("2026-12-29T14:00:00Z") })
    expect(stale(queryClient, qk.models.list("box"))).toBe(false)

    dispatch(queryClient, { event: "host_updated", data: synced("2026-12-29T14:40:50Z") })
    expect(stale(queryClient, qk.models.list("box"))).toBe(true)
    expect(stale(queryClient, qk.models.list("local"))).toBe(false)
    forgetHosts()
  })

  it("keeps the ranking and reads the models again on model_ranking_updated", () => {
    const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } })
    queryClient.setQueryData(qk.models.list("local"), [])
    const ranking = { running: true, total: 3, ranked: 1, failed: [] }

    dispatch(queryClient, { event: "model_ranking_updated", data: ranking })

    expect(queryClient.getQueryData(qk.models.ranking("local"))).toEqual(ranking)
    expect(stale(queryClient, qk.models.list("local"))).toBe(true)
  })

  it("ignores host_updated from a named host's own stream", () => {
    const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } })
    queryClient.setQueryData(qk.hosts.list(), [LOCAL, BOX])

    dispatchDomainEvent(queryClient, "box", {
      event: "host_updated",
      data: { ...BOX, status: "down", error: "gone" },
    })

    expect(queryClient.getQueryData(qk.hosts.list())).toEqual([LOCAL, BOX])
  })
})

it("refreshes the source goal usage when a remote task changes", () => {
  const client = new QueryClient()
  client.setQueryData(qk.goals.detail("local", GOAL.id), GOAL)
  const task = aTask({
    goal_id: GOAL.id,
    execution_context: {
      source_goal: { daemon_id: "source", goal_id: GOAL.id, title: GOAL.title, description: "" },
      execution_owner: "worker",
      workflow: { name: "saved", steps: [] },
      revision: 1,
      authorized: true,
      authorized_revision: 1,
    },
  })
  dispatch(client, { event: "task_updated", data: { task, transition: null } })
  expect(stale(client, qk.goals.detail("local", GOAL.id))).toBe(true)
})

describe("explanation_updated", () => {
  const explanation = (subject_kind: "task" | "pull_request", subject_id: string) => ({
    id: "explanation-1",
    subject_kind,
    subject_id,
    head_sha: "a".repeat(40),
    session_id: "session-explainer",
    model: "codex-acp:gpt-5.5",
    status: "done" as const,
    steps: [],
    created_at: "2026-12-28T10:00:00Z",
  })

  it.each([
    ["task", qk.tasks.explanation("local", "subject-1")],
    ["pull_request", qk.pullRequests.explanation("local", "subject-1")],
  ] as const)("patches the explanation of a %s with no refetch", (kind, key) => {
    const queryClient = new QueryClient()
    queryClient.setQueryData(key, null)
    const data = explanation(kind, "subject-1")

    dispatch(queryClient, { event: "explanation_updated", data })

    expect(queryClient.getQueryData(key)).toEqual(data)
    expect(queryClient.getQueryState(key)?.isInvalidated).toBe(false)
  })

  it("reads again an explanation whose read is under way, which would undo the patch", async () => {
    const queryClient = new QueryClient()
    const key = qk.tasks.explanation("local", "subject-1")
    const data = explanation("task", "subject-1")
    const reads: ((value: unknown) => void)[] = []
    const observer = new QueryObserver(queryClient, {
      queryKey: key,
      queryFn: () => new Promise((resolve) => reads.push(resolve)),
    })
    const unsubscribe = observer.subscribe(() => {})

    dispatch(queryClient, { event: "explanation_updated", data })
    await vi.waitFor(() => expect(reads).toHaveLength(2))
    reads[0]?.(null)
    reads[1]?.(data)

    await vi.waitFor(() => expect(queryClient.getQueryData(key)).toEqual(data))
    unsubscribe()
  })
})

describe("plan_document_updated", () => {
  const key = qk.goals.plan("local", GOAL.id)

  it("writes the new revision into the goal's plan document with no refetch", () => {
    const queryClient = new QueryClient()
    queryClient.setQueryData(key, aPlanDocument({ goal_id: GOAL.id }))
    const data = aPlanDocument({ goal_id: GOAL.id, revision: 2, author: "user" })

    dispatch(queryClient, { event: "plan_document_updated", data })

    expect(queryClient.getQueryData(key)).toEqual(data)
    expect(stale(queryClient, key)).toBe(false)
    expect(queryClient.getQueryData(qk.goals.plan("box", GOAL.id))).toBeUndefined()
  })

  it("keeps a newer revision that is there already", () => {
    const queryClient = new QueryClient()
    const newer = aPlanDocument({ goal_id: GOAL.id, revision: 3 })
    queryClient.setQueryData(key, newer)

    dispatch(queryClient, {
      event: "plan_document_updated",
      data: aPlanDocument({ goal_id: GOAL.id, revision: 2 }),
    })

    expect(queryClient.getQueryData(key)).toEqual(newer)
  })

  it("keeps the approval of a revision when the event of its save comes late", () => {
    const queryClient = new QueryClient()
    const approved = aPlanDocument({ goal_id: GOAL.id, approved_revision: 1 })
    queryClient.setQueryData(key, approved)

    dispatch(queryClient, {
      event: "plan_document_updated",
      data: aPlanDocument({ goal_id: GOAL.id }),
    })

    expect(queryClient.getQueryData(key)).toEqual(approved)
  })

  it("updates the live review state on the same revision when a review starts or ends", () => {
    const queryClient = new QueryClient()
    const base = aPlanDocument({ goal_id: GOAL.id, revision: 2, author: "user" })
    queryClient.setQueryData(key, base)

    const running = {
      ...base,
      review: { revision: 2, session_id: "session-1" },
    }
    dispatch(queryClient, { event: "plan_document_updated", data: running })
    expect(queryClient.getQueryData(key)).toEqual(running)

    dispatch(queryClient, { event: "plan_document_updated", data: base })
    expect(queryClient.getQueryData(key)).toEqual(base)
  })
})
