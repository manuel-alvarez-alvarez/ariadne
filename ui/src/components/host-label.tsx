import type { Host } from "@/api"
import { HostDot } from "@/components/host-dot"
import { cn } from "@/lib/format"

/** Where the host icon stands in for the name. The caller decides when it shows. */
export function HostLabel({
  host,
  className,
  title,
}: {
  host: Host
  className?: string
  title?: string
}) {
  return <HostDot host={host} title={title} className={className} />
}

/** Where the app needs the icon and the visible name together. */
export function HostName({
  host,
  className,
  title,
  wrap = false,
}: {
  host: Host
  className?: string
  title?: string
  wrap?: boolean
}) {
  return (
    <span className={cn("inline-flex min-w-0 items-center gap-1.5", className)} title={title}>
      <HostDot host={host} decorative />
      <span className={wrap ? "min-w-0 wrap-anywhere whitespace-normal" : "truncate"}>{host}</span>
    </span>
  )
}
