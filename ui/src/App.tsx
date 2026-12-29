/**
 * Provider stack, outermost first:
 *
 *   ThemeProvider        light/dark class on <html>
 *   QueryClientProvider  the cache every screen reads
 *   TooltipProvider      shared tooltip delay/portal
 *   EventStreamProvider  the single SSE connection feeding that cache
 *   RouterProvider       the shell and the routed screens
 */

import { QueryClientProvider } from "@tanstack/react-query"
import { useState } from "react"
import { RouterProvider } from "react-router-dom"
import { createQueryClient } from "@/api"
import { ReleaseUpdateNotifications } from "@/components/release-updates"
import { ThemeProvider } from "@/components/theme-provider"
import { Toaster } from "@/components/ui/sonner"
import { TooltipProvider } from "@/components/ui/tooltip"
import { EventStreamProvider } from "@/events/provider"
import { useIgnoreFileDrops } from "@/hooks/use-ignore-file-drops"
import { useOpenExternalLinks } from "@/hooks/use-open-external-links"
import { router } from "@/routes/router"
import { TelemetryProvider } from "@/telemetry/provider"

export default function App() {
  const [queryClient] = useState(createQueryClient)
  useOpenExternalLinks()
  useIgnoreFileDrops()

  return (
    <ThemeProvider>
      <TelemetryProvider>
        <QueryClientProvider client={queryClient}>
          <TooltipProvider>
            <EventStreamProvider>
              <RouterProvider router={router} />
              <ReleaseUpdateNotifications />
              <Toaster />
            </EventStreamProvider>
          </TooltipProvider>
        </QueryClientProvider>
      </TelemetryProvider>
    </ThemeProvider>
  )
}
