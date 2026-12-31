/**
 * The first place in an ordered list that `isBefore` does not hold for, or
 * `length` where it holds for all. It looks at few places of a long list, by
 * halves: every place before the answer must be before, and none after it.
 */
export function firstPlace(length: number, isBefore: (index: number) => boolean): number {
  let low = 0
  let high = length
  while (low < high) {
    const middle = (low + high) >> 1
    if (isBefore(middle)) low = middle + 1
    else high = middle
  }
  return low
}
