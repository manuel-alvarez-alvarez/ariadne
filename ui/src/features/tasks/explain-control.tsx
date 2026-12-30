/**
 * The one control of a change's explanation in the toolbar of the worktree
 * browser (044). It reads "Explain" while there is none, says that one runs,
 * and moves over the steps of one that is done. Its popover lists the steps,
 * or picks the model of the next explanation.
 */

import { useQuery } from "@tanstack/react-query"
import {
  ChevronDownIcon,
  ChevronUpIcon,
  HistoryIcon,
  LightbulbIcon,
  LoaderCircleIcon,
} from "lucide-react"
import { useState } from "react"
import { Link } from "react-router-dom"

import type { ExplanationDto, Host, StartExplanationRequest } from "@/api"
import { ErrorState } from "@/components/error-state"
import { Button } from "@/components/ui/button"
import { ButtonGroup } from "@/components/ui/button-group"
import { Popover, PopoverContent, PopoverTrigger } from "@/components/ui/popover"
import { PinPicker } from "@/features/models/pin-picker"
import { modelsQueryOptions } from "@/features/models/queries"
import { cn, plural, shortSha } from "@/lib/format"
import { usePanelSessionTo } from "@/routes/paths"
import { useSettingsStore } from "@/stores/settings"

/** What the popover of the control shows; `null` while it is closed. */
export type ExplainPane = "steps" | "picker" | null

export function ExplainControl({
  host,
  explanation,
  head,
  current,
  onGo,
  pane,
  onPane,
  asked,
  onStart,
  starting,
  error,
}: {
  /** The host of the panel, whose models are offered. */
  host: Host
  explanation: ExplanationDto | null | undefined
  /** The head of the change the browser shows. */
  head: string
  /** The step the reader is on; `-1` before the first. */
  current: number
  onGo: (index: number) => void
  pane: ExplainPane
  onPane: (pane: ExplainPane) => void
  /** The start that the daemon has not taken: the picker opens on its pick. */
  asked: StartExplanationRequest | null
  onStart: (body: StartExplanationRequest) => void
  starting: boolean
  /** Why the last start was refused. */
  error: Error | null
}) {
  if (explanation?.status === "running") return <Running sessionId={explanation.session_id} />

  const done =
    explanation?.status === "done" && explanation.steps.length > 0 ? explanation : undefined
  // A failed one of an earlier head is as old as a done one.
  const outdated = explanation != null && explanation.head_sha !== head
  const variant = done && !outdated ? "default" : "outline"
  const count = done?.steps.length ?? 0

  return (
    <Popover
      open={pane === "picker" || (pane === "steps" && done !== undefined)}
      onOpenChange={(open) => onPane(open ? (done ? "steps" : "picker") : null)}
    >
      <ButtonGroup aria-label={done ? "Steps" : "Explanation control"}>
        <PopoverTrigger
          render={
            <Button variant={variant} size="sm" className={cn(outdated && "border-dashed")} />
          }
        >
          {outdated ? <HistoryIcon role="img" aria-label="Outdated" /> : <LightbulbIcon />}
          {done ? (
            <span className="whitespace-nowrap">
              {current < 0 ? plural(count, "step") : `Step ${current + 1} of ${count}`}
            </span>
          ) : (
            "Explain"
          )}
        </PopoverTrigger>
        {done ? (
          <>
            <Button
              variant={variant}
              size="icon-sm"
              aria-label="Previous step"
              disabled={current <= 0}
              onClick={() => onGo(current - 1)}
            >
              <ChevronUpIcon />
            </Button>
            <Button
              variant={variant}
              size="icon-sm"
              aria-label="Next step"
              disabled={current >= count - 1}
              onClick={() => onGo(current + 1)}
            >
              <ChevronDownIcon />
            </Button>
          </>
        ) : null}
      </ButtonGroup>
      <PopoverContent
        align="end"
        aria-label={pane === "steps" ? "Steps of the explanation" : "Explain the change"}
        className="w-[min(24rem,calc(100vw-1rem))]"
      >
        {pane === "steps" && done ? (
          <StepList
            explanation={done}
            current={current}
            onPick={(index) => {
              onPane(null)
              onGo(index)
            }}
            onOther={() => onPane("picker")}
          />
        ) : pane === "picker" ? (
          <ModelForm
            host={host}
            asked={asked}
            onStart={onStart}
            starting={starting}
            error={error}
          />
        ) : null}
      </PopoverContent>
    </Popover>
  )
}

