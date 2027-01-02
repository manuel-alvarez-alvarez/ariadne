/**
 * "Are you sure?", for every action that cannot be taken back.
 *
 * The daemon is the authority on whether the action is allowed, so a refusal
 * is shown in the dialog and the dialog stays open — a 409 ("this task is
 * running again", "the profile is still in use") is the answer the user needs
 * to read, not something to toast away.
 *
 * The dismiss button says "Cancel" unless the dangerous verb is itself
 * "Cancel …", where the caller passes the opposite ("Keep task") so the same
 * word is never both the safe and the destructive choice in one dialog.
 *
 * The confirming click is where `variant="destructive"` earns its solid red:
 * whatever the trigger that opened this dialog looked like, the button that
 * cannot be taken back is never the quieter one on screen.
 */

import type { ComponentProps, ReactNode } from "react"

import { ErrorState } from "@/components/error-state"
import { Button } from "@/components/ui/button"
import { Dialog, DialogClose, DialogContent, DialogFooter } from "@/components/ui/dialog"
import { OverlayHeader } from "@/components/ui/overlay-header"

export function ConfirmDialog({
  open,
  onClose,
  title,
  description,
  children,
  confirmLabel,
  dismissLabel = "Cancel",
  destructive = false,
  pending = false,
  confirmDisabled = false,
  error,
  errorTitle = "The daemon refused",
  className,
  finalFocus,
  onConfirm,
}: {
  open: boolean
  onClose: () => void
  title: ReactNode
  /** What the action does, in the dialog's own description slot. */
  description: ReactNode
  /** Anything the dialog needs below the description — a field, an explanation. */
  children?: ReactNode
  confirmLabel: string
  dismissLabel?: string
  destructive?: boolean
  pending?: boolean
  /** Keeps the action out of reach when the dialog already knows it will fail. */
  confirmDisabled?: boolean
  /** The failed mutation's error, if it failed; shown in the dialog. */
  error?: unknown
  errorTitle?: string
  className?: string
  finalFocus?: ComponentProps<typeof DialogContent>["finalFocus"]
  onConfirm: () => void
}) {
  return (
    <Dialog
      open={open}
      onOpenChange={(next) => {
        if (!next) onClose()
      }}
    >
      <DialogContent className={className} finalFocus={finalFocus}>
        <OverlayHeader title={title} description={description} />
        {children}
        {error != null && <ErrorState title={errorTitle} error={error} />}
        <DialogFooter>
          <DialogClose render={<Button type="button" variant="outline" />}>
            {dismissLabel}
          </DialogClose>
          <Button
            type="button"
            variant={destructive ? "destructive" : "default"}
            pending={pending}
            disabled={confirmDisabled}
            onClick={onConfirm}
          >
            {confirmLabel}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}
