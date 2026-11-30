/**
 * What a row of the transcript asks of the console around it: the tabs of the
 * transcript region, where a subagent opens as a tab of its own (008, rule
 * 53).
 */

import { createContext, useContext } from "react"

import type { StepDto } from "@/api"

type SubagentStep = Extract<StepDto, { type: "subagent" }>

export interface Lanes {
  /** The subagent whose tab shows, where one does. */
  lane?: SubagentStep
  /** Open the tab of a subagent in the transcript region. */
  showLane: (step: SubagentStep) => void
  /** Show the main transcript again. */
  closeLane: () => void
}

export const LaneContext = createContext<Lanes | null>(null)

export function useLanes(): Lanes | null {
  return useContext(LaneContext)
}
