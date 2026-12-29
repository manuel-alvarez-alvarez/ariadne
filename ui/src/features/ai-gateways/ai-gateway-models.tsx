/**
 * The models one gateway lists now, as a table with the decision models and
 * the coding models marked. A chat model has a control that selects it for
 * coding. A row opens the model in a side panel (`ai-gateway-model-panel.tsx`).
 * A gateway that does not answer shows the daemon's own reason.
 */

import { useQuery } from "@tanstack/react-query"
import { type ReactNode, useState } from "react"
import { toast } from "sonner"

import type { AiGatewayModelDto } from "@/api"
import { Badge } from "@/components/ui/badge"
import { Button } from "@/components/ui/button"
import { Skeleton } from "@/components/ui/skeleton"
import {
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from "@/components/ui/table"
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

/** A chat model: one that an agent can code on. */
function isChatModel({ model_type }: AiGatewayModelDto): boolean {
  return model_type == null || model_type === "llm" || model_type === "vlm"
}

export function AiGatewayModels({ name }: { name: string }) {
  const {
    data: models,
    error,
    isFetching,
  } = useQuery({
    ...aiGatewayModelsQueryOptions(name),
    // No event follows the gateway's own list, so each opening reads it again,
    // and a gateway that does not answer says so without retries.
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

  if (error && !isFetching) {
    return (
      <p role="alert" className="text-sm text-destructive">
        {error.message}
      </p>
    )
  }
  if (!models) return <Skeleton aria-label={`Loading models of ${name}`} className="h-6 w-full" />
  if (models.length === 0) {
    return <p className="text-sm text-muted-foreground">This gateway lists no models.</p>
  }
  const open = models.find((model) => model.id === openId)

  function toggleCoding(selected: string[], id: string) {
    const next = selected.includes(id) ? selected.filter((one) => one !== id) : [...selected, id]
    // The daemon refuses the whole list for one id that is not a chat model it
    // lists, so a stored id that the gateway dropped or retyped is left out.
    const chat = new Set(models?.filter(isChatModel).map((model) => model.id))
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
      <Table aria-label={`Models of ${name}`}>
        <TableHeader>
          <TableRow>
            <TableHead>Model</TableHead>
            <TableHead>Type</TableHead>
            <TableHead className="text-right">Context</TableHead>
            <TableHead>Owner</TableHead>
            <TableHead>
              <span className="sr-only">Actions</span>
            </TableHead>
          </TableRow>
        </TableHeader>
        <TableBody>
          {models.map((model) => {
            const isDefault = selection.data?.gateway === name && selection.data.model === model.id
            return (
              <ModelRow
                key={model.id}
                model={model}
                isDefault={isDefault}
                isCoding={coding?.includes(model.id) ?? false}
                onOpen={() => setOpenId(model.id)}
              >
                {isChatModel(model) && coding ? (
                  <Button
                    size="xs"
                    variant="ghost"
                    disabled={setCoding.isPending}
                    onClick={(event) => {
                      event.stopPropagation()
                      toggleCoding(coding, model.id)
                    }}
                  >
                    {coding.includes(model.id) ? "Remove from coding" : "Use for coding"}
                  </Button>
                ) : null}
                {model.decision && selection.isPending ? (
                  <Skeleton
                    aria-label="Loading default decision model"
                    className="ml-auto h-6 w-24"
                  />
                ) : null}
                {(model.decision || isDefault) && selection.data ? (
                  <Button
                    size="xs"
                    variant="ghost"
                    disabled={update.isPending}
                    onClick={(event) => {
                      event.stopPropagation()
                      update.mutate(
                        isDefault
                          ? { gateway: null, model: null }
                          : { gateway: name, model: model.id },
                        { onError: (error) => toast.error(describeError(error)) },
                      )
                    }}
                  >
                    {isDefault ? "Clear default" : "Set as default"}
                  </Button>
                ) : null}
              </ModelRow>
            )
          })}
        </TableBody>
      </Table>
      {open ? (
        <AiGatewayModelPanel
          gateway={name}
          model={open}
          coding={coding?.includes(open.id) ?? false}
          onClose={() => setOpenId(null)}
        />
      ) : null}
    </>
  )
}

function ModelRow({
  model,
  isDefault,
  isCoding,
  onOpen,
  children,
}: {
  model: AiGatewayModelDto
  isDefault: boolean
  isCoding: boolean
  onOpen: () => void
  children: ReactNode
}) {
  const { context, owner } = readModelDetails(model)
  return (
    // Anywhere on the row opens the panel. The button is the keyboard's way
    // in, and its click reaches the row. The panel gives the focus back to what
    // had it, so a click on another cell focuses the button first.
    <TableRow
      className="cursor-pointer"
      onClick={(event) => {
        event.currentTarget.querySelector("button")?.focus()
        onOpen()
      }}
    >
      <TableCell className="whitespace-normal">
        <button
          type="button"
          aria-haspopup="dialog"
          className="cursor-pointer rounded-xs text-left font-mono break-all underline-offset-3 outline-none hover:underline focus-visible:ring-3 focus-visible:ring-ring/50"
        >
          {model.id}
        </button>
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
      <TableCell className="text-right">{children}</TableCell>
    </TableRow>
  )
}
