/**
 * A host as a host select offers it: its colour dot, its name, the pressure
 * dot and the lines of its load. What `FormSelect`'s `renderOption` and a
 * plain select's item draw for the New task dialog and "Move to host".
 */

import type { HostView } from "@/api"
import { HostDot } from "@/components/host-dot"
import { HostLoadLines, PressureDot } from "@/components/host-load"

export function HostOption({ name, row }: { name: string; row: HostView | undefined }) {
  return (
    <span className="flex min-w-0 items-start gap-2">
      <HostDot host={name} className="mt-1" />
      <span className="flex min-w-0 flex-col">
        <span className="flex items-center gap-1.5">
          {name}
          {row ? <PressureDot load={row} /> : null}
        </span>
        {row ? <HostLoadLines load={row} /> : null}
      </span>
    </span>
  )
}
