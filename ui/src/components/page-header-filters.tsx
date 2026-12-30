import { SlidersHorizontalIcon } from "lucide-react"
import { type ReactNode, useContext, useLayoutEffect, useRef, useState } from "react"
import { createPortal } from "react-dom"

import { PageHeaderContext } from "@/components/page-header-context"
import { Badge } from "@/components/ui/badge"
import { Button } from "@/components/ui/button"
import { Popover, PopoverContent, PopoverTrigger } from "@/components/ui/popover"
import { cn } from "@/lib/format"

export interface PageHeaderFilter {
  id: string
  control: ReactNode
  /** Whether this filter differs from its default. */
  active?: boolean
}

export function PageHeaderFilters({ filters }: { filters: readonly PageHeaderFilter[] }) {
  const slot = useContext(PageHeaderContext)

  if (!filters.length) return null
  if (!slot) {
    return (
      <div className="flex flex-wrap items-center gap-2">
        {filters.map(({ id, control }) => (
          <div key={id}>{control}</div>
        ))}
      </div>
    )
  }
  return slot.filtersSlot
    ? createPortal(<FoldingFilters filters={filters} />, slot.filtersSlot)
    : null
}

/** How long a control stays in place after its popup closes: longer than the exit animation. */
const POPUP_EXIT_MS = 150

function FoldingFilters({ filters }: { filters: readonly PageHeaderFilter[] }) {
  const row = useRef<HTMLDivElement>(null)
  const trigger = useRef<HTMLButtonElement>(null)
  const [popup, setPopup] = useState<HTMLDivElement | null>(null)
  const [foldedIds, setFoldedIds] = useState<readonly string[]>([])
  /** The controls whose popup is open or closing, and when each one may move. */
  const heldUntil = useRef(new Map<string, number>())
  const [open, setOpen] = useState(false)
  const folded = filters.filter(({ id }) => foldedIds.includes(id))
  const hasFold = folded.length > 0
  const activeCount = folded.filter(({ active }) => active).length

  // A render can move a control between the strip and the popup or replace
  // a loading control. Measure and observe the nodes from this commit.
  useLayoutEffect(() => {
    const strip = row.current
    const button = trigger.current
    if (!strip || !button) return
    const items = [
      ...strip.querySelectorAll<HTMLElement>("[data-header-filter]"),
      ...(popup?.querySelectorAll<HTMLElement>("[data-header-filter]") ?? []),
    ]
    const byId = new Map(items.map((item) => [item.dataset.headerFilter, item]))
    if (byId.size !== filters.length) return
    // Every render runs this effect, so an unchanged fold keeps its array.
    const fold = (next: string[]) =>
      setFoldedIds((current) => (current.join("\n") === next.join("\n") ? current : next))
    let release: ReturnType<typeof setTimeout> | undefined
    // A move takes away the anchor of an open popup, so its control is held.
    const readHeld = () => {
      const now = Date.now()
      for (const id of heldUntil.current.keys()) if (!byId.has(id)) heldUntil.current.delete(id)
      for (const { id } of filters) {
        if (byId.get(id)?.querySelector('[aria-expanded="true"]')) {
          heldUntil.current.set(id, Number.POSITIVE_INFINITY)
        } else if (heldUntil.current.get(id) === Number.POSITIVE_INFINITY) {
          heldUntil.current.set(id, now + POPUP_EXIT_MS)
        } else if ((heldUntil.current.get(id) ?? 0) <= now) {
          heldUntil.current.delete(id)
        }
      }
      clearTimeout(release)
      const waits = [...heldUntil.current.values()].filter(Number.isFinite)
      if (waits.length) release = setTimeout(measure, Math.min(...waits) - now)
    }
    const measure = () => {
      const room = strip.getBoundingClientRect().width
      // A detached test tree or a hidden screen has no layout.
      if (room === 0 && button.offsetWidth === 0) return
      readHeld()
      const gap = Number.parseFloat(getComputedStyle(strip).columnGap)
      const measured = filters.map(({ id }) => {
        const item = byId.get(id)
        const held = heldUntil.current.has(id)
        const inline = item !== undefined && strip.contains(item) && !item.inert
        return {
          id,
          // The popup animates with a transform. Read the untransformed width.
          width: item ? Number.parseFloat(getComputedStyle(item).width) : 0,
          heldInline: held && inline,
          heldFolded: held && !inline,
        }
      })
      const all = measured.reduce((total, { width }) => total + width, gap * (measured.length - 1))
      if (all <= room && !measured.some(({ heldFolded }) => heldFolded)) {
        fold([])
        setOpen(false)
        return
      }

      // A held control takes its room first. The others keep their order.
      let used = button.getBoundingClientRect().width
      for (const { width, heldInline } of measured) if (heldInline) used += gap + width
      let full = false
      const next: string[] = []
      for (const { id, width, heldInline, heldFolded } of measured) {
        if (heldInline) continue
        if (!heldFolded && !full) {
          full = used + gap + width > room
          if (!full) {
            used += gap + width
            continue
          }
        }
        next.push(id)
      }
      fold(next)
    }

    measure()
    // Schedule outside observer delivery. Folding changes which nodes the
    // observer watches, and the next layout may change the control widths.
    let frame = 0
    const observer = new ResizeObserver(() => {
      cancelAnimationFrame(frame)
      frame = requestAnimationFrame(measure)
    })
    // A popup can render this from its own observer. Observing then would add
    // notifications the browser cannot deliver in that frame.
    frame = requestAnimationFrame(() => {
      for (const element of [strip, button, ...items]) observer.observe(element)
    })
    const popups = new MutationObserver(measure)
    for (const item of items) {
      popups.observe(item, { attributeFilter: ["aria-expanded"], subtree: true })
    }
    return () => {
      observer.disconnect()
      popups.disconnect()
      clearTimeout(release)
      cancelAnimationFrame(frame)
    }
  })

  return (
    <Popover open={open && hasFold} onOpenChange={setOpen}>
      <div ref={row} className="relative flex h-full items-center justify-end gap-2">
        {filters.map(({ id, control }) => {
          const hidden = foldedIds.includes(id)
          if (hidden && open) return null
          return (
            <div
              key={id}
              data-header-filter={id}
              inert={hidden}
              className={cn("w-max shrink-0", hidden && "invisible fixed top-0 left-0")}
            >
              {control}
            </div>
          )
        })}
        <PopoverTrigger
          ref={trigger}
          inert={!hasFold}
          render={
            <Button
              variant="outline"
              aria-label={activeCount ? `Filters, ${activeCount} set` : "Filters"}
              title="Filters"
              className={cn(
                "w-(--filters-button-width) shrink-0 @max-[48rem]/header:px-0",
                !hasFold && "invisible absolute right-0",
              )}
            />
          }
        >
          <SlidersHorizontalIcon />
          <span className="@max-[48rem]/header:sr-only">Filters</span>
          {activeCount > 0 && (
            <Badge
              variant="secondary"
              className="px-1 tabular-nums @max-[48rem]/header:absolute @max-[48rem]/header:-top-1 @max-[48rem]/header:-right-1 @max-[48rem]/header:h-4"
            >
              {activeCount}
            </Badge>
          )}
        </PopoverTrigger>
      </div>
      <PopoverContent
        ref={setPopup}
        aria-label="Filters"
        align="end"
        className="w-max max-w-[calc(100vw-1rem)] flex-row flex-wrap items-center"
      >
        {open &&
          folded.map(({ id, control }) => (
            <div key={id} data-header-filter={id} className="w-max shrink-0">
              {control}
            </div>
          ))}
      </PopoverContent>
    </Popover>
  )
}
