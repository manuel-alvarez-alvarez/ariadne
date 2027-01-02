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
  return sortPlaces(result)
}

/**
 * The steps of a run in a list of the daemon's order: from its first step up
 * to the step its `before` cursor names, or to the end of the list. A list that
 * is only the tail of a turn may lack the first step: the run then starts at
 * the head of the list, and only where its end is the list's end or a step the
 * list holds. Else the list holds no step of the run.
 */
export function runSteps(
  ordered: readonly StepDto[],
  run: Pick<Run, "id" | "before">,
  segments: TurnDto["segments"] = [],
): StepDto[] {
  const place = (id: string) => ordered.find((step) => step.id === id)?.place
  const at = segments.findIndex((segment) => segment.id === run.id)
  const previous = at > 0 ? segments[at - 1] : undefined
  const previousPlace = previous && previous.type !== "run" ? place(previous.id) : undefined
  const start =
    place(run.id) ??
    (previous && previous.type !== "run"
      ? previousPlace == null
        ? undefined
        : previousPlace + 1
      : at === 0
        ? 0
        : undefined)
  const end = run.before ? place(run.before) : undefined
  if (start != null && (!run.before || end != null) && ordered.every((step) => step.place != null))
    return sortPlaces(
      ordered.filter(
        (step) => step.place != null && step.place >= start && (end == null || step.place < end),
      ),
    )
  const from = ordered.findIndex((step) => step.id === run.id)
  const to = run.before ? ordered.findIndex((step) => step.id === run.before) : -1
  if (from === -1 && run.before && to === -1) return []
  const offset = Math.max(from, 0)
  return ordered.slice(offset, to >= offset && (from === -1 || to > from) ? to : undefined)
}

/**
 * The steps of a turn in the daemon's order: `base` holds the runs' steps, and
 * each shown message or question that it lacks goes before the next segment
 * that it holds, else at the end. The segments are the order of the turn.
 */
export function placeShown(
  base: readonly StepDto[],
  shown: readonly StepDto[],
  segments: TurnDto["segments"],
): StepDto[] {
  const result = [...base]
  const held = (id: string) => result.findIndex((step) => step.id === id)
  segments.forEach((segment, at) => {
    if (segment.type === "run" || held(segment.id) !== -1) return
    const step = shown.find((one) => one.id === segment.id)
    if (!step) return
    const next = segments.slice(at + 1).find((one) => held(one.id) !== -1)
    const to = next ? held(next.id) : -1
    result.splice(to === -1 ? result.length : to, 0, step)
  })
  return sortPlaces(result)
}

/** Notices, oldest first, with ties by step id. */
export function inTime<T extends StepDto>(notices: readonly T[]): T[] {
  return [...notices].sort(
    (a, b) =>
      Date.parse(a.created_at) - Date.parse(b.created_at) ||
      (a.id < b.id ? -1 : a.id > b.id ? 1 : 0),
  )
}

/**
 * The id of the run that a notice came in. The run that the notice opened is its
 * own. Else the places of `steps`, the steps the console holds, leave out each
 * run that starts after the notice or ends before it. Of the runs left, it is
 * the last that began no later than the notice, else the first: an old host
 * sends no place, and the console may not hold the step that ends a run. None
 * where the turn has no run.
 */
export function runOfNotice(
  notice: StepDto,
  segments: TurnDto["segments"],
  steps: readonly StepDto[],
): string | undefined {
  const runs = segments.filter((segment): segment is Run => segment.type === "run")
  if (runs.some((run) => run.id === notice.id)) return notice.id
  const placeOf = (id?: string | null) => steps.find((step) => step.id === id)?.place
  const place = notice.place
  const around =
    place == null
      ? runs
      : runs.filter((run) => {
          const start = placeOf(run.id) ?? placeOf(segments[segments.indexOf(run) - 1]?.id)
          const end = placeOf(run.before)
          return (start == null || start <= place) && (end == null || place < end)
        })
  const at = Date.parse(notice.created_at)
  const left = around.length > 0 ? around : runs
  return (left.findLast((run) => Date.parse(run.started_at) <= at) ?? left[0])?.id
}

/** Old hosts retain the order of their lists. */
function sortPlaces(steps: StepDto[]): StepDto[] {
  return steps.every((step) => step.place != null)
    ? steps.sort((a, b) => (a.place ?? 0) - (b.place ?? 0))
    : steps
}
