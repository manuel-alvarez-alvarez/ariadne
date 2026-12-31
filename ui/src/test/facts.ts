/** The facts blocks under `root`, as a test reads them: each label, in order, with its value. */
export function factsOf(root: ParentNode = document): Map<string, HTMLElement> {
  return new Map(
    [...root.querySelectorAll("dl dt")].map((label) => [
      label.textContent ?? "",
      label.nextElementSibling as HTMLElement,
    ]),
  )
}

/** The labels of the first facts block under `root`. */
export function factLabels(root: ParentNode = document): string[] {
  return [...(root.querySelector("dl")?.querySelectorAll("dt") ?? [])].map(
    (label) => label.textContent ?? "",
  )
}

/** Whether a fact takes the full width of its block. */
export function isWide(value: HTMLElement | undefined): boolean {
  return value?.parentElement?.classList.contains("col-span-full") ?? false
}
