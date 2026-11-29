/**
 * The strip of subagent links above the composer: each subagent that runs
 * now and each subagent of the newest turn, with its state icon and its
 * title. A link opens the subagent in the transcript. While the transcript
 * shows a subagent, a `main` link comes first and closes it. An older
 * subagent is reached from its row in the transcript.
 */

import type { StepDto } from "@/api"
import { cn } from "@/lib/format"

import { useFullView } from "./full-view-context"
import { StateIcon } from "./step-icons"
import type { TrajectoryState } from "./store"

type Subagent = TrajectoryState["subagents"][number]

/** A subagent with no state of its own runs while it has no end. */
function runs(subagent: Subagent): boolean {
  return subagent.state ? subagent.state === "running" : !subagent.ended_at
}

/** The subagents that run now, and those of the newest turn, in the order the daemon gave. */
export function stripSubagents(state: TrajectoryState): Subagent[] {
  const newest = state.turns.at(-1)?.id
  return state.subagents.filter((one) => runs(one) || one.turn_id === newest)
}

const LINK =
  "flex min-w-0 max-w-[16rem] items-center gap-1 rounded-md border px-1.5 py-0.5 text-xs hover:bg-muted aria-[current=true]:bg-muted"

export function SubagentStrip({ subagents }: { subagents: Subagent[] }) {
  const view = useFullView()
  if (!view || (subagents.length === 0 && !view.lane)) return null
  const shown = view.lane
  const listed =
    shown && !subagents.some((one) => one.id === shown.id) ? [...subagents, shown] : subagents
  return (
    <nav aria-label="Subagents" className="flex flex-wrap items-center gap-1.5">
      {shown ? (
        <button type="button" className={cn(LINK, "shrink-0")} onClick={view.closeLane}>
          main
        </button>
      ) : null}
      {listed.map((one) => {
        const current = shown?.id === one.id
        return (
          <button
            key={one.id}
            type="button"
            aria-label={`Open subagent ${one.title}`}
            aria-current={current}
            className={LINK}
            onClick={() => view.showLane?.({ ...one, type: "subagent" } satisfies StepDto)}
          >
            <StateIcon state={one.state ?? (runs(one) ? "running" : "completed")} />
            <span title={one.title} className="min-w-0 truncate">
              {one.title}
            </span>
          </button>
        )
      })}
    </nav>
  )
}
