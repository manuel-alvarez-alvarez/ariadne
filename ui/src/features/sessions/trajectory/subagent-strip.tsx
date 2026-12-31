/**
 * The strip of links under the transcript (sessions-terminals-and-logs, "Strip of subagent links"):
 * `main` first, then
 * each subagent that runs now and each subagent of the newest turn, in the
 * order the daemon gave, each with its state icon and its title. Where no
 * subagent qualifies, the strip links the newest one, so a subagent stays in
 * reach. A session with no subagent shows no strip.
 *
 * A link opens its subagent as a tab of the transcript region. The open tab,
 * `main` included, is in brackets and reversed, and has `aria-current`. The
 * open subagent stays in the strip even when it no longer qualifies.
 */

import type { StepDto } from "@/api"
import { cn } from "@/lib/format"

import { useLanes } from "./lane-context"
import { StateIcon } from "./step-icons"
import type { TrajectoryState } from "./store"

type Subagent = TrajectoryState["subagents"][number]

/** A subagent with no state of its own runs while it has no end. */
function runs(subagent: Subagent): boolean {
  return subagent.state ? subagent.state === "running" : !subagent.ended_at
}

/** The subagents that run now. */
export function runningSubagents(state: TrajectoryState): Subagent[] {
  return state.subagents.filter(runs)
}

/**
 * The subagents the strip links: those that run now and those of the newest
 * turn, else the newest one.
 */
export function stripSubagents(state: TrajectoryState): Subagent[] {
  const newest = state.turns.at(-1)?.id
  const qualify = state.subagents.filter((one) => runs(one) || one.turn_id === newest)
  if (qualify.length > 0) return qualify
  const last = state.subagents.at(-1)
  return last ? [last] : []
}

const LINK =
  "flex min-w-0 shrink items-center gap-1 rounded px-1.5 py-0.5 hover:bg-muted aria-[current=true]:bg-foreground aria-[current=true]:text-background"

export function SubagentStrip({ subagents }: { subagents: Subagent[] }) {
  const lanes = useLanes()
  if (!lanes || (subagents.length === 0 && !lanes.lane)) return null
  const shown = lanes.lane
  const listed =
    shown && !subagents.some((one) => one.id === shown.id) ? [...subagents, shown] : subagents
  return (
    <nav
      aria-label="Subagents"
      className="flex min-w-0 shrink-0 items-center gap-1 overflow-hidden px-3 py-1 font-mono text-xs"
    >
      <button
        type="button"
        aria-current={!shown}
        className={cn(LINK, "shrink-0")}
        onClick={lanes.closeLane}
      >
        {shown ? "main" : "[main]"}
      </button>
      {listed.map((one) => {
        const current = shown?.id === one.id
        return (
          <button
            key={one.id}
            type="button"
            aria-label={`Open subagent ${one.title}`}
            aria-current={current}
            className={LINK}
            onClick={() => lanes.showLane({ ...one, type: "subagent" } satisfies StepDto)}
          >
            {current ? <span aria-hidden>[</span> : null}
            <StateIcon state={one.state ?? (runs(one) ? "running" : "completed")} />
            <span title={one.title} className="min-w-0 truncate">
              {one.title}
            </span>
            {current ? <span aria-hidden>]</span> : null}
          </button>
        )
      })}
    </nav>
  )
}
