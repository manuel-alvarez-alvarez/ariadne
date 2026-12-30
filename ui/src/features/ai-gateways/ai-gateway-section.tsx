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
import { HeaderActions } from "@/components/header-actions"
import { IconButton } from "@/components/icon-button"
import { SectionTitle } from "@/components/section-title"
import { StatusBadge } from "@/components/status-badge"
import { Badge } from "@/components/ui/badge"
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
  onEdit: (trigger: HTMLButtonElement | null) => void
  onRemove: (trigger: HTMLButtonElement | null) => void
}) {
  const { name } = gateway
  const [open, setOpen] = useState(true)
  const control = useRef<HTMLButtonElement>(null)
  const headingId = useId()

  return (
    <section aria-labelledby={headingId} className="min-w-0 overflow-hidden rounded-xl border">
      <header className={cn("flex items-start gap-2 p-3", open && "border-b")}>
        <IconButton
          variant="ghost"
          icon={open ? <ChevronDownIcon /> : <ChevronRightIcon />}
          label={`${open ? "Collapse" : "Expand"} ${name}`}
          aria-expanded={open}
          onClick={() => setOpen(!open)}
        />
        <div className="flex min-w-0 flex-1 flex-col gap-2 pt-0.5">
          <div className="flex flex-wrap items-baseline gap-x-3 gap-y-0.5">
            <SectionTitle level="h2" id={headingId} className="wrap-anywhere">
              {name}
            </SectionTitle>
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
            <ModelsBadge name={name} />
            <Badge variant="outline">{gateway.coding_models.length} coding</Badge>
          </div>
        </div>
        <HeaderActions
          menuLabel={`Actions for ${name}`}
          controlRef={control}
          actions={[
            {
              label: `Edit ${name}`,
              icon: <PencilIcon />,
              primary: true,
              onSelect: () => onEdit(control.current),
            },
            {
              label: "Remove",
              icon: <Trash2Icon />,
              destructive: true,
              onSelect: () => onRemove(control.current),
            },
          ]}
        />
      </header>
      {open ? (
        <div className={BODY}>
          <AiGatewayModels name={name} />
        </div>
      ) : null}
    </section>
  )
}

/** How many models the gateway lists, or that it does not answer. */
function ModelsBadge({ name }: { name: string }) {
  const models = useAiGatewayModels(name)
  if (models.isPending) {
    return <Skeleton aria-label={`Loading models of ${name}`} className="h-5 w-20" />
  }
  // The count of an earlier answer would hide that the gateway is down now.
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
  return <Badge variant="outline">{plural(models.data.length, "model")}</Badge>
}
