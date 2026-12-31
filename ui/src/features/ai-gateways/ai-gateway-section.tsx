/**
 * One gateway on the AI Gateways screen (ai-gateways, "AI Gateways page"): a header with its
 * name, base URL and the pills of its key, its counts and the default decision
 * model it holds, and under it the models it lists now
 * (`ai-gateway-models.tsx`). The section starts open. Its header reads the same
 * model list, so a folded section still says what its gateway answers.
 */

import { useQuery } from "@tanstack/react-query"
import { ChevronDownIcon, ChevronRightIcon, PencilIcon, Trash2Icon } from "lucide-react"
import { type ReactNode, useId, useRef, useState } from "react"

import { type AiGatewayDto, ApiError } from "@/api"
import { FactPill } from "@/components/fact-pill"
import { HeaderActions } from "@/components/header-actions"
import { IconButton } from "@/components/icon-button"
import { SectionTitle } from "@/components/section-title"
import { Skeleton } from "@/components/ui/skeleton"
import { PillWord } from "@/features/forge/forge-table"
import { cn } from "@/lib/format"
import {
  codingCountMark,
  defaultModelMark,
  keyMark,
  modelCountMark,
  modelsFailedMark,
} from "./ai-gateway-marks"
import { AiGatewayModels } from "./ai-gateway-models"
import { decisionModelQueryOptions, useAiGatewayModels } from "./queries"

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
  const selection = useQuery(decisionModelQueryOptions()).data
  const defaultModel = selection?.gateway === name ? selection.model : null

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
          <div className="flex flex-wrap items-center gap-x-3 gap-y-1 text-xs">
            <HeaderFact word="Key">
              <FactPill fact="Key" mark={keyMark(gateway.api_key_set)} />
            </HeaderFact>
            <HeaderFact word="Models">
              <ModelsPill name={name} />
            </HeaderFact>
            <HeaderFact word="Coding">
              <FactPill fact="Coding models" mark={codingCountMark(gateway.coding_models.length)} />
            </HeaderFact>
            {defaultModel ? (
              <HeaderFact word="Default">
                <FactPill fact="Default decision model" mark={defaultModelMark(defaultModel)} />
              </HeaderFact>
            ) : null}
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

/** A pill of the header after its word: a header has no column headings. */
function HeaderFact({ word, children }: { word: string; children: ReactNode }) {
  return (
    <span className="flex max-w-full min-w-0 items-center gap-1.5">
      <PillWord>{word}</PillWord>
      {children}
    </span>
  )
}

/** How many models the gateway lists, or that it does not answer. */
function ModelsPill({ name }: { name: string }) {
  const models = useAiGatewayModels(name)
  if (models.isPending) {
    return <Skeleton aria-label={`Loading models of ${name}`} className="h-5 w-12" />
  }
  // The count of an earlier answer would hide that the gateway is down now.
  if (models.isError) {
    const down = ApiError.is(models.error) && models.error.code === "ai_gateway_unreachable"
    return <FactPill fact="Models" mark={modelsFailedMark(down)} />
  }
  return <FactPill fact="Models" mark={modelCountMark(models.data.length)} />
}
