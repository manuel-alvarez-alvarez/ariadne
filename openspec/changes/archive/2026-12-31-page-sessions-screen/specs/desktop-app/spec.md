## ADDED Requirements

### Requirement: Next page of the Sessions screen
The Sessions screen SHALL read the next page when the reader scrolls to the end
of the table or presses "Load more sessions" there. One scroll or one press
reads one page of each host that has more sessions.

#### Scenario: A scroll to the end
- **GIVEN** a host with 130 sessions, and 50 of them in the table
- **WHEN** the reader scrolls to the end of the table
- **THEN** the table has 100 sessions
- **AND** the app has read two pages, and it reads no third page

#### Scenario: A scroll that does not get to the end
- **GIVEN** a table with 50 of 130 sessions
- **WHEN** the reader scrolls down one third of it
- **THEN** the app reads no page

#### Scenario: The last page
- **GIVEN** a table with 100 of 130 sessions
- **WHEN** the reader scrolls to the end
- **THEN** the table has 130 sessions, and "Load more sessions" is gone

### Requirement: Order of the sessions of several hosts
The Sessions screen SHALL keep the sessions of all the hosts in one order. While
a host has more pages, the screen shows no session of another host that is older
than the last page of that host, so a new page adds no row above the others.

#### Scenario: An older session of a host with no page left
- **GIVEN** `local`, whose first page ends on 18 November, and `box`, whose only
  page has sessions of 19 and 15 November
- **WHEN** the reader opens the screen under All hosts
- **THEN** the table ends with the session of 18 November
- **AND** the session of 15 November shows in its place after the next page of
  `local`

### Requirement: Loading state of the next sessions page
While the next page of the Sessions screen loads, the end of the table SHALL
read "Loading more sessions…".

#### Scenario: A page on its way
- **GIVEN** a table with 50 of 120 sessions
- **WHEN** the reader presses "Load more sessions" and the daemon did not answer
- **THEN** the button reads "Loading more sessions…"
- **AND** the 50 sessions stay in the table

### Requirement: Next sessions page that fails
When the next page of a host fails, the Sessions screen SHALL keep its rows and
show the error with **Retry** under the table. Only **Retry** reads that page
again.

#### Scenario: A page that fails and then loads
- **GIVEN** a table with 50 of 120 sessions, and a daemon that fails to answer
  the second page
- **WHEN** the reader asks for the next page
- **THEN** an alert under the table reads "Could not load more sessions" with
  the error of the daemon
- **AND** the 50 sessions stay in the table
- **AND** **Retry** reads the second page, and not the first one again

#### Scenario: An event after the failure
- **GIVEN** the alert of a page that failed
- **WHEN** a `session_updated` changes a session of the table
- **THEN** its row changes, and the alert stays

### Requirement: Sessions page with no row to show
When the loaded pages of the Sessions screen add no row, the app SHALL read the
next page with no scroll and no press, and stop after three such pages in a row.
"Load more sessions" then reads on, with the same limit.

#### Scenario: Two pages that show nothing
- **GIVEN** the filter **Needs attention**, and 120 sessions of which only one on
  the third page has a reason that the screen shows
- **WHEN** the reader opens the screen
- **THEN** the app reads the three pages, and the table has that session

#### Scenario: Many pages that show nothing
- **GIVEN** the filter **Needs attention**, and 1,000 sessions that all have the
  reason `waiting_user`
- **WHEN** the reader opens the screen
- **THEN** the app reads four pages and no fifth one
- **AND** the table reads "No session to show in the pages read so far."
- **AND** "Load more sessions" reads four more pages

### Requirement: Sessions pages after a gap in the stream
When the app reads a paged sessions list again after a gap in the stream, it
SHALL read the first page alone. The loaded rows stay until that page is there.

#### Scenario: A reconnect with three loaded pages
- **GIVEN** the Sessions screen with 150 of 200 sessions in the table
- **WHEN** the stream of the host connects again after a gap
- **THEN** the app sends one `GET /v1/sessions`, with no cursor
- **AND** the count then reads `50 of 200 sessions`

