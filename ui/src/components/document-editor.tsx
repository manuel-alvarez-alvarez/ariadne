import { defaultHighlightStyle, syntaxHighlighting } from "@codemirror/language"
import { type Diagnostic, lintGutter, setDiagnostics } from "@codemirror/lint"
import { Compartment, EditorState, type Extension } from "@codemirror/state"
import { oneDarkHighlightStyle } from "@codemirror/theme-one-dark"
import { EditorView, lineNumbers } from "@codemirror/view"
import { useTheme } from "next-themes"
import { useEffect, useRef } from "react"

/** One thing the daemon found wrong, on the one-based `line` that holds it. */
export interface LineProblem {
  line: number
  message: string
}

const editorTheme = EditorView.theme({
  "&": {
    height: "100%",
    border: "1px solid var(--input)",
    borderRadius: "0.375rem",
    fontSize: "12px",
  },
  "&.cm-focused": { outline: "2px solid var(--ring)", outlineOffset: "2px" },
  ".cm-scroller": { fontFamily: "var(--font-mono)", lineHeight: "1.55", overflow: "auto" },
  ".cm-content": { minHeight: "12rem", padding: "0.5rem 0" },
  ".cm-line": { padding: "0 0.75rem" },
  ".cm-gutters": {
    backgroundColor: "var(--muted)",
    borderRight: "1px solid var(--border)",
    color: "var(--muted-foreground)",
  },
  ".cm-lintRange-error": {
    backgroundImage: "none",
    textDecoration: "underline wavy var(--destructive)",
  },
})
const noExtensions: Extension = []

function colorTheme(dark: boolean): Extension {
  return [
    EditorView.darkTheme.of(dark),
    syntaxHighlighting(dark ? oneDarkHighlightStyle : defaultHighlightStyle),
  ]
}

/**
 * A document in a code editor, with a mark on the line of each problem. The
 * marks move with the text as it is edited, until `problems` changes: keep
 * that array the same one while what it says is the same.
 */
export function DocumentEditor({
  value,
  onChange,
  language,
  problems,
  id,
  labelId,
  extensions = noExtensions,
}: {
  value: string
  onChange: (value: string) => void
  /** Read when the editor mounts. */
  language: Extension
  problems: readonly LineProblem[]
  id: string
  labelId: string
  extensions?: Extension
}) {
  const { resolvedTheme } = useTheme()
  const dark = resolvedTheme === "dark"
  const host = useRef<HTMLDivElement | null>(null)
  const view = useRef<EditorView | null>(null)
  const document = useRef(value)
  const onDocumentChange = useRef(onChange)
  const theme = useRef(new Compartment())
  const extraExtensions = useRef(new Compartment())
  const editorConfig = useRef({ dark, language, extensions, id, labelId })
  document.current = value
  onDocumentChange.current = onChange
  editorConfig.current = { dark, language, extensions, id, labelId }

  useEffect(() => {
    const parent = host.current
    if (!parent) return
    const editor = new EditorView({
      parent,
      state: EditorState.create({
        doc: document.current,
        extensions: [
          lineNumbers(),
          editorConfig.current.language,
          editorTheme,
          theme.current.of(colorTheme(editorConfig.current.dark)),
          lintGutter(),
          EditorView.contentAttributes.of({
            id: editorConfig.current.id,
            "aria-labelledby": editorConfig.current.labelId,
            spellcheck: "false",
          }),
          EditorView.updateListener.of((update) => {
            if (update.docChanged) onDocumentChange.current(update.state.doc.toString())
          }),
          extraExtensions.current.of(editorConfig.current.extensions),
        ],
      }),
    })
    view.current = editor
    return () => {
      view.current = null
      editor.destroy()
    }
  }, [])

  useEffect(() => {
    view.current?.dispatch({ effects: theme.current.reconfigure(colorTheme(dark)) })
  }, [dark])

  useEffect(() => {
    view.current?.dispatch({ effects: extraExtensions.current.reconfigure(extensions) })
  }, [extensions])

  useEffect(() => {
    const editor = view.current
    if (!editor || editor.state.doc.toString() === value) return
    editor.dispatch({ changes: { from: 0, to: editor.state.doc.length, insert: value } })
  }, [value])

  useEffect(() => {
    const editor = view.current
    if (!editor) return
    const { doc } = editor.state
    const diagnostics = problems.map(({ line, message }): Diagnostic => {
      const { from, to } = doc.line(Math.min(Math.max(line, 1), doc.lines))
      return { from, to, severity: "error", message }
    })
    editor.dispatch(setDiagnostics(editor.state, diagnostics))
  }, [problems])

  return <div ref={host} className="min-h-48 flex-1" />
}
