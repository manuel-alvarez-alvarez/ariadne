import { hasEnded, type TaskDto } from "@/api"

import { aTaskPage } from "./fixtures"

/**
 * `GET /v1/tasks` of a daemon with these tasks, as `stubHosts` takes an answer:
 * newest first, cut by `limit` and `cursor`, narrowed by `parent` and `live`. The
 * single task route answers each whole task. `most` is the most rows of one page.
 */
export function pagedTasks(tasks: TaskDto[], most = 200): Record<string, (url: URL) => Response> {
  /** `live` leaves out each ended tree: the task with no parent says whether it ended. */
  const isLive = (task: TaskDto): boolean => {
    const parent = tasks.find((one) => one.id === task.parent_id)
    return parent ? isLive(parent) : !hasEnded(task.status)
  }
  return {
    ...Object.fromEntries(
      tasks.map((task) => [`/v1/tasks/${task.id}`, () => Response.json(task)] as const),
    ),
    "/v1/tasks": (url) => {
      const cursor = url.searchParams.get("cursor")
      const limit = Math.min(Number(url.searchParams.get("limit") ?? 50), most)
      const live = url.searchParams.get("live") === "true"
      const parent = url.searchParams.get("parent")
      const listed = aTaskPage(
        tasks.filter((task) => (!parent || task.parent_id === parent) && (!live || isLive(task))),
      )
      const left = listed.tasks.filter((row) => !cursor || row.id < cursor)
      const page = left.slice(0, limit)
      return Response.json({
        ...listed,
        tasks: page,
        next_cursor: left.length > limit ? page.at(-1)?.id : null,
      })
    },
  }
}
