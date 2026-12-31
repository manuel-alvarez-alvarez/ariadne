/**
 * The models one gateway lists now, as a table with a pill for the type of
 * each model and for what Ariadne uses it for. The menu of a model changes
 * that use. A row opens the model in a side panel (`ai-gateway-model-panel.tsx`).
 * A narrow window folds the table, as it folds the Forge tables
 * (`forge-table.tsx`). A gateway that does not answer shows the daemon's own
 * reason.
 */

import { useQuery } from "@tanstack/react-query"
import { useRef, useState } from "react"
import { toast } from "sonner"

import type { AiGatewayModelDto } from "@/api"
import { DataTable, OpenTableRow, TableEmpty } from "@/components/data-table"
import { FactPill } from "@/components/fact-pill"
import { RowMenu, RowMenuItem } from "@/components/row-menu"
import { Skeleton } from "@/components/ui/skeleton"
import { TableCell } from "@/components/ui/table"
import { LINE, PillWord } from "@/features/forge/forge-table"
import { cn, describeError, formatTokens } from "@/lib/format"
import { codingMark, defaultMark, isChatModel, typeMark } from "./ai-gateway-marks"
import { readModelDetails } from "./ai-gateway-model-details"
import { AiGatewayModelPanel } from "./ai-gateway-model-panel"
import {
  aiGatewaysQueryOptions,
  decisionModelQueryOptions,
  useAiGatewayModels,
  useSetCodingModels,
  useUpdateDecisionModel,
} from "./queries"

const COLUMNS = [
  { header: "Model", className: "min-w-40" },
  { header: "Type" },
  { header: "Context", alignRight: true },
  { header: "Owner", className: "min-w-28" },
  { header: "Ariadne use" },
  {},
]

export function AiGatewayModels({ name }: { name: string }) {
  const query = useAiGatewayModels(name)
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
      <DataTable
        fold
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
              defaultPending={selection.isPending}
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
  defaultPending,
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
  /** The default selection has not loaded yet. */
  defaultPending: boolean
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
      <TableCell className={cn(LINE, "font-mono break-all whitespace-normal")}>
        {model.id}
      </TableCell>
      {/* A raw type can be long: the pill cuts it, and its hint holds it whole.
          The limit is on the content, because a cell takes its width from it.
          The least width keeps WebKit from cutting a pill to its icon. */}
      <TableCell className={cn(LINE, "min-w-0 @min-[60rem]/table:min-w-28")}>
        <span className="flex min-w-0 items-center gap-1.5 text-xs @min-[60rem]/table:max-w-36">
          <PillWord folded>Type</PillWord>
          {/* The row is the tab stop: its panel says each fact in words. */}
          <FactPill
            fact="Type"
            mark={typeMark(model)}
            explanation={
              isChatModel(model) && model.model_type ? (
                <span>Gateway type: {model.model_type}</span>
              ) : undefined
            }
            hintTabIndex={-1}
          />
        </span>
      </TableCell>
      <TableCell
        className={cn(LINE, "text-muted-foreground tabular-nums @min-[60rem]/table:text-right")}
      >
        <PillWord folded className="mr-1.5 text-xs">
          Context
        </PillWord>
        {context === null ? "—" : formatTokens(context)}
      </TableCell>
      <TableCell
        className={cn(
          LINE,
          "whitespace-normal text-muted-foreground [overflow-wrap:anywhere] @min-[60rem]/table:min-w-28",
        )}
      >
        <PillWord folded className="mr-1.5 text-xs">
          Owner
        </PillWord>
        {owner ?? "—"}
      </TableCell>
      {/* The folded cell shares its line with the menu, which the keyboard meets last. */}
      <TableCell className="whitespace-normal @max-[60rem]/table:col-span-2 @min-[60rem]/table:min-w-36">
        <span className="flex items-start gap-1.5 text-xs">
          <PillWord folded className="leading-5">
            Ariadne
          </PillWord>
          {/* One pill for each selection that the menu offers. */}
          <span className="flex min-w-0 flex-wrap items-center gap-1">
            {onCoding ? (
              <FactPill fact="Ariadne use" mark={codingMark(isCoding)} hintTabIndex={-1} />
            ) : null}
            {onDefault ? (
              <FactPill fact="Ariadne use" mark={defaultMark(isDefault)} hintTabIndex={-1} />
            ) : null}
            {model.decision && defaultPending ? (
              <Skeleton aria-label={`Loading the default of ${model.id}`} className="h-5 w-20" />
            ) : onCoding || onDefault ? null : (
              <span className="leading-5 text-muted-foreground">—</span>
            )}
          </span>
        </span>
      </TableCell>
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
