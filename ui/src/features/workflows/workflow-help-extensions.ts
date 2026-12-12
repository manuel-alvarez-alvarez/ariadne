import {
  autocompletion,
  type CompletionContext,
  type CompletionResult,
} from "@codemirror/autocomplete"
import type { Extension } from "@codemirror/state"
import { type EditorView, hoverTooltip, type Tooltip } from "@codemirror/view"

import { type SkillOption, workflowCompletionsAt, workflowHoverAt } from "./workflow-help"

function completionSource(skills: SkillOption[]) {
  return (context: CompletionContext): CompletionResult | null => {
    const match = workflowCompletionsAt(context.state.doc.toString(), context.pos, skills)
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

function hoverSource(skills: SkillOption[]) {
  return (view: EditorView, pos: number): Tooltip | null => {
    const match = workflowHoverAt(view.state.doc.toString(), pos, skills)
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

/** Autocomplete for a workflow document's keys, rank and gate words, and skill names. */
export function workflowAutocomplete(skills: SkillOption[]): Extension {
  return autocompletion({ override: [completionSource(skills)] })
}

/** Hover help for a workflow document's keys, rank band and gate words, and skill names. */
export function workflowHover(skills: SkillOption[]): Extension {
  return hoverTooltip(hoverSource(skills))
}