### Requirement: Mounted rows of the Sessions table
The Sessions table SHALL mount only the rows near the window, with a space in
place of the others, so the number of its rows does not grow with the number of
loaded sessions. A screen reader still gets the count of the rows and the place
of each one.

#### Scenario: A table of 600 sessions
- **GIVEN** a table with 600 loaded sessions
- **WHEN** the reader scrolls to its middle, its end and back
- **THEN** the view has each session of that place, one after another
- **AND** the table has fewer than 70 rows mounted at each place

#### Scenario: The columns during a scroll
- **WHEN** the reader scrolls a table with 600 loaded sessions
- **THEN** each column keeps its place and its width

#### Scenario: Many loaded sessions when the screen opens
- **GIVEN** 600 sessions that the app loaded before
- **WHEN** the reader opens the screen again
- **THEN** the app mounts fewer than 120 rows until the table shows, and never all
  of them

### Requirement: Work of a session event
The work of a session event on the Sessions screen SHALL NOT grow with the number
of loaded sessions.

#### Scenario: Five times as many sessions
- **GIVEN** a table with 1,000 loaded sessions, and one with 5,000
- **WHEN** a `session_updated` moves a session of each to the top
- **THEN** the app looks at about as many sessions for the second table as for the
  first one

#### Scenario: Sessions that moved to the top before
- **GIVEN** the two tables, after events moved nearly every session to the top
- **WHEN** one more `session_updated` moves a session
- **THEN** the work is about the same for both tables

#### Scenario: A focused session that leaves the list
- **GIVEN** the two tables under the status `running`, with the focus on a row
- **WHEN** a `session_updated` ends the session of that row
- **THEN** the work is about the same for both tables

### Requirement: Focused row outside the view
The Sessions table SHALL keep the row that last had the focus mounted, wherever
the reader scrolls.

#### Scenario: A scroll away from the focused row
- **GIVEN** the focus on the first of 600 rows
- **WHEN** the reader scrolls to the end
- **THEN** that row still has the focus

### Requirement: Session action in the cached sessions lists
A kill, a resume and a switch SHALL patch the cached sessions lists as an event
does (see "Session event in the cached sessions lists"), with no new read. A kill
does it before the daemon answers, and takes it back when the daemon refuses.

#### Scenario: A kill on the second page
- **GIVEN** a table with 100 of 120 sessions
- **WHEN** the user kills the session of row 81
- **THEN** its row reads **Exited**, and the table keeps its 100 sessions
- **AND** the app reads no sessions list

#### Scenario: A kill during the first read of a list
- **GIVEN** a sessions list whose first read has no answer
- **WHEN** the user kills a session, and then the read answers with it as `running`
- **THEN** the list has the session as `exited`
- **AND** the app has read the list once

#### Scenario: The totals of a kill
- **GIVEN** a list of the `running` sessions with a total of 7, a list of the
  `exited` ones with a total of 3, and a running session that no loaded page holds
- **WHEN** the user kills that session, and its answer and its event arrive in any
  order
- **THEN** the totals are 6 and 4

#### Scenario: A kill that the daemon refuses
- **GIVEN** the lists of the scenario before
- **WHEN** the daemon refuses the kill
- **THEN** the totals are 7 and 3 again

### Requirement: Sessions that need attention
Under the filter **Needs attention**, the Sessions screen SHALL ask the daemon
for `attention=true` and leave out the sessions with the reason `waiting_user`,
as the attention strip and the board badges do. The total of the count line
still has them.

#### Scenario: A session that waits for the user
- **GIVEN** 120 flagged sessions, of which 119 have `waiting_user`
- **WHEN** the reader picks **Needs attention**
- **THEN** the table has one session, and the count reads `1 of 120 sessions`

### Requirement: Error of a sessions filter
When the daemon refuses a filter, the Sessions screen SHALL show the error of
the daemon, and not an empty list.

