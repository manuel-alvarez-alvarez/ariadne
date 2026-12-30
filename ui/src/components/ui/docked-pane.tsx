/**
 * The inspector's frame: it floats over the screen at the window's right edge,
 * above a scrim, so the screen keeps its full width and layout behind it. A
 * click on the scrim closes it, and Tab stays inside it while it is open.
 * Below `md` it covers the window at full width. It has no control row of its
 * own: the header of the panel draws Pin, Expand and Close (`PaneControls`) at
 * the end of its title row. Expand makes the pane near-fullscreen, centered
 * like a dialog, and a second press collapses it back to its docked width; the
 * resize handle hides while it is expanded, and the choice is forgotten the
 * next time the pane opens.
 * The pin is the shell's (`inspector-layout-context.ts`), so a panel that
 * replaces another finds it as it was.
 */

import { Maximize2Icon, Minimize2Icon, PinIcon, PinOffIcon, XIcon } from "lucide-react"
import {
  type ComponentProps,
  type CSSProperties,
  createContext,
  type KeyboardEvent,
  type RefObject,
  useContext,
  useEffect,
  useId,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
} from "react"
import { createPortal } from "react-dom"

import { IconButton } from "@/components/icon-button"
import { InspectorLayoutContext } from "@/components/inspector-layout-context"
import { SCRIM } from "@/components/ui/dialog"
import { tabStops } from "@/lib/focusable"
import { cn } from "@/lib/format"
import { useSettingsStore } from "@/stores/settings"

/**
 * What the frame gives the header of the panel in it. `controls` is the one
 * element with Pin, Expand and Close: a header that replaces another one, as
 * when the panel loads, takes it over, so a click or the focus on it is not lost.
 */
const PaneFrame = createContext<{
  titleId: string
  controls: HTMLElement
  /** The control that had the focus when its header left. */
  held: RefObject<HTMLElement | null>
} | null>(null)

/** Tab from the last stop goes to the first, and Shift+Tab from the first to the last. */
function trapTab(event: KeyboardEvent<HTMLDivElement>) {
  const pane = event.currentTarget
  if (event.key !== "Tab" || !pane.contains(event.target as Node)) return
  // The resize handle is hidden below `md`, and a hidden stop is no stop.
  const stops = tabStops(pane)
  const first = stops[0]
  const last = stops.at(-1)
  if (!first || !last) return
  const wrap = event.shiftKey
    ? (event.target === first || event.target === pane) && last
    : event.target === last && first
  if (!wrap) return
  event.preventDefault()
  wrap.focus()
}

