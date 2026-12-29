/** "Remove this gateway?": `DELETE /v1/ai-gateways/{name}`. A refusal is a toast. */

import type { ComponentProps } from "react"
import { toast } from "sonner"

import { ConfirmDialog } from "@/components/confirm-dialog"
import { describeError } from "@/lib/format"
import { useDeleteAiGateway } from "./queries"

export function RemoveAiGatewayDialog({
  open,
  onOpenChange,
  name,
  finalFocus,
}: {
  finalFocus?: ComponentProps<typeof ConfirmDialog>["finalFocus"]
  open: boolean
  onOpenChange: (open: boolean) => void
  name: string | null
}) {
  const deleteGateway = useDeleteAiGateway()
  return (
    <ConfirmDialog
      finalFocus={finalFocus}
      open={open}
      onClose={() => onOpenChange(false)}
      title={`Remove ${name}?`}
      description="Ariadne deletes its address and its key, here and on each host."
      confirmLabel="Remove gateway"
      destructive
      pending={deleteGateway.isPending}
      onConfirm={() => {
        if (!name) return
        deleteGateway.mutate(name, {
          onSuccess: () => {
            toast.success("AI gateway removed", { description: name })
            onOpenChange(false)
          },
          onError: (error) =>
            toast.error(`Could not remove ${name}`, { description: describeError(error) }),
        })
      }}
    />
  )
}
