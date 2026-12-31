/**
 * The AI Gateways screen (ai-gateways, "AI Gateways page"): one section for each gateway of
 * `local` (`ai-gateway-section.tsx`), with its models in view.
 * `ai_gateway_updated` and `ai_gateway_deleted` keep the sections current.
 *
 * "Add gateway" and each section's Edit open `ai-gateway-form-dialog.tsx`;
 * Remove asks first (`remove-ai-gateway-dialog.tsx`). No key ever reaches the
 * app.
 */

import { useQuery } from "@tanstack/react-query"
import { NetworkIcon, PlusIcon } from "lucide-react"
import { useEffect, useRef, useState } from "react"

import { type AiGatewayDto, LOCAL_HOST } from "@/api"
import { EmptyState } from "@/components/empty-state"
import { ErrorState, hostErrorDescription, RefreshWarning } from "@/components/error-state"
import { LocalNote } from "@/components/local-note"
import { PageHeader } from "@/components/page-header"
import { Button } from "@/components/ui/button"
import { Skeleton } from "@/components/ui/skeleton"
import { describeError } from "@/lib/format"
import { AiGatewayFormDialog } from "./ai-gateway-form-dialog"
import { AiGatewaySection } from "./ai-gateway-section"
import { aiGatewaysQueryOptions, decisionModelQueryOptions } from "./queries"
import { RemoveAiGatewayDialog } from "./remove-ai-gateway-dialog"

export function AiGatewaysPage() {
  const query = useQuery(aiGatewaysQueryOptions())
  // The control that opened the dialog, which gets the focus back.
  const dialogTrigger = useRef<HTMLButtonElement>(null)
  const [formOpen, setFormOpen] = useState(false)
  const [editing, setEditing] = useState<AiGatewayDto | null>(null)
  const [removeOpen, setRemoveOpen] = useState(false)
  const [removing, setRemoving] = useState<string | null>(null)
  const addButton = useRef<HTMLButtonElement>(null)

  /** The opener, or the header's Add gateway where the opener left the screen. */
  function finalFocus() {
    return dialogTrigger.current?.isConnected ? dialogTrigger.current : addButton.current
  }

  // The list is read again after a dialog closes, and can take the opener away
  // with the focus: a removed gateway's menu, or the button of the empty state.
  const { data } = query
  const dialogOpen = formOpen || removeOpen
  useEffect(() => {
    if (!data || dialogOpen || !dialogTrigger.current || dialogTrigger.current.isConnected) return
    dialogTrigger.current = null
    if (document.activeElement === document.body) addButton.current?.focus()
  }, [data, dialogOpen])

  function openForm(gateway: AiGatewayDto | null, trigger: HTMLButtonElement | null) {
    dialogTrigger.current = trigger
    setEditing(gateway)
    setFormOpen(true)
  }

  return (
    <div className="flex min-w-0 flex-col gap-4">
      <PageHeader
        title="AI Gateways"
        description="OpenAI-compatible APIs that Ariadne lists models from."
        actions={
          <Button ref={addButton} onClick={(event) => openForm(null, event.currentTarget)}>
            <PlusIcon />
            Add gateway
          </Button>
        }
      />
      <LocalNote />
      {query.isPending ? <LoadingGateways /> : null}
      {query.isError && !query.data ? (
        <ErrorState
          className="wrap-anywhere"
          title="Could not load the AI gateways"
          error={query.error}
          description={hostErrorDescription(LOCAL_HOST, query.error)}
          onRetry={() => void query.refetch()}
        />
      ) : null}
      {query.isError && query.data ? (
        <RefreshWarning
          className="wrap-anywhere"
          what="the AI gateways"
          error={query.error}
          onRetry={() => void query.refetch()}
        />
      ) : null}
      {query.data?.length === 0 ? (
        <EmptyState
          icon={<NetworkIcon className="size-5" />}
          title="No AI gateways"
          description="Add an OpenAI-compatible API to list its models here."
          action={
            <Button
              variant="outline"
              size="sm"
              onClick={(event) => openForm(null, event.currentTarget)}
            >
              <PlusIcon />
              Add gateway
            </Button>
          }
        />
      ) : null}
      {query.data?.length ? <DefaultModelError /> : null}
      {query.data?.map((gateway) => (
        <AiGatewaySection
          key={gateway.name}
          gateway={gateway}
          onEdit={(trigger) => openForm(gateway, trigger)}
          onRemove={(trigger) => {
            dialogTrigger.current = trigger
            setRemoving(gateway.name)
            setRemoveOpen(true)
          }}
        />
      ))}
      <AiGatewayFormDialog
        finalFocus={finalFocus}
        open={formOpen}
        onOpenChange={setFormOpen}
        gateway={editing}
      />
      <RemoveAiGatewayDialog
        finalFocus={finalFocus}
        open={removeOpen}
        onOpenChange={setRemoveOpen}
        name={removing}
      />
    </div>
  )
}

/** Sections drawn while the list loads: a header, and the rows under it. */
function LoadingGateways() {
  return (
    <div role="status" aria-label="Loading AI gateways" className="flex flex-col gap-4">
      {[0, 1].map((section) => (
        <div key={section} className="rounded-xl border">
          <div className="flex flex-col gap-2 border-b p-3">
            <Skeleton className="h-5 w-64 max-w-full" />
            <Skeleton className="h-5 w-40" />
          </div>
          <div className="flex flex-col gap-3 p-3">
            <Skeleton className="h-4 w-full" />
            <Skeleton className="h-4 w-full" />
          </div>
        </div>
      ))}
    </div>
  )
}

/** One read marks the default model in every section, so its failure shows once. */
function DefaultModelError() {
  const { error } = useQuery(decisionModelQueryOptions())
  if (!error) return null
  return (
    <p role="alert" className="text-sm wrap-anywhere text-destructive">
      Could not load the default decision model: {describeError(error)}
    </p>
  )
}