export function DockedPane({
  onClose,
  onKeyDown,
  onFocusCapture,
  children,
  ...props
}: ComponentProps<"div"> & { onClose: () => void }) {
  const layout = useContext(InspectorLayoutContext)
  const pinned = layout?.pinned ?? false
  const reserve = layout?.reserve
  const titleId = useId()
  const [expanded, setExpanded] = useState(false)
  const [controls] = useState(() => {
    const element = document.createElement("div")
    element.className = "flex shrink-0 items-center gap-1"
    return element
  })
  const held = useRef<HTMLElement | null>(null)
  const frame = useMemo(() => ({ titleId, controls, held }), [titleId, controls])
  const focused = useRef<{ pane: HTMLDivElement; control: Element } | null>(null)

  useEffect(() => {
    // React focus events include this pane's modal portals. Observe removals
    // there too, since a dialog can close after its opener has disappeared.
    const observer = new MutationObserver(() => {
      const last = focused.current
      if (
        last?.pane.isConnected &&
        !last.control.isConnected &&
        document.activeElement === document.body
      ) {
        last.pane.focus()
      }
    })
    const forgetOutsideFocus = (event: FocusEvent) => {
      if (event.target !== focused.current?.control) focused.current = null
    }
    observer.observe(document.body, { childList: true, subtree: true })
    document.addEventListener("focusin", forgetOutsideFocus)
    return () => {
      observer.disconnect()
      document.removeEventListener("focusin", forgetOutsideFocus)
    }
  }, [])
  const savedWidth = useSettingsStore((state) => state.panelWidth)
  const setWidth = useSettingsStore((state) => state.setPanelWidth)
  const [viewport, setViewport] = useState(window.innerWidth)
  // A drag moves this width only; the store takes it once, on release.
  const [dragWidth, setDragWidth] = useState<number | null>(null)
  const drag = useRef<{ pointer: number; x: number; from: number; to: number | null } | null>(null)
  const rem = Number.parseFloat(getComputedStyle(document.documentElement).fontSize) || 16
  const minimum = 24 * rem
  // Leave 48rem for navigation and a usable overview.
  const canPin = layout !== null && viewport >= 72 * rem
  const split = pinned && canPin && !expanded
  const maximum = Math.max(minimum, split ? viewport - 48 * rem : viewport * 0.6)
  const clamp = (value: number) => Math.min(maximum, Math.max(minimum, value))
  const width = clamp(dragWidth ?? savedWidth)

  useEffect(() => {
    reserve?.(split ? width : 0)
    return () => reserve?.(0)
  }, [reserve, split, width])

  // Whether the pane has been split since it last took the focus back.
  const wasSplit = useRef(false)
  useEffect(() => {
    // A narrow window restores the overlay trap without remounting content.
    // A pane that opens narrow was never split: `PanelSheet` places its focus.
    if (split) wasSplit.current = true
    else if (wasSplit.current && pinned && !expanded) {
      wasSplit.current = false
      const pane = document.querySelector<HTMLElement>('[data-slot="docked-pane"]')
      if (
        pane &&
        !pane.contains(document.activeElement) &&
        !document.querySelector('[role="dialog"]')
      )
        pane.focus()
    }
  }, [split, pinned, expanded])

  useEffect(() => {
    const resize = () => setViewport(window.innerWidth)
    window.addEventListener("resize", resize)
    return () => {
      window.removeEventListener("resize", resize)
      // A close in mid-drag, by Escape say, still keeps the width dragged to.
      const to = drag.current?.to
      if (to != null) useSettingsStore.getState().setPanelWidth(to)
    }
  }, [])

  const endDrag = () => {
    const to = drag.current?.to
    drag.current = null
    if (to != null) setWidth(to)
    setDragWidth(null)
  }

  return (
    <PaneFrame.Provider value={frame}>
      {/* A pointer's way out; Escape and the close button are the keyboard's. */}
      {split ? null : (
        <div
          data-slot="docked-pane-scrim"
          aria-hidden="true"
          className={cn("fixed inset-0 z-40 duration-150 animate-in fade-in-0", SCRIM)}
          onClick={onClose}
        />
      )}
      <div
        data-slot="docked-pane"
        role="region"
        aria-labelledby={titleId}
        data-pinned={split || undefined}
        tabIndex={-1}
        className={cn(
          "fixed z-40 flex min-h-0 w-full flex-col gap-4 border-l bg-background p-4 text-sm shadow-lg outline-none duration-200 animate-in",
          expanded
            ? "inset-0 m-auto h-[calc(100dvh-2rem)] w-[calc(100vw-2rem)] max-w-[calc(100vw-2rem)] fade-in-0"
            : "inset-y-0 right-0 slide-in-from-right md:w-[var(--pane-width)]",
        )}
        style={{ "--pane-width": `${width}px` } as CSSProperties}
        onKeyDown={(event) => {
          if (!split) trapTab(event)
          onKeyDown?.(event)
        }}
        {...props}
        onFocusCapture={(event) => {
          focused.current = { pane: event.currentTarget, control: event.target }
          onFocusCapture?.(event)
        }}
      >
        {children}
        {createPortal(
          <FrameControls
            pin={canPin && !expanded ? { pinned, toggle: () => layout?.setPinned(!pinned) } : null}
            expanded={expanded}
            onExpand={() => setExpanded((value) => !value)}
            onClose={onClose}
          />,
          controls,
        )}
        {expanded ? null : (
          <div
            role="separator"
            aria-label="Resize details"
            aria-orientation="vertical"
            aria-valuemin={minimum}
            aria-valuemax={maximum}
            aria-valuenow={width}
            tabIndex={0}
            className="absolute inset-y-0 -left-1 z-10 hidden w-2 cursor-col-resize touch-none hover:bg-primary/20 focus-visible:bg-primary/20 focus-visible:outline-none md:block"
            onPointerDown={(event) => {
              if (event.button !== 0) return
              event.preventDefault()
              event.currentTarget.setPointerCapture?.(event.pointerId)
              drag.current = { pointer: event.pointerId, x: event.clientX, from: width, to: null }
            }}
            onPointerMove={(event) => {
              // One pointer drags; a second finger on the handle moves nothing.
              const current = drag.current
              if (current?.pointer !== event.pointerId) return
              current.to = clamp(current.from + current.x - event.clientX)
              setDragWidth(current.to)
            }}
            onPointerUp={(event) => {
              if (drag.current?.pointer === event.pointerId) endDrag()
            }}
            onPointerCancel={(event) => {
              if (drag.current?.pointer === event.pointerId) endDrag()
            }}
            onDoubleClick={() => setWidth(clamp(36 * rem))}
            onKeyDown={(event) => {
              const next = {
                ArrowLeft: width + 16,
                ArrowRight: width - 16,
                Home: minimum,
                End: maximum,
              }[event.key]
              if (next === undefined) return
              event.preventDefault()
              setWidth(clamp(next))
            }}
          />
        )}
      </div>
    </PaneFrame.Provider>
  )
}

