/**
 * The block of short facts of a panel or a sheet, in its one design: the label
 * above the value, small text and no card frame. No caller changes the look.
 * What stays with the caller is which facts, in which order, and what each
 * value is made of.
 *
 * The column count follows the width of the pane or the sheet, not the width
 * of the window: the list measures its own box.
 *
 * The rules of a value (desktop-app, "One design of the facts blocks"):
 *
 * - An identifier and a path are a `CopyableId`, a branch is a `BranchValue`,
 *   a commit is a `CommitValue` and a pull request is a `PrLink`.
 * - A link takes {@link FACT_LINK}, which the parts above also draw.
 * - One long value or a list takes the full width: {@link Fact.wide} where it
 *   always is one, {@link Fact.text} where its length decides.
 * - A fact with no value is not rendered: no dash and no placeholder words. A
 *   count of zero is a value.
 */

import type { ReactNode } from "react"

import { cn } from "@/lib/format"

/** The one style of a link in a facts block. */
export const FACT_LINK = "underline-offset-3 hover:underline"

/** A text with more characters than this takes the full width. */
const LONG_TEXT = 40

export function FactList({ children }: { children: ReactNode }) {
  return (
    <div className="@container/facts">
      <dl className="grid grid-cols-1 gap-x-4 gap-y-2 text-xs @xs/facts:grid-cols-2 @lg/facts:grid-cols-3 @3xl/facts:grid-cols-4">
        {children}
      </dl>
    </div>
  )
}

export function Fact({
  label,
  wide = false,
  text,
  children,
}: {
  label: string
  /** One long value or a list: the fact takes the full width. */
  wide?: boolean
  /** The free text the value shows, which takes the full width where it is long. */
  text?: string | null
  children: ReactNode
}) {
  const full = wide || (text?.length ?? 0) > LONG_TEXT
  return (
    <div className={cn("min-w-0 space-y-0.5", full && "col-span-full")}>
      <dt className="text-muted-foreground">{label}</dt>
      <dd className="min-w-0 break-words">{children}</dd>
    </div>
  )
}
