import type { MorePages } from "@/api"
import { MoreRows } from "@/components/more-rows"

/** The end of a task list that has pages left. */
export function MoreTasks({ lists }: { lists: MorePages }) {
  return <MoreRows lists={lists} what="tasks" />
}
