/**
 * One gateway on the AI Gateways screen (042, rule 23): a header with its
 * name, base URL, key state and counts, and under it the models it lists now
 * (`ai-gateway-models.tsx`). The section starts open. Its header reads the same
 * model list, so a folded section still says what its gateway answers.
 */

import {
  ChevronDownIcon,
  ChevronRightIcon,
  CircleAlertIcon,
  KeyRoundIcon,
  PencilIcon,
  Trash2Icon,
} from "lucide-react"
import { useId, useRef, useState } from "react"

import { type AiGatewayDto, ApiError } from "@/api"
import { RowMenu, RowMenuItem } from "@/components/row-menu"
import { StatusBadge } from "@/components/status-badge"
import { Badge } from "@/components/ui/badge"
import { Button } from "@/components/ui/button"
import { Skeleton } from "@/components/ui/skeleton"
import { cn, plural } from "@/lib/format"
import { AiGatewayModels } from "./ai-gateway-models"
import { useAiGatewayModels } from "./queries"

// The section is the frame of its table, so the table draws no second one. An
// alert keeps a margin, and its long words wrap.
const BODY = [
  "[&_div:has(>[data-slot=table-container])]:rounded-none",
  "[&_div:has(>[data-slot=table-container])]:border-0",
  "[&_[data-slot=alert]]:m-3 [&_[data-slot=alert]]:w-auto [&_[data-slot=alert]]:wrap-anywhere",
  "[&_[data-slot=alert]:not(:last-child)]:mb-0",
].join(" ")

export function AiGatewaySection({
  gateway,
  onEdit,
  onRemove,
}: {
  gateway: AiGatewayDto
  /** Each takes the control that the dialog gives the focus back to. */
  onEdit: (trigger: HTMLButtonElement) => void
  onRemove: (trigger: HTMLButtonElement | null) => void
}) {
  const { name } = gateway
  const [open, setOpen] = useState(true)
  const menu = useRef<HTMLButtonElement>(null)
  const headingId = useId()

  return (
    <section aria-labelledby={headingId} className="min-w-0 overflow-hidden rounded-xl border">
      <header className={cn("flex items-start gap-2 p-3", open && "border-b")}>
        <Button
          variant="ghost"
          size="icon-sm"
          aria-expanded={open}
          aria-label={`${open ? "Collapse" : "Expand"} ${name}`}
          onClick={() => setOpen(!open)}
        >
          {open ? <ChevronDownIcon /> : <ChevronRightIcon />}
        </Button>
        <div className="flex min-w-0 flex-1 flex-col gap-2 pt-0.5">
          <div className="flex flex-wrap items-baseline gap-x-3 gap-y-0.5">
            <h2 id={headingId} className="font-heading text-base font-semibold wrap-anywhere">
              {name}
            </h2>
            <span className="font-mono text-xs break-all text-muted-foreground">
              {gateway.base_url}
            </span>
          </div>
          <div className="flex flex-wrap items-center gap-1.5">
            {gateway.api_key_set ? (
              <Badge variant="secondary">
                <KeyRoundIcon />
                Key set
              </Badge>
            ) : (
              <Badge variant="outline" className="text-muted-foreground">
                No key
              </Badge>
            )}
            <ModelBadges gateway={gateway} />
          </div>
        </div>
        <Button
          variant="outline"
          size="sm"
          aria-label={`Edit ${name}`}
          onClick={(event) => onEdit(event.currentTarget)}
        >
          <PencilIcon />
          Edit
        </Button>
        <RowMenu name={name} triggerRef={menu}>
          <RowMenuItem
            label="Remove"
            icon={<Trash2Icon />}
            destructive
            onClick={() => onRemove(menu.current)}
          />
        </RowMenu>
      </header>
      {open ? (
        <div className={BODY}>
          <AiGatewayModels name={name} />
        </div>
      ) : null}
    </section>
  )
}

/** How many models the gateway lists and codes on, or that it does not answer. */
function ModelBadges({ gateway }: { gateway: AiGatewayDto }) {
  const models = useAiGatewayModels(gateway.name)
  if (models.isPending) {
    return <Skeleton aria-label={`Loading models of ${gateway.name}`} className="h-5 w-32" />
  }
  // Counts of an earlier answer would hide that the gateway is down now.
  if (models.isError) {
    const down = ApiError.is(models.error) && models.error.code === "ai_gateway_unreachable"
    return (
      <StatusBadge
        box="badge"
        icon={<CircleAlertIcon className="size-3" aria-hidden />}
        label={down ? "Not answering" : "Models not loaded"}
        tone="bg-status-danger-soft text-status-danger-fg"
      />
    )
  }
  return (
    <>
      <Badge variant="outline">{plural(models.data.length, "model")}</Badge>
      <Badge variant="outline">{gateway.coding_models.length} coding</Badge>
    </>
  )
}