#### Scenario: A relative directory
- **WHEN** the directory filter is `alpha`
- **THEN** the screen shows `dir is not an absolute path: alpha`
- **AND** it does not show `No sessions found.`

### Requirement: Rows that a session event draws again
A session event SHALL draw again only the row of its session on the Sessions
screen.

#### Scenario: A session that moves to the top
- **GIVEN** a table with 50 sessions
- **WHEN** a `session_updated` gives the session of row 31 the newest activity
- **THEN** its row is the first one
- **AND** the app draws none of the other 49 rows again

### Requirement: Reads of a session row menu
The menu of a session row SHALL read the task and the goal of the session only
once it opens.

#### Scenario: A table with closed menus
- **WHEN** the table shows a session of a task, and its menu is closed
- **THEN** the menu has read no task and no goal

### Requirement: Host of a session outside the pick
Under a goal chip or a task chip, each row of a session that runs on a host
outside the pick SHALL name that host.

#### Scenario: A goal with sessions on two hosts
- **GIVEN** the pick `box`, and the chip of a goal with a session on `local` and
  one on `box`
- **WHEN** the screen shows the two rows
- **THEN** the row of the first session names `local`, and the other row names
  no host

### Requirement: Session event of a page that is not loaded
A session event SHALL NOT add a session to a paged sessions list when its place
is after the last loaded page. The page that holds it gives it.

#### Scenario: An old session that changes
- **GIVEN** a paged list with more pages, whose loaded rows end on 21 November at
  18:00
- **WHEN** a `session_updated` arrives for a session last active at 10:00
- **THEN** the loaded rows do not change

### Requirement: Total of a cached sessions list
The total of a paged sessions list SHALL move with the sessions that an event
adds to the filter or takes out of it.

#### Scenario: A new session and one that ends
- **GIVEN** a list of the `running` sessions with a total of 9
- **WHEN** a `session_created` adds a running session, and then a
  `session_updated` ends a loaded one
- **THEN** the total is 10, and then 9

#### Scenario: A session of a later page that gets active
- **GIVEN** a list of all sessions with a total of 9, and a session on a page
  that is not loaded
- **WHEN** a `session_updated` gives that session the newest activity
- **THEN** it is the first row, and the total stays 9

### Requirement: Total after the read of a next sessions page
After the read of a next page, the total of a paged sessions list SHALL be the
one of its answer, with each session that an event added or took out during the
read counted once. An event that adds no session and takes none out does not
change it.

#### Scenario: Activity during the read
- **GIVEN** a list with a total of 4, and the read of its next page
- **WHEN** a session of the list gets active, and then the answer has a total of 5
- **THEN** the total is 5

#### Scenario: A new session during the read
- **GIVEN** a list with a total of 4, and the read of its next page
- **WHEN** a `session_created` adds a session, and then the answer has a total of
  4 or of 5
- **THEN** the total is 5

### Requirement: Title of a session that moves during a read
A session event during the read of a sessions list SHALL take the title of the
session from the answer, because the event carries none. Where the answer does not
have the session, it takes the title that the app knew at the event.

#### Scenario: A search that finds a session as it moves
- **GIVEN** the first read of the search `parser`, and no title of the session
  `s` in the app
- **WHEN** a `session_updated` of `s` arrives, and then the answer has `s` with
  the title `Build the Parser`
- **THEN** the list has `s` as the event gives it, with that title
- **AND** the total is the one of the answer

#### Scenario: A session that starts to match during the read
- **GIVEN** the first read of the `running` sessions of the search `parser`, and the
  title `Build the Parser` of the ended session `s` in another list
- **WHEN** a `session_updated` gives `s` the status `running`, and then the answer
  has no `s`
- **THEN** the list has `s`, and the total has it too

## MODIFIED Requirements

### Requirement: Read of the Sessions screen
The Sessions screen SHALL open on one page of `GET /v1/sessions` from each host
that it reads: the 50 sessions with the newest activity, ended sessions
included.

