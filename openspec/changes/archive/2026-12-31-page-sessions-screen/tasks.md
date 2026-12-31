## 1. The paged read

- [x] 1.1 Read pages of 50 with every filter in the request; verify with `sessions-page.test.tsx` "asks the daemon for %s, in one request" and "opens on one page of the newest sessions, and counts them against the daemon's total"
- [x] 1.2 Merge the hosts in one order; verify with `hosts.test.tsx` "keeps one order over the hosts, and holds an older row until the pages between are read"
- [x] 1.3 Read past pages with no row to show; verify with `sessions-page.test.tsx` "hides the sessions that only wait for the user, and reads past a page with no other"
- [x] 1.4 Read the picked hosts, and every session of a chip; verify with `hosts.test.tsx` "reads under the pick %s that host alone, which lists what it runs" and "shows every session of a goal chip under a worker pick, and names the host of each outside it"

## 2. The screen

- [x] 2.1 Read the next page at the end of the table; verify with `sessions-tables.browser.test.tsx` "reads one more page each time the reader scrolls to the end of the Sessions screen"
- [x] 2.2 Show a page that loads and one that fails; verify with `sessions-page.test.tsx` "reads the next page from the end of the last one, and says that it loads" and "says at the end of the table that a page failed, keeps the rows, and reads it again on Retry"
- [x] 2.3 Show the error of a refused filter; verify with `sessions-page.test.tsx` "shows the daemon's error for a relative directory, and not an empty list"
- [x] 2.4 Memoize the rows, and read nothing for a closed row menu; verify with `sessions-page.test.tsx` "draws only the row of a session that an event moves" and "reads the task and the goal of a row's menu only once the menu opens"

## 3. The event patch

- [x] 3.1 Patch the loaded pages and the total; verify with the cases of `dispatch.test.ts` under "in a paged list"
- [x] 3.2 Hold the events of a read until it ends; verify with `dispatch.test.ts` "patches a list once its read ends, and starts no other read for the events in it" and "keeps the pages of a list whose next page is read, and reads that page once"
- [x] 3.3 Flip an optimistic status on a page; verify with `queries.test.ts` "flips the row on its page of a paged list, and puts it back"

## 4. The conventions

- [x] 4.1 State the query keys and the event handling in `ui/AGENTS.md`; verify that each symbol it names exists
