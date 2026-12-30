import { Menu } from "@base-ui/react/menu"
import { ChevronRightIcon, EllipsisVerticalIcon, Loader2Icon } from "lucide-react"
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
  hint,
  disabled = false,
  disabledReason,
  pending = false,
  destructive = false,
}: {
  label: string
  icon?: ReactNode
  onClick?: () => void
  /** A second line that says more than the label, while no reason replaces it. */
  hint?: string
  disabled?: boolean
  disabledReason?: string
  pending?: boolean
  destructive?: boolean
}) {
  const reasonId = useId()
  const reason = pending ? "In progress…" : disabledReason
  const note = reason ?? hint
  return (
    <DropdownMenuItem
      variant={destructive ? "destructive" : "default"}
      aria-label={label}
      aria-describedby={note ? reasonId : undefined}
      aria-busy={pending || undefined}
      disabled={disabled || Boolean(reason)}
      onClick={onClick}
    >
      {pending ? <Loader2Icon className="animate-spin" /> : icon}
      <span>
        {label}
        {note ? (
          <span id={reasonId} className="block text-xs text-muted-foreground">
            {note}
          </span>
        ) : null}
      </span>
    </DropdownMenuItem>
  )
}

/** A second level of row actions, such as a model's mutually exclusive ranks. */
export function RowMenuSubmenu({
  label,
  children,
  pending = false,
}: {
  label: string
  children: ReactNode
  pending?: boolean
}) {
  return (
    <Menu.SubmenuRoot>
      <Menu.SubmenuTrigger
        disabled={pending}
        aria-busy={pending || undefined}
        className="flex items-center justify-between gap-1.5 rounded-md px-1.5 py-1 text-sm outline-hidden select-none focus:bg-accent focus:text-accent-foreground data-popup-open:bg-accent data-disabled:opacity-50"
      >
        {label}
        {pending ? (
          <Loader2Icon className="size-4 animate-spin" />
        ) : (
          <ChevronRightIcon className="size-4" />
        )}
      </Menu.SubmenuTrigger>
      <DropdownMenuContent side="inline-end" sideOffset={4} className="w-64">
        {children}
      </DropdownMenuContent>
    </Menu.SubmenuRoot>
  )
}
