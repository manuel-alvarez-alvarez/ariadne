/**
 * A pending permission under its tool call row (008, rule 48): a top rule
 * `◇ permission`, the question, the exact call it allows, bold and whole,
 * the reason of the AI where it gave one, and the numbered options. An option
 * whose answer lasts after this call has a `remembered` tag.
 *
 * Only the live permission marks its pick. A click on an option makes the
 * permission live and answers with it, through the console's guards
 * (`Requests.choose`). A press and a release more than a few pixels apart, or
 * a text selection at the release, is a drag: it answers nothing.
 */

import type { MouseEvent, PointerEvent } from "react"
import { useRef } from "react"

import { Markdown } from "@/components/markdown"
import { NamedIcon } from "@/components/named-icon"
import { cn } from "@/lib/format"

import { lasting, type PermissionStep, requestItem, useRequests } from "./live-request"
import { kindIcon } from "./step-icons"

/** How far a press may move, in CSS pixels, and still be a click. */
const DRAG_PX = 4

/** True where the press that ends in `event` was a drag, or left a text selection. */
export function useDragGuard() {
  const down = useRef<{ x: number; y: number } | null>(null)
  return {
    onPointerDown: (event: PointerEvent) => {
      down.current = { x: event.clientX, y: event.clientY }
    },
    dragged: (event: MouseEvent) => {
      const from = down.current
      down.current = null
      const moved =
        from !== null && Math.hypot(event.clientX - from.x, event.clientY - from.y) > DRAG_PX
      const selected = (window.getSelection?.()?.toString() ?? "").length > 0
      return moved || selected
    },
  }
}

export function PermissionBlock({ step }: { step: PermissionStep }) {
  const requests = useRequests()
  const guard = useDragGuard()
  const key = { kind: "permission", id: step.id } as const
  const live = requests?.live?.kind === "permission" && requests.live.id === step.id
  const pick = live ? requests.pick : -1
  const subject = step.tool.subject || step.tool.title
  // A question that is the call itself shows once, as the call.
  const asksCall = step.question === subject
  return (
    <section
      aria-label="Permission"
      data-item={requestItem(key)}
      data-request={step.id}
      data-live={live || undefined}
      className="space-y-1 border-l-2 border-status-warn pl-3 text-xs"
    >
      <p className="font-mono text-status-warn-fg">
        <span aria-hidden>◇ </span>permission
        {step.subagent ? (
          <span className="text-muted-foreground"> · asked by subagent {step.subagent.title}</span>
        ) : null}
      </p>
      {step.question && !asksCall ? (
        <div className="max-w-[100ch]">
          <Markdown className="text-xs">{step.question}</Markdown>
        </div>
      ) : null}
      {/* A click on the call makes the permission live. */}
      <button
        type="button"
        data-request-call
        onClick={() => requests?.select(key)}
        className="flex w-full min-w-0 cursor-pointer items-start gap-1.5 rounded text-left font-mono font-semibold outline-none hover:bg-muted/60 focus-visible:ring-3 focus-visible:ring-ring/50"
      >
        <NamedIcon
          icon={kindIcon(step.tool.kind ?? "tool", true)}
          label={step.tool.kind ?? "tool"}
          className="mt-0.5 text-muted-foreground"
        />
        <span className="min-w-0 whitespace-pre-wrap break-words">{subject}</span>
      </button>
      {step.ai ? <p className="font-mono text-muted-foreground">{step.ai}</p> : null}
      <div role="listbox" aria-label="Answer the permission" className="space-y-0.5 font-mono">
        {step.options.map((option, index) => {
          const picked = index === pick
          return (
            <div
              key={option.id}
              role="option"
              tabIndex={-1}
              aria-selected={picked}
              aria-disabled={requests?.answering != null}
              onPointerDown={guard.onPointerDown}
              onClick={(event) => {
                if (guard.dragged(event)) return
                requests?.choose(step, index)
              }}
              onKeyDown={() => undefined}
              className={cn(
                "flex cursor-pointer items-baseline gap-2 rounded px-2 py-1 hover:bg-muted/60",
                picked && "text-primary",
              )}
            >
              <span aria-hidden className="w-3 shrink-0">
                {picked ? "❯" : ""}
              </span>
              <span className={cn("shrink-0", !picked && "text-muted-foreground")}>
                {index + 1}.
              </span>
              <span className={cn("min-w-0 break-words", picked && "font-semibold")}>
                {option.name}
                {lasting(option.kind) ? (
                  <span className="whitespace-nowrap text-status-warn-fg"> · remembered</span>
                ) : null}
              </span>
              {requests?.answering === option.id ? (
                <span className="text-muted-foreground">sending…</span>
              ) : null}
            </div>
          )
        })}
      </div>
    </section>
  )
}
