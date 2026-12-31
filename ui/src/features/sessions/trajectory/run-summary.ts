/**
 * What a run did, in words, as the terminal console's run handle says it
 * (sessions-terminals-and-logs, "Content of a run handle"), and the segments of a turn that the
 * daemon sent with none.
 *
 * - `runSummary` names the verbs of the run from the kinds of its calls:
 *   `Explored 3 files · 1 search` for reads and searches alone, else the
 *   verbs in order, as `Read 2 files · edited 1 file · ran 2 commands`. A
 *   read counts its distinct paths.
 * - `runLabel` is the text of the handle: the summary where the console holds
 *   every step of the run, else the count of its calls (`4 tools`). A run
 *   with no call is `Thinking`, unless the console holds its steps and none
 *   is a thought: then it counts its steps (`1 step`).
 * - `segmentsOf` splits a turn's steps at each message and question, as the
 *   terminal console does for a lane (`draw.rs`, `segments`), so a turn that
 *   has no segments still shows its runs, messages and questions.
 */

import type { StepDto, TurnDto } from "@/api"

type Run = Extract<TurnDto["segments"][number], { type: "run" }>

function counted(count: number, one: string, many: string): string {
  return `${count} ${count === 1 ? one : many}`
}

/** The verbs of a run from the kinds of its calls; none where it has no call. */
function runSummary(steps: readonly StepDto[]): string | undefined {
  const read = new Set<string>()
  let searches = 0
  let edited = 0
  let deleted = 0
  let moved = 0
  let ran = 0
  let fetched = 0
  let other = 0
  let agents = 0
  for (const step of steps) {
    if (step.type === "subagent") agents += 1
    if (step.type !== "tool_call") continue
    switch (step.kind) {
      case "read":
        read.add(step.subject ?? step.id)
        break
      case "search":
        searches += 1
        break
      case "edit":
        edited += Math.max(1, step.diff_stat?.files ?? 1)
        break
      case "delete":
        deleted += 1
        break
      case "move":
        moved += 1
        break
      case "execute":
        ran += 1
        break
      case "fetch":
        fetched += 1
        break
      default:
        other += 1
    }
  }
  const explored = read.size > 0 && edited + deleted + moved + ran + fetched + other === 0
  const parts: string[] = []
  if (read.size > 0)
    parts.push(`${explored ? "explored" : "read"} ${counted(read.size, "file", "files")}`)
  if (searches > 0) parts.push(counted(searches, "search", "searches"))
  for (const [count, verb] of [
    [edited, "edited"],
    [deleted, "deleted"],
    [moved, "moved"],
  ] as const)
    if (count > 0) parts.push(`${verb} ${counted(count, "file", "files")}`)
  if (ran > 0) parts.push(`ran ${counted(ran, "command", "commands")}`)
  if (fetched > 0) parts.push(counted(fetched, "fetch", "fetches"))
  if (other > 0) parts.push(counted(other, "other tool", "other tools"))
  if (agents > 0) parts.push(counted(agents, "subagent", "subagents"))
  const said = parts.join(" · ")
  return said ? said.charAt(0).toUpperCase() + said.slice(1) : undefined
}

/**
 * The text of a run's handle. `steps` are the steps of the run where the
 * console holds every one of them, else undefined.
 */
export function runLabel(run: Run, steps: readonly StepDto[] | undefined): string {
  const tools = run.completed + run.failed + run.cancelled + run.interrupted + run.running
  const thought = steps === undefined || steps.some((step) => step.type === "thought")
  if (tools === 0) return thought ? "Thinking" : counted(run.steps, "step", "steps")
  const summary = steps ? runSummary(steps) : undefined
  return summary ?? counted(tools, "tool", "tools")
}

/** The added and removed lines of the edits of a run. */
export function runDiff(steps: readonly StepDto[]): { added: number; removed: number } {
  let added = 0
  let removed = 0
  for (const step of steps) {
    if (step.type !== "tool_call" || step.kind !== "edit" || !step.diff_stat) continue
    added += step.diff_stat.added
    removed += step.diff_stat.removed
  }
  return { added, removed }
}

/** The start of a step, as the turn's order has it. */
function startOf(step: StepDto): string {
  return "started_at" in step && step.started_at ? step.started_at : step.created_at
}

/** Split the steps of a turn at each message and question, in their order. */
export function segmentsOf(steps: readonly StepDto[], running: boolean): TurnDto["segments"] {
  const result: TurnDto["segments"] = []
  let run: Run | undefined
  for (const step of steps) {
    if (step.type === "message" || step.type === "question") {
      if (run) {
        run.before = step.id
        result.push(run)
        run = undefined
      }
      result.push({ type: step.type, id: step.id })
      continue
    }
    run ??= {
      type: "run",
      id: step.id,
      before: null,
      steps: 0,
      messages: 0,
      questions: 0,
      completed: 0,
      failed: 0,
      cancelled: 0,
      interrupted: 0,
      running: 0,
      started_at: startOf(step),
      ended_at: null,
    }
    run.steps += 1
    run.ended_at = startOf(step)
    if (step.type === "tool_call") {
      if (step.status === "completed") run.completed += 1
      else if (step.status === "failed") run.failed += 1
      else if (step.status === "cancelled") run.cancelled += 1
      else if (step.status === "interrupted") run.interrupted += 1
      else run.running += 1
      run.ended_at = step.ended_at ?? null
    }
  }
  if (run) {
    if (running) run.ended_at = null
    result.push(run)
  }
  return result
}
