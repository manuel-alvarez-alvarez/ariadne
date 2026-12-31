## 1. The paged read

- [x] 1.1 Read pages of 50 with every filter in the request; verify with `sessions-page.test.tsx` "asks the daemon for %s, in one request" and "opens on one page of the newest sessions, and counts them against the daemon's total"
- [x] 1.2 Merge the hosts in one order; verify with `hosts.test.tsx` "keeps one order over the hosts, and holds an older row until the pages between are read"
- [x] 1.3 Read past pages with no row to show; verify with `sessions-page.test.tsx` "hides the sessions that only wait for the user, and reads past a page with no other" and "stops after three more pages that show nothing, and reads on when the reader asks"
- [x] 1.4 Read the picked hosts, and every session of a chip; verify with `hosts.test.tsx` "reads under the pick %s that host alone, which lists what it runs" and "shows every session of a goal chip under a worker pick, and names the host of each outside it"
- [x] 1.5 Read one page after a gap in the stream; verify with `sessions-page.test.tsx` "reads one page after a gap in the stream, whatever was loaded before it"
- [x] 1.6 Count a search by the daemon; verify with `sessions-page.test.tsx` "places the Sessions search, filters, clear button and count in the header"

## 2. The screen

- [x] 2.1 Read the next page at the end of the table; verify with `sessions-tables.browser.test.tsx` "reads one more page each time the reader scrolls to the end of the Sessions screen"
- [x] 2.2 Show a page that loads and one that fails; verify with `sessions-page.test.tsx` "reads the next page from the end of the last one, and says that it loads" and "says at the end of the table that a page failed, keeps the rows, and reads it again on Retry"
- [x] 2.3 Show the error of a refused filter; verify with `sessions-page.test.tsx` "shows the daemon's error for a relative directory, and not an empty list"
- [x] 2.4 Memoize the rows, and read nothing for a closed row menu; verify with `sessions-page.test.tsx` "draws only the row of a session that an event moves" and "reads the task and the goal of a row's menu only once the menu opens"
- [x] 2.5 Mount only the rows near the window, and keep the focused one; verify with `sessions-tables.browser.test.tsx` "mounts the rows near the window alone, and keeps the row that has the focus"
- [x] 2.6 Read the title of a task that no list gave; verify with `sessions-page.test.tsx` "reads the title of the task of a session that an event added"
- [x] 2.7 Keep the rows in blocks; verify with `row-blocks.test.ts` "stays equal to a new sort over many events, in blocks that stay small", "finds the one row that moved when its page was split or joined to another", "adds a page that landed together with an event, and keeps the blocks before it", "looks at few of %i rows to move the one near the end" and `sessions-tables.browser.test.tsx` "does the same work for an event with 1,000 and with 5,000 loaded sessions"

## 3. The event patch

- [x] 3.1 Patch the loaded pages and the total; verify with the cases of `dispatch.test.ts` under "in a paged list"
- [x] 3.2 Hold the events of a read until it ends; verify with `dispatch.test.ts` "patches a list once its read ends, and starts no other read for the events in it" and "keeps the pages of a list whose next page is read, and reads that page once"
- [x] 3.3 Write a kill as an event, and take it back when the daemon refuses; verify with `queries.test.ts` "moves the totals of a kill once, with the answer and the event after it", "moves the totals of a kill once, with the event before the answer" and "puts the totals back when the daemon refuses a kill of a session known by its %s"
- [x] 3.4 Take the title and the total from the answer of a read; verify with `dispatch.test.ts` "takes the title of a searched session from the answer of the read", "keeps the title that was known at the event, where the answer has no such row" and the cases of "after a next page, %s"
- [x] 3.5 Go through a cached list once; verify with `dispatch.test.ts` "goes through a whole list for its first event alone", "goes through %i loaded rows for the first event alone", "goes through the page that lands on %i loaded rows, and not through those rows", "looks at few of the pages of %i loaded rows for one event", "keeps the order past a page that events emptied before the next one landed" and "keeps each page short while events move every session to the top"
- [x] 3.6 Patch the lists with the answer of an action; verify with `sessions-page.test.tsx` "keeps the loaded pages after a kill, and reads no list again" and `session-actions.test.tsx` "keeps a kill in a list whose first read answers from before it"

## 4. The conventions

- [x] 4.1 State the query keys and the event handling in `ui/AGENTS.md`; verify that each symbol it names exists