/** The id the title of the panel takes, so that it names the pane. */
export function usePaneTitleId(): string | undefined {
  return useContext(PaneFrame)?.titleId
}

/** The place of Pin, Expand and Close in a header: the end of its title row. */
export function PaneControls({ className }: { className?: string }) {
  const frame = useContext(PaneFrame)
  const place = useRef<HTMLDivElement | null>(null)
  useLayoutEffect(() => {
    if (!frame) return
    const { controls, held } = frame
    place.current?.append(controls)
    held.current?.focus()
    held.current = null
    return () => {
      const active = document.activeElement
      if (active instanceof HTMLElement && controls.contains(active)) held.current = active
    }
  }, [frame])
  return frame ? <div ref={place} className={className} /> : null
}

function FrameControls({
  pin,
  expanded,
  onExpand,
  onClose,
}: {
  /** Null where the window is too narrow to pin, and while expanded. */
  pin: { pinned: boolean; toggle: () => void } | null
  expanded: boolean
  onExpand: () => void
  onClose: () => void
}) {
  return (
    <>
      {pin ? (
        <IconButton
          data-pane-control="pin"
          variant="ghost"
          icon={pin.pinned ? <PinOffIcon /> : <PinIcon />}
          label={pin.pinned ? "Unpin inspector" : "Pin inspector"}
          aria-pressed={pin.pinned}
          onClick={pin.toggle}
        />
      ) : null}
      <IconButton
        data-pane-control="expand"
        variant="ghost"
        icon={expanded ? <Minimize2Icon /> : <Maximize2Icon />}
        label={expanded ? "Collapse the panel" : "Expand the panel"}
        onClick={onExpand}
      />
      <IconButton
        data-pane-control="close"
        variant="ghost"
        icon={<XIcon />}
        label="Close"
        onClick={onClose}
      />
    </>
  )
}

/** The child owns its layout; in particular, a session fills this height. */
export function PaneBody({ children }: { children: React.ReactNode }) {
  return (
    <div
      data-slot="pane-body"
      className="@container/pane min-h-0 flex-1 overflow-y-auto has-data-[slot=pane-tabs]:scroll-pt-11"
    >
      <div className="flex h-full flex-col gap-4">{children}</div>
    </div>
  )
}
