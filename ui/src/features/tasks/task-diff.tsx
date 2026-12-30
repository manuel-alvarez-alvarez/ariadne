/**
 * The task branch against its base — the `task diff` equivalent — as the
 * worktree browser on the task's own change. The browser says what the
 * daemon's `409` means for a task: the branch does not exist yet. For a review
 * or babysit task, the daemon answers the change of its pull request.
 */

import { usePanelHost } from "@/routes/paths"
import { WorktreeBrowser } from "./worktree-browser"

export function TaskDiff({ taskId }: { taskId: string }) {
  return <WorktreeBrowser subject={{ kind: "task", id: taskId, host: usePanelHost() }} />
}
