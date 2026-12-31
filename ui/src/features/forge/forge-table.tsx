/**
 * What the rows of the two Forge tables share: the title of an item, its link
 * to the forge, its line of facts and the dot of a host. The repositories and
 * hosts tables fold with the same classes and the same word before a pill.
 */

import type { ReactNode } from "react"

import { HostDot } from "@/components/host-dot"
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip"
import { cn } from "@/lib/format"

/** A cell that takes a line of its own in the narrow layout. */
export const LINE = "@max-[60rem]/table:col-span-full"

/** A cell with nothing to show, which takes no line in the narrow layout. */
export const NO_LINE = "@max-[60rem]/table:hidden"

/** A part only the narrow layout draws. */
export const FOLDED_ONLY = "@min-[60rem]/table:hidden"

/** The word before a pill. The pill's own name says the fact, so a screen reader skips the word. */
export function PillWord({
  folded = false,
  className,
  children,
}: {
  /** Only the narrow layout, which has no headings, draws it. */
  folded?: boolean
  className?: string
  children: ReactNode
}) {
  return (
    <span
      aria-hidden="true"
      data-pill-word
      className={cn("text-muted-foreground", folded && FOLDED_ONLY, className)}
    >
      {children}
    </span>
  )
}

/** The item cell: the widest, and the one that wraps. */
export const ITEM_CELL = cn(LINE, "w-full min-w-56 whitespace-normal")

/** The title of an item, on the first line of its row. */
export function ItemTitle({ children }: { children: ReactNode }) {
  return (
    <span data-item-title className="leading-5 font-medium [overflow-wrap:anywhere]">
      {children}
    </span>
  )
}

/** The link of a row to its item in the forge. */
export function ForgeLink({
  href,
  name,
  className,
  children,
}: {
  href: string
  /** The link's accessible name, which says more than its text. */
  name: string
  className?: string
  children: ReactNode
}) {
  return (
    <a
      href={href}
      target="_blank"
      rel="noreferrer"
      aria-label={name}
      className={cn("underline-offset-3 hover:underline", className)}
    >
      {children}
    </a>
  )
}

/** The mark between two facts under an item's title. */
export function FactGap() {
  return <span aria-hidden="true">·</span>
}

/** The item cell's two lines: the title, then its facts, muted. An icon stands before both. */
export function Item({
  icon,
  title,
  facts,
}: {
  icon?: ReactNode
  title: ReactNode
  facts: ReactNode
}) {
  return (
    <div className="flex min-w-0 gap-2">
      {icon ? <span className="flex h-5 shrink-0 items-center">{icon}</span> : null}
      <div className="flex min-w-0 flex-col gap-1">
        {title}
        <span
          data-item-facts
          className="flex min-w-0 flex-wrap items-center gap-x-1.5 gap-y-0.5 text-xs leading-4 text-muted-foreground"
        >
          {facts}
        </span>
      </div>
    </div>
  )
}

/** The short facts right-aligned on the title's line. */
export function Activity({ children }: { children: ReactNode }) {
  return (
    <div className="flex h-5 items-center justify-end text-xs whitespace-nowrap text-muted-foreground tabular-nums">
      {children}
    </div>
  )
}

/** A hint that holds a host name: a long one breaks inside it. */
export const HOST_HINT = "[overflow-wrap:anywhere]"

/** A host that lists an item, as its dot alone. The hint and the name say which. */
export function HostMark({ host }: { host: string }) {
  const name = `Host: ${host}`
  return (
    <Tooltip>
      <TooltipTrigger
        render={
          <span
            role="img"
            aria-label={name}
            className="inline-flex size-4 items-center justify-center"
          />
        }
      >
        <HostDot host={host} decorative />
      </TooltipTrigger>
      <TooltipContent className={HOST_HINT}>{name}</TooltipContent>
    </Tooltip>
  )
}
