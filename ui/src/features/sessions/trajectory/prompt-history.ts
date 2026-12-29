/**
 * The prompt history of the input (008, rules 44 and 49): the prompts typed
 * at the console, which Up and Down walk once the caret is on the first or
 * the last row of the box. The draft comes back after the newest prompt.
 */

import type { TurnDto } from "@/api"

import { contentText, promptText, sentIntoTurn } from "./store"

/** The prompts typed at a console in `turns`, oldest first: a daemon prompt is not one. */
export function typedPrompts(turns: readonly TurnDto[]): string[] {
  const prompts: string[] = []
  for (const turn of turns) {
    const prompt = turn.prompt
    if (prompt && (prompt.source ?? "console") === "console") {
      const text = promptText(prompt)
      if (text.length > 0) prompts.push(text)
    }
    for (const message of sentIntoTurn(turn)) {
      const text = contentText(message.content)
      if (text.length > 0) prompts.push(text)
    }
  }
  return prompts
}

/**
 * The history of the console: the prompts the turns hold, then the prompts
 * sent here that no turn holds yet. A sent prompt joins once it is sent and
 * leaves once the prompts the turns hold end with it.
 */
export function withSent(typed: readonly string[], sent: readonly string[]): string[] {
  let confirmed = 0
  for (let count = sent.length; count >= 0; count -= 1) {
    const head = sent.slice(0, count)
    if (
      head.length <= typed.length &&
      head.every((one, at) => one === typed[typed.length - head.length + at])
    ) {
      confirmed = count
      break
    }
  }
  return [...typed, ...sent.slice(confirmed)]
}

/** Where the caret of a box stands: on its first visual row, on its last, or both. */
export function caretRows(field: HTMLTextAreaElement): { first: boolean; last: boolean } {
  const caret = field.selectionStart
  if (field.selectionEnd !== caret) return { first: false, last: false }
  const before = field.value.slice(0, caret)
  const after = field.value.slice(caret)
  const count = rowCounter(field)
  if (!count) return { first: !before.includes("\n"), last: !after.includes("\n") }
  try {
    return { first: count.rows(before) <= 1, last: count.rows(field.value) === count.rows(before) }
  } finally {
    count.done()
  }
}

/**
 * A counter of the visual rows a text takes in the box, by a hidden mirror of
 * its width and font; `undefined` where the box has no layout.
 */
function rowCounter(field: HTMLTextAreaElement) {
  const style = getComputedStyle(field)
  const line = Number.parseFloat(style.lineHeight)
  if (!(line > 0) || !(field.clientWidth > 0)) return undefined
  const mirror = document.createElement("div")
  for (const name of [
    "fontFamily",
    "fontSize",
    "fontWeight",
    "letterSpacing",
    "lineHeight",
    "paddingLeft",
    "paddingRight",
    "borderLeftWidth",
    "borderRightWidth",
    "tabSize",
  ] as const)
    mirror.style[name] = style[name]
  mirror.style.boxSizing = "border-box"
  mirror.style.width = `${field.offsetWidth}px`
  mirror.style.whiteSpace = "pre-wrap"
  mirror.style.overflowWrap = "break-word"
  mirror.style.position = "absolute"
  mirror.style.visibility = "hidden"
  mirror.style.left = "-9999px"
  document.body.append(mirror)
  return {
    rows(text: string) {
      // A trailing line break needs a character, or the row after it has no height.
      mirror.textContent = `${text}\u200b`
      return Math.max(1, Math.round(mirror.clientHeight / line))
    },
    done: () => mirror.remove(),
  }
}
