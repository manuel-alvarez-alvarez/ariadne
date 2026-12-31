## Context

`GET /v1/sessions` already filters, orders and pages. The task lists already use
one infinite query for each host (`useHostPages`). The proposal has the reason
for the change, and the delta has the behavior.

## Goals / Non-Goals

**Goals:** the requests, the drawn rows and the work of an event do not grow with
the number of sessions.

**Non-Goals:** a virtual list library, and a host filter in the daemon.

## Decisions

- **A separate cache entry for pages.** `qk.sessions.pages` ends in `"pages"`
  under the same `lists` prefix. The panels, the board and the palette keep their
  whole lists. One entry for both would hold two shapes.
- **Each page keeps the place of its last row.** The cursor is opaque, and the
  last row can move. The stored place says whether an event belongs on a loaded
  page, and how far the merged order of the hosts is known. The alternative, the
  last row that is loaded, moves with each event.
- **Events wait for a read, and start none.** A new read for each event in a read
  never ends while agents work. The newest event of a session is its newest row,
  so the patch after the read is right for an answer from before or after it.
- **The patch writes the data alone.** A normal cache write also clears the error
  of a page that failed, and copies each row that shifts. With the same row
  objects, a memoized row is not drawn again.
- **`live` without `all`.** The daemon takes one status, and lists the three live
  ones when the request has no `all`. A `since` bound lifts its default week.

- **A small window of rows, with no library.** `WindowBody` measures each row that
  it mounts and puts a space in place of the others. The columns get fixed widths,
  because the browser would size them by the mounted rows. A cap on the loaded
  pages would be simpler, but the reader could not get to the older sessions.
- **One page for each full read.** The query takes `pages: 1`, so a gap in the
  stream does not read every page again. An action on a session then patches the
  lists with its answer: a read would take the reader back to the first page.
- **Three pages without a row.** The daemon cannot leave out `waiting_user`, so a
  host with thousands of such sessions would be read to its end. After three pages
  the reader decides.
- **The total after a next page.** The daemon counts at some moment among the
  events of the read. An answer between the old total and the one with every event
  has some of them, so all of them count. Any other answer tells of a change with
  no event, and it stays.
- **An index of each cached list.** It has the rows by id, and moves along with each
  patch and each page that lands, which adds its own rows alone. The order finds the
  page and the place of a row by halves. The whole lists of the board and the palette stay arrays, which their readers
  need, so a patch copies one: that took 0.02 to 0.13 ms for 10,000 sessions.
- **Rows in blocks.** One array of all the rows, made and sorted again for each
  event, cost 15 ms more at 5,000 loaded sessions than at 50. Blocks of at most 100
  rows stay the same objects while their rows do, so an event costs the one or two
  blocks that it changes, in the merge of the hosts and in the heights of the window.
  A page that lands together with an event is added the same way, with no new sort.
  A focused row that left can only have been in a block that changed, so the search
  for it skips the others.
- **Cached pages that split and join.** Events move rows to the first page, which
  would come to hold every loaded session. A page of more than 100 rows is cut in
  two, and a short one joins the next. `pageParams` stays as it was read, so it says
  how many pages the app read.
- **A kill is written as an event.** To change only the status in the caches, and the
  lists later, lost what the session was before. Then no list could tell whether its
  total had the session.

## Risks / Trade-offs

- An event of a session that no page or detail holds cannot say whether the total
  had it → the total stays, and the next page corrects it.
- A next page that counts as many sessions as the list had can come from before the
  events of its read, or from after them with a change that no session event tells,
  such as a new title of a task → the app takes the first, which is far more common,
  and the next page corrects the other.
- A search needs a title, which an event does not carry → it comes from the
  cached session, task, goal or pull request. With none, the session joins the
  list at its next read.
- A host that fails its next page could hold back the rows of the others → it
  holds none back until **Retry** reads that page.
