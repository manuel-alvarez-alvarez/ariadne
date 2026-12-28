/**
 * The AI Gateways screen (042, rule 23): every gateway of `local`, with its
 * name, base URL and whether it has a key. `ai_gateway_updated` and
 * `ai_gateway_deleted` keep the table current.
 *
 * "Add gateway" and each row's Edit open `ai-gateway-form-dialog.tsx`; Remove
 * asks first (`remove-ai-gateway-dialog.tsx`). A row opens onto the models its
 * gateway lists now (`ai-gateway-models.tsx`). No key ever reaches the app.
 */

import { useQuery } from "@tanstack/react-query"
import { ChevronDownIcon, ChevronRightIcon, PencilIcon, PlusIcon, Trash2Icon } from "lucide-react"
import { useState } from "react"

import type { AiGatewayDto } from "@/api"
import { IconButton } from "@/components/icon-button"
import { LocalNote } from "@/components/local-note"
import { PageHeader } from "@/components/page-header"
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
import { describeError } from "@/lib/format"
import { AiGatewayFormDialog } from "./ai-gateway-form-dialog"
import { AiGatewayModels } from "./ai-gateway-models"
import { aiGatewaysQueryOptions } from "./queries"
import { RemoveAiGatewayDialog } from "./remove-ai-gateway-dialog"

export function AiGatewaysPage() {
  const { data: gateways = [], error, isPending } = useQuery(aiGatewaysQueryOptions())
  const [formOpen, setFormOpen] = useState(false)
  const [editing, setEditing] = useState<AiGatewayDto | null>(null)
  const [removeOpen, setRemoveOpen] = useState(false)
  const [removing, setRemoving] = useState<string | null>(null)

  function openForm(gateway: AiGatewayDto | null) {
    setEditing(gateway)
    setFormOpen(true)
  }

  return (
    <div className="flex flex-col gap-4">
      <PageHeader
        title="AI Gateways"
        description="OpenAI-compatible APIs that Ariadne lists models from."
        actions={
          <Button onClick={() => openForm(null)}>
            <PlusIcon />
            Add gateway
          </Button>
        }
      />
      <LocalNote />
      {error ? (
        <p role="alert" className="text-sm text-destructive">
          Could not load the AI gateways: {describeError(error)}
        </p>
      ) : null}
      <Table>
        <TableHeader>
          <TableRow>
            <TableHead>Name</TableHead>
            <TableHead>Base URL</TableHead>
            <TableHead>API key</TableHead>
            <TableHead>
              <span className="sr-only">Actions</span>
            </TableHead>
          </TableRow>
        </TableHeader>
        <TableBody>
          {isPending
            ? [0, 1, 2].map((row) => (
                <TableRow key={row}>
                  <TableCell colSpan={4}>
                    <Skeleton aria-label="Loading AI gateways" className="h-10 w-full" />
                  </TableCell>
                </TableRow>
              ))
            : gateways.map((gateway) => (
                <GatewayRow
                  key={gateway.name}
                  gateway={gateway}
                  onEdit={() => openForm(gateway)}
                  onRemove={() => {
                    setRemoving(gateway.name)
                    setRemoveOpen(true)
                  }}
                />
              ))}
        </TableBody>
      </Table>
      <AiGatewayFormDialog open={formOpen} onOpenChange={setFormOpen} gateway={editing} />
      <RemoveAiGatewayDialog open={removeOpen} onOpenChange={setRemoveOpen} name={removing} />
    </div>
  )
}

/** One gateway, and under it its models while the row is open. */
function GatewayRow({
  gateway,
  onEdit,
  onRemove,
}: {
  gateway: AiGatewayDto
  onEdit: () => void
  onRemove: () => void
}) {
  const [expanded, setExpanded] = useState(false)
  return (
    <>
      <TableRow>
        <TableCell>{gateway.name}</TableCell>
        <TableCell className="font-mono break-all whitespace-normal">{gateway.base_url}</TableCell>
        <TableCell>{gateway.api_key_set ? "set" : "—"}</TableCell>
        <TableCell className="text-right">
          <IconButton
            variant="ghost"
            size="icon-xs"
            icon={expanded ? <ChevronDownIcon /> : <ChevronRightIcon />}
            label={`Models of ${gateway.name}`}
            tooltip="Models"
            aria-expanded={expanded}
            onClick={() => setExpanded(!expanded)}
          />
          <IconButton
            variant="ghost"
            size="icon-xs"
            icon={<PencilIcon />}
            label={`Edit ${gateway.name}`}
            tooltip="Edit"
            onClick={onEdit}
          />
          <IconButton
            variant="ghost"
            size="icon-xs"
            icon={<Trash2Icon />}
            label={`Remove ${gateway.name}`}
            tooltip="Remove"
            onClick={onRemove}
          />
        </TableCell>
      </TableRow>
      {expanded ? (
        <TableRow className="hover:bg-transparent">
          <TableCell colSpan={4} className="py-2 pr-2 pl-6 whitespace-normal">
            <AiGatewayModels name={gateway.name} />
          </TableCell>
        </TableRow>
      ) : null}
    </>
  )
}
