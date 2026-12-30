/**
 * "Discard setup" of a saved setup that stopped: `DELETE /v1/hosts/{name}/setup`.
 * It deletes the saved record only. Files on the remote machine stay.
 */

import type { ComponentProps } from "react"
import { ConfirmDialog } from "@/components/confirm-dialog"
import { HostLabel } from "@/components/host-label"
import { useDiscardSetup } from "./queries"

export function DiscardSetupDialog({
  name,
  finalFocus,
  onClose,
}: {
  finalFocus?: ComponentProps<typeof ConfirmDialog>["finalFocus"]
  /** The setup to discard; null while the dialog is closed. */
  name: string | null
  onClose: () => void
}) {
  const discard = useDiscardSetup()
  return (
    <ConfirmDialog
      finalFocus={finalFocus}
      open={name !== null}
      onClose={() => {
        discard.reset()
        onClose()
      }}
      title={
        name ? (
          <>
            Discard the setup of <HostLabel host={name} />?
          </>
        ) : (
          "Discard setup?"
        )
      }
      description="Ariadne forgets this setup, and a new setup starts from its first step. Files on the remote machine stay."
      confirmLabel="Discard setup"
      destructive
      pending={discard.isPending}
      error={discard.error}
      errorTitle="Could not discard the setup"
      onConfirm={() => name && discard.mutate(name, { onSuccess: onClose })}
    />
  )
}
