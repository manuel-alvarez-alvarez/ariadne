import { EllipsisVerticalIcon, Loader2Icon } from "lucide-react"
import { type ReactNode, type RefObject, useId } from "react"

import { Button } from "@/components/ui/button"
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu"

export function RowMenu({
  name,
  children,
  triggerRef,
  onOpenChange,
  onOpenChangeComplete,
  busy = false,
  restoreFocus = true,
}: {
  name: string
  children: ReactNode
  /** Pass this to a dialog's finalFocus when an item opens that dialog. */
  triggerRef?: RefObject<HTMLButtonElement | null>
  onOpenChange?: (open: boolean) => void
  onOpenChangeComplete?: (open: boolean) => void
  busy?: boolean
  /** Disable restoration when an action moves focus to a panel or dialog. */
  restoreFocus?: boolean
}) {
  const busyId = useId()
  return (
    <DropdownMenu onOpenChange={onOpenChange} onOpenChangeComplete={onOpenChangeComplete}>
      <DropdownMenuTrigger
        ref={triggerRef}
        aria-describedby={busy ? busyId : undefined}
        render={
          <Button
            variant="ghost"
            size="icon-sm"
            aria-label={`Actions for ${name}`}
            title="Actions"
            onClick={(event) => event.stopPropagation()}
          />
        }
      >
        {busy ? <Loader2Icon className="animate-spin" /> : <EllipsisVerticalIcon />}
      </DropdownMenuTrigger>
      {busy ? (
        <span id={busyId} role="status" className="sr-only">
          Action in progress
        </span>
      ) : null}
      <DropdownMenuContent
        align="end"
        className="w-max min-w-40 max-w-64 text-left"
        finalFocus={restoreFocus ? undefined : false}
        onClick={(event) => event.stopPropagation()}
        onKeyDown={(event) => event.stopPropagation()}
      >
        {children}
      </DropdownMenuContent>
    </DropdownMenu>
  )
}

export function RowMenuItem({
  label,
  icon,
  onClick,
  disabledReason,
  pending = false,
  destructive = false,
}: {
  label: string
  icon?: ReactNode
  onClick?: () => void
  disabledReason?: string
  pending?: boolean
  destructive?: boolean
}) {
  const reasonId = useId()
  const reason = pending ? "In progress…" : disabledReason
  return (
    <DropdownMenuItem
      variant={destructive ? "destructive" : "default"}
      aria-label={label}
      aria-describedby={reason ? reasonId : undefined}
      aria-busy={pending || undefined}
      disabled={Boolean(reason)}
      onClick={onClick}
    >
      {pending ? <Loader2Icon className="animate-spin" /> : icon}
      <span>
        {label}
        {reason ? (
          <span id={reasonId} className="block text-xs text-muted-foreground">
            {reason}
          </span>
        ) : null}
      </span>
    </DropdownMenuItem>
  )
}
