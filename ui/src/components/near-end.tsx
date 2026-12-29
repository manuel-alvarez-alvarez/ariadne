import { useEffect, useRef } from "react"

/** How close to the end of the list the next page starts to load. */
const NEAR_END_MARGIN = "0px 0px 400px 0px"

/**
 * A mark under a list that asks for the next page once it scrolls within
 * {@link NEAR_END_MARGIN} of the view. The observer is made again for each
 * new page: a mark still in view after a short page reports it at once.
 */
export function NearEnd({
  armed,
  pages,
  onReach,
}: {
  armed: boolean
  pages: number
  onReach: () => void
}) {
  const mark = useRef<HTMLDivElement>(null)
  const reach = useRef(onReach)
  reach.current = onReach
  // A new page is a new observer, which reports where the mark is now.
  // biome-ignore lint/correctness/useExhaustiveDependencies: `pages` re-arms the observer
  useEffect(() => {
    const node = mark.current
    if (!armed || !node || typeof IntersectionObserver === "undefined") return
    const observer = new IntersectionObserver(
      (entries) => {
        if (entries.some((entry) => entry.isIntersecting)) reach.current()
      },
      { rootMargin: NEAR_END_MARGIN },
    )
    observer.observe(node)
    return () => observer.disconnect()
  }, [armed, pages])
  return <div ref={mark} aria-hidden="true" />
}
