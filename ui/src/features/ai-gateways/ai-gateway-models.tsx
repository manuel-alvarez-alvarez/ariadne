/**
 * The models one gateway lists now, as a table with the decision models and
 * the coding models marked. The menu of a chat model selects it for
 * coding. A row opens the model in a side panel (`ai-gateway-model-panel.tsx`).
 * A gateway that does not answer shows the daemon's own reason.
 */

import { useQuery } from "@tanstack/react-query"
import { useRef, useState } from "react"
import { toast } from "sonner"

import type { AiGatewayModelDto } from "@/api"
import { DataTable, OpenTableRow, TableEmpty } from "@/components/data-table"
import { RowMenu, RowMenuItem } from "@/components/row-menu"
import { Badge } from "@/components/ui/badge"
import { TableCell } from "@/components/ui/table"
import { describeError, formatTokens } from "@/lib/format"
import { readModelDetails } from "./ai-gateway-model-details"
import { AiGatewayModelPanel } from "./ai-gateway-model-panel"
import {
  aiGatewayModelsQueryOptions,
  aiGatewaysQueryOptions,
  decisionModelQueryOptions,
  useSetCodingModels,
  useUpdateDecisionModel,
} from "./queries"

const COLUMNS = [
  { header: "Model", className: "min-w-40" },
  { header: "Type" },
  { header: "Context", alignRight: true },
  { header: "Owner", className: "min-w-28" },
  {},
]

/** A chat model: one that an agent can code on. */
function isChatModel({ model_type }: AiGatewayModelDto): boolean {
  return model_type == null || model_type === "llm" || model_type === "vlm"
}

export function AiGatewayModels({ name }: { name: string }) {
  const query = useQuery({
    ...aiGatewayModelsQueryOptions(name),
    // No event follows the gateway's own list, so each opening reads it again.
    staleTime: 0,
    retry: false,
  })
  const selection = useQuery(decisionModelQueryOptions())
  const update = useUpdateDecisionModel()
  // The selection is on the gateway's own row, which `ai_gateway_updated` reads again.
  const coding = useQuery(aiGatewaysQueryOptions()).data?.find(
    (gateway) => gateway.name === name,
  )?.coding_models
  const setCoding = useSetCodingModels(name)
  const [openId, setOpenId] = useState<string | null>(null)
  const [codingId, setCodingId] = useState<string | null>(null)

  const opener = useRef<HTMLElement>(null)
  const open = query.data?.find((model) => model.id === openId)

  function toggleCoding(selected: string[], id: string) {
    const next = selected.includes(id) ? selected.filter((one) => one !== id) : [...selected, id]
    // The daemon refuses the whole list for one id that is not a chat model it
    // lists, so a stored id that the gateway dropped or retyped is left out.
    const chat = new Set(query.data?.filter(isChatModel).map((model) => model.id))
    setCodingId(id)
    setCoding.mutate(
      next.filter((one) => chat.has(one)),
      { onError: (error) => toast.error(describeError(error)) },
    )
  }

  return (
    <>
      {selection.error ? (
        <p role="alert" className="text-sm text-destructive">
          Could not load the default decision model: {describeError(selection.error)}
        </p>
      ) : null}
      <DataTable
        pinnedEnd
        label={`Models of ${name}`}
        query={query}
        columns={COLUMNS}
        errorTitle={`Could not load models of ${name}`}
        empty={<TableEmpty title="This gateway lists no models." />}
        rowKey={(model) => model.id}
        renderRow={(model) => {
          const isDefault = selection.data?.gateway === name && selection.data.model === model.id
          return (
            <ModelRow
              model={model}
              isDefault={isDefault}
              isCoding={coding?.includes(model.id) ?? false}
              codingBusy={setCoding.isPending && codingId === model.id}
              codingUpdating={setCoding.isPending}
              onCoding={
                isChatModel(model) && coding ? () => toggleCoding(coding, model.id) : undefined
              }
              busy={
                update.isPending &&
                (update.variables?.model === model.id ||
                  (isDefault && update.variables?.model === null))
              }
              onOpen={(element) => {
                opener.current = element
                setOpenId(model.id)
              }}
              onDefault={
                (model.decision || isDefault) && selection.data
                  ? () =>
                      update.mutate(
                        isDefault
                          ? { gateway: null, model: null }
                          : { gateway: name, model: model.id },
                        { onError: (error) => toast.error(describeError(error)) },
                      )
                  : undefined
              }
              updating={update.isPending}
            />
          )
        }}
      />
      {open ? (
        <AiGatewayModelPanel
          gateway={name}
          model={open}
          coding={coding?.includes(open.id) ?? false}
          onClose={() => setOpenId(null)}
          finalFocus={opener}
        />
      ) : null}
    </>
  )
}

function ModelRow({
  model,
  isDefault,
  isCoding,
  codingBusy,
  codingUpdating,
  busy,
  updating,
  onOpen,
  onDefault,
  onCoding,
}: {
  model: AiGatewayModelDto
  isDefault: boolean
  isCoding: boolean
  /** The coding change in progress is this row's. */
  codingBusy: boolean
  codingUpdating: boolean
  busy: boolean
  updating: boolean
  onOpen: (element: HTMLElement | null) => void
  onDefault?: () => void
  /** Absent for a model that no agent can code on. */
  onCoding?: () => void
}) {
  const { context, owner } = readModelDetails(model)
  const trigger = useRef<HTMLButtonElement>(null)
  return (
    <OpenTableRow onOpen={onOpen} aria-label={model.id}>
      <TableCell className="font-mono break-all whitespace-normal">
        {model.id}
        {isDefault ? (
          <Badge className="ml-2" variant="secondary">
            default
          </Badge>
        ) : null}
        {isCoding ? (
          <Badge className="ml-2" variant="secondary">
            coding
          </Badge>
        ) : null}
      </TableCell>
      <TableCell className="text-muted-foreground">
        {model.decision ? <Badge variant="secondary">decision</Badge> : (model.model_type ?? "—")}
      </TableCell>
      <TableCell className="text-right text-muted-foreground tabular-nums">
        {context === null ? "—" : formatTokens(context)}
      </TableCell>
      <TableCell className="text-muted-foreground">{owner ?? "—"}</TableCell>
      <TableCell className="text-right">
        <RowMenu name={model.id} triggerRef={trigger} busy={busy || codingBusy}>
          <RowMenuItem label="Open" onClick={() => onOpen(trigger.current)} />
          {onDefault ? (
            <RowMenuItem
              label={isDefault ? "Clear default" : "Set as default"}
              pending={busy}
              disabledReason={updating ? "A default change is in progress." : undefined}
              onClick={onDefault}
            />
          ) : null}
          {onCoding ? (
            <RowMenuItem
              label={isCoding ? "Remove from coding" : "Use for coding"}
              pending={codingBusy}
              disabledReason={codingUpdating ? "A coding change is in progress." : undefined}
              onClick={onCoding}
            />
          ) : null}
        </RowMenu>
      </TableCell>
    </OpenTableRow>
  )
}
