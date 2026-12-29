/**
 * The models one gateway lists now, as a table with the decision models
 * marked. A row opens the model in a side panel (`ai-gateway-model-panel.tsx`).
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
  decisionModelQueryOptions,
  useUpdateDecisionModel,
} from "./queries"

const COLUMNS = [
  { header: "Model", className: "min-w-40" },
  { header: "Type" },
  { header: "Context", alignRight: true },
  { header: "Owner", className: "min-w-28" },
  {},
]

export function AiGatewayModels({ name }: { name: string }) {
  const query = useQuery({
    ...aiGatewayModelsQueryOptions(name),
    // No event follows the gateway's own list, so each opening reads it again.
    staleTime: 0,
    retry: false,
  })
  const selection = useQuery(decisionModelQueryOptions())
  const update = useUpdateDecisionModel()
  const [openId, setOpenId] = useState<string | null>(null)

  const opener = useRef<HTMLElement>(null)
  const open = query.data?.find((model) => model.id === openId)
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
  busy,
  updating,
  onOpen,
  onDefault,
}: {
  model: AiGatewayModelDto
  isDefault: boolean
  busy: boolean
  updating: boolean
  onOpen: (element: HTMLElement | null) => void
  onDefault?: () => void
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
      </TableCell>
      <TableCell className="text-muted-foreground">
        {model.decision ? <Badge variant="secondary">decision</Badge> : (model.model_type ?? "—")}
      </TableCell>
      <TableCell className="text-right text-muted-foreground tabular-nums">
        {context === null ? "—" : formatTokens(context)}
      </TableCell>
      <TableCell className="text-muted-foreground">{owner ?? "—"}</TableCell>
      <TableCell className="text-right">
        <RowMenu name={model.id} triggerRef={trigger} busy={busy}>
          <RowMenuItem label="Open" onClick={() => onOpen(trigger.current)} />
          {onDefault ? (
            <RowMenuItem
              label={isDefault ? "Clear default" : "Set as default"}
              pending={busy}
              disabledReason={updating ? "A default change is in progress." : undefined}
              onClick={onDefault}
            />
          ) : null}
        </RowMenu>
      </TableCell>
    </OpenTableRow>
  )
}
