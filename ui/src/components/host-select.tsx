/**
 * The one select over hosts, for a dialog, a drawer or a filter. Its list
 * draws each host as `HostOption` and is as wide as those rows need, however
 * narrow the trigger is. The trigger is one line: the colour dot and the name.
 */

import { HostDot } from "@/components/host-dot"
import { HostOption, type HostOptionRow } from "@/components/host-option"
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select"
import { cn } from "@/lib/format"

export function HostSelect<H extends HostOptionRow>({
  hosts,
  value,
  onChange,
  first = [],
  isDisabled = (host) => Boolean(host.unreachable),
  id,
  ariaLabel,
  invalid,
  disabled,
  size,
  align = "start",
  className,
}: {
  hosts: readonly H[]
  value: string
  onChange: (value: string) => void
  /** The choices before the hosts that are no host, such as "Automatic". */
  first?: readonly { value: string; label: string }[]
  /** Whether a host is listed but cannot be picked: by default, one the app cannot reach. */
  isDisabled?: (host: H) => boolean
  id?: string
  ariaLabel?: string
  invalid?: boolean
  disabled?: boolean
  size?: "sm" | "default"
  align?: "start" | "end"
  className?: string
}) {
  return (
    <Select
      value={value}
      disabled={disabled}
      onValueChange={(next, { reason }) => {
        // Base UI puts the first value it had back when the list loses the
        // current one. Nobody picked that, so the value stays.
        const listed =
          first.some((one) => one.value === value) || hosts.some((host) => host.name === value)
        if (next === null || (reason === "none" && !listed)) return
        onChange(next)
      }}
      items={[
        ...first.map(({ value, label }) => ({
          value,
          label: <span className="truncate">{label}</span>,
        })),
        ...hosts.map(({ name }) => ({
          value: name,
          label: (
            <span className="flex min-w-0 items-center gap-1.5">
              <HostDot host={name} />
              <span className="truncate">{name}</span>
            </span>
          ),
        })),
      ]}
    >
      <SelectTrigger
        id={id}
        size={size}
        aria-label={ariaLabel}
        aria-invalid={invalid ? true : undefined}
        className={cn("w-full", className)}
      >
        <SelectValue />
      </SelectTrigger>
      <SelectContent
        alignItemWithTrigger={false}
        align={align}
        className="w-max max-w-[min(22rem,var(--available-width))] min-w-(--anchor-width)"
      >
        {first.map((one) => (
          <SelectItem key={one.value} value={one.value}>
            <span className="min-w-0 wrap-anywhere whitespace-normal">{one.label}</span>
          </SelectItem>
        ))}
        {hosts.map((host) => (
          <SelectItem key={host.name} value={host.name} disabled={isDisabled(host)}>
            <HostOption name={host.name} load={host} reason={host.unreachable} />
          </SelectItem>
        ))}
      </SelectContent>
    </Select>
  )
}
