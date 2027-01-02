import type { InfiniteData } from "@tanstack/react-query"

import type { TaskDto, TaskPageDto, TaskRowDto, TaskStatus } from "./types"

/** The cached pages of one task list. */
export type TaskPages = InfiniteData<TaskPageDto>

/**
 * Nothing works on the task now: it finished, it was cancelled, or it failed
 * and waits for a retry. The Active board and the daemon's `live` list leave
 * it out, and the user may delete it.
 */
export function hasEnded(status: TaskStatus): boolean {
  return status === "finished" || status === "cancelled" || status === "failed"
}

/** The list row of a whole task, as `GET /v1/tasks` gives it. */
export function taskRow(task: TaskDto): TaskRowDto {
  const context = task.execution_context
  // The agent of a task with no workflow works no column.
  const agent = task.agents.find(({ step }) => !step)
  return {
    id: task.id,
    goal_id: task.goal_id,
    parent_id: task.parent_id,
    parent_step: task.parent_step,
    subtasks: task.subtasks,
    title: task.title,
    status: task.status,
    step: task.step,
    // A whole task of an older Ariadne has none.
    members: task.members?.map(({ id, title, status }) => ({ id, title, status })),
    steps: task.steps?.map(({ id, title, form, session, gates, members }) => ({
      id,
      title,
      form,
      session,
      gates,
      members: members?.map(({ id, title }) => ({ id, title })),
    })),
    agent: agent && { model: agent.model, effort: agent.effort },
    stalled: task.stalled,
    running: task.agents.some((agent) => !!agent.session_id),
    reason: task.reason,
    branch: task.branch,
    landing: task.landing,
    wait: task.wait,
    pr_url: task.pr_url,
    operation: task.operation,
    depends_on: task.depends_on,
    stacked_on: task.stacked_on,
    usage: task.usage.total,
    tree_usage: task.tree_usage,
    created_at: task.created_at,
    updated_at: task.updated_at,
    host: task.host,
    host_daemon_id: task.host_daemon_id,
    host_unreachable: task.host_unreachable,
    host_pending: task.host_pending,
    execution_context: context && {
      execution_owner: context.execution_owner,
      source_goal: context.source_goal && {
        daemon_id: context.source_goal.daemon_id,
        goal_id: context.source_goal.goal_id,
        title: context.source_goal.title,
      },
      source_daemon_id: context.source_daemon_id,
    },
  }
}

/**
 * What a host answers for one page. A host with an older Ariadne, which is
 * updated on its own, answers every whole task at once: that is its one page.
 */
export function taskPage(answer: TaskPageDto | TaskDto[]): TaskPageDto {
  if (!Array.isArray(answer)) return answer
  return {
    tasks: answer.map(taskRow).sort(newestFirst),
    daemon_id: "",
    next_cursor: null,
    total: answer.length,
  }
}

/** The latest thing that happened to a task: its own change or session activity. */
export function taskActivity(task: TaskRowDto): string {
  return latestActivity(task.updated_at, task.last_activity_at) ?? task.updated_at
}

export function latestActivity(
  before: string | null | undefined,
  after: string | null | undefined,
): string | null | undefined {
  return after && (!before || Date.parse(after) > Date.parse(before)) ? after : before
}

/** Advance the activity of a loaded row without changing its place or total. */
export function patchTaskActivity(
  list: TaskPages,
  activity: ReadonlyMap<string, string>,
): TaskPages {
  let changed = false
  const pages = list.pages.map((page) => {
    let touched = false
    const tasks = page.tasks.map((row) => {
      const latest = latestActivity(row.last_activity_at, activity.get(row.id))
      if (latest === row.last_activity_at) return row
      touched = true
      return { ...row, last_activity_at: latest }
    })
    changed ||= touched
    return touched ? { ...page, tasks } : page
  })
  return changed ? { ...list, pages } : list
}

/** The daemon's order of a task list. */
function newestFirst(a: TaskRowDto, b: TaskRowDto): number {
  return a.id < b.id ? 1 : a.id > b.id ? -1 : 0
}

/**
 * The rows of every loaded page. A row leaves out the host where it is the
 * daemon that answered, so it is filled in here.
 */
export function taskRows(list: TaskPages | undefined): TaskRowDto[] {
  return (list?.pages ?? []).flatMap((page) =>
    page.tasks.map((row) => ({
      ...row,
      host: row.host ?? "local",
      host_daemon_id: row.host_daemon_id ?? page.daemon_id,
    })),
  )
}

/**
 * The pages with a changed task written in, or taken out where `belongs` says
 * that the list's filter no longer holds it. The order is the daemon's: newest
 * task first. A task older than every loaded row is on a page that is not read
 * yet, so the pages stay the same object.
 */
export function patchTaskPages(list: TaskPages, row: TaskRowDto, belongs: boolean): TaskPages {
  const holds = (page: TaskPageDto) => page.tasks.some((one) => one.id === row.id)
  const held = list.pages.some(holds)
  if (held) {
    return {
      ...list,
      pages: list.pages.map((page) => ({
        ...page,
        total: belongs ? page.total : page.total - 1,
        tasks: page.tasks.flatMap((one) =>
          one.id !== row.id
            ? [one]
            : belongs
              ? [
                  {
                    ...row,
                    last_activity_at: latestActivity(one.last_activity_at, row.last_activity_at),
                  },
                ]
              : [],
        ),
      })),
    }
  }
  if (!belongs) return list
  const newerThanSome = list.pages.findIndex((page) => page.tasks.some((one) => one.id < row.id))
  if (newerThanSome < 0 && list.pages.at(-1)?.next_cursor) return list
  const at = newerThanSome < 0 ? list.pages.length - 1 : newerThanSome
  return {
    ...list,
    pages: list.pages.map((page, index) => ({
      ...page,
      total: page.total + 1,
      tasks: index === at ? [...page.tasks, row].sort(newestFirst) : page.tasks,
    })),
  }
}
