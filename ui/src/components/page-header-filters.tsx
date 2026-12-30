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

function FoldingFilters({ filters }: { filters: readonly PageHeaderFilter[] }) {
  const row = useRef<HTMLDivElement>(null)
  const trigger = useRef<HTMLButtonElement>(null)
  const [popup, setPopup] = useState<HTMLDivElement | null>(null)
  const [inlineCount, setInlineCount] = useState(filters.length)
  const [open, setOpen] = useState(false)
  const folded = filters.slice(inlineCount)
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
    const measure = () => {
      const room = strip.getBoundingClientRect().width
      // A detached test tree or a hidden screen has no layout.
      if (room === 0 && button.offsetWidth === 0) return
      const gap = Number.parseFloat(getComputedStyle(strip).columnGap)
      const widths = filters.map(({ id }) => {
        const item = byId.get(id)
        // The popup animates with a transform. Read the untransformed width.
        return item ? Number.parseFloat(getComputedStyle(item).width) : 0
      })
      const all = widths.reduce((total, width) => total + width, gap * (widths.length - 1))
      if (all <= room) {
        setInlineCount(widths.length)
        setOpen(false)
        return
      }

      let used = button.getBoundingClientRect().width
      const firstFolded = widths.findIndex((width) => {
        used += gap + width
        return used > room
      })
      setInlineCount(firstFolded < 0 ? widths.length : firstFolded)
    }

    measure()
    // Schedule outside observer delivery. Folding changes which nodes the
    // observer watches, and the next layout may change the control widths.
    let frame = 0
    const observer = new ResizeObserver(() => {
      cancelAnimationFrame(frame)
      frame = requestAnimationFrame(measure)
    })
    for (const element of [strip, button, ...items]) observer.observe(element)
    return () => {
      observer.disconnect()
      cancelAnimationFrame(frame)
    }
  })

  return (
    <Popover open={open && hasFold} onOpenChange={setOpen}>
      <div ref={row} className="relative flex h-full items-center justify-end gap-2">
        {filters.map(({ id, control }, index) => {
          const hidden = index >= inlineCount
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
                "w-(--filters-button-width) shrink-0",
                !hasFold && "invisible absolute right-0",
              )}
            />
          }
        >
          <SlidersHorizontalIcon />
          <span className="@max-[42rem]/header:sr-only">Filters</span>
          {activeCount > 0 && (
            <Badge variant="secondary" className="px-1 tabular-nums">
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
