/**
 * The AI permission model's settings: the gateway and model that answer, the
 * switch, the thresholds, and whether the model can answer now — one card,
 * because there is one row behind it (`GET /v1/permissions/ai`) and nothing
 * here is a list. With no gateway and no model of its own, the default
 * decision model answers.
 *
 * Every control sends its own change the moment it is made: there is no Save
 * button, and the row the daemon answers with is what the card is drawn from —
 * the same pattern the agents screen's flag editor and rank picker use. A
 * refusal is toasted with the daemon's own message and the control is left as
 * it was, since the cached row was never touched.
 */

import { useQuery } from "@tanstack/react-query"
import { FlaskConicalIcon } from "lucide-react"
import { useState } from "react"
import { toast } from "sonner"
import {
  type AiPermissionsStatusDto,
  type Host,
  LOCAL_HOST,
  type TestAiPermissionResponse,
  type UpdateAiPermissionsRequest,
} from "@/api"
import { CopyableId } from "@/components/copyable-id"
import { Fact, FactList } from "@/components/fact-list"
import { HeaderActions } from "@/components/header-actions"
import { HostLabel } from "@/components/host-label"
import { SectionTitle } from "@/components/section-title"
import { StatusBadge } from "@/components/status-badge"
import { Button } from "@/components/ui/button"
import { Field, FieldDescription, FieldLabel } from "@/components/ui/field"
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select"
import { Skeleton } from "@/components/ui/skeleton"
import { Switch } from "@/components/ui/switch"
import { aiGatewayModelsQueryOptions, aiGatewaysQueryOptions } from "@/features/ai-gateways/queries"
import { describeError } from "@/lib/format"

import { AiTestPanel } from "./ai-test-panel"
import { useUpdateAiPermissions } from "./queries"
import { ThresholdRange } from "./threshold-range"

const STATE_LABELS: Record<AiPermissionsStatusDto["state"], string> = {
  disabled: "Disabled",
  ready: "Ready",
  unavailable: "Unavailable",
}

/** The status ramp step each state takes, from the same tokens as the task board. */
const STATE_TONE: Record<AiPermissionsStatusDto["state"], string> = {
  disabled: "bg-muted text-muted-foreground",
  ready: "bg-status-done-soft text-status-done-fg",
  unavailable: "bg-status-danger-soft text-status-danger-fg",
}

/**
 * The model to ask: the daemon's `in_use`, else the own selection. A host
 * that predates the default decision model sends no `in_use`.
 */
function modelInUse(status: AiPermissionsStatusDto) {
  return {
    gateway: status.in_use?.gateway ?? status.gateway,
    model: status.in_use?.model ?? status.model,
    isDefault: status.in_use?.source === "default",
  }
}

/** What the state means for a request, with the daemon's reason where it has one. */
function stateLine(status: AiPermissionsStatusDto): string {
  switch (status.state) {
    case "disabled":
      return "The model is off."
    case "ready": {
      const { gateway, model, isDefault } = modelInUse(status)
      const name = `${model} on ${gateway}`
      return isDefault
        ? `${name}, the default decision model, answers permission requests.`
        : `${name} answers permission requests.`
    }
    case "unavailable":
      return `Requests go to the console: ${status.unavailable_reason}.`
  }
}

function inUseLine(status: AiPermissionsStatusDto): string {
  const { gateway, model, isDefault } = modelInUse(status)
  if (!gateway || !model) return "No model is in use."
  const line = `In use: ${model} on ${gateway}`
  return isDefault ? `${line}, the default decision model.` : `${line}.`
}

function SectionHeading({ children }: { children: string }) {
  return <SectionTitle className="border-b pb-2">{children}</SectionTitle>
}

/**
 * One host's AI model. The settings are synced from `local`, so only `local`'s
 * card writes them; another host's card shows what that host holds, and
 * whether the model answers from there.
 */
