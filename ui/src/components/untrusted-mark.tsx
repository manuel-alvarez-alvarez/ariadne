import type { ReactNode } from "react"

import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip"
import { cn } from "@/lib/format"

/**
 * Untrusted text: a highlight and a tooltip on hover and keyboard focus (desktop-app,
 * "Highlight of untrusted prose").
 */
export function UntrustedMark({ children, block }: { children: ReactNode; block?: boolean }) {
  return (
    <Tooltip>
      <TooltipTrigger
        render={
          <mark
            className={cn("rounded bg-status-warn-soft text-inherit", block && "block")}
            // biome-ignore lint/a11y/noNoninteractiveTabindex: The tooltip must be available on keyboard focus.
            tabIndex={0}
            title="Untrusted content"
          />
        }
      >
        {children}
      </TooltipTrigger>
      <TooltipContent>Untrusted content</TooltipContent>
    </Tooltip>
  )
}
