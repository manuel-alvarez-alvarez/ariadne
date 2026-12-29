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
import { PencilIcon, PlusIcon, Trash2Icon } from "lucide-react"
import { useRef, useState } from "react"

import type { AiGatewayDto } from "@/api"
import { DataTable, TableEmpty } from "@/components/data-table"
import { LocalNote } from "@/components/local-note"
import { PageHeader } from "@/components/page-header"
import { RowMenu, RowMenuItem } from "@/components/row-menu"
import { Button } from "@/components/ui/button"
import { TableCell, TableRow } from "@/components/ui/table"
import { AiGatewayFormDialog } from "./ai-gateway-form-dialog"
import { AiGatewayModels } from "./ai-gateway-models"
import { aiGatewaysQueryOptions } from "./queries"
import { RemoveAiGatewayDialog } from "./remove-ai-gateway-dialog"

const COLUMNS = [
  { header: "Name", className: "min-w-32" },
  { header: "Base URL", className: "min-w-56" },
  { header: "API key" },
  {},
]

export function AiGatewaysPage() {
  const query = useQuery(aiGatewaysQueryOptions())
  const dialogTrigger = useRef<HTMLButtonElement>(null)
  const [formOpen, setFormOpen] = useState(false)
  const [editing, setEditing] = useState<AiGatewayDto | null>(null)
  const [removeOpen, setRemoveOpen] = useState(false)
  const [removing, setRemoving] = useState<string | null>(null)

  function openForm(gateway: AiGatewayDto | null, trigger: HTMLButtonElement | null = null) {
    dialogTrigger.current = trigger
    setEditing(gateway)
    setFormOpen(true)
  }

  return (
    <div className="@container flex min-w-0 flex-col gap-4">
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
      <DataTable
        pinnedEnd
        label="AI Gateways"
        query={query}
        columns={COLUMNS}
        errorTitle="Could not load the AI gateways"
        empty={<TableEmpty title="No AI gateways" />}
        rowKey={(gateway) => gateway.name}
        renderRow={(gateway) => (
          <GatewayRow
            gateway={gateway}
            onEdit={(trigger) => openForm(gateway, trigger)}
            onRemove={(trigger) => {
              dialogTrigger.current = trigger
              setRemoving(gateway.name)
              setRemoveOpen(true)
            }}
          />
        )}
      />
      <AiGatewayFormDialog
        finalFocus={editing ? dialogTrigger : undefined}
        open={formOpen}
        onOpenChange={setFormOpen}
        gateway={editing}
      />
      <RemoveAiGatewayDialog
        finalFocus={dialogTrigger}
        open={removeOpen}
        onOpenChange={setRemoveOpen}
        name={removing}
      />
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
  onEdit: (trigger: HTMLButtonElement | null) => void
  onRemove: (trigger: HTMLButtonElement | null) => void
}) {
  const [expanded, setExpanded] = useState(false)
  const trigger = useRef<HTMLButtonElement>(null)
  return (
    <>
      <TableRow data-table-row>
        <TableCell>{gateway.name}</TableCell>
        <TableCell className="font-mono break-all whitespace-normal">{gateway.base_url}</TableCell>
        <TableCell>{gateway.api_key_set ? "set" : "—"}</TableCell>
        <TableCell className="text-right">
          <RowMenu name={gateway.name} triggerRef={trigger}>
            <RowMenuItem
              label={expanded ? "Hide models" : "Show models"}
              onClick={() => setExpanded(!expanded)}
            />
            <RowMenuItem
              label="Edit"
              icon={<PencilIcon />}
              onClick={() => onEdit(trigger.current)}
            />
            <RowMenuItem
              label="Remove"
              icon={<Trash2Icon />}
              destructive
              onClick={() => onRemove(trigger.current)}
            />
          </RowMenu>
        </TableCell>
      </TableRow>
      {expanded ? (
        <TableRow className="hover:bg-transparent">
          <TableCell colSpan={COLUMNS.length} className="whitespace-normal">
            {/* Keep the nested scrollport as wide as the visible gateway table. */}
            <div className="sticky left-3 w-[calc(100cqw-1.5rem-2px)]">
              <AiGatewayModels name={gateway.name} />
            </div>
          </TableCell>
        </TableRow>
      ) : null}
    </>
  )
}