export function AiCard({
  status,
  host = LOCAL_HOST,
}: {
  status: AiPermissionsStatusDto
  host?: Host
}) {
  const used = modelInUse(status)

  return (
    <div className="flex flex-col gap-4 rounded-xl border bg-card p-4">
      {host === LOCAL_HOST ? (
        <AiSettings status={status} />
      ) : (
        <>
          <header className="flex items-center gap-2">
            <CardTitle status={status}>
              AI on <HostLabel host={host} />
            </CardTitle>
          </header>
          <StateLine status={status} />
          {used.gateway || used.model ? (
            <FactList>
              {used.gateway ? (
                <Fact label="Gateway" text={used.gateway}>
                  {used.gateway}
                </Fact>
              ) : null}
              {used.model ? (
                <Fact label="Model" wide>
                  <span className="flex min-w-0 items-start gap-1">
                    <CopyableId value={used.model} label="model id" wrap />
                    {used.isDefault ? <span>(default)</span> : null}
                  </span>
                </Fact>
              ) : null}
            </FactList>
          ) : null}
        </>
      )}
    </div>
  )
}

function CardTitle({
  status,
  children,
}: {
  status: AiPermissionsStatusDto
  children: React.ReactNode
}) {
  return (
    <>
      <SectionTitle level="h2">{children}</SectionTitle>
      <StatusBadge label={STATE_LABELS[status.state]} tone={STATE_TONE[status.state]} />
    </>
  )
}

function StateLine({ status }: { status: AiPermissionsStatusDto }) {
  return (
    <p data-slot="ai-state" className="text-sm break-words text-muted-foreground">
      {stateLine(status)}
    </p>
  )
}

function AiSettings({ status }: { status: AiPermissionsStatusDto }) {
  const update = useUpdateAiPermissions()

  // Held here, not in the test panel, because the range control needs the
  // danger too: this is what draws its marker, so a dragged or typed
  // threshold recolours the same score rather than losing it.
  const [testResult, setTestResult] = useState<TestAiPermissionResponse | null>(null)
  const [testOpen, setTestOpen] = useState(false)

  function send(body: UpdateAiPermissionsRequest, failureTitle: string) {
    update.mutate(body, {
      onError: (error) => toast.error(failureTitle, { description: describeError(error) }),
    })
  }

  return (
    <>
      <header className="flex flex-wrap items-center justify-between gap-3">
        <div className="flex items-center gap-2">
          <CardTitle status={status}>AI</CardTitle>
        </div>

        <div className="flex items-center gap-3">
          <Switch
            aria-label="Enable the AI permission model"
            checked={status.enabled}
            disabled={update.isPending}
            onCheckedChange={(checked) =>
              send(
                { enabled: checked },
                checked ? "Could not turn the model on" : "Could not turn the model off",
              )
            }
          />
          <HeaderActions
            menuLabel="More AI actions"
            actions={[
              {
                label: "Test a request",
                icon: <FlaskConicalIcon />,
                primary: true,
                onSelect: () => setTestOpen(true),
              },
            ]}
          />
        </div>
        <AiTestPanel
          open={testOpen}
          onOpenChange={setTestOpen}
          status={status}
          result={testResult}
          onResult={setTestResult}
        />
      </header>
      <StateLine status={status} />

      <div className="flex flex-col gap-2">
        <SectionHeading>Model</SectionHeading>
        <div className="grid gap-3 sm:grid-cols-2">
          <GatewaySelect
            gateway={status.gateway ?? null}
            disabled={update.isPending}
            // A model belongs to its gateway, so another gateway clears it.
            onPick={(gateway) =>
              send({ gateway, model: null }, "Could not change the model's gateway")
            }
          />
          <ModelSelect
            gateway={status.gateway ?? null}
            model={status.model ?? null}
            disabled={update.isPending}
            onPick={(model) => send({ model }, "Could not change the model")}
          />
        </div>
        <div className="flex flex-wrap items-center justify-between gap-3">
          <p className="text-sm break-words text-muted-foreground">{inUseLine(status)}</p>
          <Button
            variant="outline"
            size="sm"
            disabled={update.isPending || (status.gateway === null && status.model === null)}
            onClick={() => send({ gateway: null, model: null }, "Could not use the default")}
          >
            Use the default
          </Button>
        </div>
      </div>

      <div className="flex flex-col gap-2">
        <SectionHeading>Thresholds</SectionHeading>
        <ThresholdRange
          allowThreshold={status.allow_threshold}
          denyThreshold={status.deny_threshold}
          danger={testResult && !testResult.ai_error ? (testResult.danger ?? undefined) : undefined}
          mutate={update.mutate}
        />
      </div>
    </>
  )
}

