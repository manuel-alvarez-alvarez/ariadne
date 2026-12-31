/**
 * The end of a list that has pages left. A scroll to the end loads the
 * next page, and so does the button, which a list too short to scroll needs.
 *
 * The mark works only after a scroll, and one scroll loads one page: a list
 * that opens with its end in view must not read page after page on its own.
 *
 * A page asked for while the list is read again waits for that read: to start
 * at once would cancel the read, and lose what it was started for.
 */

import { useEffect, useRef, useState } from "react"

import type { MorePages } from "@/api"
import { NearEnd } from "@/components/near-end"
import { Button } from "@/components/ui/button"

export function MoreRows({
  lists,
  what,
}: {
  lists: MorePages
  /** What a page holds, lower case: "tasks", "sessions". */
  what: string
}) {
  const box = useRef<HTMLDivElement>(null)
  const [scrolled, setScrolled] = useState(false)
  const [asked, setAsked] = useState(false)
  const { hasNextPage, isFetching } = lists
  const fetchNextPage = useRef(lists.fetchNextPage)
  fetchNextPage.current = lists.fetchNextPage
  useEffect(() => {
    if (!asked || isFetching) return
    setAsked(false)
    if (hasNextPage) fetchNextPage.current()
  }, [asked, isFetching, hasNextPage])
  useEffect(() => {
    if (!hasNextPage) return
    // A scroll event does not bubble, so the scroll of the box around this
    // list is heard on its way down.
    const onScroll = (event: Event) => {
      if (event.target instanceof Node && event.target.contains(box.current)) setScrolled(true)
    }
    document.addEventListener("scroll", onScroll, { capture: true, passive: true })
    return () => document.removeEventListener("scroll", onScroll, { capture: true })
  }, [hasNextPage])

  if (!hasNextPage) return null
  function load() {
    setScrolled(false)
    setAsked(true)
  }
  const loading = asked || lists.isFetchingNextPage
  return (
    <div ref={box} className="col-span-full flex flex-col items-center py-2">
      <Button
        variant="ghost"
        size="sm"
        disabled={loading}
        onClick={load}
        className="text-muted-foreground"
      >
        {loading ? `Loading more ${what}…` : `Load more ${what}`}
      </Button>
      <NearEnd armed={scrolled && !loading && !isFetching} pages={lists.pages} onReach={load} />
    </div>
  )
}
