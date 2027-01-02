import {
  autocompletion,
  type CompletionContext,
  type CompletionResult,
} from "@codemirror/autocomplete"
import type { Extension } from "@codemirror/state"
import { type EditorView, hoverTooltip, type Tooltip } from "@codemirror/view"

import { type WorkflowCatalogs, workflowCompletionsAt, workflowHoverAt } from "./workflow-help"

function completionSource(catalogs: WorkflowCatalogs) {
  return (context: CompletionContext): CompletionResult | null => {
    const match = workflowCompletionsAt(context.state.doc.toString(), context.pos, catalogs)
    if (!match) return null
    return {
      from: match.from,
      to: match.to,
      options: match.options.map((option) => ({
        label: option.label,
        detail: option.detail,
      })),
    }
  }
}

function hoverSource(catalogs: WorkflowCatalogs) {
  return (view: EditorView, pos: number): Tooltip | null => {
    const match = workflowHoverAt(view.state.doc.toString(), pos, catalogs)
    if (!match) return null
    return {
      pos: match.from,
      end: match.to,
      above: true,
      create() {
        const dom = document.createElement("div")
        dom.className = "cm-tooltip-workflow-help"
        dom.textContent = match.text
        return { dom }
      },
    }
  }
}

/** Autocomplete for a workflow document's keys, the values of them, and the names of the catalogs. */
export function workflowAutocomplete(catalogs: WorkflowCatalogs): Extension {
  return autocompletion({ override: [completionSource(catalogs)] })
}

/** Hover help for a workflow document's keys, its rank and gate words, and its skill names. */
export function workflowHover(catalogs: WorkflowCatalogs): Extension {
  return hoverTooltip(hoverSource(catalogs))
}
