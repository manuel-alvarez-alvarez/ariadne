import { useQuery } from "@tanstack/react-query"
import { ChevronRightIcon, FlagIcon } from "lucide-react"
import { type ReactNode, useEffect, useState } from "react"
import type {
  ParsedWorkflowDto,
  WorkflowEntryDto,
  WorkflowIncludeDto,
  WorkflowMemberDto,
  WorkflowStepDto,
} from "@/api"
import { SectionTitle } from "@/components/section-title"
import { Badge } from "@/components/ui/badge"
import { Collapsible, CollapsibleContent, CollapsibleTrigger } from "@/components/ui/collapsible"
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip"
import { describeError } from "@/lib/format"

import { workflowsQueryOptions } from "./queries"
import type { WorkflowParseResult } from "./use-workflow-parse"

function StepBadge({ kind, value }: { kind: "rank" | "session" | "gate"; value: string }) {
  const meaning =
    kind === "rank"
      ? "A model capability this step may be staffed on."
      : kind === "session"
        ? "The earlier step whose session this step runs in."
        : "What must be true before the next step starts."
  const label =
    kind === "gate" ? `Gate: ${value}` : kind === "session" ? `Session: ${value}` : value
  return (
    <Tooltip>
      <TooltipTrigger render={<Badge variant="outline" />}>{label}</TooltipTrigger>
      <TooltipContent>{meaning}</TooltipContent>
    </Tooltip>
  )
}

const CARD = "min-w-48 flex-1 rounded-lg border bg-card p-3 shadow-sm"

/** The title, the id, the description, the skills and the ranks of a step or a member. */
function WorkFacts({
  work,
  children,
}: {
  work: WorkflowStepDto | WorkflowMemberDto
  children?: ReactNode
}) {
  return (
    <>
      <div className="flex flex-wrap items-baseline gap-2">
        <SectionTitle>{work.title}</SectionTitle>
        <span className="font-mono text-muted-foreground text-xs">{work.id}</span>
      </div>
      <p className="mt-2 max-w-prose whitespace-pre-line text-muted-foreground text-sm">
        {work.description}
      </p>
      <div className="mt-3 flex flex-wrap items-center gap-1.5">
        {work.skills.map((skill) => (
          <Badge key={skill} variant="secondary">
            {skill}
          </Badge>
        ))}
        {work.ranks.map((rank) => (
          <StepBadge key={rank} kind="rank" value={rank} />
        ))}
        {children}
      </div>
    </>
  )
}

function StepCard({ step }: { step: WorkflowStepDto }) {
  return (
    <article className={CARD}>
      <WorkFacts work={step}>
        {step.session ? <StepBadge kind="session" value={step.session} /> : null}
      </WorkFacts>
      {step.subflow ? (
        <section aria-label={`Subflow of ${step.title}`} className="mt-3 border-t pt-3">
          <SectionTitle level="h4" className="mb-2">
            Each subtask runs
          </SectionTitle>
          <ol className="flex flex-col">
            <Rail entries={step.subflow} />
          </ol>
        </section>
      ) : null}
      {step.members ? (
        <ul aria-label={`Members of ${step.title}`} className="mt-3 flex flex-wrap gap-3">
          {step.members.map((member) => (
            <li key={member.id} className={CARD}>
              <WorkFacts work={member} />
            </li>
          ))}
        </ul>
      ) : null}
    </article>
  )
}

/** One card for the steps of another workflow, which opens to them. */
function IncludeCard({ include }: { include: WorkflowIncludeDto }) {
  const workflow = useQuery(workflowsQueryOptions("local")).data?.find(
    ({ name }) => name === include.workflow,
  )
  return (
    <Collapsible className={CARD}>
      <CollapsibleTrigger className="group flex w-full items-center gap-2 text-left">
        <ChevronRightIcon className="size-4 flex-none transition-transform group-data-[panel-open]:rotate-90" />
        <span className="font-medium font-mono text-sm">{include.workflow}</span>
      </CollapsibleTrigger>
      {workflow?.description ? (
        <p className="mt-2 max-w-prose text-muted-foreground text-sm">{workflow.description}</p>
      ) : null}
      <CollapsibleContent>
        <ol className="mt-3 flex flex-col border-t pt-3">
          <Rail entries={workflow?.steps ?? []} />
        </ol>
      </CollapsibleContent>
    </Collapsible>
  )
}

function StepMarker({ index }: { index: number }) {
  return (
    <span className="flex size-7 flex-none items-center justify-center rounded-full border bg-background font-medium text-xs">
      {index + 1}
    </span>
  )
}

function Connector({ gates }: { gates: WorkflowStepDto["gates"] }) {
  return (
    <div className="flex min-h-8 gap-3">
      <div className="flex w-7 flex-none flex-col items-center">
        <span className="w-px flex-1 bg-border" aria-hidden />
      </div>
      <div className="flex flex-1 flex-wrap items-center gap-1.5">
        {gates.map((gate) => (
          // The document spells `request-merged` with a hyphen.
          <StepBadge key={gate} kind="gate" value={gate.replace("_", "-")} />
        ))}
      </div>
    </div>
  )
}

/** The entries of one list of steps, each numbered on a vertical rail. */
function Rail({ entries }: { entries: WorkflowEntryDto[] }) {
  return entries.map((entry, index) => {
    const include = entry.form === "include"
    return (
      <li key={include ? `include ${entry.workflow}` : entry.id}>
        <div className="flex gap-3">
          <div className="flex w-7 flex-none flex-col items-center">
            <StepMarker index={index} />
            <span className="w-px flex-1 bg-border" aria-hidden />
          </div>
          {include ? <IncludeCard include={entry} /> : <StepCard step={entry} />}
        </div>
        <Connector gates={include ? [] : entry.gates} />
      </li>
    )
  })
}

export function WorkflowPreview({ parsed }: { parsed: WorkflowParseResult }) {
  const [lastGood, setLastGood] = useState<ParsedWorkflowDto | null>(null)
  useEffect(() => {
    if (parsed.data) setLastGood(parsed.data)
  }, [parsed.data])
  const refusal = parsed.isError ? describeError(parsed.error) : null
  const line = parsed.errorLine
  const shown = parsed.data ?? lastGood
  const steps = shown?.steps ?? []
  return (
    <section aria-label="Workflow preview" className="flex min-h-0 flex-1 flex-col gap-3">
      <header>
        <SectionTitle level="h2">Preview</SectionTitle>
        <p className="text-muted-foreground text-sm">Steps as the daemon reads this draft.</p>
      </header>
      {refusal ? (
        <p role="alert" className="text-destructive text-sm">
          {line ? `Line ${line}: ` : ""}
          {refusal}
        </p>
      ) : null}
      {shown?.description ? (
        <p className={refusal ? "max-w-prose text-sm opacity-50" : "max-w-prose text-sm"}>
          {shown.description}
        </p>
      ) : null}
      <ol className={refusal ? "flex flex-col opacity-50" : "flex flex-col"}>
        <Rail entries={steps} />
        {steps.length > 0 ? (
          <li className="flex items-center gap-3">
            <span
              className="flex size-7 flex-none items-center justify-center rounded-full border bg-muted text-muted-foreground"
              aria-hidden
            >
              <FlagIcon className="size-3.5" />
            </span>
            <span className="text-muted-foreground text-sm">End of task</span>
          </li>
        ) : null}
      </ol>
    </section>
  )
}
