/**
 * How a screen opens the daemon-logs drawer the shell mounts, with one host
 * picked. Its own module, so a screen's test does not import the shell for
 * it; with no shell around a screen, it does nothing.
 */

import { createContext } from "react"

import type { Host } from "@/api"

export const OpenHostLogsContext = createContext<(host: Host) => void>(() => {})
