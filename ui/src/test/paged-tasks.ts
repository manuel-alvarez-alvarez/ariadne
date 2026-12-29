import type { TaskDto } from "@/api"

import { aTaskPage } from "./fixtures"

/**
 * `GET /v1/tasks` of a daemon with these tasks, as `stubHosts` takes an answer:
 * newest first, cut by `limit` and `cursor`, narrowed by `goal`. The single
 * task route answers each whole task. `most` is the most rows of one page.
 */
export function pagedTasks(tasks: TaskDto[], most = 200): Record<string, (url: URL) => Response> {
  return {
    ...Object.fromEntries(
      tasks.map((task) => [`/v1/tasks/${task.id}`, () => Response.json(task)] as const),
    ),
    "/v1/tasks": (url) => {
      const goal = url.searchParams.get("goal")
      const cursor = url.searchParams.get("cursor")
      const limit = Math.min(Number(url.searchParams.get("limit") ?? 50), most)
      const listed = aTaskPage(tasks.filter((task) => !goal || task.goal_id === goal))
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
