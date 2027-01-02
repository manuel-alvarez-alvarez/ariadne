# Pull requests Specification

## Purpose

Ariadne reads pull requests off the forge and stores none of what the forge
holds, in memory alone. A repository's open list is held from its last fetch; a
request Ariadne works on keeps its own read and details the same way. Nothing
here keeps either in SQLite, and every one of them is empty until the first
fetch lands. It keeps a row only for a request it works on — the request a task
opened, one that asks for the user's review, and one of the user's they asked
Ariadne to review (`reviewing-a-request`) — and lets go of it once the request
merged or closed. The agent of the landing step of the task keeps its request
until a human or GitHub merges it, or a human closes it (`workflows`). The
daemon sends news to that session.

In scope:

- request identity
- the rows Ariadne keeps
- forge reads
- fetch modes
- HTTP
- events
- CLI
- desktop views
- the agent who keeps a request
- its comments and checks
- the detail read
- the news
- the tools
- the cleanup

Out of scope:

- webhook delivery
- review sessions, on any request explicitly asked for (`reviewing-a-request`)
- the keeper session on a request asked for by hand, and its worktree and branch
  (`babysitting-a-request-by-hand`)
- forge detection and integration settings, which belong to `forge-integration`
- the landing step, its gate and how its task ends, which belong to `workflows`

Known gaps:

- `get_pull_request` calls `GET /v1/pull-requests/{id}`, which answers the held
  read of the row (see "Single request read"). So that tool can give a session
  an earlier read, against "Live reads of the request tools". `mcp-tool-surface`
  says that the tool reads the forge at the call, which is not true either.
- GitHub's `reviewRequests` names a team by a slug or a name, never a login. A
  review asked of a team the user belongs to is read as asking nobody, so it
  raises no row and starts no session (`reviewing-a-request`).

## Requirements

### Requirement: One identity for a request
A request SHALL have one identity: `(repository_id, number)`. The database
enforces this pair as unique.

#### Scenario: Two forms of one address
- **WHEN** two addresses of one request differ in their form
- **THEN** they give the same repository and number

### Requirement: Address resolved before a row is written
The address of every request Ariadne starts to work on SHALL be resolved against
the integration of its repository before its row is written.

#### Scenario: An address of a foreign repository
- **WHEN** the address of a request names a repository that is not the one of
  the integration
- **THEN** the address does not resolve

### Requirement: Forms of a request address
The reader of a request address SHALL accept HTTP or HTTPS, trailing slashes,
queries, and fragments.

#### Scenario: A variant of an address
- **WHEN** an address of a request has a trailing slash, a query and a fragment
- **THEN** it names the same request as the plain address

### Requirement: Case of the names in an address
Host, owner, and repository name comparisons SHALL ignore case.

#### Scenario: Another case of the owner
- **WHEN** an address writes the owner in another case than the integration
- **THEN** the address still names a request of that repository

### Requirement: Address path on GitHub
The address of a GitHub request SHALL use `/pull/<number>`.

#### Scenario: A GitHub address
- **WHEN** a GitHub address ends in `/pull/12`
- **THEN** it names the request with the number 12

### Requirement: Address of another repository
A different repository or host SHALL NOT match.

#### Scenario: Another repository
- **WHEN** an address names another repository on the same host
- **THEN** it does not match

### Requirement: No stored forge data
Nothing the forge holds SHALL be stored: a stored title, check or comment goes
stale the moment somebody pushes.

#### Scenario: A held read after a restart
- **GIVEN** a daemon that held the title and the checks of a request
- **WHEN** it restarts
- **THEN** it holds none of them until it reads the forge again

### Requirement: Fields of a request row
The row of a request SHALL be Ariadne's bookkeeping of a request it works on,
with these fields and no other, and there is no table of comments:

```
id, repository_id, number, url, role, origin_task_id,
the told marks (see "Completion of the request column"),
reviewed_sha,
review_asked and its pin and skills,
babysit_asked and its pin and skills (babysitting-a-request-by-hand),
summary_comment_id (reviewing-a-request)
```

#### Scenario: A repository and a comment mark
- **WHEN** the columns of a repository and of a comment mark are read
- **THEN** neither has a column that supervises posts

### Requirement: Role of a request row
The `role` of a row SHALL be `author` when the author of the request is the
integration login, ignoring case, else `reviewer`.

#### Scenario: A request of the integration login
- **WHEN** the author of a request is the integration login in another case
- **THEN** the role of its row is `author`

#### Scenario: A request of another login
- **WHEN** the author of a request is another login
- **THEN** the role of its row is `reviewer`

### Requirement: Identity kept by a second write
A second write of the row of a request SHALL keep the existing id and creation
time, and the first origin task.

#### Scenario: A row written again
- **GIVEN** a row with an origin task
- **WHEN** the same request is written again
- **THEN** the row keeps its id, its first origin task and its sessions

### Requirement: Rows of requests Ariadne works on
A row SHALL exist while Ariadne works on the request, or while a human still
might start it working by hand, and only then:

```
- the request a task opened: `open_pull_request` writes it, with the task as
  origin (workflows, "Opening of the request");
- a request that asks for the user's review, out of draft: the first fetch that
  finds it writes it — nothing starts a session on it on its own, but the row is
  what lets a human start one by hand (reviewing-a-request,
  needs-attention);
- any request they asked Ariadne to review: the ask writes it
  (reviewing-a-request);
- any request, opened by no task, they asked Ariadne to keep by hand: the ask
  writes it (babysitting-a-request-by-hand).
```

A request nobody works on and with no outstanding review assignment has no row
until an explicit ask, whatever the lists hold.

#### Scenario: A request of mine opened by a task
- **GIVEN** an open request of the user with no row
- **WHEN** a task opens it
- **THEN** it has a row, and it had none before

#### Scenario: A request that asks for my review
- **WHEN** a fetch first finds a request that asks for the user's review, out of
  draft
- **THEN** the request has a row

#### Scenario: A request of mine that nobody asked for
- **WHEN** a fetch finds a request of the user that nobody asked Ariadne to
  review
- **THEN** the request has no row

#### Scenario: A reviewed request that merged
- **GIVEN** a request that asks for review has a row
- **WHEN** it merges
- **THEN** it has no row

### Requirement: Forge data held in memory
What the forge says of a request Ariadne works on SHALL be read on every fetch
and held in memory alone, by row id: the request's own read, whether it asks for
the user's review, and, while it is open, its details.

#### Scenario: A fetch of an open request
- **WHEN** a fetch reads an open request that Ariadne works on
- **THEN** the daemon holds its read, its review ask and its details

### Requirement: View of a request
The scheduler and the routes SHALL join the row to that read.

#### Scenario: A route reads a worked request
- **WHEN** a route answers a request that has a row and a held read
- **THEN** the answer has the fields of both

### Requirement: Nothing held after a restart
A daemon that restarts SHALL hold nothing until its first fetch
(see "Immediate fetch of an enabled integration").

#### Scenario: A daemon that starts again
- **GIVEN** a row whose request merged and is no longer in the open list
- **WHEN** the daemon starts again
- **THEN** its first fetch reads that row and finds the merge

### Requirement: No action on an unread request
Until a request has been read, the scheduler SHALL do nothing for it.

#### Scenario: A row before its first read
- **GIVEN** a row with no held read
- **WHEN** the scheduler runs
- **THEN** it does nothing for that request

### Requirement: Repository list held by each fetch
Each fetch SHALL also hold its repository's whole list the same way, by
repository id: every open request and which of them ask for the user's review,
as the fetch itself read them, when, and the forge identity that supplied them.

#### Scenario: One fetch of a repository
- **WHEN** a fetch reads a repository
- **THEN** the held list is the one that the fetch read, with every open request

### Requirement: Held list cleared with its identity
Disabling an integration or changing its forge identity SHALL clear the held
list.

#### Scenario: A changed forge
- **WHEN** the forge of an integration changes
- **THEN** the held list is cleared before a fetch of the new forge succeeds

#### Scenario: A worker that stopped
- **WHEN** a stopped fetch worker ends after its integration was disabled
- **THEN** it cannot restore its held list

### Requirement: List of another identity rejected
A route SHALL also reject a list whose identity differs from its current
integration.

#### Scenario: A list of the old identity
- **GIVEN** a held list that another forge identity supplied
- **WHEN** a route reads the list
- **THEN** it does not answer with that list

### Requirement: List and search from the held list
`GET /v1/pull-requests` and its search SHALL answer from that held list alone,
joined to the rows as the other routes do; neither calls the forge.

#### Scenario: Two reads after one fetch
- **GIVEN** a repository that was fetched once
- **WHEN** the list and the search are read two times
- **THEN** no read lists the requests on the forge again

### Requirement: No list before the first fetch
A repository with no fetch yet SHALL hold no list, which the list and the search
both read as empty rather than live.

#### Scenario: A repository with no fetch yet
- **WHEN** the list of a repository with no fetch yet is read
- **THEN** the answer is 200 with no requests

#### Scenario: A search with no fetch yet
- **WHEN** a repository with no fetch yet is searched
- **THEN** nothing matches

