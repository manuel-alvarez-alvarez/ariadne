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
- **An index of a whole list.** The board and the palette keep every session in one
  array. Its rows by id are gone through once after a read and move along with each
  patch, and the order finds the place of a row.

## Risks / Trade-offs

- An event of a session that no page or detail holds cannot say whether the total
  had it → the total stays, and the next page corrects it.
- A search needs a title, which an event does not carry → it comes from the
  cached session, task, goal or pull request. With none, the session joins the
  list at its next read.
- A host that fails its next page could hold back the rows of the others → it
  holds none back until **Retry** reads that page.