function GatewaySelect({
  gateway,
  disabled,
  onPick,
}: {
  gateway: string | null
  disabled: boolean
  onPick: (gateway: string) => void
}) {
  const gateways = useQuery(aiGatewaysQueryOptions())
  const names = gateways.data?.map(({ name }) => name) ?? []

  return (
    <Field>
      <FieldLabel htmlFor="ai-gateway">Gateway</FieldLabel>
      {gateways.isPending ? (
        <Skeleton aria-label="Loading the AI gateways" className="h-9 w-full" />
      ) : (
        <PickOne
          id="ai-gateway"
          label="Gateway"
          placeholder="Select a gateway"
          value={gateway}
          options={names}
          disabled={disabled || names.length === 0}
          onPick={onPick}
        />
      )}
      {gateways.isError ? (
        <FieldDescription>
          Could not load the gateways: {describeError(gateways.error)}
        </FieldDescription>
      ) : gateways.isSuccess && names.length === 0 ? (
        <FieldDescription>No AI gateway is registered.</FieldDescription>
      ) : null}
    </Field>
  )
}

function ModelSelect({
  gateway,
  model,
  disabled,
  onPick,
}: {
  gateway: string | null
  model: string | null
  disabled: boolean
  onPick: (model: string) => void
}) {
  const models = useQuery({
    ...aiGatewayModelsQueryOptions(gateway ?? ""),
    enabled: gateway !== null,
  })
  const ids = models.data?.filter(({ decision }) => decision).map(({ id }) => id) ?? []

  return (
    <Field>
      <FieldLabel htmlFor="ai-model">Model</FieldLabel>
      {gateway !== null && models.isPending ? (
        <Skeleton aria-label="Loading the decision models" className="h-9 w-full" />
      ) : (
        <PickOne
          id="ai-model"
          label="Model"
          placeholder={gateway === null ? "Select a gateway first" : "Select a model"}
          value={model}
          options={ids}
          disabled={disabled || ids.length === 0}
          onPick={onPick}
        />
      )}
      {models.isError ? (
        <FieldDescription>
          Could not load the models of {gateway}: {describeError(models.error)}
        </FieldDescription>
      ) : models.isSuccess && ids.length === 0 ? (
        <FieldDescription>{gateway} lists no decision model.</FieldDescription>
      ) : null}
    </Field>
  )
}

/** A select over plain names. A value that is not an option any more still shows. */
function PickOne({
  id,
  label,
  placeholder,
  value,
  options,
  disabled,
  onPick,
}: {
  id: string
  label: string
  placeholder: string
  value: string | null
  options: string[]
  disabled: boolean
  onPick: (value: string) => void
}) {
  return (
    <Select
      value={value}
      disabled={disabled}
      onValueChange={(next) => {
        if (next !== null && next !== value) onPick(next)
      }}
    >
      <SelectTrigger id={id} aria-label={label} className="w-full">
        <SelectValue placeholder={placeholder} />
      </SelectTrigger>
      <SelectContent alignItemWithTrigger={false}>
        {options.map((option) => (
          <SelectItem key={option} value={option}>
            {option}
          </SelectItem>
        ))}
      </SelectContent>
    </Select>
  )
}
