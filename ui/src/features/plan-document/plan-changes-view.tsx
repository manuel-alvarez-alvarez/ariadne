/**
 * Unified difference view between two revisions of a plan document, built on
 * CodeMirror's `@codemirror/merge` (`unifiedMergeView`) so it stays readable
 * inside narrow side panels (down to ~34rem) with every added and deleted line
 * wrapped instead of scrolling sideways.
 */

import { markdown } from "@codemirror/lang-markdown"
import { defaultHighlightStyle, syntaxHighlighting } from "@codemirror/language"
import { unifiedMergeView } from "@codemirror/merge"
import { EditorState } from "@codemirror/state"
import { oneDarkHighlightStyle } from "@codemirror/theme-one-dark"
import { EditorView, lineNumbers } from "@codemirror/view"
import { useTheme } from "next-themes"
import { useEffect, useRef } from "react"

const changesTheme = EditorView.theme({
  "&": {
    height: "100%",
    width: "100%",
    maxWidth: "100%",
    border: "1px solid var(--border)",
    borderRadius: "0.375rem",
    backgroundColor: "transparent",
    color: "var(--foreground)",
    fontSize: "12px",
  },
  "&.cm-focused": { outline: "none" },
  ".cm-scroller": {
    fontFamily: "var(--font-mono)",
    lineHeight: "1.55",
    overflow: "auto",
  },
  ".cm-content": {
    padding: "0.5rem 0",
    minWidth: "0",
    maxWidth: "100%",
  },
  ".cm-line": {
    padding: "0 0.75rem",
    overflowWrap: "anywhere",
  },
  ".cm-gutters": {
    backgroundColor: "var(--muted)",
    borderRight: "1px solid var(--border)",
    color: "var(--muted-foreground)",
    userSelect: "none",
  },
  ".cm-cursor, .cm-dropCursor": { display: "none" },
  "&.cm-merge-b .cm-changedLine": {
    backgroundColor: "var(--diff-add-soft)",
  },
  "&.cm-merge-b .cm-changedText": {
    background: "var(--diff-add-strong)",
  },
  ".cm-deletedChunk": {
    padding: "0 0.75rem",
    backgroundColor: "var(--diff-remove-soft)",
    whiteSpace: "pre-wrap",
    overflowWrap: "anywhere",
    wordBreak: "break-word",
  },
  ".cm-deletedChunk .cm-deletedLine": {
    whiteSpace: "pre-wrap",
    overflowWrap: "anywhere",
  },
  ".cm-deletedChunk .cm-deletedText": {
    background: "var(--diff-remove-strong)",
  },
  ".cm-deletedChunk del": {
    textDecoration: "none",
  },
  ".cm-collapsedLines": {
    padding: "0.25rem 0.75rem",
    background: "color-mix(in oklab, var(--muted) 60%, transparent)",
    color: "var(--muted-foreground)",
    borderTop: "1px solid var(--border)",
    borderBottom: "1px solid var(--border)",
    fontSize: "11px",
  },
})

export function PlanChangesView({
  original,
  current,
  label,
}: {
  original: string
  current: string
  label: string
}) {
  const { resolvedTheme } = useTheme()
  const dark = resolvedTheme === "dark"
  const host = useRef<HTMLDivElement | null>(null)
  const identical = original === current

  useEffect(() => {
    if (identical) return
    const parent = host.current
    if (!parent) return
    const view = new EditorView({
      parent,
      state: EditorState.create({
        doc: current,
        extensions: [
          EditorState.readOnly.of(true),
          EditorView.editable.of(false),
          EditorView.lineWrapping,
          lineNumbers(),
          markdown(),
          changesTheme,
          EditorView.darkTheme.of(dark),
          syntaxHighlighting(dark ? oneDarkHighlightStyle : defaultHighlightStyle),
          EditorView.contentAttributes.of({ "aria-label": label }),
          unifiedMergeView({
            original,
            highlightChanges: true,
            gutter: true,
            mergeControls: false,
            collapseUnchanged: { margin: 3, minSize: 4 },
          }),
        ],
      }),
    })
    return () => view.destroy()
  }, [original, current, dark, label, identical])

  if (identical) {
    return (
      <section
        aria-label={label}
        className="flex min-h-24 flex-1 items-center justify-center rounded-md border px-4 py-6 text-muted-foreground text-sm"
      >
        No differences between these revisions.
      </section>
    )
  }

  return <div ref={host} className="min-h-0 w-full min-w-0 flex-1 overflow-hidden" />
}
