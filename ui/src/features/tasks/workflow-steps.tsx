/**
 * Where a stepped task is in its goal's workflow, and who is running each
 * column, as one track: a node per column in order, and under each node the
 * column's title, its agent's skills, the model it runs on and a link to its
 * live session. Nothing opens and nothing is picked — every column says what
 * it is at once, and the section is a few lines tall however many columns
 * the workflow has. The column's description is left to the workflow's own
 * document.
 *
 * A node is its state: a filled check for a column the task has been through,
 * a pulsing dot for the one it is in, a hollow ring for one still ahead — and
 * the track between two nodes is drawn in the completion colour up to the
 * current one. The state is also a label read to assistive technology, so
 * the colour never stands alone.
 *
 * A task still pending is in no column yet, so nothing is current; a
 * finished task has been through every one.
 *
 * A parallel step is one node that holds a row for each member: its title, its
 * state, its agent and its session, and the report of one that failed.
 *
 * The node of a fan-out step also counts its subtasks: `2/5 subtasks`, those
 * that are finished or cancelled of all of them, and the failed ones where
 * there is one.
 */

import { CheckIcon } from "lucide-react"

import type { TaskDto, WorkflowStepDto } from "@/api"
import { Markdown } from "@/components/markdown"
import { AgentSummary } from "@/features/models/agent-summary"
import { cn } from "@/lib/format"
import { APPROVAL_META, needsApproval, waitsForYou } from "./approval"
import {
  type MemberState,
  memberState,
  type StepState,
  stepAgent,
  stepState,
  stepTitle,
} from "./steps"
import { subtaskCount } from "./subtasks"
import { SessionLink } from "./task-sessions"

const STATE_META: Record<
  StepState,
  {
    label: string
    /** The node on the track. */
    node: string
    /** The track leaving the node, towards the next one. */
    track: string
  }
> = {
  done: {
    label: "Done",
    node: "border-status-done bg-status-done text-background",
    track: "bg-status-done",
  },
  current: {
    label: "Current",
    node: "border-status-active bg-status-active-soft",
    track: "bg-border",
  },
  ahead: {
    label: "Pending",
    node: "border-border bg-background",
    track: "bg-border",
  },
}

/** The current node while the task waits there for the user. */
const WAITING = {
  label: APPROVAL_META.label.toLowerCase(),
  node: "border-status-warn bg-status-warn-soft",
  track: "bg-border",
}

/** The state of a member, in words. A failed one says so in the danger colour. */
const MEMBER_META: Record<MemberState, { label: string; text: string }> = {
  done: { label: "Done", text: "text-status-done" },
  current: { label: "Current", text: "text-status-active" },
  ahead: { label: "Pending", text: "text-muted-foreground" },
  failed: { label: "Failed", text: "text-status-danger" },
}

