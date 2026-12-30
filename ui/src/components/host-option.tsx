/**
 * A host as a host select offers it: its icon, its name, the pressure
 * dot and the lines of its load. What `FormSelect`'s `renderOption` and a
 * plain select's item draw for the New task dialog and "Move to host".
 */

import type { HostDto } from "@/api"
import { HostDot } from "@/components/host-dot"
import { HostLoadLines, PressureDot } from "@/components/host-load"

export function HostOption({
  name,
  row,
  reason,
}: {
  name: string
  row: HostDto | undefined
  reason?: string | null
}) {
  return (
    <span className="flex min-w-0 items-start gap-2">
      <HostDot host={name} className="mt-1" decorative />
      <span className="flex min-w-0 flex-col">
        <span className="flex items-center gap-1.5">
          {name}
          {row ? <PressureDot load={row} /> : null}
        </span>
        {row ? <HostLoadLines load={row} /> : null}
        {reason ? (
          <span className="text-xs whitespace-normal text-muted-foreground">{reason}</span>
        ) : null}
      </span>
    </span>
  )
}
