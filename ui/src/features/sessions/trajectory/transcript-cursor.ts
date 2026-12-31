/**
 * The transcript cursor of the terminal console (sessions-terminals-and-logs,
 * "Cursor keys of the transcript") over the
 * items of the DOM. Each block that the cursor selects has one stable key,
 * its `data-item` (desktop-app, "Key of each transcript item"), so the cursor is a key: it stays on
 * its
 * item while the stream changes the items, and goes to the nearest drawn item
 * when its item is gone, first the item above it.
 */

/** The attribute that marks the item at the cursor. */
export const CURSOR_ATTRIBUTE = "data-cursor"

/** The elements of the items drawn in `box`, in order; the first element of a key wins. */
function itemElements(box: Element): HTMLElement[] {
  const seen = new Set<string>()
  const items: HTMLElement[] = []
  for (const element of box.querySelectorAll<HTMLElement>("[data-item]")) {
    const key = element.dataset.item
    if (!key || seen.has(key)) continue
    seen.add(key)
    items.push(element)
  }
  return items
}

/** The keys of the items drawn in `box`, in order. */
export function itemKeys(box: Element): string[] {
  return itemElements(box).map((element) => element.dataset.item as string)
}

/** The element of an item, by its key. */
export function itemElement(box: Element, key: string): HTMLElement | null {
  return box.querySelector<HTMLElement>(`[data-item="${CSS.escape(key)}"]`)
}

/** The key of the item around an item: a step's run, a group's run. */
export function parentKey(element: Element): string | undefined {
  return element.parentElement?.closest<HTMLElement>("[data-item]")?.dataset.item
}

/**
 * The key the cursor goes to when its item is gone: the nearest drawn item
 * above it in the order it was last drawn in, else the nearest below.
 */
export function nearestKey(
  gone: string,
  before: readonly string[],
  drawn: ReadonlySet<string>,
): string | undefined {
  const at = before.indexOf(gone)
  if (at === -1) return undefined
  for (let up = at - 1; up >= 0; up -= 1) {
    const key = before[up]
    if (key !== undefined && drawn.has(key)) return key
  }
  for (let down = at + 1; down < before.length; down += 1) {
    const key = before[down]
    if (key !== undefined && drawn.has(key)) return key
  }
  return undefined
}

/** The control that opens or closes the item itself, not an item inside it. */
export function toggleOf(element: HTMLElement, expanded: boolean): HTMLElement | null {
  for (const control of element.querySelectorAll<HTMLElement>("[aria-expanded]")) {
    if (control.closest("[data-item]") !== element) continue
    if ((control.getAttribute("aria-expanded") === "true") === expanded) return control
  }
  return null
}

/** The Raw control of the call in an item, not one of an item inside it. */
export function rawControlOf(element: HTMLElement): HTMLElement | null {
  for (const control of element.querySelectorAll<HTMLElement>("button[aria-pressed]")) {
    if (control.closest("[data-item]") !== element) continue
    if (control.getAttribute("aria-label") === "Raw") return control
  }
  return null
}

/** The text of an item as drawn, where the console has no source text for it. */
export function drawnText(element: HTMLElement): string {
  // innerText keeps the line breaks of the drawn item, which textContent loses.
  // biome-ignore lint/performance/useDomNodeTextContent: a copy keeps its lines
  return (element.innerText ?? element.textContent ?? "").trim()
}