export function WorkflowSteps({ task, steps }: { task: TaskDto; steps: WorkflowStepDto[] }) {
  const current = steps.findIndex((step) => step.id === task.step)
  return (
    <ol aria-label="Workflow steps" className="flex items-start text-xs">
      {steps.map((step, index) => {
        const state = stepState(task, index, current)
        const waiting = state === "current" && waitsForYou(task)
        const meta = waiting ? WAITING : STATE_META[state]
        const agent = stepAgent(task, step)
        return (
          <li
            key={step.id}
            aria-current={state === "current" ? "step" : undefined}
            data-step-state={state}
            className="flex min-w-0 flex-1 flex-col items-center gap-1 text-center"
          >
            <span className="flex w-full items-center">
              <span
                className={cn(
                  "h-px flex-1",
                  index === 0 ? "invisible" : STATE_META[stepState(task, index - 1, current)].track,
                )}
                aria-hidden
              />
              <span
                className={cn(
                  "flex size-5 shrink-0 items-center justify-center rounded-full border-2",
                  meta.node,
                )}
                aria-hidden
              >
                {state === "done" ? (
                  <CheckIcon className="size-3" strokeWidth={3} />
                ) : state === "current" ? (
                  <span
                    className={cn(
                      "size-2 rounded-full",
                      waiting ? "bg-status-warn" : "animate-pulse bg-status-active",
                    )}
                  />
                ) : null}
              </span>
              <span
                className={cn("h-px flex-1", index === steps.length - 1 ? "invisible" : meta.track)}
                aria-hidden
              />
            </span>
            <span
              className={cn(
                "max-w-full truncate px-2",
                state === "current" ? "font-medium" : "text-muted-foreground",
              )}
            >
              {step.title}
            </span>
            <span className={waiting ? APPROVAL_META.text : "sr-only"}>{meta.label}</span>
            {needsApproval(step) && !waiting ? (
              <span className="text-muted-foreground">Gate: approved</span>
            ) : null}
            {step.subflow ? (
              <span className="text-muted-foreground">{subtasksOf(task, step.id)}</span>
            ) : null}
            {step.members ? (
              <ul
                aria-label={`Members of ${step.title}`}
                className="flex w-full min-w-0 flex-col gap-2 px-2"
              >
                {step.members.map((member) => (
                  <MemberRow
                    key={member.id}
                    task={task}
                    member={member}
                    state={memberState(task, member.id, state)}
                  />
                ))}
              </ul>
            ) : (
              <StepAgentSummary
                agent={agent}
                shares={step.session ? stepTitle(steps, step.session) : undefined}
              />
            )}
          </li>
        )
      })}
    </ol>
  )
}

/** Who works a step or a member: the skills, the model and the session of its agent. */
function StepAgentSummary({
  agent,
  shares,
}: {
  agent: TaskDto["agents"][number] | undefined
  /** The title of the step whose agent works this one too. */
  shares?: string
}) {
  if (!agent) return <span className="text-muted-foreground italic">none staffed</span>
  return (
    <span className="flex w-full min-w-0 flex-col items-center gap-0.5 px-2">
      {shares ? <span className="text-muted-foreground">shares {shares}</span> : null}
      <AgentSummary
        skills={agent.skills}
        model={agent.model}
        effort={agent.effort}
        className="max-w-full items-center"
      />
      {agent.session_id ? (
        <span className="whitespace-nowrap">
          <SessionLink sessionId={agent.session_id} />
        </span>
      ) : null}
    </span>
  )
}

/** One member of a parallel step, with its report where it failed. */
function MemberRow({
  task,
  member,
  state,
}: {
  task: TaskDto
  member: Pick<WorkflowStepDto, "id" | "title">
  state: MemberState
}) {
  const meta = MEMBER_META[state]
  const report =
    state === "failed" ? task.members.find(({ id }) => id === member.id)?.report : undefined
  return (
    <li
      aria-current={state === "current" ? "step" : undefined}
      data-member-state={state}
      className="flex min-w-0 flex-col items-center gap-0.5 rounded-md border px-1 py-1.5"
    >
      <span className="flex max-w-full min-w-0 items-center gap-1.5">
        <span
          className={cn(
            "min-w-0 truncate",
            state === "current" ? "font-medium" : "text-muted-foreground",
          )}
          title={member.title}
        >
          {member.title}
        </span>
        <span className={cn("shrink-0", meta.text)}>{meta.label}</span>
      </span>
      <StepAgentSummary agent={stepAgent(task, { id: member.id, session: null })} />
      {report ? (
        <div className="max-h-48 min-h-0 w-full overflow-y-auto px-1 text-left">
          <Markdown>{report}</Markdown>
        </div>
      ) : null}
    </li>
  )
}

/** What the node of a fan-out step says of its subtasks: `2/5 subtasks · 1 failed`. */
function subtasksOf(task: Pick<TaskDto, "subtasks">, step: string): string {
  const { done = 0, all = 0, failed = 0 } = subtaskCount(task, step) ?? {}
  return `${done}/${all} subtasks${failed > 0 ? ` · ${failed} failed` : ""}`
}
