/**
 * The note of a screen `local` owns.
 *
 * The skills, workflows, permissions, agents and repositories screens write
 * `local`, and the daemon pushes what it holds to each host (037). The note
 * says so while a named host is listed. How far that push got is the host
 * picker's drop down to say, and no screen's.
 */

import { LOCAL_HOST, useHosts } from "@/api"
import { Skeleton } from "@/components/ui/skeleton"

export function LocalNote() {
  const { hosts, isPending } = useHosts()
  if (isPending) return <Skeleton aria-label="Loading local note" className="h-4 w-full" />
  if (hosts.every((host) => host.name === LOCAL_HOST)) return null
  return (
    <p className="text-xs text-muted-foreground" data-testid="local-note">
      This screen shows and writes the settings of <span className="font-mono">local</span>,
      whichever host the picker has selected. Ariadne pushes them to the other hosts.
    </p>
  )
}