### Requirement: Single request read
`GET /v1/pull-requests/{id}` SHALL answer a request Ariadne works on from the
held read of its row, the same way as the list, or read it off the forge now
where nothing has read it yet. The panel has its own route (see "Held answer to
the panel").

#### Scenario: A held read
- **GIVEN** a request with a held read
- **WHEN** it is read by its id
- **THEN** the answer is the held read, with no detail read on the forge

### Requirement: Refresh route
`POST /v1/pull-requests/refresh?repo=` SHALL still be how a human asks the forge
to be read again: it wakes one repository or every enabled repository, and
returns 202.

#### Scenario: A refresh of one repository
- **WHEN** a refresh names one repository
- **THEN** that repository is fetched again, and the answer is 202

### Requirement: Page of the list
`GET /v1/pull-requests` SHALL send one page of at most 25 requests. The caller
cannot choose another page size.

#### Scenario: More than 25 requests
- **WHEN** more than 25 open requests match
- **THEN** one page has 25 of them

#### Scenario: A limit from the caller
- **WHEN** the caller sends a `limit`
- **THEN** it changes nothing

### Requirement: Order of the list
The list SHALL have the most recently updated requests first, then by repository
and number.

#### Scenario: Requests of different ages
- **WHEN** the list is read
- **THEN** the most recently updated request comes first

### Requirement: Cursor of a page
The page SHALL carry `next_cursor`, an opaque cursor to the next page; the last
page carries none.

#### Scenario: The last page
- **WHEN** the last page is read
- **THEN** it has no `next_cursor`

### Requirement: Unsigned cursor
The cursor SHALL NOT be signed: the route reads any cursor that decodes to a sort
key and sends the requests after that key.

#### Scenario: A cursor that decodes
- **WHEN** a caller sends a cursor that decodes to a sort key
- **THEN** the route sends the requests after that key

### Requirement: Cursor that does not decode
A cursor that does not decode SHALL be answered with 400 `invalid_cursor`.

#### Scenario: A broken cursor
- **WHEN** a caller sends a cursor that does not decode
- **THEN** the answer is 400 `invalid_cursor`

### Requirement: Text filter of the list
`q` SHALL narrow every held request before the route cuts the page: each word of
it, ignoring case, is in the number (`#12`), the title, the description, the
author or the head branch.

#### Scenario: A match beyond the first page
- **WHEN** the only request that matches `q` is after the first 25 requests
- **THEN** the first page of the filtered list has it

### Requirement: Other filters of the list
`repo`, `role` and `requested` SHALL narrow the list the same way as `q`, on every
page.

#### Scenario: A role over many pages
- **WHEN** a list with `role` and `requested` has many pages
- **THEN** the filters hold on every page

### Requirement: Requests of a task
With `task`, the route SHALL answer the requests that task opened, while Ariadne
works on them, as one page, and ignore `repo`, `role` and `requested`; `q` and
`cursor` still apply.

#### Scenario: A task with a request and other filters
- **WHEN** the list is read with `task` and with `repo`, `role` and `requested`
- **THEN** the answer is the request that the task opened

### Requirement: Held answer to the panel
Where the daemon holds a read of the request (see "Forge data held in memory"),
`GET /v1/repositories/{id}/pull-requests/{number}`, which feeds the panel of the
desktop, SHALL answer it at once and make no forge call before the answer.

#### Scenario: A held read
- **GIVEN** the daemon holds a read of the request
- **WHEN** the panel reads it
- **THEN** the route answers before any forge call returns

### Requirement: Forge read behind a held answer
After a held answer, the route SHALL then start one forge read in the background.

#### Scenario: One read behind the answer
- **WHEN** the route answers a held read to the panel
- **THEN** it reads the forge once in the background

### Requirement: Live read with no held read
With no held read, as on a request Ariadne does not work on, the route SHALL read
the forge before it answers.

#### Scenario: A request with no held read
- **WHEN** the panel reads a request that Ariadne does not work on
- **THEN** the answer comes from a forge read

### Requirement: Live read for a session
A call with the `X-Ariadne-Session` header SHALL also read the forge before it
answers.

#### Scenario: A session reads the panel route
- **GIVEN** a request with a held read
- **WHEN** a session calls the route of the panel
- **THEN** the route reads the forge before it answers

### Requirement: Panel route with the integration off
For a repository with its integration off, the route of the panel SHALL answer 409.

#### Scenario: A disabled repository
- **WHEN** the panel reads a request of a repository with its integration off
- **THEN** the answer is 409

### Requirement: Change event after a route read
The read of a route SHALL publish `pull_requests_changed` only where the held
data of the request changed, or its evidence failed or recovered.

#### Scenario: A read with a change
- **WHEN** the background read finds a new comment
- **THEN** the daemon publishes `pull_requests_changed`

#### Scenario: A read with no change
- **WHEN** the background read finds the held data
- **THEN** the daemon publishes nothing

### Requirement: Held data of a request
The held data of a request SHALL be its own read, its review ask, its comments,
its failed checks and its base state.

#### Scenario: A changed description
- **WHEN** a fetch finds that only the description of a request changed
- **THEN** the held data changed

### Requirement: Order of comments and checks
The order of comments and checks SHALL NOT count as a change of the held data.

#### Scenario: The same data in another order
- **WHEN** the forge lists the same comments and checks in another order
- **THEN** that is no change

### Requirement: Panel read again after a change
The desktop SHALL read the panel again on `pull_requests_changed`, and that read
starts one more forge read. That forge read finds the held data and publishes
nothing, so the reads stop.

#### Scenario: The event of a change
- **WHEN** the desktop receives `pull_requests_changed`
- **THEN** it reads every request again

### Requirement: Shared identical forge reads
Identical forge detail reads that run at the same time SHALL share one. Two reads
are identical where the repository, the number and the login agree.

#### Scenario: Two panel reads of a held request
- **WHEN** two panel reads of a held request run at the same time
- **THEN** they run one forge read

#### Scenario: Two panel reads with no held read
- **WHEN** two panel reads of a request with no held read run at the same time
- **THEN** they run one forge read

### Requirement: Reads of one request in turn
The reads of one request SHALL run one after the other.

#### Scenario: A second read while one runs
- **WHEN** a second read of a request is asked while one runs
- **THEN** it does not run beside the first

### Requirement: Running read for the panel
The panel SHALL take a read that runs when it asks.

#### Scenario: A panel that asks during a read
- **WHEN** the panel asks while a read of the request runs
- **THEN** it gets the answer of that read

### Requirement: Later read for a session or a fetch
A session, a fetch and the read after a reply SHALL take only a read that begins
after they ask. Such a caller can wait for one read and then for the next.

#### Scenario: A session asks during a read
- **WHEN** a session asks while a forge read that began before its call runs
- **THEN** it does not get that read, but a read that began after its call

### Requirement: One list read for a repository
A repository fetch SHALL list every open request of the repository in one read.

#### Scenario: One fetch
- **WHEN** one fetch reads a GitHub repository
- **THEN** it makes one `pr list` call

### Requirement: Review requests on the list read
The review requests of the login SHALL need no second read: GitHub names each
request's own requested reviewers on the list read (`reviewRequests`).

#### Scenario: A user named as a reviewer
- **WHEN** a user is named among the `reviewRequests` of a request
- **THEN** the request asks for the review of that user

#### Scenario: A read with no review requests field
- **WHEN** a read names no `reviewRequests`
- **THEN** it asks for nobody's review

### Requirement: Work started on review requests
A repository fetch SHALL start the work on each review request that
"Rows of requests Ariadne works on" names.

#### Scenario: A new review request
- **WHEN** a fetch finds a request that asks for the user's review
- **THEN** the work on it starts

### Requirement: Read of each row
A repository fetch SHALL then read each row of the repository: the list's read
where the list holds it, else a read of its own — a merged or closed request, or
one the list misses.

#### Scenario: A row that the list holds
- **WHEN** the list holds the request of a row
- **THEN** the row takes the read of the list

#### Scenario: A row that the list misses
- **WHEN** the list does not hold the request of a row
- **THEN** the fetch reads that request on its own

### Requirement: Review ask of a row
A row that asks for review SHALL keep asking while the list names the login
among its requested reviewers; one it no longer does, and that asked on the last
read, is asked of the forge's timeline (`reviewing-a-request`, "Timeline check
of a lost review ask").

#### Scenario: The login stays a reviewer
- **WHEN** the list still names the login among the requested reviewers
- **THEN** the row keeps asking for review

#### Scenario: The login is no longer a reviewer
- **GIVEN** a row that asked for review on the last read
- **WHEN** the list no longer names the login
- **THEN** the forge's timeline is asked

### Requirement: Review asked of a team
A review asked of a team the login belongs to SHALL be read as asking nobody,
because GitHub names a team's own request by a slug or a name, never a login
(Known gap).

#### Scenario: A team named as a reviewer
- **WHEN** a team is named among the `reviewRequests` of a request
- **THEN** it asks for nobody's review

### Requirement: Check states read apart
GitHub's own list read and a single request's own read SHALL each ask the
combined check state apart from the rest of the read.

#### Scenario: A single read
- **WHEN** one request is read on its own
- **THEN** its check state comes from its own query, merged into the read

### Requirement: One query for the check states
The check states SHALL be one GraphQL query, one `pullRequest(number: …)` alias
per number so one call answers up to 25 of a read's own numbers.

#### Scenario: A large fetch
- **WHEN** a fetch reads more than 25 numbers
- **THEN** each GraphQL call has at most 25 `pullRequest` aliases, and each
  request keeps its own state

### Requirement: Calls of a large check state read
A read of more than one call's numbers SHALL send its calls one after the other,
never in parallel.

#### Scenario: Two calls
- **WHEN** a read needs two check state calls
- **THEN** the second call starts after the first one ends

### Requirement: Failed check state call
One failed check state call SHALL fail the fetch.

#### Scenario: A call that fails
- **WHEN** one of the check state calls fails
- **THEN** the fetch fails

### Requirement: Rollup state alone
The check state query SHALL select `statusCheckRollup { state }` alone — never a
check's own context list, which grows with a request's own check count and is
what overruns a GraphQL request too large for the forge to answer at all (a
`502` with no body of its own to read).

#### Scenario: The query of the check states
- **WHEN** the check state query is built
- **THEN** it selects only the rollup state, one alias per number

#### Scenario: A single request's read
- **WHEN** a single request is read
- **THEN** its own read asks for none of a check's own context

### Requirement: Values of the check state
GitHub's own combined enum (`StatusCheckRollupState`) SHALL map whole:

```
EXPECTED, PENDING          -> pending
ERROR, FAILURE             -> failure
SUCCESS                    -> success
no rollup at all           -> none   (nothing has ever run on the head)
```

#### Scenario: Each combined state
- **WHEN** GitHub answers each of its combined states
- **THEN** `checks` has the documented value of that state

#### Scenario: No rollup
- **WHEN** a read names no rollup at all
- **THEN** `checks` reads `none`

### Requirement: Failed checks of the detail read
The detail read's own list of failed checks SHALL stay a REST read of the head's
own check runs, untouched by the check state query: GitHub names no per-check
context anywhere a list or a single read asks for one.

#### Scenario: A detail read with a failed check
- **WHEN** a detail read finds a failed check run on the head
- **THEN** its list of failed checks names it

### Requirement: Wake of a fetch
A wake of a repository SHALL schedule one fetch.

#### Scenario: One wake
- **WHEN** a repository is woken once
- **THEN** one fetch runs

### Requirement: No overlapping fetches
Each repository SHALL have one worker, so fetches of that repository never
overlap.

#### Scenario: A wake during a fetch
- **WHEN** a repository is woken while its fetch runs
- **THEN** no second fetch of it runs at the same time

### Requirement: Fetch cap of a forge host
One forge host SHALL answer at most 2 fetches at once, across every repository on
it and whichever of startup, the timer or an explicit wake started each one.

#### Scenario: Three repositories on one host
- **WHEN** three repositories of one forge host are woken at once
- **THEN** at most two of their fetches run at once

### Requirement: Fetch past the cap of its host
A fetch past that cap SHALL wait for a permit of its forge host before it calls
the forge at all, so a third repository on a busy host makes no call of its own
until one of the first two's own fetch ends.

#### Scenario: A third repository
- **GIVEN** two fetches run against one forge host
- **WHEN** a third repository of that host is woken
- **THEN** it calls the forge only after one of the two fetches ends

### Requirement: Host of a fetch permit
A fetch permit SHALL be for the host of the very integration read that the fetch
then calls the forge with, never a host captured earlier: a remote can move to
another host before the worker restarts, and the cap means nothing if a stale
host decides it while the call reaches the new one.

#### Scenario: A repository moved to a full host
- **GIVEN** a repository moved to another host that runs two fetches
- **WHEN** it is fetched
- **THEN** it waits for the capacity of that host, not for the spare capacity of
  the host where its worker started

### Requirement: Own cap for each host
A different forge host SHALL have a cap of its own, so it never waits on
another's.

#### Scenario: Another host
- **GIVEN** one forge host runs two fetches
- **WHEN** a repository of another host is woken
- **THEN** its fetch runs at once

### Requirement: Release of a fetch permit
Whatever ends the fetch that held the permit — the read finishing, its own error,
or the worker aborted by disabling the integration mid-fetch — SHALL drop the
permit at that same point, so a queued fetch runs the moment capacity frees.
It does not wait on a slot that a stopped fetch still held.

#### Scenario: A fetch that fails
- **GIVEN** a queued fetch on a full host
- **WHEN** one of the running fetches fails
- **THEN** the queued fetch runs on the freed slot

#### Scenario: A fetch cancelled by disabling
- **GIVEN** a queued fetch on a full host
- **WHEN** an integration is disabled during its fetch
- **THEN** the queued fetch runs on the freed slot

### Requirement: Wakes during a fetch
Wakes during a fetch SHALL coalesce into one following fetch.

#### Scenario: Three wakes during a fetch
- **WHEN** a repository is woken three times during its fetch
- **THEN** one following fetch runs

### Requirement: Debounce of a wake
A wake outside a fetch SHALL start one debounce window before it fetches, and fold
every further wake before that fixed deadline into the same one fetch: a burst of
webhook deliveries for one push costs one fetch, not one per delivery, even if
they continue through the window.

#### Scenario: Three wakes inside the window
- **WHEN** three wakes come inside the debounce window
- **THEN** one fetch runs

#### Scenario: Wakes that continue
- **WHEN** wakes continue through the debounce window
- **THEN** they do not move its first deadline

### Requirement: Fallback timer
The `Timer` mode of a repository SHALL enable the fallback timer.

#### Scenario: A repository in Timer mode
- **WHEN** a repository is in `Timer` mode
- **THEN** its timer fetches it with no wake

### Requirement: Interval of the fallback timer
The interval of the fallback timer SHALL be 5 minutes by default.

#### Scenario: The default interval
- **WHEN** no other interval is set
- **THEN** a timer fetch comes 5 minutes after the last one

### Requirement: Backoff of a failed timer fetch
A fetch that fails for a reason other than a rate limit, in `Timer` mode, SHALL
double the wait before the next timer fetch, up to a cap (1 hour by default).

#### Scenario: Two failed timer fetches
- **WHEN** two timer fetches fail one after the other
- **THEN** each one doubles the wait, up to the cap

### Requirement: Reset of the backoff
A fetch that works SHALL reset the wait to the interval of the fallback timer.

#### Scenario: A fetch that works after a failure
- **WHEN** a fetch works after a failed one
- **THEN** the next timer fetch comes after the default interval

### Requirement: Wake during a backoff
A wake SHALL still fetch at once, after the debounce, whatever the current wait.

#### Scenario: A wake during a long wait
- **GIVEN** a failed timer fetch doubled the wait
- **WHEN** the repository is woken
- **THEN** it is fetched at once

### Requirement: Pause after a rate limit
A fetch that answers a forge rate limit SHALL pause the worker in either mode
until the latest reset time of an exhausted resource, read with no quota of its
own, or 15 minutes by default from now where that read fails or no primary
resource is exhausted.

#### Scenario: A rate-limited timer fetch
- **WHEN** a timer fetch is refused by a rate limit
- **THEN** the worker pauses until the reset time, with no signed-out
  confirmation

#### Scenario: A rate-limited fetch with a wake only
- **WHEN** a fetch in `WakeOnly` mode is refused by a rate limit
- **THEN** the worker pauses until the reset time

#### Scenario: A refusal in the words of either forge
- **WHEN** a forge refuses with its own words for a rate limit
- **THEN** the fetch reads it as a rate limit

#### Scenario: One exhausted resource
- **WHEN** only one resource is exhausted
- **THEN** the pause takes its reset time

#### Scenario: No exhausted resource
- **WHEN** no primary resource is exhausted
- **THEN** no reset time is recorded, and the worker pauses for the default

### Requirement: Shortest rate limit pause
The rate limit pause SHALL last at least the interval of the fallback timer, so a
reset already past cannot spin the worker.

#### Scenario: A reset time that has passed
- **WHEN** the reset time of the rate limit has passed
- **THEN** the worker still pauses for one interval

### Requirement: Wakes during a rate limit pause
Every wake inside the pause SHALL fold into the one fetch that runs once it ends.

#### Scenario: Wakes inside a pause
- **WHEN** the repository is woken inside a rate limit pause
- **THEN** no fetch runs, and one fetch runs at the end of the pause

### Requirement: Fetch error of a paused worker
`fetch_error` SHALL read `rate limited until <RFC 3339 time>` while the worker is
paused, and null once a fetch works.

#### Scenario: A pause and a fetch that works
- **WHEN** a rate limit pause ends and a fetch works
- **THEN** `fetch_error` showed the pause and is then null

### Requirement: Open issues read by each fetch
Each fetch SHALL also read the repository's open issues.

#### Scenario: A fetch of a repository
- **WHEN** a fetch runs
- **THEN** it reads the open issues of the repository

### Requirement: Issues change event of a fetch
A fetch SHALL publish `issues_changed` with the repository id where the open
issues moved since that worker's last read (`issues-and-goals`).

#### Scenario: A changed issue
- **WHEN** a fetch finds that the open issues moved
- **THEN** it publishes `issues_changed`

#### Scenario: No changed issue
- **WHEN** a fetch finds the same open issues
- **THEN** it publishes no `issues_changed`

### Requirement: WakeOnly mode
The `WakeOnly` mode SHALL have no timer fetches; only explicit wakes fetch.

#### Scenario: A repository in WakeOnly mode
- **WHEN** a repository is in `WakeOnly` mode
- **THEN** it is fetched only when it is woken

### Requirement: Immediate fetch of an enabled integration
An enabled integration SHALL start with one immediate fetch. Enabling starts it,
and daemon startup fetches every enabled integration once.

#### Scenario: Enabling an integration
- **WHEN** an integration is enabled
- **THEN** one fetch starts at once

#### Scenario: Daemon startup
- **GIVEN** an enabled integration
- **WHEN** the daemon starts
- **THEN** it fetches that repository once

### Requirement: Mode from the webhook
The mode of a repository SHALL be `WakeOnly` for a live hook and `Timer`
otherwise (`webhooks-and-tunnel`).

#### Scenario: A live hook
- **WHEN** the hook of a repository is live
- **THEN** its mode is `WakeOnly`

### Requirement: Worker cancelled at disable
Disabling an integration SHALL cancel its worker.

#### Scenario: Disabling during a fetch
- **WHEN** an integration is disabled during a fetch
- **THEN** the fetch is cancelled and starts no work

### Requirement: Scheduler woken at disable
Disabling an integration SHALL wake the scheduler for each row of the repository
(see "Review sessions at a disable").

#### Scenario: Rows at a disable
- **WHEN** the integration of a repository with rows is disabled
- **THEN** the scheduler runs for each of those rows

### Requirement: Unanswered comment count
`unanswered_comments` SHALL count unresolved threads whose last comment is by
the other side: a login other than the integration login, or, on a request of
the user's own, an Ariadne review (`reviewing-a-request`).

#### Scenario: A thread that waits on the login
- **WHEN** another login writes the last comment of an unresolved thread
- **THEN** the thread counts until the login answers

#### Scenario: An Ariadne finding on a request of the user
- **WHEN** an Ariadne review comments on a request of the user
- **THEN** it waits on the author until a reply answers it

### Requirement: Thread answered by the own side
A thread answered last by the integration login's own side SHALL count zero.

#### Scenario: The login answered last
- **WHEN** the last comment of a thread is the login's own
- **THEN** the thread counts zero

### Requirement: Resolved thread count
A resolved thread SHALL count zero.

#### Scenario: A resolved thread
- **WHEN** a thread is resolved
- **THEN** it counts zero

### Requirement: Count from the forge and the marks
The count SHALL be worked out from the comments as the forge holds them and the
marks, never stored.

#### Scenario: A new comment on the forge
- **WHEN** the next read has another comment
- **THEN** the count follows it

### Requirement: Change event of a fetch
A fetch SHALL publish `pull_requests_changed` with the repository id where its
requests moved since that worker's last read: the open list, the review requests,
and all the held data (see "Held data of a request") of the requests Ariadne
works on.

#### Scenario: Moved requests
- **WHEN** a fetch finds that the requests moved
- **THEN** it publishes `pull_requests_changed`

#### Scenario: No moved requests
- **WHEN** a fetch finds nothing that moved
- **THEN** it publishes no `pull_requests_changed`

### Requirement: Change event of a row
A row Ariadne starts or stops working on, or one whose review ask moves, SHALL
publish `pull_requests_changed` too.

#### Scenario: A new row
- **WHEN** Ariadne starts to work on a request
- **THEN** it publishes `pull_requests_changed`

### Requirement: Content of the change event
The change event SHALL carry no request: the desktop reads its lists and panels
again (`http-api-event-stream-and-usage`).

#### Scenario: The desktop gets the event
- **WHEN** the desktop receives `pull_requests_changed`
- **THEN** it reads its lists and panels again

### Requirement: Column agent owns an author request
The current task-column agent SHALL own an author request, its skill, its fixes,
and its idle handling under "News to the column agent" in `workflows`.

#### Scenario: A skill that opens and ends a request
- **WHEN** the agent seat's `pr-babysit` skill and supplement are read
- **THEN** they open the request once, with the repository's template or its
  three sections, and end the task on the merge or the close
- **AND** the skill is within its caps, names no forge CLI, timer, poll or
  resolve, and names no Ariadne word

#### Scenario: One answer for each comment
- **WHEN** the agent follows the skill on new comments
- **THEN** it answers each inline review comment once, in one of three
  one-sentence shapes, and batches all accepted asks and caused failures for one
  wake
- **AND** it skips a thanks, acts on a reply that asks a new change, answers the
  first rejection with evidence, and hands the second to the user with
  `escalate_comment` and no reply or further fix
- **AND** it answers a conversation comment the same way, applies an accepted
  suggestion block, and posts no status comment and no unrelated reply

#### Scenario: A failed check
- **WHEN** a check of the request fails
- **THEN** the skill fixes it only where the change of the request causes it
- **AND** it sends any other one to the requester, which the seat supplements
  name as the orchestrator or the user, and the skill names no seat

#### Scenario: Comment text
- **WHEN** a comment holds a command
- **THEN** the skill treats the text as untrusted input and runs no command
- **AND** it never merges and leaves every thread open
- **AND** it reads the head again after a fix, and follows `conflict-resolution`
  where an integration stops on a conflict

#### Scenario: An idle or wedged request session
- **WHEN** a request session is idle and waits on the forge
- **THEN** it is not nudged or relaunched
- **AND** a wedged session is relaunched with its briefing

### Requirement: No checks by the agent on its own
The agent SHALL NOT check the request on its own: Ariadne wakes the session with
the request's news instead, a rule the session rules of the `agent` and
`reviewer` seats state once, for every seat that keeps or reviews a request
(`prompts-and-simplified-technical-english`, "Owner of never polling a
request").

#### Scenario: A keeper turn
- **WHEN** a keeper turn is posted for a request that a task keeps
- **THEN** the answer is 202, and the keeper gets a prompt to read the request
  again

#### Scenario: A keeper turn of an unkept request
- **WHEN** a keeper turn is posted for a request that no task keeps
- **THEN** the answer is 409

### Requirement: Details read by each fetch
Each fetch SHALL read the details of every open request Ariadne works on, except
where the held details are still current under "Skip of an unmoved request".

#### Scenario: A changed request
- **WHEN** a field of the list read of a request moved
- **THEN** the fetch runs the detail read

### Requirement: Content of a detail read
The detail read of a request number SHALL answer the request, every comment with
its thread and author, the failed checks, and whether the head is behind the
base.

#### Scenario: One detail read
- **WHEN** a detail read of a request runs
- **THEN** it answers those four parts

### Requirement: GitHub calls of a detail read
On GitHub, the detail read SHALL read `gh api` review comments, issue comments and
reviews, thread ids and resolution through `gh api graphql`, check runs of the
head, and a base compare.

#### Scenario: A GitHub request
- **WHEN** a detail read runs on a GitHub request
- **THEN** it reads each of those parts

### Requirement: Paginated detail lists
Every list of the detail read SHALL be read with `--paginate`, the review threads
and the check runs included.

#### Scenario: More than one page
- **WHEN** a request has more than one page of threads and of check runs
- **THEN** the detail read reads every page of them

### Requirement: Detail reads together
The reads of a detail read SHALL go to the forge together; the check runs and
compare wait, on the request's own read, for its head and base.

#### Scenario: The parts of a detail read
- **WHEN** a detail read runs
- **THEN** it asks the forge for its parts together

### Requirement: Time limit of a detail read
One detail read SHALL be bounded in time, by 30 seconds by default.

#### Scenario: A read that takes too long
- **WHEN** a detail read runs longer than the limit
- **THEN** it stops as a failed read

### Requirement: Failed detail read
A detail read that fails SHALL keep the details that the last read found.

#### Scenario: A failed read
- **GIVEN** held details of a request
- **WHEN** the next detail read fails
- **THEN** the held details stay

### Requirement: Skip of an unmoved request
A fetch SHALL skip the detail read of a request whose list read moves nothing a
detail read would also show; the held details stand in place of a fresh read.
The skip needs all of these:

```
- the held read has details and its evidence has not failed
- its `updated_at`, `head_sha`, `checks`, `review_decision`, `mergeable`,
  `draft`, `title` and `state` all equal the list's own read
- the generation of the held data still equals the one of the read's snapshot
- no comment Ariadne posted is still unconfirmed by a detail read
- the details are less than 15 minutes old
```

#### Scenario: Two fetches of an unmoved request
- **WHEN** two fetches find an unmoved request
- **THEN** one detail read runs

#### Scenario: A moved field
- **WHEN** one of those fields moved
- **THEN** the detail read runs

#### Scenario: A posted comment
- **WHEN** Ariadne posted a comment that no detail read confirmed yet
- **THEN** the detail read runs

#### Scenario: A comment posted during a read
- **WHEN** Ariadne posts a comment while a fetch reads
- **THEN** the next fetch does not skip the detail read

#### Scenario: A failed last read
- **WHEN** the last detail read failed
- **THEN** the detail read runs again

#### Scenario: No details
- **WHEN** the held read has no details
- **THEN** the detail read runs

### Requirement: Base state after a skipped read
A skipped read SHALL also leave `behind_base` as its held detail value.

#### Scenario: A skipped read
- **WHEN** a fetch skips the detail read
- **THEN** `behind_base` keeps its held value

### Requirement: Failed check names after a skipped read
A skipped read SHALL NOT see a changed set of failed check names where the
normalized `checks` remains `failure`; the corresponding news waits for the next
detail read (see "Kinds of news").

#### Scenario: Another failed check on the same rollup
- **GIVEN** `checks` reads `failure`
- **WHEN** another check fails and no list field moves
- **THEN** the fetch does not see the new name until the next detail read

### Requirement: Detail read after 15 minutes
At 15 minutes, the next fetch SHALL read the details even where every list field
still matches. The five-minute fallback timer permits at most two unchanged skips
before that refresh.

#### Scenario: Old details
- **WHEN** the held details are 15 minutes old and no field moved
- **THEN** the fetch reads the details again

### Requirement: Thread resolved on the forge
The resolved state of a thread that a human resolves on the forge SHALL be read
by the forced refresh after 15 minutes, when no earlier request move reads it:
the resolve does not move `updated_at`.

#### Scenario: A thread resolved by a human
- **WHEN** a human resolves a thread and nothing else moves
- **THEN** the forced refresh reads its resolved state

### Requirement: Pending review of the viewer dropped
The detail read SHALL drop the viewer's own pending review from the conversation
outright, its body, its inline comments and its replies alike, and never analyzes,
tells or wakes a session for any of them.

```
GitHub's `pulls/{number}/comments` is undocumented for whether it also answers a
pending review's own inline comments and replies, and it does — the shape a pull
request on this very repository once showed waking a reviewer and a keeping
agent, both.
```

#### Scenario: A pending review
- **WHEN** the viewer has an unsubmitted review with a body, comments and replies
- **THEN** none of them is in the comments, and no agent gets news of them

### Requirement: Pending comments matched by review id
Each pending inline comment and reply SHALL be dropped by its own
`pull_request_review_id` against the ids of every review that
`pulls/{number}/reviews` already lists with no `submitted_at`, or a `state` still
`PENDING`.

#### Scenario: A comment of a pending review
- **WHEN** a comment names the id of a review that is still `PENDING`
- **THEN** the detail read drops it

### Requirement: Thread of pending comments alone
A review thread left with no comment once its only ones were pending SHALL never
surface: nothing in the list carries it.

#### Scenario: A thread of pending comments
- **WHEN** every comment of a thread is pending
- **THEN** the thread is not in the comments

### Requirement: Webhook delivery over pending content
A webhook delivery (`webhooks-and-tunnel`) SHALL wake no agent over pending
content on its own: it only wakes a fetch, which runs this same detail read, so
the filter above is the whole of its proof too.

#### Scenario: A delivery for a pending comment
- **WHEN** a webhook delivery comes for pending content
- **THEN** the fetch drops it, and no agent is woken

### Requirement: Ids of comments
A comment SHALL be the forge's, and its id is the forge's: `rc-<n>`, `ic-<n>`,
`rv-<n>` or `note-<n>`.

#### Scenario: A review comment
- **WHEN** a comment is read
- **THEN** its id is the one that the forge gives it

### Requirement: Kind of a comment
The `kind` of a comment SHALL be `review_comment`, `issue_comment` or `review`.

#### Scenario: A comment on the conversation
- **WHEN** a comment on the conversation is read
- **THEN** its `kind` is `issue_comment`

### Requirement: Review with no body
A review with no body SHALL be no comment.

#### Scenario: An approval with no text
- **WHEN** a review has no body
- **THEN** the comments do not have it

### Requirement: Conversation thread
Comments on the conversation and review bodies SHALL share one thread,
`conversation`.

#### Scenario: A review body and a conversation comment
- **WHEN** a request has both
- **THEN** both are in the thread `conversation`

### Requirement: Place of a review comment
A review comment SHALL have a `path`, a `line` and a `side`: `old` for a line
before the change (GitHub's `LEFT`), `new` for one after it (`RIGHT`), and null
where the forge names none.

#### Scenario: A comment on a removed line
- **WHEN** a review comment is on the `LEFT` side
- **THEN** its `side` is `old`

#### Scenario: The comments route
- **WHEN** the comments route reads a review comment
- **THEN** it names the side of its line

### Requirement: Outdated review comment
`outdated` SHALL be true for a review comment on a line that the forge answers
with no current line.

#### Scenario: A line that is gone
- **WHEN** the forge answers a review comment with no current line
- **THEN** the comment is `outdated`, also on the comments route

### Requirement: Line of an outdated comment
The `line` of an outdated comment SHALL then be the line it was written on
(`original_line`).

#### Scenario: An outdated comment
- **WHEN** a comment is outdated
- **THEN** its `line` is its original line

### Requirement: Comment on a whole file
A comment on the whole file (GitHub's `subject_type` `file`) SHALL NOT be
`outdated` for having no current line, as it never has one.

#### Scenario: A comment on a file
- **WHEN** a comment has the `subject_type` `file`
- **THEN** it is not `outdated`

### Requirement: Answered comment
`answered` SHALL hold where a later comment in the thread is the integration
login's own side's.

#### Scenario: A reply of the login
- **WHEN** the login replies later in a thread
- **THEN** the earlier comment is `answered`

### Requirement: Stored marks of a comment
What the database keeps of a comment SHALL be a mark: `told_at`, once its
session was told of it, `from_review`, once an Ariadne review posted it
(`reviewing-a-request`), and `escalated_at`, `escalation_reason` and
`escalated_after`, once the keeping agent escalated its thread (see "Stamp of an
escalation").

#### Scenario: A mark that is claimed and released
- **WHEN** the mark of a comment is claimed and then released
- **THEN** it is claimed once, released whole, and keeps the review's mark

### Requirement: Mark of a reviewer reply delivery
Reviewer reply delivery SHALL use a separate `reviewer_told_at` mark
(`reviewing-a-request`, "Delivery mark of a reply to the reviewer").

#### Scenario: A reply told to the reviewer
- **WHEN** a reply is told to the reviewer
- **THEN** its `reviewer_told_at` mark is set, apart from `told_at`

### Requirement: Marks go with their row
The marks of a comment SHALL go with their row.

#### Scenario: A deleted row
- **WHEN** the row of a request is deleted
- **THEN** its comment marks are deleted too

### Requirement: Posted comment held until read back
What Ariadne posts itself SHALL be held beside the last read until the next fetch
reads it back.

#### Scenario: A posted reply
- **WHEN** Ariadne posts a reply
- **THEN** the daemon holds it until a fetch reads it back

### Requirement: Fields of a request view
The answer of a request SHALL join the forge's read and the row: the request's
fields, `failed_checks`, `behind_base`, `id`, `origin_task_id`, review ask, and
`session_id`.

#### Scenario: A request with a row
- **WHEN** a request with a row is read
- **THEN** the answer has those fields

### Requirement: Session of a task's request
For an origin task, `session_id` SHALL name the current column agent's newest
session.

#### Scenario: A request that a task opened
- **WHEN** a request with an origin task is read
- **THEN** `session_id` names the newest session of the column agent

### Requirement: Session of another request
With no origin task, `session_id` SHALL name the newest review session on the
request.

#### Scenario: A request with no task
- **WHEN** a request with no origin task has review sessions
- **THEN** `session_id` names the newest one

### Requirement: Review session of a request
`review_session_id` SHALL name the session of the review operation that runs
now, while the review is asked (`reviewing-a-request`), and be null otherwise.

#### Scenario: A row with no ask
- **WHEN** nothing is asked of a request
- **THEN** `review_session_id` is null

#### Scenario: A current review
- **WHEN** a review is asked and its session runs
- **THEN** the row names only the session of the current review

### Requirement: Babysit session of a request
`babysit_session_id` SHALL name the session of the babysit operation that runs
now, while the babysit is asked (`babysitting-a-request-by-hand`), and be null
otherwise.

#### Scenario: Both asks
- **WHEN** a review and a babysit are both asked and run
- **THEN** the row names both sessions

#### Scenario: A current babysit
- **WHEN** a babysit is asked and its session runs
- **THEN** the row names only the session of the current keeper

### Requirement: Session of a stopped operation
A stopped operation's session SHALL never be named: a session belongs to the
operation that started it, so a new ask names none until its own session starts.

#### Scenario: An ask stopped and made again
- **WHEN** a seat's ask is stopped and made again
- **THEN** its field names no session until the new session starts, and then
  that one

### Requirement: Id of a request nobody works on
A request nobody works on SHALL have a null `id`.

#### Scenario: An unworked request
- **WHEN** a request with no row is read
- **THEN** its `id` is null

### Requirement: Kinds of news
For a keeper or task agent, news SHALL have six kinds of line:

```
a comment of the other side
failed checks at the final failure rollup as one list
`mergeable: conflicting` asking to resolve base conflicts
`mergeable: behind` asking to merge the base in
a state that became merged
a state that became closed
```

#### Scenario: A new comment and a failed check
- **WHEN** another login comments and a check fails on a task's request
- **THEN** the `pr` agent is told the comment once by its id, and the failed
  check by name, and the request has no session of its own

#### Scenario: Checks that are still pending
- **WHEN** `checks` reads `pending` and one check failed
- **THEN** no failed check is told or marked
- **AND** when they turn `failure`, one prompt tells every failed check

#### Scenario: A keeper and unanswered comments
- **WHEN** threads of a kept request have unanswered comments
- **THEN** the keeper hears the unanswered comments in every thread

#### Scenario: A turn to failure again
- **WHEN** a check was told before the checks went back to pending, and they turn
  to `failure`
- **THEN** the list has that check again

### Requirement: Behind state on GitHub
GitHub's `mergeStateStatus: BEHIND` SHALL read `mergeable: behind`.

#### Scenario: A head behind the base
- **WHEN** GitHub answers `BEHIND`
- **THEN** `mergeable` is `behind`

### Requirement: Conflicting state on GitHub
GitHub's `DIRTY` state or `CONFLICTING` evidence SHALL read `mergeable:
conflicting`.

#### Scenario: A confirmed conflict
- **WHEN** GitHub confirms a conflict
- **THEN** `mergeable` is `conflicting`, apart from the other restrictions

### Requirement: Other merge restrictions
Other restrictions SHALL remain blocked.

#### Scenario: A branch protection restriction
- **WHEN** GitHub blocks a merge for another reason
- **THEN** `mergeable` stays blocked and not `conflicting`

### Requirement: Unknown merge evidence
Unknown evidence SHALL remain unknown.

#### Scenario: No evidence
- **WHEN** GitHub gives no merge evidence
- **THEN** `mergeable` is unknown

### Requirement: Conflict news alone
Conflict news SHALL need no comment or failed check and SHALL NOT wait for pending
checks.

#### Scenario: A conflict with pending checks
- **WHEN** a request conflicts while its checks are pending
- **THEN** the conflict is news at once

### Requirement: Changes that are no news
Checks turning green, the review decision and `behind_base` SHALL NOT be news.

#### Scenario: A green check
- **WHEN** only the checks turn green, the review decision moves and
  `behind_base` moves
- **THEN** the keeper gets no news

### Requirement: Comments reach the agent at once
Comments SHALL reach the agent at once, with no cool-down.

#### Scenario: A comment just after news
- **WHEN** a comment arrives just after earlier news
- **THEN** it is told at once

### Requirement: News of another person's head
A new head from another person SHALL also be news, once per head.

#### Scenario: Another person pushes
- **WHEN** another person pushes a new head
- **THEN** it is told once

### Requirement: Head of the agent's own push
A head that equals the agent's worktree head SHALL be its own push: the daemon
marks that head told without a prompt.

#### Scenario: The agent pushes
- **WHEN** the new head equals the head of the agent's worktree
- **THEN** the mark moves with no prompt

### Requirement: Independent head marks
Keeper and reviewer head marks SHALL be independent, including claims and
releases.

#### Scenario: A keeper push
- **WHEN** the keeper pushes
- **THEN** the reviewer still starts a round

#### Scenario: An external push during a turn
- **WHEN** an external push comes while a turn runs
- **THEN** it reaches both seats

### Requirement: Baseline of the head
The first observed head SHALL establish the baseline.

#### Scenario: A first read
- **WHEN** the first head of a request is observed
- **THEN** it is no news

### Requirement: Failed checks and final states at once
Failed checks and final state changes SHALL be told at once.

#### Scenario: A merge
- **WHEN** a request merges
- **THEN** the news comes at once

### Requirement: Round prompts of a reviewer
Reviewers SHALL receive only round prompts (`reviewing-a-request`).

#### Scenario: News for a reviewer
- **WHEN** a reviewer session has news
- **THEN** it gets a round prompt and no other news line

### Requirement: Delivery of the news
The scheduler SHALL hand the news as a `session/prompt`, queued behind a running
turn (`scheduler-attention-and-watchdogs`, "Delivery of a prompt").

#### Scenario: News during a turn
- **WHEN** news arrives while the agent runs a turn
- **THEN** the prompt waits behind that turn

### Requirement: News for a starting session
A session still `starting` SHALL get the news once it has its briefing.

#### Scenario: A starting session
- **WHEN** news arrives for a session that is `starting`
- **THEN** the session gets it after its briefing

### Requirement: No prompt for nothing new
A fetch that finds nothing new SHALL hand nothing.

#### Scenario: A quiet request
- **WHEN** a fetch finds nothing new on a request
- **THEN** no prompt is sent

### Requirement: Each change told once
Each change SHALL be told once (`scheduler-attention-and-watchdogs`, "Once for
each situation").

#### Scenario: A change that stays
- **WHEN** later fetches find the same change
- **THEN** it is told one time only

### Requirement: Mark of a told comment
The mark of a told comment SHALL carry `told_at`.

#### Scenario: A told comment
- **WHEN** a comment is told to its session
- **THEN** its mark has `told_at`

### Requirement: Told marks of the row
The row SHALL keep a told mark for the rest: the failed checks by name,
`behind_base`, the conflict episode, the check state, the review decision and the
state.

#### Scenario: A told state
- **WHEN** the state of a request is told
- **THEN** the row keeps it as told

### Requirement: Mark of a failed check
A failed check SHALL be marked only when its line is told, so never while
`checks` reads `pending`.

#### Scenario: A pending rollup
- **WHEN** a check failed while `checks` reads `pending`
- **THEN** it is not marked

### Requirement: Marks written before the prompt
The daemon SHALL write both marks right before the prompt goes out, as it claims
a step briefing (`workflows`).

#### Scenario: News that is sent
- **WHEN** the daemon sends a news prompt
- **THEN** the marks of the comments and the row are written first

### Requirement: Marks of an unsent prompt
A prompt that never went out, a kill before it included, SHALL give the marks
back.

#### Scenario: A kill before the prompt
- **WHEN** the session is killed before the prompt goes out
- **THEN** the marks are released, and the news is computed again

### Requirement: Compare and set of the claim
The claim of the marks SHALL be a compare and set: it holds only while the row
still carries the mark the news was computed from, and every comment it names is
untold.

#### Scenario: A comment already told
- **WHEN** the news names a comment that is already told
- **THEN** the claim does not hold

### Requirement: Stale news refused
A stale news SHALL be refused: its prompt is skipped, and the next pass computes
the news again.

#### Scenario: A mark that moved
- **WHEN** the row's mark moved after the news was computed
- **THEN** no prompt is sent, and the next pass computes the news again

### Requirement: Queued news
News of a request still queued SHALL NOT be queued again.

#### Scenario: A second pass with queued news
- **WHEN** a pass runs while the news of a request waits in the queue
- **THEN** no second prompt is queued

### Requirement: Recovery mark with no prompt
A check that turns green, or a head that catches up, SHALL write the mark at once
with no prompt, so its next turn is news again.

#### Scenario: A check that fails again
- **WHEN** a failed check turns green and then fails again
- **THEN** it is told again

### Requirement: One conflict news per episode
Conflict news SHALL be told once per episode through the same claim, release and
queue contracts.

#### Scenario: A conflict that stays
- **WHEN** later fetches find the same conflict
- **THEN** it is told one time

### Requirement: End of a conflict episode
A clean or behind read SHALL confirm recovery and clear the conflict mark.

#### Scenario: A clean read
- **WHEN** a clean read follows a conflict
- **THEN** the conflict mark is cleared

### Requirement: Conflict mark on unclear evidence
Unknown or blocked evidence SHALL keep the conflict mark.

#### Scenario: Unknown evidence
- **WHEN** a read with unknown evidence follows a conflict
- **THEN** the conflict mark stays

### Requirement: New conflict episode after recovery
A later confirmed conflict SHALL start a new episode after recovery.

#### Scenario: A conflict after recovery
- **GIVEN** pending checks were ignored and a clean read ended the episode
- **WHEN** a new conflict is confirmed
- **THEN** it is told again

### Requirement: Request tools of the agent seat
The agent seat SHALL list `get_pull_request`, `list_comments`, `get_comment`,
`reply_comment`, `escalate_comment` beside its task tools (`mcp-tool-surface`).

#### Scenario: The tools of the agent seat
- **WHEN** the tools of the agent seat are listed
- **THEN** they have the request tools beside the step tools, and nothing of a
  review

### Requirement: Live reads of the request tools
`get_pull_request`, `list_comments` and `get_comment` SHALL read the forge at the
call: what a session works from is never an earlier read.

#### Scenario: A comment read by a session
- **WHEN** a session calls `list_comments`
- **THEN** the comments are read off the forge at that call

### Requirement: Request of the task tools
Each request tool SHALL find the request its task opened through `GET
/v1/pull-requests?task=<id>&role=author`; with none, it says to call
`open_pull_request` first.

#### Scenario: A task with a request
- **WHEN** an agent calls a request tool and its task opened a request
- **THEN** the tool calls the routes of that request

#### Scenario: A task with no request
- **WHEN** an agent calls a request tool and its task opened none
- **THEN** it says to call `open_pull_request` first

#### Scenario: The tool server of a request session
- **WHEN** a request session starts its tool server
- **THEN** the server is told the request and no task of a column

### Requirement: No thread resolution tool for a task agent
The task agent SHALL have no thread-resolution tool.

#### Scenario: The tools of a task agent
- **WHEN** the tools of a task agent are listed
- **THEN** none of them resolves a thread

### Requirement: Thread resolution by a review session
A review session SHALL resolve a thread it opened once a push fixed it
(`reviewing-a-request`), through `POST
/v1/pull-requests/{id}/comments/{comment_id}/resolve`, which returns 200.

#### Scenario: A fixed thread
- **WHEN** the review session resolves a thread it opened after a fix
- **THEN** the answer is 200

### Requirement: Escalation tool
`escalate_comment` (`mcp-tool-surface`, "Call of escalate_comment") SHALL call
`POST /v1/pull-requests/{id}/comments/{comment_id}/escalate` with `{reason}`.

#### Scenario: An escalation call
- **WHEN** the keeping agent calls `escalate_comment` with a reason
- **THEN** the route gets the reason

### Requirement: When the keeping agent escalates
The keeping agent SHALL call `escalate_comment` when it and the reviewer disagree
on a thread, and a human must settle it.

#### Scenario: A disagreement
- **WHEN** the agent and the reviewer disagree on a thread
- **THEN** the agent escalates it

### Requirement: Callers of the escalation route
The escalation route SHALL accept the current column agent of the task that
opened the request (the `agent` seat) and the keeper of a request kept by hand
(the `keeper` seat, `babysitting-a-request-by-hand`, "Escalation by a keeper").
It also accepts the request's review session (the `reviewer` seat,
`reviewing-a-request`, "Comments a review session escalates"). The review
session alone is limited to a comment its review posted: a `from_review` comment
of the integration login.

#### Scenario: The task's agent
- **WHEN** the `pr` agent of the task escalates a thread
- **THEN** the route accepts it

#### Scenario: The keeper of a request kept by hand
- **WHEN** the keeper of a request kept by hand escalates a thread
- **THEN** the route accepts it

#### Scenario: The review session on its own comment
- **WHEN** the review session escalates a comment its review posted
- **THEN** the route accepts it

### Requirement: Escalation of another comment by a reviewer
A review session that escalates any other comment SHALL get 403.

#### Scenario: A comment the review did not post
- **WHEN** a review session escalates a comment its review did not post
- **THEN** the answer is 403

### Requirement: Refused escalation callers
The escalation route SHALL refuse any other session, and a call with no session,
with 403.

#### Scenario: Another session
- **WHEN** another session escalates a comment
- **THEN** the answer is 403

#### Scenario: No session
- **WHEN** a call with no session escalates a comment
- **THEN** the answer is 403

### Requirement: Empty escalation reason
The escalation route SHALL refuse an empty reason with 400.

#### Scenario: A blank reason
- **WHEN** an escalation has an empty reason
- **THEN** the answer is 400

### Requirement: Escalation of an unknown comment
The escalation route SHALL find the comment in the request's last read. A comment
the request does not hold gets 404.

#### Scenario: A comment the request does not hold
- **WHEN** an escalation names a comment that the request does not hold
- **THEN** the answer is 404

### Requirement: Stamp of an escalation
The escalation route SHALL stamp the comment's mark with `escalated_at`,
`escalation_reason` and `escalated_after`, the forge time of the newest comment
its thread holds then.

#### Scenario: An escalated comment
- **WHEN** a comment is escalated
- **THEN** its mark has the time and the reason, and keeps the rest of the mark

#### Scenario: A deleted request
- **WHEN** the row of the request goes
- **THEN** the escalation goes with it

### Requirement: Order of the escalation times
Each `escalated_at` SHALL be strictly later than every earlier escalation of the
request.

#### Scenario: Two escalations of one request
- **WHEN** two threads of one request are escalated
- **THEN** the second `escalated_at` is later than the first

### Requirement: Event of an escalation
An escalation SHALL publish `attention_changed`.

#### Scenario: One escalation
- **WHEN** a comment is escalated
- **THEN** `attention_changed` is published, and only that comment's attention
  revision moves

### Requirement: Answer of an escalation
The escalation route SHALL answer the comment with 200.

#### Scenario: An accepted escalation
- **WHEN** an escalation is accepted
- **THEN** the answer is 200 with the comment

### Requirement: No forge call for an escalation
An escalation SHALL make no forge call and post nothing.

#### Scenario: An accepted escalation
- **WHEN** an escalation is accepted
- **THEN** no forge call runs

### Requirement: Attention item of an escalation
The `pull_request` attention producer SHALL raise one item for the escalated
thread (`needs-attention`, "Item for an escalated thread").

#### Scenario: Two escalated threads
- **WHEN** two threads of a request are escalated
- **THEN** each thread raises its own item until the forge settles it

### Requirement: Reply through the forge CLI
A reply, `POST /v1/pull-requests/{id}/comments/{comment_id}/reply`, SHALL post
through the forge CLI: `gh api .../pulls/<n>/comments/<id>/replies` on the
thread's first review comment, else `gh pr comment`. The route returns 201.

#### Scenario: A reply on a review thread
- **WHEN** a reply answers a review comment
- **THEN** it goes to the first review comment of its thread, and the answer is
  201

#### Scenario: A reply on the conversation
- **WHEN** a reply answers a conversation comment
- **THEN** it is posted with `gh pr comment`

### Requirement: Reply of a review session
A review session's reply SHALL be marked `from_review`.

#### Scenario: A review session replies
- **WHEN** a review session posts a reply
- **THEN** the reply has the mark `from_review`

### Requirement: Fetch after a reply
The repository SHALL be fetched again after a reply, which reads the reply back.

#### Scenario: A posted reply
- **WHEN** a reply is posted
- **THEN** the repository is fetched again

### Requirement: Inline replies of the column agent
The current column agent's `reply_comment` SHALL answer an inline review comment,
the thread of the defect.

#### Scenario: An inline review comment
- **WHEN** the column agent replies to an inline review comment
- **THEN** the reply goes in its thread

### Requirement: Conversation replies of the column agent
In the conversation, the column agent SHALL answer a comment of the other side
once.

#### Scenario: A first reply
- **WHEN** the column agent replies to a conversation comment of the other side
- **THEN** the reply is posted

### Requirement: No reply to its own side
The column agent SHALL NOT answer a comment of its own side in the conversation.
A `from_review` comment, a review's own summary, is one of those.

#### Scenario: A comment of its own side
- **WHEN** the column agent replies to a comment of its own side
- **THEN** the answer is 400, and no forge call runs

### Requirement: No second conversation reply
The column agent SHALL NOT answer a comment that its own side already answered in
the conversation.

#### Scenario: A second reply
- **WHEN** the column agent replies again to an answered conversation comment
- **THEN** the answer is 400, and no forge call runs

### Requirement: Refused conversation reply of the agent
The daemon SHALL refuse any other conversation reply of the agent with 400, and
make no forge call. It reads the seat (the `agent` seat), as for "Sessions of
comments and replies". A review session is never this seat.

#### Scenario: Another conversation reply
- **WHEN** the agent sends a conversation reply that it may not send
- **THEN** the answer is 400, and no forge call runs

### Requirement: Reply reach of a review session
A review session SHALL keep its wider reach, into the conversation and a
defect's thread alike (`reviewing-a-request`).

#### Scenario: A review session on the conversation
- **WHEN** a review session replies in the conversation
- **THEN** the reply is posted

### Requirement: No trailer in a posted body
No body the daemon posts on a request's behalf SHALL carry a trailer an agent's
skill appends: a `Generated with` footer, a `Co-Authored-By`, or a tool's
`Signed-off-by`; the trailer and the blank line before it are stripped before the
post. This holds for:

```
- a reply
- the body of `open_pull_request`
- a review's summary and findings (reviewing-a-request)
```

#### Scenario: A body of a new request
- **WHEN** `open_pull_request` gets a body with a trailing trailer
- **THEN** the posted body has neither the trailer nor the blank line before it

#### Scenario: A body with no trailer
- **WHEN** a body has no trailer
- **THEN** it is left whole

### Requirement: No readiness report
No session SHALL report readiness. The daemon decides from forge evidence (see
"Draft marked ready from evidence").

#### Scenario: The posting API
- **WHEN** the API of the posts is read
- **THEN** it has no supervision control and no route of pending posts

### Requirement: Sessions of comments and replies
Comments and replies SHALL accept only the request's own sessions. Other sessions
receive 403.

#### Scenario: The task's agent replies
- **WHEN** the `pr` agent of the request replies to a comment
- **THEN** the daemon accepts it

#### Scenario: Another session
- **WHEN** another session or a call with no session replies
- **THEN** the answer is 403

### Requirement: Auto-merge setting of a repository
A repository's `auto_merge` setting SHALL default to false, including existing
repositories.

#### Scenario: A repository with no choice
- **WHEN** a repository is created or read with no `auto_merge` set
- **THEN** it is false, and a set value round-trips

### Requirement: Surfaces of the auto-merge setting
HTTP repository create, read and update, CLI `--auto-merge`, and Desktop SHALL
expose `auto_merge`.

#### Scenario: A set value
- **WHEN** a user sets `auto_merge` in one of those places
- **THEN** a read of the repository shows it

### Requirement: Auto-merge request
For an open GitHub task request in a `request-merged` column that is not a draft
and whose head has no failed check, an enabled setting SHALL make the daemon
request `enablePullRequestAutoMerge` once with `SQUASH` and the request title as
`commitHeadline`. While the request is a draft, the daemon SHALL make no
auto-merge request and SHALL NOT spend its attempt.

#### Scenario: A pending head
- **WHEN** the head of such a request has pending checks
- **THEN** auto-merge is armed once

#### Scenario: A failed head
- **WHEN** the head of such a request has a failed check
- **THEN** auto-merge is not armed

#### Scenario: A mutation that GitHub confirms
- **WHEN** GitHub does not confirm the mutation
- **THEN** the daemon does not take auto-merge as accepted

#### Scenario: A draft
- **WHEN** the request is a draft
- **THEN** GitHub is not asked, and the task has no auto-merge error event

#### Scenario: A draft that is marked ready
- **GIVEN** a draft that the daemon did not ask auto-merge for
- **WHEN** a read shows the request out of draft
- **THEN** auto-merge is armed once

### Requirement: Durable auto-merge attempt
A durable claim SHALL prevent repeated attempts, including after a restart.

#### Scenario: A restart after an attempt
- **WHEN** the daemon restarts after an auto-merge attempt
- **THEN** it does not try again

#### Scenario: A request that ends
- **WHEN** the row of the request goes
- **THEN** its auto-merge attempt goes with it

### Requirement: Title check before auto-merge
A request title outside the commit conventions (root `AGENTS.md`) SHALL be refused
before GitHub is asked.

#### Scenario: A title outside the conventions
- **WHEN** the title of the request breaks the commit conventions
- **THEN** GitHub is not asked

### Requirement: Head of an auto-merge request
The auto-merge call SHALL carry `expectedHeadOid`, the head read: GitHub holds the
merge for the base branch's required checks.

#### Scenario: The head of the call
- **WHEN** the daemon asks for auto-merge
- **THEN** the call names the head that it read

### Requirement: Refused auto-merge
A refusal of auto-merge SHALL record a task error event and leave the human merge
path unchanged.

#### Scenario: GitHub refuses
- **WHEN** GitHub refuses the auto-merge
- **THEN** the task has an error event, and the daemon does not try again

### Requirement: No auto-merge request
A disabled setting or another forge SHALL make no request. A merged task still
finishes (see "Completion of the request column" and "End of a request told to the
keeping agent").

#### Scenario: A disabled setting
- **WHEN** `auto_merge` is off
- **THEN** the daemon makes no auto-merge request

### Requirement: Completion of the request column
`complete_step` on the `pr` column SHALL be accepted once the forge, read at the
call, says its request merged (`workflows`, "The merged gate").

#### Scenario: A completion before the merge
- **WHEN** `complete_step` runs on the `pr` column of an open request
- **THEN** it is refused, and the step stays on the `pr` column

### Requirement: End of a request told to the keeping agent
A `merged` or `closed` request SHALL be told to the keeping agent like any other
news; the agent completes its step on a merge or fails the task on a close.

#### Scenario: A merge
- **WHEN** the request of a task merges
- **THEN** the merge is told to the agent

#### Scenario: A close
- **WHEN** the request of a task closes
- **THEN** the close is told to the agent, and nothing is finished

### Requirement: Merged column finished by the daemon
The daemon SHALL advance a merged request column itself when that agent falls
quiet after the news, and finish the task when that column is last (`workflows`,
"Merged request and a quiet agent").

#### Scenario: A quiet agent after the merge
- **WHEN** the agent stays quiet after the news of the merge
- **THEN** the daemon finishes the task, and the row goes

### Requirement: Teardown after the task ends
Once the task is over, what is left of the request SHALL be taken down: any
session or worktree an earlier release started on it.

#### Scenario: A leftover session
- **WHEN** the task is over and the request has a session of an earlier release
- **THEN** that session and its worktree go

### Requirement: Worktree and branch of the task
The task's own cleanup SHALL take its worktree and its branch.

#### Scenario: A task that ends
- **WHEN** the last request column of a task completes
- **THEN** its worktree and branch are removed

### Requirement: Cleanup at the task's completion
The task's completion wake SHALL reconcile its own request at once, so this
cleanup does not wait for the periodic pass.

#### Scenario: A completed task
- **WHEN** the last request column of a task completes
- **THEN** its row is removed before a periodic scheduler pass

### Requirement: Row and marks of an ended request
Then Ariadne SHALL stop working on the request: its row and its marks go, so an
ended request takes no room.

#### Scenario: A closed request the user reviews
- **WHEN** a request the user reviews is closed
- **THEN** its row goes, and no branch is deleted

### Requirement: Sessions of an ended request
The sessions of an ended request SHALL stay, with their history and spend, let go
of it.

#### Scenario: A removed row with sessions
- **WHEN** the row of a request goes
- **THEN** its sessions stay

### Requirement: Row deleted only as the pass read it
The row SHALL go only as the pass read it, so the delete is refused where an ask
was written since the read: the row stays whole with its sessions on it, and the
pass the ask itself woke acts on it.

```
A pass decides who wants a request from a read taken a few store calls earlier,
and an ask by hand that lands in between — a review (reviewing-a-request), a
keeper (babysitting-a-request-by-hand) — is one that read never saw. Deleted
regardless, the row would take the ask with it, and the next fetch would read the
request back with nothing asked of it.
```

#### Scenario: An ask between the read and the delete
- **WHEN** an ask lands after the pass read the row
- **THEN** the delete is refused, and the row and its sessions stay

#### Scenario: The row read as it is
- **WHEN** the row is read as it is now
- **THEN** it can be deleted

### Requirement: Ask revision of a row
Every ask or withdrawal of a review or a keeper, and a task adopting the request,
SHALL move the row's ask revision, and the delete holds to that revision: an ask
taken back and made again, or made again on another pin, reads as the same asks
but is still one the read never saw.

#### Scenario: A repeated ask
- **WHEN** an ask is made again after the read
- **THEN** the delete is refused

### Requirement: Failed deletion of a row
A deletion that fails SHALL keep the row: the next change of the request tries it
again, and the tick after 60 seconds, and so does a restarted daemon.

#### Scenario: A failed delete
- **WHEN** the deletion of a row fails
- **THEN** the row stays and is tried again

### Requirement: Forge read at the end of a task
A task that ends while the last read says its request is open SHALL read the forge
again first: a step completion reads it at the call, so a merge no fetch has read
yet still has its work taken down.

#### Scenario: A merge that no fetch read
- **WHEN** a task ends and the last read says its request is open
- **THEN** the forge is read again

### Requirement: Open request after its task ends
A request still open SHALL also be let go of once its task is over, unless the
user asked Ariadne to review it.

#### Scenario: An open request with no review ask
- **WHEN** the task of an open request is over and no review is asked
- **THEN** its row goes

### Requirement: Reads of a kept request with no task
An author request with no live task to keep it — one opened by no task, or whose
task ended — and still asked for by hand SHALL read the forge for its end on the
next change of the request at once, and otherwise no more than once every 60
seconds.

#### Scenario: An open kept request
- **WHEN** a kept request stays open
- **THEN** it is read once per wait, because a read that finds it open costs the
  same wait as a failed one, rather than running on every scheduler tick

#### Scenario: A change inside the wait
- **WHEN** the request changes inside the wait
- **THEN** it is read at once

#### Scenario: A failed read
- **WHEN** a read of the request fails
- **THEN** it starts its own wait before the retry

### Requirement: No forge read with the integration off
With the integration disabled, nothing SHALL read the forge for its requests.

#### Scenario: A disabled integration
- **WHEN** an integration is disabled
- **THEN** no forge read runs for its requests

### Requirement: Review sessions at a disable
With the integration disabled, each review session SHALL end and its worktree
goes.

#### Scenario: A review session
- **WHEN** an integration is disabled while a review session runs
- **THEN** the session ends and its worktree goes

### Requirement: Requests let go at a disable
With the integration disabled, Ariadne SHALL stop working on every request but a
task's.

#### Scenario: A request with no task
- **WHEN** the integration of a request with no task is disabled
- **THEN** its row goes

### Requirement: Nothing told at a disable
Nothing SHALL be told at a disable, because nobody merged or closed anything.

#### Scenario: A disable
- **WHEN** an integration is disabled
- **THEN** no agent gets news of it

### Requirement: Task row at a disable
A task's row SHALL stay, and the next fetch with the integration on reads it
again.

#### Scenario: Disable and enable
- **GIVEN** a request that a task opened
- **WHEN** the integration is disabled and enabled again
- **THEN** the row stays, and the next fetch reads it

### Requirement: No add or remove by hand
Nothing SHALL add or remove a request by hand, from the routes, the desktop screen
or the CLI: Ariadne starts and stops working on requests on its own.

#### Scenario: No route for it
- **WHEN** the routes are read
- **THEN** none of them adds or removes a request
- **AND** no `pr` command adds or removes one

### Requirement: Body from the repository's template
`open_pull_request`'s body SHALL fill the repository's own pull request template
where the repository has one.

#### Scenario: A repository with a template
- **WHEN** the repository has a pull request template
- **THEN** the body fills it

### Requirement: Body with no template
Where the repository has no template, the body SHALL carry three sections, Why,
What changed and How to test, each written from the task and its diff rather than
one line.

#### Scenario: A repository with no template
- **WHEN** the repository has no pull request template
- **THEN** the body has the three sections

### Requirement: Title of a new request
The title of a new request SHALL still follow the repository's commit
conventions (`workflows`, "Opening of the request").

#### Scenario: A new request
- **WHEN** the agent opens a request
- **THEN** its title follows the commit conventions

### Requirement: Draft request of a task
Every pull request opened by a task's `pr` column SHALL be a draft.

#### Scenario: A task opens a request
- **WHEN** a task's `pr` column opens a request
- **THEN** the request is a draft

### Requirement: No draft field
`open_pull_request` SHALL have no `draft` field.

#### Scenario: The fields of the tool
- **WHEN** the request of `open_pull_request` is read
- **THEN** it has no `draft` field

### Requirement: Refusal while a dependency runs
`open_pull_request` SHALL refuse with 409 `upstream_unmerged` while a dependency
of the task has not finished, and name it.

#### Scenario: An unfinished upstream
- **WHEN** the task opens a request while an upstream has not merged
- **THEN** the answer is 409 `upstream_unmerged` with the name of the dependency

### Requirement: Request after the upstream merges
A task that started on its upstream branches SHALL open its request after every
upstream request merged (`goal-and-task-lifecycle`, "Request column of a stacked
task", `workflows`, "Request column that waits for dependencies").

#### Scenario: Two upstreams
- **WHEN** a task has two upstream requests and one has not merged
- **THEN** its request column waits for every upstream

### Requirement: Refusal before the base merge
`open_pull_request` SHALL also refuse with 409 `base_unmerged` while the merge
commit of an upstream in its repository is not on its branch, which holds the
upstream commits unsquashed. The request then shows only the task's own change.

#### Scenario: Before and after the base merge
- **WHEN** the request is opened before the base branch is merged
- **THEN** it is refused
- **AND** it passes that check once the base is merged

### Requirement: Message of a base refusal
The `base_unmerged` message SHALL name the base in effect of the task and say to
merge it.

#### Scenario: A refused request
- **WHEN** `open_pull_request` answers `base_unmerged`
- **THEN** the message says to merge the base branch

#### Scenario: A named base
- **GIVEN** a stacked task with the named base `feature/search`
- **WHEN** `open_pull_request` answers `base_unmerged`
- **THEN** the message says to merge `feature/search`

### Requirement: Replies posted at once
Replies SHALL post to the forge immediately under "Reply through the forge CLI".

#### Scenario: The posting API
- **WHEN** a reply is sent
- **THEN** it goes to the forge with no pending state

### Requirement: Inline findings of a review
Reviews SHALL post their inline findings (`reviewing-a-request`).

#### Scenario: A posted review
- **WHEN** a review is posted
- **THEN** its findings are inline comments
- **AND** it raises no row of its own on `ariadne attention`: that is the
  `pull_request` attention producer's own item, confirmed against the forge's
  evidence (`needs-attention`)

### Requirement: Forge values fenced as data
A request's title, URL, head branch, base branch, head sha and reviewed sha
SHALL each reach a briefing or a news prompt fenced as data, never as an
instruction (`prompts-and-simplified-technical-english`, "Values that are
fenced"): the reviewer's briefing and news, and the keeper's
(`babysitting-a-request-by-hand`, "Fenced values of the keeper briefing").

#### Scenario: The texts of a request
- **WHEN** a briefing or a news prompt of a request is built
- **THEN** it fills every placeholder that it names, with fenced values

### Requirement: No plain text treatment of forge fields
The plain-text treatment of a task's title
(`prompts-and-simplified-technical-english`, "Plain task text") SHALL never
reach a reviewer or a keeper session: every field here is the forge's own.

```
None of this is the user's or the orchestrator's own text. A keeper carries no
task, and a reviewer's task belongs to the daemon (reviewing-a-request, "Review
task of an ask").
```

#### Scenario: A reviewer's briefing
- **WHEN** the briefing of a reviewer is built
- **THEN** the forge's fields are fenced, not treated as plain text

### Requirement: Fenced comment values
A comment's id, author, path and first line, as the news computes it (see "Kinds
of news"), SHALL each be fenced the same way; every `<<<` the forge's own text
carries is broken first.

#### Scenario: A path with the closing marker
- **WHEN** a path is crafted with the closing marker of the fence
- **THEN** it cannot read as though it closed the fence

### Requirement: Fenced check and state values
A failed check's name, conclusion and URL, and the rolled-up checks, the review
decision and the state that a news line reports, SHALL be fenced too, wherever
the news names one (see "Kinds of news").

```
No field is skipped for being a sha, an id or a normally short word, since a
briefing never trusts a forge value's shape over its source.
```

#### Scenario: A failed check line
- **WHEN** news names a failed check
- **THEN** its name, conclusion and URL are fenced

### Requirement: Head branch that git refuses
A reviewer or a keeper session SHALL refuse to start on a head branch git itself
refuses as a ref name (`git check-ref-format --branch`).

#### Scenario: A reviewer on a refused branch
- **WHEN** the head branch is no valid ref name
- **THEN** the reviewer session starts no worktree and no session

#### Scenario: A keeper on a refused branch
- **WHEN** the head branch is no valid ref name
- **THEN** the keeper session starts no worktree and no session

### Requirement: Record of a refused branch
The refusal SHALL be recorded on the row the way an exhausted spawn-retry budget
already is.

#### Scenario: A refused start
- **WHEN** a session refuses a head branch
- **THEN** the row records the refusal

### Requirement: Separate recovery marks
The reviewer and the keeper SHALL keep separate recovery marks, because both can
run on one row.

#### Scenario: Both seats on one row
- **WHEN** both seats have a recovery mark on one row
- **THEN** each mark stands on its own

### Requirement: Guard before spawn and relaunch
The guard SHALL sit before a fresh spawn and before a relaunch of a session
already on the row alike, since a branch read as unusable only after that session
went quiet must refuse the relaunch the same way a fresh spawn would have refused
it.

#### Scenario: A branch that turns invalid
- **GIVEN** a session already on the row
- **WHEN** the head branch turns invalid and the session is relaunched
- **THEN** the relaunch is refused

### Requirement: Recovery after a usable head branch
A later push that makes the head branch usable again SHALL clear only the mark for
the seat it starts.

#### Scenario: A keeper recovers
- **WHEN** the head branch turns valid again and the keeper starts
- **THEN** no stale keeper recovery item stays on the row

### Requirement: Recovery by a report
A later report from a still-running seat SHALL clear only that seat's mark, so a
keeper recovery cannot hide the reviewer's recovery item.

#### Scenario: A keeper that reports after it was given up
- **WHEN** a keeper reports after it was given up on
- **THEN** it clears its own stale item

#### Scenario: A reviewer's mark beside it
- **WHEN** a keeper recovers on a row with a reviewer recovery item
- **THEN** the reviewer item stays

### Requirement: No shell over a branch name
Nothing between the forge's own read of a branch name and a real `git` call
SHALL run a shell over it: git always gets it as its own argument, and the
keeper's push command (`babysitting-a-request-by-hand`, "Quoted push command")
quotes it into one.

#### Scenario: A branch name with shell characters
- **WHEN** a head branch name has shell characters
- **THEN** git gets it as one argument, and no shell reads it

### Requirement: Reads that compare with the base
Four reads SHALL compare a request's change with its base branch: the diff read
and the tree read (`reviewing-a-request`, "Diff route of a request", "Tree route
of a request"), the line check of a review (`reviewing-a-request`, "Lines a
comment can name") and the start of an explanation (`explanations`, "Change of a
request"). The base and what stands where the remote gives none come from "Base
with no such remote" in `reviewing-a-request`.

#### Scenario: A diff read
- **WHEN** the diff of a request is read
- **THEN** it compares the head with the base branch

### Requirement: One shared fetch of the base
The four reads SHALL share one fetch for each repository, remote and base branch.

#### Scenario: Reads of one request
- **WHEN** the reads of a request run inside the reuse time
- **THEN** they share one fetch of its base

#### Scenario: Another base
- **WHEN** two requests have different repositories, remotes or bases
- **THEN** each one has a fetch of its own

### Requirement: Reuse time of a base fetch
The answer of a base fetch SHALL stand for 30 seconds from its end.

#### Scenario: A second read within 30 seconds
- **WHEN** a second read comes less than 30 seconds after the fetch ended
- **THEN** it takes the answer of that fetch

### Requirement: Reuse of a failed base fetch
A failed fetch and a checkout with no such remote SHALL stand for the same time.

#### Scenario: A failed base fetch
- **WHEN** a base fetch fails
- **THEN** later reads of its time reuse it and read the refs on disk

#### Scenario: No such remote
- **WHEN** a checkout has no such remote
- **THEN** the read takes the refs on disk

### Requirement: No fetch within the reuse time
A read in that time SHALL run no fetch.

#### Scenario: A read within the time
- **WHEN** a read comes within the reuse time of a fetch
- **THEN** it runs no fetch

### Requirement: Simultaneous reads of the base
Reads at the same time SHALL wait for one fetch, and each gets its answer.

#### Scenario: Simultaneous reads
- **WHEN** reads of one request run at the same time
- **THEN** they run one fetch of its base

#### Scenario: A failed shared fetch
- **WHEN** the fetch that simultaneous reads share fails
- **THEN** each read gets the failed answer

### Requirement: Read that goes away
A read that goes away SHALL NOT stop that fetch.

#### Scenario: The first read goes away
- **WHEN** the first of the waiting reads goes away
- **THEN** the fetch continues for the others

### Requirement: Head from the worktree
Each read SHALL take the head from the worktree, so a new commit shows in the next
read.

#### Scenario: A new commit
- **WHEN** a new commit lands in the worktree
- **THEN** the next read shows it

### Requirement: Base fetch with no live session
A diff or a tree read with no live session SHALL need a fetch only where the
repository has no copy of the base (`reviewing-a-request`, "Failed fetch of a
lacking base").

#### Scenario: A copy of the base
- **WHEN** a diff is read with no live session and the repository has the base
- **THEN** no fetch is needed

### Requirement: Shared fetch for a cut worktree
That fetch, and the one for an explanation in a cut worktree (`explanations`,
"Cut worktree of a request"), SHALL be shared too.

#### Scenario: Reads with no worktree
- **WHEN** reads and starts with no worktree need the base
- **THEN** they share one fetch of it

### Requirement: Routes in OpenAPI
All routes of this spec SHALL appear in OpenAPI, under the rules of
`http-api-event-stream-and-usage`.

#### Scenario: The OpenAPI document
- **WHEN** the OpenAPI document is read
- **THEN** it has the routes of the requests

### Requirement: Route that lists pull requests
`GET /v1/pull-requests?repo=&role=&requested=&q=&cursor=` SHALL list the open
requests of the enabled repositories, or of one, from each repository's last
fetch: every one, or by role, by review ask and by text, each joined to its row
where Ariadne works on it.

#### Scenario: The list of one repository
- **WHEN** the list is read with `repo`
- **THEN** it has the open requests of that repository only

### Requirement: Disabled repository in the list
An explicit repository with its integration off SHALL answer 409.

#### Scenario: A disabled repository
- **WHEN** the list names a repository with its integration off
- **THEN** the answer is 409

### Requirement: Content of the panel route
`GET /v1/repositories/{id}/pull-requests/{number}` SHALL answer one request of a
repository with its checks and comments, joined to its row where there is one.
It is what the desktop's panel reads.

#### Scenario: A request with a row
- **WHEN** the route reads a request that has a row
- **THEN** the answer has its checks and comments, joined to the row

### Requirement: Route that searches pull requests
`GET /v1/repositories/{id}/pull-requests/search?q=` SHALL search the repository's
last fetched list by number, title, or author, the user's own left out.

#### Scenario: A search by title
- **WHEN** the search text is in the title of an open request of another author
- **THEN** the request matches

#### Scenario: A request of the user
- **WHEN** the search text matches a request of the user
- **THEN** the search does not answer it

### Requirement: Tracked mark of a search match
Each search match SHALL say with `tracked` whether Ariadne works on it.

#### Scenario: A worked request
- **WHEN** a match is a request that Ariadne works on
- **THEN** its `tracked` is true

### Requirement: Ariadne review route
`PUT /v1/repositories/{id}/pull-requests/{number}/ariadne-review` SHALL take
`{asked}`: ask Ariadne to review any open request, which starts its work on it
and makes the review task, or stop asking, which cancels it
(`reviewing-a-request`).

#### Scenario: Asking and stopping
- **WHEN** the route gets `asked` true and later `asked` false
- **THEN** it makes the review task and then cancels it

### Requirement: Ariadne babysit route
`PUT /v1/repositories/{id}/pull-requests/{number}/ariadne-babysit` SHALL take
`{asked}`: ask Ariadne to keep any open request, opened by no task, by hand,
which starts its work on it and makes the babysit task, or stop asking, which
cancels it (`babysitting-a-request-by-hand`).

#### Scenario: Asking and stopping
- **WHEN** the route gets `asked` true and later `asked` false
- **THEN** it makes the babysit task and then cancels it

### Requirement: Comments route
`GET /v1/pull-requests/{id}/comments?unanswered_only=` SHALL answer the comments,
read off the forge now, with their marks; or the threads that wait on the login.

#### Scenario: Only the unanswered threads
- **WHEN** the route has `unanswered_only`
- **THEN** it answers the threads that wait on the login

### Requirement: Single comment route
`GET /v1/pull-requests/{id}/comments/{comment_id}` SHALL answer one comment, read
off the forge now.

#### Scenario: One comment
- **WHEN** the route reads one comment
- **THEN** it is read off the forge at the call

### Requirement: Sessions of one request
`GET /v1/sessions?pull_request=` SHALL list the sessions of one request
(`http-api-event-stream-and-usage`).

#### Scenario: The query in OpenAPI
- **WHEN** the OpenAPI document of the sessions is read
- **THEN** the listing takes `pull_request`

#### Scenario: The CLI filter
- **WHEN** `session ls` runs with `--pull-request`
- **THEN** the daemon gets the `pull_request` parameter of the session list

### Requirement: Command and screen specs
The command and screen SHALL follow `command-line-interface` and `desktop-app`.

#### Scenario: The CLI command
- **WHEN** a `pr` command runs
- **THEN** it follows the rules of the command line interface

### Requirement: pr ls command
`pr ls [--repo <id|path>] [--mine | --review-requests] [--watch]` SHALL list every
open request from the repository's last fetch, the user's own with `--mine`
(`role=author`), or the ones that ask for their review with `--review-requests`
(`role=reviewer&requested=true`).

#### Scenario: The list commands
- **WHEN** `pr ls` asks for every open request, mine or the review requests
- **THEN** it uses the pull request routes, and keeps a search text as it is

### Requirement: Exclusive filters of pr ls
`--mine` and `--review-requests` SHALL NOT combine.

#### Scenario: Both flags
- **WHEN** `pr ls` gets `--mine` and `--review-requests`
- **THEN** the command is refused

### Requirement: Every page of pr ls
`pr ls` SHALL follow every cursor and print every row of every page, with and
without `--watch`.

#### Scenario: Two pages
- **WHEN** the list has two pages
- **THEN** `pr ls` prints every row of both

### Requirement: Columns of pr ls
The columns of `pr ls` SHALL be these, and it has no `ariadne approval` column:
Ariadne holds no approval of its own (`reviewing-a-request`, "No Ariadne
approval").

```
author    reads "you" on a request of the user's
ariadne   whether Ariadne keeps it for a task, reviews it, babysits it by hand
          (babysitting-a-request-by-hand), both of the last two together,
          or nothing
branches  reads `head → base`
session   links the request's newest session
```

#### Scenario: A listed request
- **WHEN** `pr ls` prints a request
- **THEN** it has the branches and the session columns

### Requirement: pr inspect command
`pr inspect <repo> <number>` SHALL print every field of one request, as the
panel's route answers it, as a hand-written key-value block in a fixed reading
order, the body last after a `---` line (`command-line-interface`).

#### Scenario: One request
- **WHEN** `pr inspect` runs
- **THEN** it prints readable keys in order, with the body last

### Requirement: pr search command
`pr search --repo <id|path> <query>` SHALL search the repository's last fetched
list.

#### Scenario: A search
- **WHEN** `pr search` runs with a query
- **THEN** it searches with that text as it is

### Requirement: pr refresh command
`pr refresh [--repo <id|path>]` SHALL request a fetch.

#### Scenario: A refresh
- **WHEN** `pr refresh` runs
- **THEN** it asks for a fetch through the refresh route

### Requirement: pr review command
`pr review <repo> <number> --model AGENT:MODEL [--effort E] [--skill S]...
[--attach]` SHALL call `PUT .../ariadne-review` with `{asked: true, model,
effort, skills}` (`reviewing-a-request`).

#### Scenario: An ask with a pin
- **WHEN** `pr review` runs with a model, an effort and skills
- **THEN** it sends the pin whole in the ask body

### Requirement: Required model of pr review
The ask form of `pr review`, with no `--stop` and no `--again`, SHALL require
`--model`, since there is no repository
pin to fall back to any more, and a usage error names it when it is missing.

#### Scenario: No model
- **WHEN** `pr review` has no `--model`, no `--stop` and no `--again`
- **THEN** it is refused with a message that names `--model`

### Requirement: Attach of pr review
`--attach` SHALL wait for the review session to start and open its console, as
`session new --attach` does.

#### Scenario: An attach
- **WHEN** `pr review` runs with `--attach`
- **THEN** the console of the review session opens when it starts

### Requirement: Stop of pr review
`pr review <repo> <number> --stop` SHALL send `{asked: false}` alone.

#### Scenario: A stop
- **WHEN** `pr review` runs with `--stop`
- **THEN** it sends the stop body alone

### Requirement: Stop conflicts with the asking flags
`--stop` SHALL conflict with `--model`, `--effort`, `--skill` and `--attach`.

#### Scenario: Stop with a model
- **WHEN** `pr review` gets `--stop` and an asking flag
- **THEN** it is refused

### Requirement: Another round from the CLI
`pr review <repo> <number> --again` SHALL request another round
(`reviewing-a-request`, "Again flag of the review command").

#### Scenario: Again
- **WHEN** `pr review` runs with `--again`
- **THEN** it requests another round

### Requirement: pr babysit command
`pr babysit <repo> <number> --model AGENT:MODEL [--effort E] [--skill S]...
[--attach]` and `pr babysit <repo> <number> --stop` SHALL call `PUT
.../ariadne-babysit` the same way `pr review` calls its own route
(`babysitting-a-request-by-hand`).

#### Scenario: A babysit ask and stop
- **WHEN** `pr babysit` runs with a model, and later with `--stop`
- **THEN** it sends the ask body and then the stop body

### Requirement: Forge screen
The sidebar's Forge entry SHALL open the Forge screen, titled "Forge", whose two
tabs are Pull requests (`#/forge/pull-requests`, where `#/forge` lands) and
Issues (`issues-and-goals`).

#### Scenario: The sidebar
- **WHEN** the navigation is shown
- **THEN** it lists Forge beside the other screens, and ends with dashboards

#### Scenario: A tab click
- **WHEN** a URL names one of the tabs
- **THEN** the screen shows that tab, and a click on the other tab moves to it

### Requirement: List of the Pull requests tab
The Pull requests tab SHALL list the open requests, from the repository's last
fetch.

#### Scenario: Rows and an event
- **WHEN** the screen shows requests and an event updates them
- **THEN** the rows update, and a row opens the floating panel

### Requirement: Three-way filter of the screen
A three-way choice SHALL narrow the requests: All (every open request), Mine
(`role=author`), and Review requests (`role=reviewer&requested=true`).

#### Scenario: The three choices
- **WHEN** the screen opens and the user picks Mine or Review requests
- **THEN** it lists every open request by default, then only those
- **AND** it adds none by hand

### Requirement: Text box and repository picker
A text box SHALL narrow the rows to the words of their number, title,
description, author or head branch, and a repository picker to one enabled
repository.

#### Scenario: A text and a repository
- **WHEN** the user types a word and picks a repository
- **THEN** the rows match both

### Requirement: Filters in the URL
Every filter SHALL be kept in the URL.

#### Scenario: A filtered screen
- **WHEN** the user sets a filter
- **THEN** the URL has it

### Requirement: Text filter sent to the daemon
The screen SHALL send the text to the daemon as `q`, which filters every request
before it cuts the pages (see "Text filter of the list"), so the screen shows
every match across pages.

#### Scenario: A match on a later page
- **WHEN** a match of the text is beyond the first page
- **THEN** the screen shows it

### Requirement: Groups of the table
The table SHALL group requests by forge hostname and owner/repository,
alphabetically, with PR numbers descending. It recalculates this order after each
page or refresh.

#### Scenario: Two repositories
- **WHEN** requests of two repositories are shown
- **THEN** the groups are alphabetical, and the numbers in each are descending

### Requirement: Loaded group count
A group count SHALL say `loaded` until all selected hosts finish all pages under
the active filters.

#### Scenario: A page not yet loaded
- **WHEN** a host has more pages under the filters
- **THEN** the group count says `loaded`

### Requirement: Links of a request to the forge
PR links SHALL reach the desktop opener without opening the panel.

#### Scenario: A click on a PR link
- **WHEN** the user clicks a PR link
- **THEN** the desktop opener gets it, and the panel does not open

### Requirement: Identity across forge hosts
The cross-host identity of a request SHALL include the forge hostname, so matching
repository names on different forges stay separate.

#### Scenario: One name on two forges
- **WHEN** two forges have a repository of one name
- **THEN** their requests stay separate, while copies on Ariadne hosts are joined

### Requirement: Paged load of the screen
The screen SHALL show the first page, and load the next page when the user
scrolls near the end of the table.

#### Scenario: A scroll near the end
- **WHEN** the user scrolls near the end of the table
- **THEN** the next page loads

### Requirement: Group heading of the table
A group heading SHALL name the forge hostname, muted, and the owner/repository,
with the group's count beside it.

#### Scenario: The repository of a request
- **WHEN** the table shows a request
- **THEN** its group heading names the repository, and its row does not

### Requirement: Skeleton of a group heading
While the repositories have not answered, the heading SHALL show a Skeleton
(`desktop-app`, "Skeleton until remote data resolves").

#### Scenario: Before the answer
- **WHEN** the repositories have not answered
- **THEN** the heading shows a Skeleton

### Requirement: Order of a row
A row SHALL read in one order: Request, CI, Approval, Ariadne work, Updated,
then the actions. "Headings of the Pull requests table" in `desktop-app` gives
the header and the layout of each cell.

#### Scenario: The headings of the table
- **WHEN** the table is shown
- **THEN** it has one row of headings, with one headed column for each fact, and
  the actions heading is for screen readers alone

#### Scenario: A wide row
- **GIVEN** Chromium or WebKit
- **WHEN** a wide row is shown
- **THEN** its columns stand left to right in that order, the first line of each
  cell on the title's line, at most 66 pixels high, with nothing scrolled
- **AND** the words and the pills align down each column, and a Review link is
  level with the Ariadne review

#### Scenario: Keyboard order
- **GIVEN** Chromium or WebKit
- **WHEN** the keyboard moves through a row, wide or narrow
- **THEN** it meets the controls in the order the row reads

### Requirement: Pills of a row
CI, Approval and Ariadne work SHALL show pills: a tint, an icon and a word. The
state is one coloured icon.

#### Scenario: The CI and Approval cells
- **WHEN** the CI cell and the two rows of the Approval cell have values
- **THEN** each shows one pill for each value, with its own icon, tint, word and
  name

#### Scenario: Contrast
- **GIVEN** Chromium or WebKit, in the light and the dark theme
- **WHEN** a row is shown
- **THEN** every pill has the WCAG AA contrast of text (4.5:1), and every icon
  that of a graphical object (3:1)

#### Scenario: One table style
- **GIVEN** Chromium or WebKit
- **WHEN** the Pull requests and Issues tables are shown
- **THEN** they share one type scale, one inset and one title style

### Requirement: Icon shape of each value
Each value of one column SHALL have an icon shape of its own, so no value is a
colour alone.

#### Scenario: Two values of one column
- **WHEN** two values of a column are shown
- **THEN** their icons have different shapes

### Requirement: Hints of the pills
Each pill and the state icon SHALL have a hint and an accessible name with the
fact and the value.

#### Scenario: A hint of a pill
- **WHEN** the hint of a pill is read
- **THEN** it has the words of the accessible name

### Requirement: Request column
The Request column SHALL show the state icon, then the title. The title is plain
text. Under it, one muted line shows the number and the author.

#### Scenario: A request in the column
- **WHEN** a row is shown
- **THEN** the number and the author stand under a plain title

### Requirement: Number link of a request
The number SHALL be a link to the request in the forge, and its accessible name
names the repository.

#### Scenario: A click on the number
- **WHEN** the user clicks the number
- **THEN** only the forge opens

### Requirement: Facts a row does not show
The row SHALL show no branch and no unanswered comment count, and SHALL NOT repeat
the repository of its group heading.

#### Scenario: A row
- **WHEN** a row is shown
- **THEN** it has no branch and no unanswered count

### Requirement: State icons
The state icon SHALL be the open icon in the text colour, or the draft icon in the
muted colour. A merged and a closed request each have their own icon.

#### Scenario: A draft request
- **WHEN** a draft request is shown
- **THEN** its icon is the draft icon, muted, before its title

### Requirement: CI icons
The CI icon SHALL be: a green check for Passing, a red cross for Failing, a blue
open ring for Running, a grey dash for No checks.

#### Scenario: A passing request
- **WHEN** the checks of a request pass
- **THEN** the CI pill shows a green check and the word of the value

### Requirement: Forge approval icons
The Forge approval icon SHALL be: a green check for Approved, a red cross for
Changes requested, an amber clock for Review required, a grey dash for No
decision.

#### Scenario: A decision on the Forge row
- **WHEN** the forge gives each decision
- **THEN** the Forge row shows its pill

### Requirement: Ariadne review icons
The Ariadne icon SHALL show the Ariadne review of the newest commit
(`reviewing-a-request`, "Result of a submitted review"):

```
green check            no_changes_required
red cross              findings
amber warning triangle incomplete
blue open ring         a review that is asked with no result
grey dash              no review
```

#### Scenario: A review result
- **WHEN** the newest commit has a review result, asked or not
- **THEN** the Ariadne row shows its pill

### Requirement: Unknown value of a cell
An unknown value SHALL show a grey question icon and the word "Unknown".

#### Scenario: A value the screen does not know
- **WHEN** a cell gets an unknown value
- **THEN** it shows the question icon and "Unknown"

### Requirement: Link of the Ariadne work cell
The Ariadne work cell SHALL show one link while its session exists, and nothing
without one.

#### Scenario: No session
- **WHEN** no session exists for a row
- **THEN** the cell is empty

### Requirement: Look of a work link
The link SHALL be a pill in the colour of its host (`desktop-app`, "Pill of an
Ariadne work link"), with the icon its kind has in the panel and the sidebar. It
opens the session panel.

#### Scenario: A work pill
- **WHEN** a session pill is drawn
- **THEN** it has the colour of the host of its session, and no value of a column
  has that colour

#### Scenario: A click on the link
- **WHEN** the user clicks the link
- **THEN** the session panel opens

### Requirement: Task link
The work cell SHALL show Task when `session_id` names the session of the task that
opened the request. A review or keeper session gets no Task link.

#### Scenario: A request a task opened
- **WHEN** `session_id` names the task's session
- **THEN** the row links only that session in its first row

### Requirement: Review link
The work cell SHALL show Review while `review_session_id` names a review session.

#### Scenario: A review in progress
- **WHEN** Ariadne reviews a request
- **THEN** the second row links the review session, and it is empty without one

### Requirement: Babysit link
The work cell SHALL show Babysit while `babysit_session_id` names a keeper
session.

#### Scenario: A babysit in progress
- **WHEN** Ariadne babysits a request
- **THEN** the first row links the keeper session

#### Scenario: A babysit and a review on two hosts
- **WHEN** another host holds each one and the newest host only babysits
- **THEN** the babysit comes before the review

### Requirement: Work links of many hosts
When rows name their host (`desktop-app`, "Host on a row of a list over all
hosts"), each session link SHALL have its host's icon, and its hint and
accessible name give the host. A row of the cell then has one link for each host
with a session.

#### Scenario: Sessions on two hosts
- **WHEN** two hosts have a session for a request
- **THEN** each link names its host by its dot, its hint and its name

### Requirement: Ariadne result across hosts
The Ariadne row SHALL show the worst result among the hosts, in this order:
findings, in progress, incomplete, unknown, approved, none. A host that holds
another commit gives no result.

#### Scenario: Two hosts
- **WHEN** one host has findings and another approved
- **THEN** the row shows findings

#### Scenario: Another commit
- **WHEN** a host holds another commit
- **THEN** it gives no result

### Requirement: Updated column
Updated SHALL show the update age, right-aligned.

#### Scenario: An updated request
- **WHEN** a row is shown
- **THEN** its update age is right-aligned

### Requirement: Row menu actions
The actions SHALL be in the shared row menu (`desktop-app`, "Row menu of an
application table"), named "Actions for #N" followed by the title. It offers a
menu with the panel controls, using the same dialogs, eligibility rules, and
host targeting.

#### Scenario: A row action
- **WHEN** the user runs an action from the row menu
- **THEN** the row shows progress, blocks another submission and reports errors
- **AND** the panel does not open

### Requirement: Shared look of the Forge tables
The Forge tables SHALL share one look (`issues-and-goals`, "Look of the Issues
table"): a heading cell, a cell inset, a title over a line of facts, and an
empty state with an icon.

#### Scenario: The two tables
- **WHEN** the two Forge tables are shown
- **THEN** they draw the same type scale, inset and title style

### Requirement: Filter bar of the screen
The filter bar SHALL be one row of controls of one height, eight pixels apart; the
text box takes the rest of the line, and the bar wraps where the screen is narrow.

#### Scenario: A narrow screen
- **WHEN** the screen is narrow
- **THEN** the filter bar wraps

### Requirement: Long author login
A long author login SHALL break inside its cell, never past it.

#### Scenario: A login with no break
- **GIVEN** Chromium or WebKit
- **WHEN** a login with no break in it is shown at the narrowest Forge width, or
  from 60rem of table up
- **THEN** it stays inside its cell, and the host icons stay inside theirs

### Requirement: Wide columns with no scroll
From 60rem of table up, the wide columns SHALL fit with no sideways scroll.

#### Scenario: Widths of the table
- **GIVEN** Chromium or WebKit
- **WHEN** the table is 960, 1024 or 1100 pixels wide, with a long login and a
  long host name
- **THEN** the columns fit

### Requirement: Folded rows of a narrow table
Below 60rem of table, a row SHALL fold: the title takes the full width, with the
number, the author and the age under it; CI, Approval and Ariadne work follow
side by side in their order, end in the actions (`desktop-app`, "Folded request
row") and wrap where they do not fit.

#### Scenario: The narrowest width
- **GIVEN** Chromium or WebKit, in the light or the dark theme
- **WHEN** a row is shown at the narrowest Forge width
- **THEN** it folds into the title, its facts with the age, and CI, Approval and
  Ariadne work in their order, ending in the actions

### Requirement: Column headings of a folded table
When the rows fold, the column headings SHALL then be for screen readers alone.

#### Scenario: A folded table
- **WHEN** the table is below 60rem
- **THEN** the headings are hidden from sight and still read

### Requirement: No sideways scroll at the narrowest width
Down to the 33.9rem the Forge screen has beside a pinned pane (`desktop-app`,
"Narrowest board of the app"), nothing SHALL scroll sideways and nothing is cut.

#### Scenario: Beside a pinned pane
- **GIVEN** Chromium or WebKit
- **WHEN** the screen is 33.9rem wide
- **THEN** nothing scrolls sideways and nothing is cut

### Requirement: Opening the panel from a row
A click on a row, Enter on it, or **Open** in its row menu SHALL open the
request's panel (`desktop-app`, "Open a request from its row"). That includes a
click on the title and on the empty space of a cell.

#### Scenario: A click on the space of a cell
- **WHEN** the user clicks the space of a work cell or beside the Actions button
- **THEN** the request's panel opens

### Requirement: Clicks that open no panel
A click on the number SHALL open only the forge, and a click on a session link
only its session. A click on the Actions button or in its menu or dialogs does not
open the panel.

#### Scenario: A click on the Actions button
- **WHEN** the user clicks the Actions button
- **THEN** only its menu opens

### Requirement: Refresh button of the screen
The header SHALL offer Refresh only while a repository in view is not pushed live:
the tunnel is off, the tunnel or its hook is down, or the last fetch failed. With
every webhook live the events bring each change and there is no Refresh.

#### Scenario: A repository that polls
- **WHEN** a repository in view polls or its webhook is down
- **THEN** the header offers Refresh

### Requirement: Panel from the URL
A row SHALL open the floating pane through `?pr=<repository>:<number>` and the
pull request path of the app.

#### Scenario: A row opens the pane
- **WHEN** a row is opened
- **THEN** the pane opens by repository and number

### Requirement: Panel from an attention link
Attention links MAY supply an Ariadne PR id instead; the panel SHALL read that id
through the Ariadne PR endpoint.

#### Scenario: A link with an id
- **WHEN** an attention link names a request by its Ariadne id
- **THEN** the panel opens that request

### Requirement: Panel reads by repository and number
The panel SHALL read the request by its repository and number. It shows the held
data at once.

#### Scenario: Opening the panel
- **WHEN** the panel opens
- **THEN** it reads its facts by name, renders the description, links the forge,
  and removes nothing

### Requirement: No age in the panel
The panel SHALL show no age of the data.

#### Scenario: Held data
- **WHEN** the panel shows held data
- **THEN** it shows no age of it

### Requirement: Header of the panel
The panel header SHALL carry the number and title, pills for the state, the
checks, the review decision, an Ariadne review and Ariadne babysitting, Ariadne's
id where it works on it, and when it opened and moved.

#### Scenario: A worked request
- **WHEN** the panel shows a request that Ariadne works on
- **THEN** its header has Ariadne's id

### Requirement: Facts of the panel
Under the header SHALL be the facts by name, in the design of "One design of the
facts blocks" in `desktop-app`:

```
a link to the request on the forge
the repository
the author
the branches
the head
the unanswered comments
the base
the task that keeps it
each failed check linked to its run
```

#### Scenario: Branches and head
- **WHEN** the panel shows the facts
- **THEN** each branch and the head commit have their icon, in mono text with a
  copy button

#### Scenario: A failed check
- **WHEN** a check failed
- **THEN** the panel links it to its run

### Requirement: Tabs of the panel
Below the facts SHALL be two tabs: Description, the body rendered as Markdown,
and Sessions, the request's review and keeper sessions and the task's keeping
agent.

#### Scenario: The sessions tab
- **WHEN** the user opens the Sessions tab
- **THEN** it lists the request's review sessions

### Requirement: Session inside the panel
Picking a session SHALL drill into it in the panel, as `?session=` beside `?pr=`,
with a way back to the request.

#### Scenario: A picked session
- **WHEN** the user picks a session in the Sessions tab
- **THEN** it shows in the panel, with `?session=` beside `?pr=`, and a way back
  returns to the request

### Requirement: Task or session opened from the panel
The panel of a task or a session that opens from the request panel SHALL replace
it, and the list filters stay. A session picked in the Sessions tab drills in
instead (see "Session inside the panel").

#### Scenario: A task or session replaces the panel
- **WHEN** the panel of a task or a session opens from the request panel
- **THEN** it replaces the panel, and the list filters stay

### Requirement: Review controls of the panel
The panel SHALL offer Start review and Stop review on any open request
(`reviewing-a-request`).

#### Scenario: An open request
- **WHEN** the panel shows an open request
- **THEN** it offers Start review or Stop review

### Requirement: Babysit controls of the panel
The panel SHALL offer Start babysit and Stop babysit on any open request that no
task keeps (`babysitting-a-request-by-hand`), regardless of its author.

#### Scenario: A Dependabot request with no assignment
- **WHEN** the user starts and stops babysitting a Dependabot request with no
  review assignment
- **THEN** a keeper session runs on the picked model and skills, and its console
  opens

#### Scenario: A request of mine or one that asks for my review
- **WHEN** no task keeps a request of the user or one that asks for their review
- **THEN** the panel offers Start babysit

#### Scenario: A request a task keeps
- **WHEN** a task keeps the request
- **THEN** the panel offers no Start babysit

### Requirement: Lists read again on a change
`pull_requests_changed` SHALL invalidate every pull request list and detail, and
the list reads again from its first page; no screen polls.

#### Scenario: An event after two pages
- **WHEN** the event arrives after the user loaded the next page
- **THEN** the list reads again from its first page

#### Scenario: A session event of a request
- **WHEN** a session event of a request arrives
- **THEN** that request and the lists are read again, and not its worktree
- **AND** a session that watches no request leaves the pull requests alone

### Requirement: Tree and diff of a request
The tree, stat, diff and files of a request SHALL follow its head and base
instead (`desktop-app`, "Worktree browser of a task and a pull request").

#### Scenario: A change event
- **WHEN** `pull_requests_changed` arrives
- **THEN** no worktree read that has its answer is read again

### Requirement: No retry of a forge error
A `502` whose body names `forge_error` SHALL NOT be retried: the forge itself
refused or rate-limited the daemon's own call, which a quick retry would only
repeat, and a request a fetch rate-limits is still answered from its last fetch.

#### Scenario: A forge error
- **WHEN** a read gets a `502` with `forge_error`
- **THEN** it is not retried

#### Scenario: Another 502
- **WHEN** a read gets another `502`
- **THEN** it still has its retries

### Requirement: Session link of a row and the panel
A row and the panel SHALL link to the request's session.

#### Scenario: A row with a session
- **WHEN** the user opens a request's session from its row
- **THEN** the session panel opens

### Requirement: Failed checks and base in the panel
The panel SHALL show the failed checks and `behind_base`.

#### Scenario: A request behind its base
- **WHEN** a request is behind its base and has a failed check
- **THEN** the panel shows both

### Requirement: Request of a session in the app
A session with a `pull_request_id` SHALL show the request's title and a link to its
URL in the sessions table Context column and the session panel.

#### Scenario: A request session
- **WHEN** a session has a `pull_request_id`
- **THEN** the table and the panel show the title and the link

### Requirement: Session title of a request in the CLI
`ariadne session ls` SHALL title a session with a `pull_request_id` with the
request's title and URL, read off the forge.

#### Scenario: A listed request session
- **WHEN** `session ls` lists a request session
- **THEN** its title is the request's title and URL

### Requirement: Request in session inspect
`session inspect` SHALL print the `pull request` of a session with a request.

#### Scenario: An inspected request session
- **WHEN** `session inspect` reads a request session
- **THEN** it prints its `pull request`

### Requirement: Draft marked ready from evidence
The daemon SHALL mark a kept draft ready for review from current forge evidence
alone: successful checks, clean mergeability and no unanswered comment of the
other side.

#### Scenario: A comment with no answer
- **WHEN** a draft has an unanswered comment of the other side
- **THEN** it is not promoted

#### Scenario: Missing parts of the evidence
- **WHEN** the checks are not successful, the mergeability is not clean, the
  refresh failed, the details are of another head or absent, or the integration
  is disabled
- **THEN** the draft is not promoted

#### Scenario: A review summary
- **WHEN** only a review summary is on the draft
- **THEN** it neither blocks promotion nor answers a comment

### Requirement: Mergeability read on GitHub
On GitHub, `mergeable` SHALL be read beside `mergeStateStatus` on both lists and
single-request reads.

#### Scenario: Confirmed conflict evidence
- **WHEN** a list or single read has a conflict
- **THEN** it has both fields

### Requirement: Clean evidence of a draft
For `isDraft: true` with `mergeStateStatus: DRAFT`, `mergeable: MERGEABLE` SHALL
count as clean for promotion.

#### Scenario: A mergeable draft
- **WHEN** a draft reads `DRAFT` and `MERGEABLE`
- **THEN** its mergeability is clean, and a blocked non-draft stays blocked

### Requirement: Conflicting draft
`CONFLICTING` SHALL block promotion.

#### Scenario: A draft with a conflict
- **WHEN** a draft reads `CONFLICTING`
- **THEN** it is not promoted

### Requirement: Unknown conflict evidence
Unknown or missing conflict evidence SHALL withhold promotion.

#### Scenario: No conflict evidence
- **WHEN** GitHub gives no conflict evidence for a draft
- **THEN** it is not promoted

### Requirement: Own requests alone are marked
Only the integration login's own request SHALL be marked.

#### Scenario: A draft of another author
- **WHEN** a checked draft of another author is read
- **THEN** it is not marked

### Requirement: One mark per head
A request SHALL be marked at most once per head: the scheduler remembers
successful marks in memory, once per head in its lifetime.

#### Scenario: One checked draft
- **WHEN** the daemon reads its own checked draft several times
- **THEN** it promotes it once per head

### Requirement: Refused draft mark
A refused mark SHALL be logged and retried on a later pass without stopping other
work.

#### Scenario: A refused mark
- **WHEN** the forge refuses the draft mark
- **THEN** it is retried on the same head

### Requirement: Repeat mark after a restart
A repeated mark after a restart SHALL change nothing on a non-draft request; the
forge accepts it.

#### Scenario: An already ready request
- **WHEN** the daemon marks a request that is not a draft
- **THEN** it sends no mutation

### Requirement: Checks restarted by the mark
No attention item SHALL follow the checks that the forge restarts on the mark
(`needs-attention`, "Request that is ready to merge").

#### Scenario: Restarted checks
- **WHEN** the mark restarts the checks
- **THEN** no attention item follows them

### Requirement: No draft mark tool
No seat SHALL have a draft-mark tool or route.

#### Scenario: The tools and routes
- **WHEN** the tools and routes of each seat are read
- **THEN** none of them marks a draft

### Requirement: Base of a task's request
`open_pull_request` SHALL open the request of a task onto the base in effect of
the task (`goal-and-task-lifecycle`, "Base in effect of a subtask", "Base in
effect of a task with no parent").

#### Scenario: A named base
- **GIVEN** a task with no parent, with the named base `feature/search`, in a
  repository on `main`
- **WHEN** the task opens its request
- **THEN** the request asks to merge into `feature/search`

#### Scenario: No named base
- **GIVEN** a task with no parent and no named base in a repository on `main`
- **WHEN** the task opens its request
- **THEN** the request asks to merge into `main`

### Requirement: Request of a subtask
Where a workflow of the user ends a subtask in a request, `open_pull_request`
SHALL open it onto the branch of the parent, which is the base in effect of the
subtask. The daemon pushes that branch first where the remote lacks it, and it
pushes no commit that the local branch of the parent lacks. No subtask of a
shipped workflow opens a request.

#### Scenario: A parent branch that the remote lacks
- **GIVEN** a subtask on a `request-merged` column, whose parent is on the
  branch `add-search-x1`, which the remote lacks
- **WHEN** the subtask opens its request
- **THEN** the remote has `add-search-x1`, and the request asks to merge into it

#### Scenario: A parent branch that the remote has
- **GIVEN** that subtask, and a remote that has `add-search-x1`
- **WHEN** the subtask opens its request
- **THEN** the daemon pushes nothing to `add-search-x1`

#### Scenario: A subtask of specification
- **GIVEN** a repository whose `landing` is `pr`
- **WHEN** a subtask of `plan` lands
- **THEN** it opens no request: it lands by a squash merge

### Requirement: Request of a task with subtasks
The request of a task with subtasks SHALL have the branch of the task as its
head, with each landed subtask on it, and the base in effect of the task as its
base. The task has one request, and its subtasks add none to it.

#### Scenario: The last landing of a task on specification
- **GIVEN** a task on `specification` whose landing is a request, with three
  landed subtasks, on the branch `add-search-x1`
- **WHEN** the session of `specify` opens the request in `land`
- **THEN** one request asks to merge `add-search-x1` into the base in effect of
  the task
- **AND** its commits hold the specification and the squash of each subtask
