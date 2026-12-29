/**
 * The models one gateway lists now, as a table with the decision models
 * marked. A row opens the model in a side panel (`ai-gateway-model-panel.tsx`).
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
  decisionModelQueryOptions,
  useUpdateDecisionModel,
} from "./queries"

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
                onOpen={() => setOpenId(model.id)}
              >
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
        <AiGatewayModelPanel gateway={name} model={open} onClose={() => setOpenId(null)} />
      ) : null}
    </>
  )
}

function ModelRow({
  model,
  isDefault,
  onOpen,
  children,
}: {
  model: AiGatewayModelDto
  isDefault: boolean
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