function Running({ sessionId }: { sessionId: string }) {
  const to = usePanelSessionTo(sessionId)
  return (
    // biome-ignore lint/a11y/useSemanticElements: a fieldset is a form's
    <div
      role="group"
      aria-label="Explanation control"
      className="flex h-7 items-center gap-2 rounded-md border px-2 text-[0.8rem] whitespace-nowrap"
    >
      <span role="status" className="flex items-center gap-1.5 text-muted-foreground">
        <LoaderCircleIcon className="size-3.5 animate-spin" />
        Explaining…
      </span>
      <Link to={to} replace aria-label="Explainer session" className="underline underline-offset-3">
        Session
      </Link>
    </div>
  )
}

/** What the explanation ran on, and its steps to go to. */
function StepList({
  explanation,
  current,
  onPick,
  onOther,
}: {
  explanation: ExplanationDto
  current: number
  onPick: (index: number) => void
  onOther: () => void
}) {
  const { model, effort, head_sha, steps } = explanation
  return (
    <>
      <dl className="flex flex-wrap gap-x-3 gap-y-1 text-xs">
        <Fact name="Model" value={model || "not recorded"} />
        <Fact name="Effort" value={effort || "auto"} />
        <Fact name="Head" value={shortSha(head_sha)} />
      </dl>
      <ol aria-label="Steps" className="-mx-1 max-h-72 overflow-y-auto">
        {steps.map((step, index) => (
          // biome-ignore lint/suspicious/noArrayIndexKey: the steps of one explanation never move
          <li key={index}>
            <button
              type="button"
              aria-current={index === current ? "step" : undefined}
              onClick={() => onPick(index)}
              className="flex w-full items-start gap-2 rounded px-1 py-1 text-left hover:bg-muted focus-visible:outline-2 aria-[current=step]:bg-muted aria-[current=step]:font-medium"
            >
              <span className="w-5 shrink-0 text-right font-mono text-xs leading-5 text-muted-foreground">
                {index + 1}
              </span>
              <span className="min-w-0 flex-1">
                <span className="block break-words">{step.title}</span>
                {step.anchors[0] ? (
                  <span className="block truncate font-mono text-xs font-normal text-muted-foreground">
                    {step.anchors[0].path}
                  </span>
                ) : null}
              </span>
            </button>
          </li>
        ))}
      </ol>
      <Button variant="outline" size="sm" onClick={onOther}>
        Explain with another model
      </Button>
    </>
  )
}

function Fact({ name, value }: { name: string; value: string }) {
  return (
    <div className="flex min-w-0 gap-1">
      <dt className="text-muted-foreground">{name}</dt>
      <dd className="min-w-0 font-mono break-all">{value}</dd>
    </div>
  )
}

/** The model and the effort of the next explanation, on `asked`, else on what the last start ran on. */
function ModelForm({
  host,
  asked,
  onStart,
  starting,
  error,
}: {
  host: Host
  asked: StartExplanationRequest | null
  onStart: (body: StartExplanationRequest) => void
  starting: boolean
  error: Error | null
}) {
  const [pin, setPin] = useState(() => {
    if (asked) return { host, model: asked.model, effort: asked.effort ?? "" }
    const { explainModel, explainEffort } = useSettingsStore.getState()
    return { host, model: explainModel, effort: explainEffort }
  })
  const models = useQuery(modelsQueryOptions(host))
  const model = pin.model.trim()
  const effort = pin.effort.trim()
  return (
    <>
      <PinPicker
        host={host}
        model={pin.model}
        effort={pin.effort}
        onChange={setPin}
        models={models.data}
        label="Model to explain with"
      />
      {models.error ? (
        <ErrorState
          title="Could not load the models"
          error={models.error}
          onRetry={() => void models.refetch()}
        />
      ) : null}
      {error ? (
        <ErrorState
          title="Could not explain the change"
          error={error}
          description={error.message}
        />
      ) : null}
      <Button
        size="sm"
        pending={starting}
        disabled={model === ""}
        onClick={() => onStart({ model, ...(effort ? { effort } : {}) })}
      >
        Start explanation
      </Button>
    </>
  )
}
