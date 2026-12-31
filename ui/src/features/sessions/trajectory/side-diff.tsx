/**
 * One file of an edit with its two sides next to each other, for a wide pane
 * (desktop-app, "Edit in two columns on a wide pane"). Each row pairs an old line with the new line
 * that takes its
 * place: a run of deleted lines pairs with the run of added lines after it, and
 * a context line shows on both sides. A narrow pane shows the current diff
 * (`DiffEditor`) in its place.
 */

import { Fragment } from "react"

import { cn } from "@/lib/format"

import type { DiffFile } from "../../tasks/diff-parse"

type Side = { number: number; text: string } | null
type Row = { old: Side; new: Side; kind: "context" | "change" }

/** The rows of a hunk: context lines on both sides, and each change run paired. */
function rowsOf(hunk: DiffFile["hunks"][number]): Row[] {
  const rows: Row[] = []
  let oldLine = hunk.oldStart
  let newLine = hunk.newStart
  let dels: Side[] = []
  let adds: Side[] = []
  const flush = () => {
    for (let index = 0; index < Math.max(dels.length, adds.length); index += 1)
      rows.push({ old: dels[index] ?? null, new: adds[index] ?? null, kind: "change" })
    dels = []
    adds = []
  }
  for (const line of hunk.lines) {
    if (line.kind === "del") {
      if (adds.length > 0) flush()
      dels.push({ number: oldLine, text: line.text })
      oldLine += 1
    } else if (line.kind === "add") {
      adds.push({ number: newLine, text: line.text })
      newLine += 1
    } else {
      flush()
      rows.push({
        old: { number: oldLine, text: line.text },
        new: { number: newLine, text: line.text },
        kind: "context",
      })
      oldLine += 1
      newLine += 1
    }
  }
  flush()
  return rows
}

function Cell({ side, tint, at }: { side: Side; tint: string; at: "old" | "new" }) {
  return (
    <>
      <span className="select-none px-2 text-right text-muted-foreground">{side?.number}</span>
      <span
        data-diff-side={at}
        className={cn("min-w-0 pr-2 break-all whitespace-pre-wrap", side ? tint : "bg-muted/40")}
      >
        {side?.text}
      </span>
    </>
  )
}

export function SideBySideDiff({ file }: { file: DiffFile }) {
  return (
    <div
      data-side-diff={file.path}
      className="grid grid-cols-[auto_minmax(0,1fr)_auto_minmax(0,1fr)] font-mono text-xs leading-5"
    >
      {file.hunks.map((hunk) => (
        <Fragment key={hunk.header}>
          <div className="col-span-4 bg-muted/60 px-2 text-muted-foreground">{hunk.header}</div>
          {rowsOf(hunk).map((row, index) => (
            // The rows of a hunk never reorder: their place is their key.
            // biome-ignore lint/suspicious/noArrayIndexKey: the rows of a hunk are fixed
            <div key={index} className="col-span-4 grid grid-cols-subgrid">
              <Cell
                side={row.old}
                at="old"
                tint={row.kind === "change" ? "bg-diff-remove-soft" : ""}
              />
              <Cell
                side={row.new}
                at="new"
                tint={row.kind === "change" ? "bg-diff-add-soft" : ""}
              />
            </div>
          ))}
        </Fragment>
      ))}
    </div>
  )
}
