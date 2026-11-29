/**
 * The full view of one step: its whole content, with no set height. On a
 * console panel of 880 CSS pixels or wider it sits beside the conversation,
 * and on a narrower panel it is a modal drawer. The width is the panel's,
 * not the browser's.
 *
 * Escape in the full view closes it, and the keyboard goes back to the
 * control that opened it. The Escape stops at the view, so it never reaches
 * the console, which would cancel the running turn.
 */

import { XIcon } from "lucide-react"
import {
  type ReactNode,
  useCallback,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
} from "react"

import type { Host, StepDto } from "@/api"
import { Button } from "@/components/ui/button"
import { Sheet, SheetContent, SheetTitle } from "@/components/ui/sheet"
import { cn } from "@/lib/format"

import { ChildStepsContext, type FullView, FullViewContext } from "./full-view-context"
import { LaneTranscript } from "./lane-transcript"
import { StepBody } from "./step-detail"
import type { TrajectoryState } from "./store"

/** The narrowest console panel that shows the full view beside the conversation. */
const WIDE_PX = 880

export function StepWorkspace({
  host,
  sessionId,
  className,
  trajectory,
  footer,
  children,
}: {
  host: Host
  sessionId: string
  trajectory: TrajectoryState
  /** The classes of the conversation's own box. */
  className?: string
  /** What sits under the conversation and the view, and reads the view: the dock. */
  footer?: ReactNode
  children: ReactNode
}) {
  const root = useRef<HTMLDivElement>(null)
  const aside = useRef<HTMLElement>(null)
  const bodyBox = useRef<HTMLDivElement>(null)
  const close = useRef<HTMLButtonElement>(null)
  const trigger = useRef<HTMLElement | null>(null)
  // The drawer can restore focus after the selection has cleared.
  const shownId = useRef<string | undefined>(undefined)
  const laneTrigger = useRef<HTMLElement | null>(null)
  const [lane, setLane] = useState<Extract<StepDto, { type: "subagent" }>>()
  const [lanes, setLanes] = useState<Extract<StepDto, { type: "subagent" }>[]>([])
  const showLane = useCallback((next: Extract<StepDto, { type: "subagent" }>) => {
    laneTrigger.current =
      document.activeElement instanceof HTMLElement ? document.activeElement : null
    setLanes((current) =>
      current.some((one) => one.subagent_id === next.subagent_id) ? current : [...current, next],
    )
    setSelected(undefined)
    setLane(next)
  }, [])
  const closeLane = useCallback(() => setLane(undefined), [])
  useLayoutEffect(() => {
    if (lane)
      root.current?.querySelector<HTMLElement>('[role="log"][tabindex="-1"]:not([hidden])')?.focus()
    else laneTrigger.current?.focus()
  }, [lane])
  const [selected, setSelected] = useState<StepDto>()
  const turn = selected && trajectory.turns.find((turn) => turn.id === selected.turn_id)
  const step =
    selected &&
    (trajectory.children[selected.id] ??
      turn?.steps.find((step) => step.id === selected.id) ??
      turn?.attention.find((step) => step.id === selected.id) ??
      trajectory.pages[selected.turn_id]?.steps.find((step) => step.id === selected.id) ??
      selected)
  const [wide, setWide] = useState(false)

  useEffect(() => {
    const element = root.current
    if (!element) return
    setWide(element.getBoundingClientRect().width >= WIDE_PX)
    if (typeof ResizeObserver === "undefined") return
    const observer = new ResizeObserver(([entry]) => {
      if (entry) setWide(entry.contentRect.width >= WIDE_PX)
    })
    observer.observe(element)
    return () => observer.disconnect()
  }, [])

  /**
   * The control the keyboard goes back to: the one that opened the view, else
   * the row of the step shown, else the console's own box.
   */
  const returnTarget = useCallback((): HTMLElement | null => {
    const back = trigger.current
    trigger.current = null
    if (back?.isConnected) return back
    const id = shownId.current
    const row = id
      ? root.current?.querySelector<HTMLElement>(`button[data-step-id="${CSS.escape(id)}"]`)
      : null
    return row ?? root.current
  }, [])

  // The drawer gives the keyboard back itself, through its `finalFocus`.
  const dismiss = useCallback(() => {
    const target = wide ? returnTarget() : null
    setSelected(undefined)
    target?.focus()
  }, [wide, returnTarget])

  const shownStep = step
  const view = useMemo<FullView>(
    () => ({
      shown: shownStep,
      lane,
      showLane,
      closeLane,
      close: dismiss,
      show: (next, from) => {
        // An Open inside the view keeps the control that opened the view at first.
        if (!from || !bodyBox.current?.contains(from)) trigger.current = from ?? null
        shownId.current = next.id
        setSelected(next)
      },
    }),
    [shownStep, dismiss, lane, showLane, closeLane],
  )

  // The aside is inside the console, whose own Escape cancels the turn: the
  // view claims the key first, on its own element.
  const shown = step !== undefined
  useEffect(() => {
    const element = aside.current
    if (!shown || !wide || !element) return
    const onKey = (event: KeyboardEvent) => {
      if (event.key !== "Escape" || event.metaKey) return
      event.preventDefault()
      event.stopPropagation()
      dismiss()
    }
    element.addEventListener("keydown", onKey)
    return () => element.removeEventListener("keydown", onKey)
  }, [shown, wide, dismiss])

  // Each step the view shows hands the keyboard to its Close button: an Open
  // inside the view unmounts with the body it was in.
  const id = step?.id
  // biome-ignore lint/correctness/useExhaustiveDependencies: a new step or a new placement moves the keyboard
  useEffect(() => {
    if (id !== undefined) close.current?.focus()
  }, [id, wide])

  useEffect(() => {
    const element = root.current?.parentElement
    if (!lane || !element) return
    const onKey = (event: KeyboardEvent) => {
      if (event.key !== "Escape" || event.metaKey) return
      if ((event.target as Element).closest('[aria-label="Full view"]')) return
      event.preventDefault()
      event.stopPropagation()
      closeLane()
    }
    element.addEventListener("keydown", onKey, true)
    return () => element.removeEventListener("keydown", onKey, true)
  }, [lane, closeLane])

  const title = step ? viewTitle(step) : "Step"
  const header = (
    <div className="flex shrink-0 items-center justify-between gap-2 border-b px-3 py-1.5">
      {wide ? (
        <h3 className="min-w-0 truncate text-sm font-medium">{title}</h3>
      ) : (
        <SheetTitle className="min-w-0 truncate text-sm">{title}</SheetTitle>
      )}
      <Button
        ref={close}
        size="icon-xs"
        variant="ghost"
        onClick={dismiss}
        aria-label="Close the full view"
      >
        <XIcon />
      </Button>
    </div>
  )
  const body = step ? (
    <div ref={bodyBox} className="min-h-0 flex-1 overflow-y-auto p-3">
      {/* A new step is a new body: nothing the last one showed, its Raw included, stays. */}
      {step.type === "subagent" ? (
        <LaneTranscript
          host={host}
          sessionId={sessionId}
          lane={step.subagent_id}
          live={trajectory.children}
          now={new Date().toISOString()}
        />
      ) : (
        <StepBody
          key={step.id}
          host={host}
          sessionId={sessionId}
          step={step}
          now={new Date().toISOString()}
          full
        />
      )}
    </div>
  ) : null

  return (
    <FullViewContext.Provider value={view}>
      <ChildStepsContext.Provider value={trajectory.children}>
        <div
          ref={root}
          data-step-workspace
          tabIndex={-1}
          className="flex min-h-0 flex-1 outline-none"
        >
          <div hidden={lane !== undefined} className={cn("min-w-0", className, lane && "hidden")}>
            {children}
          </div>
          {lanes.map((one) => (
            <div
              key={one.subagent_id}
              hidden={lane?.subagent_id !== one.subagent_id}
              tabIndex={-1}
              role="log"
              aria-label="Subagent transcript"
              className={cn(
                "min-h-0 min-w-0 flex-1 overflow-y-auto p-3",
                lane?.subagent_id !== one.subagent_id && "hidden",
              )}
            >
              <LaneTranscript
                host={host}
                sessionId={sessionId}
                lane={one.subagent_id}
                live={trajectory.children}
                now={new Date().toISOString()}
              />
            </div>
          ))}
          {wide && step ? (
            <aside
              ref={aside}
              aria-label="Full view"
              className="flex min-h-0 w-[45%] min-w-0 flex-col border-l bg-background"
            >
              {header}
              {body}
            </aside>
          ) : null}
        </div>
        {footer}
        {wide ? null : (
          <Sheet
            open={step !== undefined}
            onOpenChange={(open) => {
              if (!open) setSelected(undefined)
            }}
          >
            <SheetContent
              showCloseButton={false}
              // The drawer does not scroll: the header and Close stay, and the body scrolls.
              className="flex w-full flex-col gap-0 overflow-hidden p-0 sm:max-w-2xl"
              initialFocus={() => close.current}
              finalFocus={() => returnTarget() ?? false}
              onKeyDown={(event) => {
                if (event.key === "Escape") event.stopPropagation()
              }}
            >
              {/* One box that fills the drawer: the popup's own children never shrink. */}
              <div className="flex min-h-0 flex-1 flex-col">
                {/* The dock and its strip sit behind the modal: `main` is also here. */}
                {step?.type === "subagent" ? (
                  <div className="shrink-0 border-b px-3 py-1.5">
                    <Button size="xs" variant="outline" onClick={dismiss}>
                      main
                    </Button>
                  </div>
                ) : null}
                {header}
                {body}
              </div>
            </SheetContent>
          </Sheet>
        )}
      </ChildStepsContext.Provider>
    </FullViewContext.Provider>
  )
}

function viewTitle(step: StepDto): string {
  switch (step.type) {
    case "tool_call":
    case "subagent":
      return step.title
    case "permission":
      return step.tool.title
    default:
      return step.type
  }
}
