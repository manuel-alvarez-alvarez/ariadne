/**
 * How many tasks a row of the goals board depends on, but for the one it
 * already stands under. The tooltip names each. The title of a task that the
 * board has not loaded is read when the tooltip opens.
 */

import { useQueries } from "@tanstack/react-query"
import { Link2Icon } from "lucide-react"

import type { Host } from "@/api"
import { Skeleton } from "@/components/ui/skeleton"
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip"
import { plural } from "@/lib/format"
import { taskQueryOptions } from "./queries"

/** A task by its id, and its title where the board has loaded it. */
export interface Dependency {
  id: string
  title: string | undefined
}

export function DependencyMark({
  host,
  dependencies,
}: {
  host: Host
  dependencies: readonly Dependency[]
}) {
  if (dependencies.length === 0) return null
  return (
    <Tooltip>
      <TooltipTrigger
        tabIndex={-1}
        render={
          <span
            role="img"
            data-dependencies
            aria-label={plural(dependencies.length, "dependency", "dependencies")}
            className="inline-flex shrink-0 items-center gap-0.5 tabular-nums"
          />
        }
      >
        <Link2Icon aria-hidden className="size-3" />
        {dependencies.length}
      </TooltipTrigger>
      <TooltipContent className="flex-col items-start gap-0.5">
        <span className="text-background/70">Depends on</span>
        <Titles host={host} dependencies={dependencies} />
      </TooltipContent>
    </Tooltip>
  )
}

/** Mounted with the open tooltip, so no closed one reads a task. */
function Titles({ host, dependencies }: { host: Host; dependencies: readonly Dependency[] }) {
  const reads = useQueries({
    queries: dependencies.map(({ id, title }) => ({
      ...taskQueryOptions(host, id),
      enabled: title === undefined,
    })),
  })
  return dependencies.map(({ id, title }, index) => {
    const read = reads[index]
    const name = title ?? read?.data?.title
    if (name) return <span key={id}>{name}</span>
    if (read?.isError) return <span key={id}>{id}</span>
    return <Skeleton key={id} aria-label="Loading title" className="h-3 w-32" />
  })
}
