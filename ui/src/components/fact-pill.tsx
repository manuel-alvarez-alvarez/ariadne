/**
 * One fact of a table row as a pill: a tint, an icon and the word of its value.
 * The Forge pull request table, the repositories table and the hosts table draw
 * their facts with it.
 */

import type { LucideIcon } from "lucide-react"
import type { ReactNode } from "react"

import { StatusBadge } from "@/components/status-badge"

/**
 * One fact of a table row: its word, its shape and its colour. The colour is the
 * tint and the text of a pill, or the text colour of a state icon.
 */
export type Mark = { label: string; icon: LucideIcon; tone: string }

/** The pill's name and its hint both say the fact and its value. */
export function FactPill({
  fact,
  mark,
  detail,
  explanation,
  hintTabIndex,
  to,
  trailing,
}: {
  fact: string
  mark: Mark
  /** The part of the value that the pill draws as its icon and its tint alone. */
  detail?: string
  /** What the hint says after the fact and its value. */
  explanation?: ReactNode
  /** The hint's tab stop: `-1` where the row is the tab stop. */
  hintTabIndex?: number
  /** Where the pill leads, for a fact with a page. */
  to?: string
  trailing?: ReactNode
}) {
  const { icon: Icon, label, tone } = mark
  const name = `${fact}: ${label}${detail ? `, ${detail}` : ""}`
  return (
    <StatusBadge
      label={label}
      icon={<Icon aria-hidden="true" className="size-3 shrink-0" />}
      tone={tone}
      ariaLabel={name}
      hint={
        explanation ? (
          <span className="flex min-w-0 flex-col gap-0.5">
            <span className="font-medium">{name}</span>
            {explanation}
          </span>
        ) : (
          name
        )
      }
      hintTabIndex={hintTabIndex}
      to={to}
      truncate
      trailing={trailing}
      className="gap-1"
    />
  )
}
