import type { ComponentProps, ReactNode } from "react"

import { Button } from "@/components/ui/button"
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip"
import { cn } from "@/lib/format"

/**
 * A labelled action of the screen header. A narrow header draws the icon
 * alone, at the size of an icon button, and the tooltip still names it.
 */
export function HeaderButton({
  icon,
  label,
  className,
  ...props
}: Omit<ComponentProps<typeof Button>, "aria-label" | "children" | "size"> & {
  icon: ReactNode
  label: string
}) {
  return (
    <Tooltip>
      <TooltipTrigger
        render={
          <Button
            className={cn("@max-[72rem]/header:w-8 @max-[72rem]/header:px-0", className)}
            {...props}
          />
        }
      >
        {icon}
        <span className="@max-[72rem]/header:sr-only">{label}</span>
      </TooltipTrigger>
      <TooltipContent>{label}</TooltipContent>
    </Tooltip>
  )
}
