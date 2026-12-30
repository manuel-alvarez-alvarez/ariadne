import { LaptopIcon, ServerIcon } from "lucide-react"
import { LOCAL_HOST } from "@/api"
import { LucideIcon } from "@/components/lucide-icon"
import { useHostAppearance } from "@/hooks/use-host-appearance"
import { cn } from "@/lib/format"
import { HOST_HUE_CLASSES } from "@/lib/host-colors"

/** The host icon, with an accessible name when it stands alone. */
export function HostDot({
  host,
  className,
  title = host,
  decorative = false,
}: {
  host: string
  className?: string
  title?: string
  decorative?: boolean
}) {
  const { hue, icon } = useHostAppearance(host)
  return (
    <span
      role="img"
      aria-label={decorative ? undefined : host}
      aria-hidden={decorative || undefined}
      title={title}
      data-slot="host-icon"
      data-host-color={hue}
      className={cn(
        "inline-flex size-4 shrink-0 align-[-0.2em]",
        hue === null ? "animate-pulse text-muted-foreground" : HOST_HUE_CLASSES[hue].icon,
        className,
      )}
    >
      <LucideIcon
        className="size-full"
        name={icon}
        fallback={host === LOCAL_HOST ? LaptopIcon : ServerIcon}
      />
    </span>
  )
}
