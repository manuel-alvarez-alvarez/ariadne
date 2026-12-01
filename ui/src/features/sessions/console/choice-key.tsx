/**
 * The number of a question choice as one small muted keycap. Its width is
 * fixed and its digits are tabular, so the labels of all choices start at one
 * column. It sits on the first line of a label that wraps.
 */
export function ChoiceKey({ n }: { n: number }) {
  return (
    <kbd
      aria-hidden
      data-choice-key
      className="inline-flex h-5 w-6 shrink-0 items-center justify-center rounded border bg-muted font-mono text-xs text-muted-foreground tabular-nums"
    >
      {n}
    </kbd>
  )
}
