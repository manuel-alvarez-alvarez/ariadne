/**
 * The mark of a review or babysit row that does not stand under its original
 * task: a link to the panel of that task, which its tooltip names.
 */

import { CornerLeftUpIcon } from "lucide-react"
import { Link } from "react-router-dom"

import type { Host } from "@/api"
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip"
import { useTaskPanelTo } from "@/routes/paths"

/** The task that opened the pull request of a review or babysit. */
export interface OriginalTask {
  /** The host that lists the task. */
  host: Host
  id: string
  title: string
}

export function OriginalMark({ host, id, title }: OriginalTask) {
  const to = useTaskPanelTo(id, host)
  return (
    <Tooltip>
      <TooltipTrigger
        tabIndex={-1}
        render={
          <Link
            to={to}
            replace={to.replace}
            data-original
            aria-label={`Original task: ${title}`}
            className="flex size-5 items-center justify-center rounded-sm hover:text-foreground"
          />
        }
      >
        <CornerLeftUpIcon aria-hidden className="size-3" />
      </TooltipTrigger>
      <TooltipContent className="flex-col items-start gap-0.5">
        <span className="text-background/70">Original task</span>
        <span>{title}</span>
      </TooltipContent>
    </Tooltip>
  )
}
