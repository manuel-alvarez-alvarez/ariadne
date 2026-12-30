import type { ComponentProps } from "react"

import { cn } from "@/lib/format"

/** The title of a section inside a screen, a pane, a sheet or a dialog. */
export function SectionTitle({
  level: Heading = "h3",
  className,
  ...props
}: ComponentProps<"h3"> & {
  /** Set by the document outline, never by the wanted size. */
  level?: "h2" | "h3" | "h4"
}) {
  return (
    <Heading
      data-slot="section-title"
      className={cn("font-heading text-sm font-medium", className)}
      {...props}
    />
  )
}
