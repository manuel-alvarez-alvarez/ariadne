/**
 * A host as every dialog and popover offers it (desktop-app, "Summary line of a host in a list"):
 * its
 * icon, its name, the pressure dot, the "Held" badge, the lines of its
 * load and the reason it cannot be reached. No line is cut: each one wraps to
 * the width of the list. `HostSelect` draws it, and so does the host column of
 * the model picker.
 */

import type { HostView } from "@/api"
import { HostDot } from "@/components/host-dot"
import { HostLoadLines, HostLoadMarks } from "@/components/host-load"
import type { HostLoad } from "@/lib/host-load"

/** What a list of hosts reads of each one; a host with only a name shows only that. */
export type HostOptionRow = HostLoad & Pick<HostView, "name"> & Partial<HostView>

export function HostOption({
  name,
  load,
  reason,
}: {
  name: string
  load?: HostLoad
  /** Why the app cannot reach the host. */
  reason?: string | null
}) {
  return (
    <span className="flex min-w-0 flex-1 items-start gap-2 whitespace-normal">
      <HostDot host={name} className="mt-1" decorative />
      <span className="flex min-w-0 flex-1 flex-col gap-0.5">
        <span className="flex min-w-0 flex-wrap items-center gap-x-1.5 gap-y-0.5">
          <span data-slot="option-label" className="min-w-0 wrap-anywhere">
            {name}
          </span>
          {load ? <HostLoadMarks load={load} /> : null}
        </span>
        {load ? <HostLoadLines load={load} /> : null}
        {reason ? (
          <span className="text-xs leading-snug wrap-anywhere text-muted-foreground">
            Not reachable: {reason}
          </span>
        ) : null}
      </span>
    </span>
  )
}