#### Scenario: An ended session
- **GIVEN** a session that ended
- **WHEN** the user opens the Sessions screen with no filter
- **THEN** the table lists that session

#### Scenario: A host with 120 sessions
- **WHEN** the user opens the Sessions screen
- **THEN** the app sends one `GET /v1/sessions`, with `limit=50`
- **AND** the table has the 50 newest sessions

### Requirement: Filters of the Sessions header
The header filters SHALL narrow the listing by agent from `GET /v1/acp-agents`,
status, seat, directory, since day and until day.

#### Scenario: One agent
- **GIVEN** a session of `claude-agent-acp` and one of `codex-acp`
- **WHEN** the user picks the agent `codex-acp`
- **THEN** the table shows only the second session

#### Scenario: One directory
- **GIVEN** sessions in `/work/alpha/build` and `/work/beta/docs`
- **WHEN** the directory filter is `/work/alpha`
- **THEN** the table shows only the first session

#### Scenario: A part of a directory name
- **GIVEN** a session in `/work/alpha/build`
- **WHEN** the directory filter is `/work/al`
- **THEN** the table does not show it, because the filter matches whole path
  parts

#### Scenario: A since day
- **GIVEN** sessions active on 10 November 2026 and 1 November 2026
- **WHEN** the since day is 5 November 2026
- **THEN** the table shows only the session of 10 November

#### Scenario: An until day
- **GIVEN** sessions active on 10 November 2026 and 1 November 2026
- **WHEN** the until day is 2 November 2026
- **THEN** the table shows only the session of 1 November

### Requirement: Sessions filters of the daemon
Each filter of the Sessions screen SHALL reach `GET /v1/sessions`: the status,
the seat, the goal, the task, the agent, the directory, the since day, the until
day and the search.

#### Scenario: A seat filter
- **WHEN** the user picks a seat
- **THEN** the app reads `GET /v1/sessions` with that seat

#### Scenario: A search
- **WHEN** the user searches for `PARSER`
- **THEN** the app reads `GET /v1/sessions` with `q=PARSER`

#### Scenario: The live sessions
- **WHEN** the user picks the status **Live**
- **THEN** the app reads `GET /v1/sessions` without `all`, and with a `since`
  that every session is after
- **AND** the table has each live session, also one with no activity for a week

### Requirement: Count line of the Sessions screen
The count line of the Sessions screen SHALL read `<shown> of <total> sessions`.
`<shown>` counts the rows of the table, and `<total>` is the `total` of the
daemon under the filters, over each host that the screen reads.

#### Scenario: A search with one match
- **GIVEN** two sessions, of which one matches the search `build`
- **WHEN** the user opens `/sessions?q=build`
- **THEN** the count reads `1 of 1 sessions`

#### Scenario: More sessions than one page
- **GIVEN** a host with 120 sessions
- **WHEN** the user opens the screen, and then reads the next page
- **THEN** the count reads `50 of 120 sessions`, and then `100 of 120 sessions`

### Requirement: Host filter by the run host
The host filter SHALL select the host where a task or session runs, not the
daemon that lists it. The goals board and the sessions screen show a row when
its run host is in the selection. Under a goal chip or a task chip, the sessions
screen shows every session of that goal or task, on each host, because the total
of the daemon counts them all.

#### Scenario: The board under the pick malvarez
- **GIVEN** a goal on `local` with a task that runs on `malvarez`
- **WHEN** the user picks `malvarez`
- **THEN** the board shows that task, under its goal that lives on `local`

#### Scenario: The sessions screen under the pick malvarez
- **GIVEN** a session that runs on `local` and a session that runs on `malvarez`,
  and no goal chip or task chip
- **WHEN** the user picks `malvarez`
- **THEN** the sessions screen shows only the session that runs on `malvarez`

#### Scenario: The pick local
- **GIVEN** a goal on `local` with a task that runs on `local` and a task that
  runs on `malvarez`
- **WHEN** the user picks `local`
- **THEN** the board shows only what runs on this machine
- **AND** the sessions screen does so too while it has no goal chip and no task
  chip

