import type { StepDto, TurnDto } from "@/api"

type Run = Extract<TurnDto["segments"][number], { type: "run" }>

/**
 * Merge lists that each hold steps in the daemon's order. A step already held
 * is replaced by the later list's version, the newer one. A step not held goes
 * after the step before it in its own list, else before the next step it
 * shares with the result, else at the end. No id is compared: the order of the
 * lists is the order of the daemon.
 */
export function mergeInOrder(...lists: readonly (readonly StepDto[])[]): StepDto[] {
  const result: StepDto[] = []
  for (const list of lists) {
    // No step shared with the result yet: what waits goes after it, never before.
    let anchor: number | undefined
    let waiting: StepDto[] = []
    for (const step of list) {
      const at = result.findIndex((one) => one.id === step.id)
      if (at === -1) {
        waiting.push(step)
        continue
      }
      result[at] = step
      if (waiting.length > 0) {
        result.splice(at, 0, ...waiting)
        waiting = []
        anchor = result.findIndex((one) => one.id === step.id)
      } else anchor = at
    }
    if (waiting.length > 0)
      result.splice(anchor === undefined ? result.length : anchor + 1, 0, ...waiting)
  }
  return result
}

/**
 * The steps of a run in a list of the daemon's order: from its first step up
 * to the step its `before` cursor names, or to the end of the list.
 */
export function runSteps(ordered: readonly StepDto[], run: Pick<Run, "id" | "before">): StepDto[] {
  const from = ordered.findIndex((step) => step.id === run.id)
  if (from === -1) return []
  const to = run.before ? ordered.findIndex((step) => step.id === run.before) : -1
  return ordered.slice(from, to > from ? to : undefined)
}
