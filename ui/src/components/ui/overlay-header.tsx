import { Dialog as OverlayPrimitive } from "@base-ui/react/dialog"
import { XIcon } from "lucide-react"
import { type ComponentProps, type ReactNode, type Ref, useCallback, useRef } from "react"

import { IconButton } from "@/components/icon-button"
import { HEADER_TITLE } from "@/components/title-style"
import { tabStops } from "@/lib/focusable"
import { cn } from "@/lib/format"

/**
 * The one header of a sheet and of a dialog: the title, the controls of the
 * header, then Close at the top right. Every sheet and every dialog draws it,
 * so no caller places a title or a Close of its own.
 */
export function OverlayHeader({
  title,
  description,
  descriptionHidden = false,
  actions,
  hidden = false,
  className,
}: {
  title: ReactNode
  description?: ReactNode
  /** Keeps the description for a screen reader alone. */
  descriptionHidden?: boolean
  /** Controls of the title row, before Close. */
  actions?: ReactNode
  /**
   * Names the overlay for a screen reader alone, with no Close. For an overlay
   * whose content has its own bar with the way out.
   */
  hidden?: boolean
  className?: string
}) {
  const heading = (
    <OverlayPrimitive.Title
      data-slot="overlay-title"
      className={cn(HEADER_TITLE, "min-w-0 flex-1 wrap-anywhere")}
    >
      {title}
    </OverlayPrimitive.Title>
  )
  const detail = description ? (
    <OverlayPrimitive.Description
      data-slot="overlay-description"
      className={
        descriptionHidden
          ? "sr-only"
          : "text-sm text-muted-foreground *:[a]:underline *:[a]:underline-offset-3 *:[a]:hover:text-foreground"
      }
    >
      {description}
    </OverlayPrimitive.Description>
  ) : null

  if (hidden)
    return (
      <div data-slot="overlay-header" className="sr-only">
        {heading}
        {detail}
      </div>
    )
  return (
    <div data-slot="overlay-header" className={cn("flex flex-col gap-1", className)}>
      <div className="flex items-start gap-2">
        {heading}
        {actions ? (
          <div className="flex min-w-0 flex-wrap items-center justify-end gap-2">{actions}</div>
        ) : null}
        <OverlayPrimitive.Close
          data-slot="overlay-close"
          render={
            <IconButton
              icon={<XIcon />}
              label="Close"
              variant="ghost"
              className="-mt-0.5 -mr-1.5"
            />
          }
        />
      </div>
      {detail}
    </div>
  )
}

type PopupProps = ComponentProps<typeof OverlayPrimitive.Popup>

/**
 * Close leads the tab order of an overlay, but an overlay opens on its own
 * first control. An overlay with no other control opens on Close.
 */
export function useOverlayFocus(
  ref: Ref<HTMLDivElement> | undefined,
  initialFocus: PopupProps["initialFocus"],
): Pick<PopupProps, "ref" | "initialFocus"> {
  const popup = useRef<HTMLDivElement | null>(null)
  const setPopup = useCallback(
    (node: HTMLDivElement | null) => {
      popup.current = node
      if (typeof ref === "function") return ref(node)
      if (ref) ref.current = node
    },
    [ref],
  )
  return {
    ref: setPopup,
    initialFocus:
      initialFocus ??
      ((opened) => {
        // A touch opens no on-screen keyboard: Base UI focuses the popup.
        if (opened === "touch" || !popup.current) return true
        return tabStops(popup.current).find((stop) => stop.dataset.slot !== "overlay-close") ?? true
      }),
  }
}