#### Scenario: A goal chip under the pick box
- **GIVEN** a goal on `local` with a session on `local` and a session on `box`
- **WHEN** the reader has the pick `box` and the chip of that goal
- **THEN** the sessions screen shows both sessions
- **AND** the count reads `2 of 2 sessions`

### Requirement: Hosts that the board and the sessions screen read
The goals board SHALL read every reachable host, each goal from its own daemon.
The sessions screen SHALL read the sessions of the picked hosts alone, since a
daemon lists what it runs itself, and under a goal chip or a task chip those of
the host of the chip.

#### Scenario: The pick box
- **GIVEN** the host pick `box`, a goal on `local` and a goal on `box`
- **WHEN** the user opens the goals board
- **THEN** the app reads `GET /v1/goals` from `local` and from `box`

#### Scenario: The sessions screen under the pick box
- **GIVEN** the host pick `box`, and a session on each of `local` and `box`
- **WHEN** the user opens the sessions screen with no chip
- **THEN** the app reads `GET /v1/sessions` from `box` alone

### Requirement: Session event in the cached sessions lists
`session_created` and `session_updated` SHALL patch the row into every cached
sessions list that it belongs in, newest activity first, and refetch none of
them. A paged list takes the row on its loaded pages, by every filter that the
daemon applies.

#### Scenario: A session that moves
- **GIVEN** two cached lists with the sessions `a` and `b`, in that order
- **WHEN** a `session_updated` gives `b` the newest activity
- **THEN** each list has `b` and then `a`
- **AND** the app reads no sessions list

#### Scenario: A session that ends
- **GIVEN** a cached list of the `running` sessions with `a`, a cached list of
  the `exited` sessions, and a cached list of another goal
- **WHEN** a `session_updated` gives `a` the status `exited`
- **THEN** `a` moves from the first list to the second one
- **AND** the list of the other goal does not change

#### Scenario: A new session
- **GIVEN** a cached list of all sessions
- **WHEN** a `session_created` arrives with the newest activity
- **THEN** the new session is the first row of the list

#### Scenario: A session of a searched list
- **GIVEN** a cached paged list of the search `parser`, and the cached task
  `Build the Parser`
- **WHEN** a `session_created` of that task arrives
- **THEN** the session is in the list

#### Scenario: A far session
- **GIVEN** a cached paged list of all sessions and one of the goal `g`
- **WHEN** an event of a far session of `g` arrives
- **THEN** the session is in the list of `g` alone, as the daemon lists it

### Requirement: Task title of a session that an event added
The Sessions screen SHALL read the task of a session that an event added from
`GET /v1/tasks/{id}` while the app has no title of that task, because the event
carries none.

#### Scenario: A session that starts while the screen is open
- **GIVEN** the Sessions screen, with no loaded row of the task `t1`
- **WHEN** a `session_created` event adds a session of `t1`
- **THEN** the app reads `GET /v1/tasks/t1`
- **AND** the row shows the title from that answer

### Requirement: Session event during a read of a sessions list
A session event SHALL patch a sessions list whose read is still under way once
that read ends. It starts no other read, so events that keep arriving cannot keep
a list in a read.

#### Scenario: An event during the first read
- **GIVEN** a sessions list whose first read has no answer
- **WHEN** two `session_updated` of a session arrive, the last one with the
  status `exited`, and then the read ends with that session as `running`
- **THEN** the list has the session as `exited`
- **AND** the app has read the list once

#### Scenario: Events during the read of the next page
- **GIVEN** a paged list with one loaded page, and the read of its second page
- **WHEN** a session of the first page moves three times before the answer
- **THEN** the list has both pages, with the session in its newest place
- **AND** the app has read each page once

## REMOVED Requirements

### Requirement: Sessions filters of the screen
**Reason**: The screen holds only the pages that it read, so a filter in the app
would miss the sessions of every other page.
**Migration**: The daemon applies the filters `agent`, `dir`, `since`, `until`
and `q` (see "Sessions filters of the daemon").
