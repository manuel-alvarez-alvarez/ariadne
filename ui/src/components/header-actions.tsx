import { EllipsisVerticalIcon } from "lucide-react"
import type { ComponentProps, ReactNode, RefObject } from "react"

import { IconButton } from "@/components/icon-button"
import { RowMenuItem } from "@/components/row-menu"
import { ButtonGroup } from "@/components/ui/button-group"
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu"

/** The most icon buttons a header draws before its menu. */
const PRIMARY_LIMIT = 2

export type HeaderAction = {
  label: string
  icon: ReactNode
  onSelect: () => void
  /** Asks for an icon button. A destructive action never gets one. */
  primary?: boolean
  destructive?: boolean
  /** Names what the action is about, where two actions share a label. */
  group?: string
  tooltip?: string
  /** A second line under the label, in the menu. */
  hint?: string
  pending?: boolean
  disabled?: boolean
}

/**
 * The actions of a header: at most two icon buttons, then one overflow menu
 * with the rest. Each destructive action is in the menu.
 */
export function HeaderActions({
  actions,
  menuLabel,
  controlRef,
  size = "icon-sm",
  variant = "outline",
  menu,
}: {
  actions: HeaderAction[]
  /** The accessible name of the menu trigger. */
  menuLabel: string
  /**
   * Holds the control of the last selected action: its icon button, or the
   * menu trigger. Pass it to the `finalFocus` of the dialog an action opens.
   */
  controlRef?: RefObject<HTMLButtonElement | null>
  size?: ComponentProps<typeof IconButton>["size"]
  variant?: "ghost" | "outline"
  /** Props of the menu trigger alone, such as its tab stop on a table row. */
  menu?: Pick<ComponentProps<typeof IconButton>, "tabIndex" | "className" | "mark">
}) {
  const primary = actions
    .filter((action) => action.primary && !action.destructive)
    .slice(0, PRIMARY_LIMIT)
  const rest = actions.filter((action) => !primary.includes(action))

  const overflow =
    rest.length > 0 ? (
      <OverflowMenu
        actions={rest}
        label={menuLabel}
        controlRef={controlRef}
        size={size}
        variant={variant}
        {...menu}
      />
    ) : null
  // No wrapper around a lone menu: a card places its trigger itself.
  if (primary.length === 0) return overflow
  return (
    <div data-slot="header-actions" className="flex shrink-0 items-center gap-1">
      {primary.map((action) => {
        const key = actionKey(action)
        const button = (
          <IconButton
            key={key}
            icon={action.icon}
            label={action.label}
            tooltip={action.tooltip}
            size={size}
            variant={variant}
            pending={action.pending}
            disabled={action.disabled}
            onClick={(event) => {
              if (controlRef) controlRef.current = event.currentTarget
              action.onSelect()
            }}
          />
        )
        return action.group ? (
          <ButtonGroup key={key} aria-label={action.group}>
            {button}
          </ButtonGroup>
        ) : (
          button
        )
      })}
      {overflow}
    </div>
  )
}

/** Two groups can share a label, so the group is part of the key. */
function actionKey(action: HeaderAction): string {
  return `${action.group ?? ""}:${action.label}`
}

function OverflowMenu({
  actions,
  label,
  controlRef,
  tabIndex,
  ...trigger
}: Pick<
  ComponentProps<typeof IconButton>,
  "size" | "variant" | "tabIndex" | "className" | "mark"
> & {
  actions: HeaderAction[]
  label: string
  controlRef?: RefObject<HTMLButtonElement | null>
}) {
  return (
    <DropdownMenu
      onOpenChange={(open, details) => {
        if (open && controlRef) controlRef.current = details.trigger as HTMLButtonElement | null
      }}
    >
      <DropdownMenuTrigger
        tabIndex={tabIndex}
        render={
          <IconButton
            icon={<EllipsisVerticalIcon />}
            label={label}
            tabIndex={tabIndex}
            {...trigger}
          />
        }
      />
      <DropdownMenuContent align="end" className="w-max min-w-40 max-w-64">
        {actions.map((action) => (
          <RowMenuItem
            key={actionKey(action)}
            label={action.label}
            icon={action.icon}
            hint={action.hint}
            pending={action.pending}
            disabled={action.disabled}
            destructive={action.destructive}
            onClick={action.onSelect}
          />
        ))}
      </DropdownMenuContent>
    </DropdownMenu>
  )
}
