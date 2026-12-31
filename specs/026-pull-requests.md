---
id: pull-requests
status: current
updated: 2026-12-31
areas: [store, api, daemon, cli, ui]
commits: []
tests:
  - crates/ariadne-daemon/src/attention/pull_requests.rs
  - crates/ariadne-daemon/src/base_fetch.rs
  - crates/ariadne-daemon/src/forge/mod.rs
  - crates/ariadne-daemon/src/forge/news.rs
  - crates/ariadne-daemon/src/forge/live.rs
  - crates/ariadne-daemon/src/forge/pulls.rs
  - crates/ariadne-daemon/src/forge/poll.rs
  - crates/ariadne-daemon/src/forge/github/pulls.rs
  - crates/ariadne-daemon/src/forge/github/reviews.rs
  - crates/ariadne-daemon/src/forge/github/details.rs
  - crates/ariadne-daemon/src/agents/prompts.rs
  - crates/ariadne-daemon/src/launcher.rs
  - crates/ariadne-daemon/src/scheduler/tasks.rs
  - crates/ariadne-daemon/tests/it/pull_requests.rs
  - crates/ariadne-daemon/tests/it/pull_request_base_fetch.rs
  - crates/ariadne-daemon/tests/it/pull_request_reviews.rs
  - crates/ariadne-daemon/tests/it/pull_request_detail_skip.rs
  - crates/ariadne-daemon/tests/it/pull_request_lists.rs
  - crates/ariadne-daemon/tests/it/pull_request_panel.rs
  - crates/ariadne-daemon/tests/it/forge_rate_limit.rs
  - crates/ariadne-daemon/tests/it/forge_host_limit.rs
  - crates/ariadne-daemon/tests/it/tunnel.rs
  - crates/ariadne-daemon/tests/it/kept_requests.rs
  - crates/ariadne-daemon/tests/it/pull_request_keep_retry.rs
  - crates/ariadne-daemon/tests/it/pull_request_babysit.rs
  - crates/ariadne-daemon/tests/it/workflow_pull_request.rs
  - crates/ariadne-daemon/tests/it/stacked_dependencies.rs
  - crates/ariadne-daemon/tests/it/scheduler_attention.rs
  - crates/ariadne-daemon/tests/it/adapters.rs
  - crates/ariadne-daemon/tests/it/session_list.rs
  - crates/ariadne-store/tests/store.rs
  - crates/ariadne-daemon/tests/it/attention.rs
  - crates/ariadne-cli/src/commands/pr.rs
  - crates/ariadne-cli/src/commands/mcp.rs
  - crates/ariadne-cli/src/commands/mcp/tools.rs
  - crates/ariadne-cli/src/commands/session.rs
  - crates/ariadne-cli/src/commands/attention.rs
  - crates/ariadne-cli/tests/attention.rs
  - crates/ariadne-store/src/defaults.rs
  - crates/ariadne-store/src/skill_tests/operate.rs
  - crates/ariadne-store/src/skill_tests/template.rs
  - ui/src/features/pull-requests/pull-requests-page.test.tsx
  - ui/src/features/forge/forge-tables.browser.test.tsx
  - ui/src/features/pull-requests/hosts.test.tsx
  - ui/src/features/forge/forge-page.test.tsx
  - ui/src/features/forge/forge-hosts.test.tsx
  - ui/src/components/app-shell.test.tsx
  - ui/src/features/pull-requests/pull-request-panel.test.tsx
  - ui/src/routes/paths.test.ts
  - ui/src/events/dispatch.test.ts
  - ui/src/api/queries.test.ts
---

# Pull requests

Ariadne reads pull requests off the forge and stores none of what the forge holds, in memory alone.
A repository's open list is held from its last fetch; a request Ariadne works on keeps its own read and details the same way.
Nothing here keeps either in SQLite, and every one of them is empty until the first fetch lands.
It keeps a row only for a request it works on — the request a task opened, one that asks for the user's review, and one of the user's they asked Ariadne to review (029) — and lets go of it once the request merged or closed.
The agent of the task's `pr` column keeps its request until a human or GitHub merges it, or a human closes it (030). The daemon sends news to that session.

## Scope

In: request identity, the rows Ariadne keeps, forge reads, fetch modes, HTTP, events, CLI, and desktop views.
Also in: the agent who keeps a request, its comments and checks, the detail read, the news, the tools, and the cleanup.

Out: webhook delivery, and review sessions, on any request explicitly asked for ([029](029-reviewing-a-request.md)).
Also out: the keeper session on a request asked for by hand, and its worktree and branch ([032](032-babysitting-a-request-by-hand.md)).
Forge detection and integration settings belong to [025](025-forge-integration.md).
The `pr` column, its gate and how its task ends belong to [030](030-workflows.md).

## Behavior

1. A request has one identity: `(repository_id, number)`.
   The database enforces this pair as unique.
   `PullRequestRef::parse(url, integration)` resolves every request Ariadne starts to work on before `Store::upsert_pull_request` writes it.
   The parser accepts HTTP or HTTPS, trailing slashes, queries, and fragments.
   Host, owner, and repository name comparisons ignore case.
   GitHub uses `/pull/<number>`.
   A different repository or host does not match.
2. Nothing the forge holds is stored: a stored title, check or comment goes stale the moment somebody pushes.
   A `pull_requests` row (`PullRequestRow`) is Ariadne's bookkeeping of a request it works on: `id`, `repository_id`, `number`, `url`, `role`, `origin_task_id`, the told marks (rule 18), `reviewed_sha`, `review_asked` and its pin and skills, `babysit_asked` and its pin and skills (032), and `summary_comment_id` (029). The row holds no other column, and there is no comments table.
   `role` is `author` when the request's author is the integration login, ignoring case, else `reviewer`.
   An upsert keeps the existing id and creation time, and the first origin task.
3. A row exists while Ariadne works on the request, or while a human still
   might start it working by hand, and only then:
   - the request a task opened: `open_pull_request` writes it, with the task as origin (030 rule 10);
   - a request that asks for the user's review, out of draft: the first fetch that finds it writes it — nothing starts a session on it on its own, but the row is what lets a human start one by hand (029, 031);
   - any request they asked Ariadne to review: the ask writes it (029);
   - any request, opened by no task, they asked Ariadne to keep by hand: the ask writes it (032).
   A request nobody works on and with no outstanding review assignment has no row until an explicit ask, whatever the lists hold.
4. What the forge says of a request Ariadne works on is read on every fetch and held in memory alone (`forge::live::LivePulls`, by row id): the request's own read, whether it asks for the user's review, and, while it is open, its details.
   The scheduler and the routes join the row to that read (`PullRequest`, the view). A daemon that restarts holds nothing until its first fetch, which runs at once; until a request has been read, the scheduler does nothing for it.
   Each fetch also holds its repository's whole list the same way (`forge::live::LivePulls`, by repository id): every open request and which of them ask for the user's review, as the fetch itself read them, when, and the forge identity that supplied them.
   Disabling an integration or changing that identity clears the held list; a route also rejects a list whose identity differs from its current integration.
   `GET /v1/pull-requests` and its search answer from that held list alone, joined to the rows as the routes above do; neither calls the forge. A repository with no fetch yet holds no list, which both read as empty rather than live.
   `GET /v1/pull-requests/{id}` answers the held read of the row the same way. Rule 4b covers the route of the panel.
   `POST /v1/pull-requests/refresh` is still how a human asks the forge to be read again.
4a. `GET /v1/pull-requests` sends one page of at most 25 requests (`PULL_REQUEST_PAGE_SIZE`), the most recently updated first, then by repository and number.
    The caller cannot choose another page size.
    The page carries `next_cursor`, an opaque cursor to the next page; the last page carries none.
    The cursor is not signed: the route reads any cursor that decodes to a sort key and sends the requests after that key.
    A cursor that does not decode answers 400 `invalid_cursor`.
    `q` narrows every held request before the route cuts the page: each word of it, ignoring case, is in the number (`#12`), the title, the description, the author or the head branch.
    `repo`, `role` and `requested` narrow the list the same way, on every page.
    With `task`, the route answers the requests that task opened and ignores `repo`, `role` and `requested`, as it did before the list had pages; `q` and `cursor` still apply.
4b. `GET /v1/repositories/{id}/pull-requests/{number}` feeds the panel of the desktop.
    Where the daemon holds a read of the request (rule 4), the route answers it at once and makes no forge call before the answer.
    It then starts one forge read in the background.
    With no held read, as on a request Ariadne does not work on, the route reads the forge before it answers.
    A call with the `X-Ariadne-Session` header also reads the forge before it answers.
    A repository with its integration off answers 409.
    The read of a route publishes `pull_requests_changed` only where the held data of the request changed, or its evidence failed or recovered.
    Held data is the request's own read, its review ask, its comments, its failed checks and its base state.
    The order of comments and checks does not count.
    The desktop reads the panel again on that event, and that read starts one more forge read.
    That forge read finds the held data and publishes nothing, so the reads stop.
4c. Identical forge detail reads that run at the same time share one (`forge::reads::DetailReads`).
    Two reads are identical where the repository, the number and the login agree.
    The reads of one request run one after the other.
    The panel takes a read that runs when it asks.
    A session, a fetch and the read after a reply take only a read that begins after they ask.
    Such a caller can wait for one read and then for the next.

5. A repository fetch lists every open request of the repository in one read; GitHub names each request's own requested reviewers on that same read (`reviewRequests`), so the login's own review requests need no second read.
   It starts the work on each review request rule 3 names, then reads each row of the repository: the list's read where the list holds it, else a read of its own — a merged or closed request, or one the list misses.
   A row that asks for review keeps asking while the list names the login among its requested reviewers; one it no longer does, and that asked on the last read, is asked of the forge's timeline (029 rule 3).
   GitHub names a team's own request by a slug or a name, never a login, so a review asked of a team the login belongs to is read as asking nobody (Known gap).
   GitHub's own list read and a single request's own read each ask the combined check state apart from the rest of the read: one GraphQL query, one `pullRequest(number: …)` alias per number so one call answers up to 25 of a read's own numbers; a read of more sends its calls one after the other, never in parallel, and one failed call fails the fetch, selecting `statusCheckRollup { state }` alone — never a check's own context list, which grows with a request's own check count and is what overruns a GraphQL request too large for the forge to answer at all (a `502` with no body of its own to read). GitHub's own combined enum (`StatusCheckRollupState`) maps whole: `EXPECTED` and `PENDING` both read `pending`; `ERROR` and `FAILURE` both read `failure`; `SUCCESS` reads `success`; no rollup at all — nothing has ever run on the head — reads `none`. The detail read's own failed-check list (rule 9) stays a REST read of the head's own check runs, untouched by this: GitHub names no per-check context anywhere a list or a single read asks for one.
6. `ForgePoll::wake(repository_id)` schedules one fetch.
   Each repository has one worker, so fetches of that repository never overlap.
   One forge host answers at most `forge::poll::FORGE_HOST_FETCH_LIMIT` (2) fetches at once, across every repository on it and whichever of startup, the timer or an explicit wake started each one; a fetch past that cap waits for a permit of a host-keyed semaphore before it calls the forge at all, so a third repository on a busy host makes no call of its own until one of the first two's own fetch ends. The permit is acquired on the very integration read the fetch itself then calls the forge with, inside that one fetch, never on a host a worker's own loop captured earlier: a repository's remote can move it to another host between one fetch and the next, well before `sync`'s own `integration_changed` tears the old worker down and starts the new one, and the cap means nothing if a stale host still decided which semaphore a fetch waited on while its own call already reached the new one. A different host's own cap is a semaphore of its own, so it never waits on another's. Whatever ends the fetch that held the permit — the read finishing, its own error, or the worker's task aborted by disabling the integration mid-fetch — drops the permit at that same point, so a queued fetch runs the moment capacity frees rather than waiting on a slot a fetch that is no longer running still held.
   Wakes during a fetch coalesce into one following fetch.
   A wake outside a fetch starts one `Timeouts::forge_wake_debounce` window before it fetches, folding every further wake that arrives before that fixed deadline into the same one fetch: a burst of webhook deliveries for one push costs one fetch, not one per delivery, even if the deliveries continue through the window.
   `set_mode(repository_id, Mode::Timer)` enables the fallback timer.
   `Timeouts::forge_poll` defaults to 5 minutes.
   A fetch that fails for a reason other than a rate limit, in `Mode::Timer`, doubles the wait before the next timer fetch, up to `Timeouts::forge_poll_backoff_cap` (1 hour by default); a fetch that works resets it to `Timeouts::forge_poll`.
   A wake still fetches at once (after the debounce above), whatever the current wait.
   A fetch that answers a forge rate limit pauses the worker in either mode until the latest reset time of an exhausted forge resource, read with no quota of its own (`ForgeClient::rate_limit_reset`), or `Timeouts::forge_rate_limit_pause` (15 minutes by default) from now where that read fails or no primary resource is exhausted; the pause lasts at least `Timeouts::forge_poll`, so a reset already past cannot spin the worker. Every wake inside the pause folds into the one fetch that runs once it ends. `fetch_error` reads `rate limited until <RFC 3339 time>` while paused (`forge::poll::FORGE_RATE_LIMITED`), and null once a fetch works.
   Each fetch also reads the repository's open issues, and publishes `issues_changed` with the repository id where they moved since that worker's last read (028).
   `Mode::WakeOnly` has no timer fetches; only explicit wakes fetch.
   Enabled integrations start with one immediate fetch.
   [027](027-webhooks-and-tunnel.md) chooses `WakeOnly` for a live hook and `Timer` otherwise.
   Enabling starts one immediate fetch; disabling cancels its worker and wakes the scheduler for each row of the repository (rule 20).
   Daemon startup fetches every enabled integration once.
7. `unanswered_comments` counts unresolved threads whose last comment is by the other side: a login other than the integration login, or, on a request of the user's own, an Ariadne review (029).
   A thread answered last by the integration login's own side counts zero. A resolved thread counts zero.
   It is worked out from the comments as the forge holds them and the marks (`forge::live`), never stored.
8. A fetch publishes `pull_requests_changed` with the repository id where its requests moved since that worker's last read: the open list, the review requests, and all the held data (rule 4b) of the requests Ariadne works on.
   A row Ariadne starts or stops working on, or one whose review ask moves, publishes it too.
   The event carries no request: the desktop reads its lists and panels again (012).

## The agent who keeps a request

The current task-column agent owns an author request, its skill, its fixes,
and its idle handling under [030](030-workflows.md), rule 10. It never
checks the request on its own: Ariadne wakes the session with the
request's news instead, a rule the session rules of the `agent` and
`reviewer` seats state once, for every seat that keeps or reviews a
request ([006](006-prompts-and-simplified-technical-english.md) rule 5).

## Comments, checks and the detail read

9. Each fetch reads the details of every open request Ariadne works on, except where the held details are still current under the skip rule below.
    `ForgeClient::details(number)` answers the request, every comment with its thread and author, the failed checks, and whether the head is behind the base.
    GitHub reads `gh api` review comments, issue comments and reviews, thread ids and resolution through `gh api graphql`, check runs of the head, and a base compare.
    Every list is read with `--paginate`, the review threads and the check runs included.
    The reads go to the forge together; the check runs and compare wait, on the request's own read, for its head and base.
    One detail read is bounded by `Timeouts::forge_details`, 30 seconds by default. One that fails keeps the details the last read found.
    A fetch skips the detail read of a request whose list read moves nothing a detail read would also show: the held read has details and `evidence_ok`, its `updated_at`, `head_sha`, `checks`, `review_decision`, `mergeable`, `draft`, `title` and `state` all equal the list's own read, its `LivePulls::generation` still equals the read's snapshot, no comment Ariadne posted is still unconfirmed by a detail read, and the details are less than 15 minutes old (`forge::live::Live::unmoved`). The held details stand in place of a fresh read.
    A skipped read also leaves `behind_base` as its held detail value, and does not see a changed set of failed check names where normalized `checks` remains `failure`; the corresponding rule 12 news waits for the next detail read. At 15 minutes, the next fetch reads the details even where every list field still matches. The five-minute fallback timer permits at most two unchanged skips before that refresh.
    A thread a human resolves on the forge does not move `updated_at`; its resolved state is read by that forced refresh when no earlier request move reads it.
    The detail read drops the viewer's own pending review from the conversation outright, its body, its inline comments and its replies alike, and never analyzes, tells or wakes a session for any of them: GitHub's `pulls/{number}/comments` is undocumented for whether it also answers a pending review's own inline comments and replies, and it does — the shape a pull request on this very repository once showed waking a reviewer and a keeping agent, both — so each is dropped by its own `pull_request_review_id` against the ids of every review `pulls/{number}/reviews` already lists with no `submitted_at`, or a `state` still `PENDING` (`forge/github/details.rs::pending_review_ids`). A review thread left with no comment once its only ones were pending has nothing in the list to carry it, so it never surfaces either. A webhook delivery (027) wakes no agent over pending content on its own: it only calls `ForgePoll::wake`, which runs this same detail read, so the filter above is the whole of its proof too.
10. A comment is the forge's, and its id is the forge's: `rc-<n>`, `ic-<n>`, `rv-<n>` or `note-<n>`.
    `kind` is `review_comment`, `issue_comment` or `review`. A review with no body is no comment.
    Comments on the conversation and review bodies share one thread, `conversation`.
    A review comment has a `path`, a `line` and a `side`: `old` for a line before the change (GitHub's `LEFT`), `new` for one after it (`RIGHT`), and null where the forge names none.
    `outdated` is true for a review comment on a line that the forge answers with no current line. Its `line` is then the line it was written on (`original_line`).
    A comment on the whole file (GitHub's `subject_type` `file`) never has a current line, so it is not `outdated` for that.
    `answered` holds where a later comment in the thread is the integration login's own side's.
    What the database keeps of one is a mark (`pull_request_comment_marks`): `told_at`, once its session was told of it, `from_review`, once an Ariadne review posted it (029), and `escalated_at`, `escalation_reason` and `escalated_after`, once the keeping agent escalated its thread (rule 15, migration `0010_escalated_comments.sql`). Reviewer reply delivery uses a separate `reviewer_told_at` mark (029 rule 8). The marks go with their row.
    What Ariadne posts itself is held beside the last read until the next fetch reads it back.
11. The DTO joins the forge's read and the row.
    It includes the request's fields, `failed_checks`, `behind_base`, `id`, `origin_task_id`, review ask, and `session_id`.
    For an origin task, `session_id` names the current column agent's newest session.
    Otherwise it names the newest review session on the request.
    `review_session_id` names the session of the review operation that runs now, while the review is asked (029), and is null otherwise.
    `babysit_session_id` names the session of the babysit operation that runs now, while the babysit is asked (032), and is null otherwise.
    A session belongs to the operation that started it, so a stopped operation's session is never named: a new ask names none until its own session starts.
    A request nobody works on has a null `id`.

## The news

12. For a keeper or task agent, news has six kinds of line:
    a comment of the other side; failed checks at the final failure rollup as one list;
    `mergeable: conflicting` asking to resolve base conflicts;
    `mergeable: behind` asking to merge the base in; and a state that became merged or closed.
    GitHub's `mergeStateStatus: BEHIND` reads `mergeable: behind`.
    GitHub's `DIRTY` state or `CONFLICTING` evidence reads `mergeable: conflicting`.
    Other restrictions remain blocked; unknown evidence remains unknown.
    Conflict news needs no comment or failed check and does not wait for pending checks.
    Checks turning green, the review decision and `behind_base` are not news.
    Comments reach the agent at once, with no cool-down.
    A new head from another person is also news, once per head.
    A head that equals the agent's worktree head is its own push.
    The daemon marks that head told without a prompt.
    Keeper and reviewer head marks are independent, including claims and releases.
    The first observed head establishes the baseline.
    Failed checks and final state changes are told at once.
    Reviewers receive only round prompts (029).
13. The scheduler hands the news as a `session/prompt`, queued behind a running turn (009 rule 6).
    A session still `starting` gets the news once it has its briefing.
    A fetch that finds nothing new hands nothing.
14. Each change is told once (009 rule 4).
    A told comment's mark carries `told_at`. The row keeps a told mark for the rest: the failed checks by name (a failed check is marked only when its line is told, so never while `checks` reads `pending`), `behind_base`, the conflict episode, the check state, the review decision and the state.
    The ACP driver writes both right before the prompt goes out, as it claims a step briefing (030). A prompt that never went out, a kill before it included, gives them back.
    The claim is a compare and set: it holds only while the row still carries the mark the news was computed from, and every comment it names is untold. A stale news is refused, its prompt is skipped, and the next pass computes the news again.
    News of a request still queued is not queued again.
    A check that turns green, or a head that catches up, writes the mark at once with no prompt, so its next turn is news again.

    Conflict news is told once per episode through the same claim, release and queue contracts.
    A clean or behind read confirms recovery and clears the conflict mark.
    Unknown or blocked evidence keeps the mark; a later confirmed conflict starts a new episode after recovery.

## Tools and replies

15. The agent seat lists `get_pull_request`, `list_comments`, `get_comment`, `reply_comment`, `escalate_comment` beside its task tools (013).
    `get_pull_request`, `list_comments` and `get_comment` read the forge at the call: what a session works from is never an earlier read.
    Each finds the request its task opened through `GET /v1/pull-requests?task=<id>&role=author`; with none, it says to call `open_pull_request` first.
    The task agent has no thread-resolution tool. A review session resolves a thread it opened once a push fixed it (029).
    `escalate_comment` (013 rule 16) calls `POST /v1/pull-requests/{id}/comments/{comment_id}/escalate` with `{reason}`. The keeping agent calls it when it and the reviewer disagree on a thread, and a human must settle it.
    The route accepts the current column agent of the task that opened the request (`Seat::Agent`) and the keeper of a request kept by hand (`Seat::Keeper`, 032 rule 12).
    It also accepts the request's review session (`Seat::Reviewer`, 029 rule 11), on a comment its review posted alone: a `from_review` comment of the integration login. A review session that escalates any other comment gets 403.
    It refuses any other session, and a call with no session, with 403. It refuses an empty reason with 400.
    It finds the comment in the request's last read. A comment the request does not hold gets 404.
    It stamps the comment's mark with `escalated_at`, `escalation_reason` and `escalated_after`, the forge time of the newest comment its thread holds then. `escalated_at` strictly later than every earlier escalation of the request. It publishes `attention_changed`, and answers the comment with 200.
    It makes no forge call and posts nothing. The `pull_request` attention producer raises one item for the thread (031 rule 17).
16. A reply posts through the forge CLI: `gh api .../pulls/<n>/comments/<id>/replies` on the thread's first review comment, else `gh pr comment`.
    A review session's reply is marked `from_review`. The repository is fetched again, which reads the reply back.
    The current column agent's `reply_comment` answers an inline review comment, the thread of the defect. In the conversation, it answers a comment of the other side once. It may not answer a comment of its own side. A `from_review` comment, a review's own summary, is one of those. It may not answer a comment that its own side already answered in the conversation. The daemon reads the seat (`Seat::Agent`), as for rule 17. A review session is never this seat. The daemon refuses any other conversation reply of the agent with 400, and makes no forge call. A review session keeps its wider reach, into the conversation and a defect's thread alike (029).
    No body the daemon posts on a request's behalf — this reply, `open_pull_request`'s own body, and a review's summary and findings (029) — carries a trailer an agent's skill appends: a `Generated with` footer, a `Co-Authored-By`, or a tool's `Signed-off-by`, and the blank line before it, are stripped before the post.
17. No session reports readiness. The daemon decides from forge evidence (rule 27).
    Comments and replies accept only the request's own sessions. Other sessions receive 403.
17a. A repository's `auto_merge` setting defaults to false, including existing repositories.
     HTTP repository create, read and update, CLI `--auto-merge`, and Desktop expose it.
     For an open GitHub task request in a `request-merged` column whose head has no failed check,
     an enabled setting makes the daemon request `enablePullRequestAutoMerge` once with `SQUASH` and the request title as `commitHeadline`.
     A durable claim prevents repeated attempts, including after a restart.
     A request title outside the commit conventions (root `AGENTS.md`) is refused before GitHub is asked.
     The call carries `expectedHeadOid`, the head read: GitHub holds the merge for the base branch's required checks.
     A refusal records a task error event and leaves the human merge path unchanged.
     A disabled setting or another forge makes no request. Rules 18–19 still finish merged tasks.

18. `complete_step` on the `pr` column is accepted once the forge, read at the call, says its request merged (030 rule 5). A close is told to the agent, which fails the task.

## Cleanup

19. A `merged` or `closed` request is told to the keeping agent like any other news; the agent completes its step on a merge or fails the task on a close.
    The daemon advances a merged request column itself when that agent falls quiet after the news, and finishes the task when that column is last (030 rule 10).
    Once the task is over, what is left of the request is taken down: any session or worktree an earlier release started on it.
    The task's own cleanup took its worktree and its branch.
    The task's completion wake reconciles its own request at once, so this cleanup does not wait for the periodic pass.
    Then Ariadne stops working on the request: its row and its marks go, so an ended request takes no room. Its sessions stay, with their history and spend, let go of it.
    The row goes only as the pass read it: a pass decides who wants a request from a read taken a few store calls earlier, and an ask by hand that lands in between — a review (029), a keeper (032) — is one that read never saw. Deleted regardless, the row would take the ask with it, and the next fetch would read the request back with nothing asked of it; so the delete is refused where an ask was written since the read, the row stays whole with its sessions on it, and the pass the ask itself woke acts on it. Every ask or withdrawal of a review or a keeper, and a task adopting the request, moves the row's ask revision, and the delete holds to that revision: an ask taken back and made again, or made again on another pin, reads as the same asks but is still one the read never saw.
    A deletion that fails keeps the row: the next change of the request tries it again, and the tick after 60 seconds, and so does a restarted daemon.
    A task that ends while the last read says its request is open reads the forge again first: a step completion reads it at the call, so a merge no fetch has read yet still has its work taken down. A request still open lets go of it too, unless the user asked Ariadne to review it.
    An author request with no live task to keep it — one opened by no task, or whose task ended — and still asked for by hand reads the forge for its end on the next change of the request at once, and otherwise no more than once every 60 seconds: a read that finds it still open costs the same wait a failed one does, rather than running on every scheduler tick:
    `pull_request_keep_retry.rs::an_open_kept_request_is_read_once_per_wait`.
20. With the integration disabled, nothing reads the forge for its requests: each review session ends and its worktree goes, and Ariadne stops working on every request but a task's. Nobody merged or closed anything, so nothing is told.
    A task's row stays, and the next fetch with the integration on reads it again.
21. Nothing adds or removes a request by hand, from the desktop or the CLI: Ariadne starts and stops working on requests on its own.
22. `open_pull_request`'s body fills the repository's own pull request template where the repository has one. Where it has none, the body carries three sections, Why, What changed and How to test, each written from the task and its diff rather than one line. The title still follows the repository's commit conventions (030 rule 10).
23. Every pull request opened by a task's `pr` column is a draft.
    `open_pull_request` has no `draft` field.
23a. `open_pull_request` refuses with 409 `upstream_unmerged` while a dependency of the task has not finished, and names it.
     A task that started on its upstream branches opens its request after every upstream request merged (001 rule 10, 030 rule 10).
     Its branch holds the upstream commits unsquashed, so `open_pull_request` also refuses with 409 `base_unmerged`
     while the merge commit of an upstream in its repository is not on its branch. The message says to merge the base branch.
     The request then shows only the task's own change.
24. Replies post to the forge immediately under rule 16. Reviews post their inline findings (029).

26. A request's title, URL, head branch, base branch, head sha and
    reviewed sha each reach a briefing or a news prompt fenced as data,
    never as an instruction (006 rule 18): the reviewer's own briefing
    and news, and the keeper's (032 rule 5). None of this is the user's
    or the orchestrator's own text, so 006 rule 19's plain-text
    treatment of a task's or a user-typed goal's title never reaches a
    reviewer or a keeper session either: a keeper carries no task and no
    goal, a reviewer's task belongs to the daemon (029 rule 10b), and every
    field this rule names is the forge's own
    regardless. A comment's id, author, path and first line, as rule
    12's news computes it, are each fenced
    the same way — a path crafted with the closing marker cannot read as
    though it closed the fence, since every `<<<` the forge's own text
    carries is broken first. So is a failed check's name, conclusion and
    URL, and the rolled-up checks, the review decision and the state a
    news line reports, wherever rule 12's news names one: no field is
    skipped for being a sha, an id or a normally short word, since a
    briefing never trusts a forge value's shape over its source. A
    reviewer or a keeper session refuses to start on a head
    branch git itself refuses as a ref name (`git check-ref-format
    --branch`), and the refusal is recorded on the row the way an
    exhausted spawn-retry budget already is. The reviewer and the keeper
    keep separate recovery marks, because both can run on one row. The
    guard sits before a fresh spawn and before a relaunch of a session
    already on the row alike, since a branch read as unusable only after
    that session went quiet must refuse the relaunch the same way a
    fresh spawn would have refused it. A later push that makes the head
    branch usable again clears only the mark for the seat it starts. A
    later report from a still-running seat clears only that seat's mark,
    so a keeper recovery cannot hide the reviewer's recovery item. Nothing
    between the forge's own read of a branch name and a real `git` call
    ever runs a shell over it: `GitManager` always passes it as its own
    argument, and the keeper's own push command (032 rule 4) quotes it
    into one.

## The fetch of the base branch

27. Four reads compare a request's change with its base branch.
    They are the diff read and the tree read (029 rules 12 and 12a), the line check of a review (029 rule 13) and the start of an explanation (044 rule 6).
    029 rule 12 names the base and what stands where the remote gives none.
    The four reads share one fetch for each repository, remote and base branch.
    The answer of a fetch stands for `Timeouts::base_fetch_reuse` (30 seconds) from its end.
    A failed fetch and a checkout with no such remote stand for the same time.
    A read in that time runs no fetch.
    Reads at the same time wait for one fetch, and each gets its answer.
    A read that goes away does not stop that fetch.
    Each read takes the head from the worktree, so a new commit shows in the next read.
    A diff or a tree read with no live session needs a fetch only where the repository has no copy of the base (029 rule 12).
    That fetch, and the one for an explanation in a cut worktree (044 rule 4), are shared too.

## HTTP

All routes appear in OpenAPI, under the rules of [012](012-http-api-events-and-usage.md).

| Route | Behavior |
| --- | --- |
| `GET /v1/pull-requests?repo=&role=&requested=&q=&cursor=` | List the open requests of the enabled repositories, or of one, from each repository's last fetch: every one, or by role, by whether a request asks for the user's review and by text, each joined to its row where Ariadne works on it. Answer one page of at most 25 with its `next_cursor` (rule 4a). A repository with no fetch yet answers none of its requests. An explicit repository with its integration off answers 409. |
| `GET /v1/pull-requests?task=` | The request a task opened, while Ariadne works on it, as one page (rule 4a). |
| `GET /v1/pull-requests/{id}` | A request Ariadne works on, as the last fetch found it, or read off the forge now where nothing has read it yet. |
| `GET /v1/repositories/{id}/pull-requests/{number}` | One request of a repository with its checks and comments, joined to its row where there is one: the held read at once, else a read off the forge now (rule 4b). What the desktop's panel reads. |
| `GET /v1/repositories/{id}/pull-requests/search?q=` | Search the repository's last fetched list by number, title, or author, the user's own left out. Each match says with `tracked` whether Ariadne works on it. A repository with no fetch yet matches nothing. |
| `PUT /v1/repositories/{id}/pull-requests/{number}/ariadne-review` | Take `{asked}`: ask Ariadne to review any open request, which starts its work on it and makes the review task, or stop asking, which cancels it (029). |
| `PUT /v1/repositories/{id}/pull-requests/{number}/ariadne-babysit` | Take `{asked}`: ask Ariadne to keep any open request, opened by no task, by hand, which starts its work on it and makes the babysit task, or stop asking, which cancels it (032). |
| `POST /v1/pull-requests/refresh?repo=` | Wake one repository or every enabled repository. Return 202. |
| `GET /v1/pull-requests/{id}/comments?unanswered_only=` | The comments, read off the forge now, with their marks; or the threads that wait on the login. |
| `GET /v1/pull-requests/{id}/comments/{comment_id}` | One comment, read off the forge now. |
| `POST /v1/pull-requests/{id}/comments/{comment_id}/reply` | Post a reply through the forge CLI. Return 201. |
| `POST /v1/pull-requests/{id}/comments/{comment_id}/resolve` | Resolve, from the review session, a thread it opened (029). Return 200. |
| `POST /v1/pull-requests/{id}/comments/{comment_id}/escalate` | Take `{reason}` from the request's keeping agent, or its review session on its own comment, mark the comment escalated, and make no forge call (rule 15). Return 200. |
| `GET /v1/sessions?pull_request=` | List the sessions of one request (012). |

There is no route that adds or removes a request.

## CLI and desktop

The command and screen follow [014](014-command-line-interface.md) and [015](015-desktop-app.md).

- `pr ls [--repo <id|path>] [--mine | --review-requests] [--watch]` lists every open request from the repository's last fetch, the user's own with `--mine` (`role=author`), or the ones that ask for their review with `--review-requests` (`role=reviewer&requested=true`); the two do not combine. It follows every cursor and prints every row of every page, with and without `--watch`. Its author column reads "you" on a request of the user's, its `ariadne` column says whether Ariadne keeps it for a task, reviews it, babysits it by hand (032), both of the last two together, or nothing, its `branches` column reads `head → base`, and its `session` column links the request's newest session. It has no `ariadne approval` column: Ariadne holds no approval of its own (029 rule 15a).
- `pr inspect <repo> <number>` prints every field of one request, as the panel's route answers it (rule 4b), as a hand-written key-value block in a fixed reading order, the body last after a `---` line (014).
- `pr search --repo <id|path> <query>` searches the repository's last fetched list.
- `pr refresh [--repo <id|path>]` requests a fetch.
- `pr review <repo> <number> --model AGENT:MODEL [--effort E] [--skill S]... [--attach]` calls `PUT .../ariadne-review` with `{asked: true, model, effort, skills}` (029): `--model` is required, since there is no repository pin to fall back to any more, and a usage error names it when it is missing. `--attach` waits for the review session to start and opens its console, as `session new --attach` does. `pr review <repo> <number> --stop` sends `{asked: false}` alone, and conflicts with `--model`, `--effort`, `--skill` and `--attach`.
- `pr review <repo> <number> --again` requests another round (029 rule 10aa).
- `pr babysit <repo> <number> --model AGENT:MODEL [--effort E] [--skill S]... [--attach]` and `pr babysit <repo> <number> --stop` call `PUT .../ariadne-babysit` the same way `pr review` calls its own route (032).

The sidebar's Forge entry opens the Forge screen, titled "Forge", whose two tabs are Pull requests (`#/forge/pull-requests`, where `#/forge` lands) and Issues (028).
Pull requests lists the open requests, from the repository's last fetch. A three-way choice narrows them: All (every open request), Mine (`role=author`), and Review requests (`role=reviewer&requested=true`).
A text box narrows the rows to the words of their number, title, description, author or head branch, and a repository picker to one enabled repository. Every filter is kept in the URL.
The screen sends the text to the daemon as `q`, which filters every request before it cuts the pages (rule 4a), so the screen shows every match across pages.
The table groups requests by forge hostname and owner/repository, alphabetically, with PR numbers descending. It recalculates this order after each page or refresh. A group count says `loaded` until all selected hosts finish all pages under the active filters. PR links reach the desktop opener without opening the panel. Cross-host identity includes the forge hostname, so matching repository names on different forges stay separate.

The screen shows the first page, and loads the next page when the user scrolls near the end of the table.
A group heading names the forge hostname, muted, and the owner/repository, with the group's count beside it. While the repositories have not answered, the heading shows a Skeleton (015 rule 113).
A row reads in one order: Request, CI, Approval, Ariadne work, Updated, then the actions. 015 rule 150 gives the header and the layout of each cell.
CI, Approval and Ariadne work show pills: a tint, an icon and a word. The state is one coloured icon. Each value of one column has an icon shape of its own, so no value is a colour alone. Each pill and the state icon have a hint and an accessible name with the fact and the value.
The Request column shows the state icon, then the title. The title is plain text. Under it, one muted line shows the number and the author. The number is a link to the request in the forge, and its accessible name names the repository. The row shows no branch and no unanswered comment count, and does not repeat the repository of its group heading.
- State: the open icon in the text colour, or the draft icon in the muted colour. A merged and a closed request each have their own icon.
- CI: a green check for Passing, a red cross for Failing, a blue open ring for Running, a grey dash for No checks.
- Forge, the forge approval: a green check for Approved, a red cross for Changes requested, an amber clock for Review required, a grey dash for No decision.
- Ariadne, the Ariadne review of the newest commit (029 rule 19): a green check for `no_changes_required`, a red cross for `findings`, an amber warning triangle for `incomplete`, a blue open ring for a review that is asked with no result, a grey dash for no review.
An unknown value shows a grey question icon and the word "Unknown".
The Ariadne work cell shows one link while its session exists, and nothing without one. The link is a pill in the colour of its host (015 rule 150), with the icon its kind has in the panel and the sidebar. It opens the session panel:
- Task, when `session_id` names the session of the task that opened the request. A review or keeper session gets no Task link.
- Review, while `review_session_id` names a review session.
- Babysit, while `babysit_session_id` names a keeper session.
When rows name their host (015 rule 74), each session link has its host's icon, and its hint and accessible name give the host. A row of the cell then has one link for each host with a session. The Ariadne row shows the worst result among the hosts, in this order: findings, in progress, incomplete, unknown, approved, none. A host that holds another commit gives no result.
Updated shows the update age, right-aligned.
The actions are in the shared row menu (015 rule 138), named "Actions for #N" followed by the title. It offers a menu with the panel controls, using the same dialogs, eligibility rules, and host targeting.
The Forge tables share one look (028 rule 6): a heading cell, a cell inset, a title over a line of facts, and an empty state with an icon. The filter bar is one row of controls of one height, eight pixels apart; the text box takes the rest of the line, and the bar wraps where the screen is narrow.
A long author login breaks inside its cell, never past it. From 60rem of table up, the wide columns fit with no sideways scroll.
Below 60rem of table, a row folds. The title takes the full width, with the number, the author and the age under it. CI, Approval and Ariadne work follow side by side in their order, and end in the actions (015 rule 150). They wrap onto more lines where they do not fit. The column headings are then for screen readers alone. Down to the 33.9rem the Forge screen has beside a pinned pane (015 rule 2), nothing scrolls sideways and nothing is cut.
A click on a row, Enter on it, or **Open** in its row menu opens the request's panel (015 rule 138). That includes a click on the title and on the empty space of a cell. A click on the number opens only the forge, and a click on a session link only its session. A click on the Actions button or in its menu or dialogs does not open the panel.
The header offers Refresh only while a repository in view is not pushed live: the tunnel is off, the tunnel or its hook is down, or the last fetch failed. With every webhook live the events bring each change and there is no Refresh.
A row opens the floating pane through `?pr=<repository>:<number>` and `paths.pullRequest`. Attention links may supply an Ariadne PR id instead; the panel reads that id through the Ariadne PR endpoint (`pull-request-panel.test.tsx::opens the request named by an attention link`).
The panel reads the request by its repository and number. It shows the held data at once and reads again on `pull_requests_changed` (rule 4b). It shows no age of the data. Its header carries the number and title, pills for the state, the checks, the review decision, an Ariadne review and Ariadne babysitting, Ariadne's id where it works on it, and when it opened and moved.
Under it are the facts by name — a link to the request on the forge, the repository, the author, the branches, the head, the unanswered comments, the base, the task that keeps it and each failed check linked to its run, in the design of 015 rule 151 — then two tabs: Description, the body rendered as Markdown, and Sessions, the request's review and keeper sessions and the task's keeping agent.
Picking a session drills into it in the panel, as `?session=` beside `?pr=`, with a way back to the request.
The panel offers Start review and Stop review on any open request (029), and, on any open request that no task keeps, Start babysit and Stop babysit (032), regardless of its author. Nothing on the screen adds or removes a request.
`pull_requests_changed` invalidates every pull request list and detail, and the list reads again from its first page; no screen polls. The tree, stat, diff and files of a request follow its head and base instead (015, rule 132).
A `502` whose body names `forge_error` is not retried: the forge itself refused or rate-limited the daemon's own call, which a quick retry would only repeat, and a request a fetch rate-limits is still answered from its last fetch.
A row and the panel link to the request's session. The panel shows the failed checks and `behind_base`.
A session with a `pull_request_id` shows the request's title and a link to its URL in the sessions table Context column and the session panel.
`ariadne session ls` titles such a session with the request's title and URL, read off the forge. `session inspect` prints its `pull request`.

27. The daemon marks a kept draft ready for review from current forge evidence alone:
    successful checks, clean mergeability and no unanswered comment of the other side.
    GitHub reads `mergeable` beside `mergeStateStatus` on both lists and single-request reads.
    For `isDraft: true` with `mergeStateStatus: DRAFT`, `mergeable: MERGEABLE` counts as clean for promotion.
    `CONFLICTING` blocks promotion. Unknown or missing conflict evidence withholds it.
    Only the integration login's own request is marked, at most once per head.
    The scheduler remembers successful marks in memory, once per head in its lifetime.
    A refused mark is logged and retried on a later pass without stopping other work.
    After a restart the forge accepts a repeat without changing a non-draft request.
    The forge restarts checks on the mark. No attention item follows them (031 rule 15).
    No seat has a draft-mark tool or route.
## Acceptance criteria

- Auto-merge defaults and updates: `store.rs::repository_auto_merge_defaults_off_and_round_trips`.
- GitHub mutation confirmation and the title rule: `workflow_pull_request::github_accepts_auto_merge_only_with_a_confirmed_mutation`.
- A pending head is armed once: `workflow_pull_request::auto_merge_arms_a_pending_head_once`.
- A failed head is not armed: `workflow_pull_request::auto_merge_does_not_arm_a_failed_head`.
- Attempt persistence and cleanup: `store.rs::auto_merge_attempts_survive_reopen_and_end_with_the_request`.
- Opt-in, squash, title, refusal and one attempt: `workflow_pull_request::auto_merge_refusal_is_visible_and_does_not_repeat`.


- Green checks, review decisions and `behind_base` are no news:
  `news.rs::tests::green_checks_reviews_and_behind_base_are_not_keeper_news`.
- Comments arrive immediately, and another person's head is told once:
  `news.rs::tests::comments_arrive_without_a_cool_down`,
  `news.rs::tests::another_persons_head_is_told_once`.
- The agent's own push updates the mark without a prompt:
  `news.rs::tests::an_own_push_is_marked_without_a_prompt`.
- A keeper push still starts a reviewer round; an external push reaches both seats despite a busy turn:
  `pull_request_babysit.rs::keeper_push_and_external_push_reach_the_reviewer_independently`.
- A non-draft makes no mutation:
  `forge_integration.rs::marking_an_already_ready_request_sends_no_mutation`.
- A refused draft mark is retried on the same head:
  `kept_requests.rs::a_refused_draft_mark_is_retried_on_the_same_head`.
- An unanswered comment blocks promotion:
  `kept_requests.rs::an_unanswered_comment_blocks_draft_promotion`.
- Each other missing part of the evidence withholds promotion:
  `attention/pull_requests.rs::tests::only_successful_checks_are_ready`,
  `::only_a_clean_mergeability_is_ready`, `::a_failed_refresh_is_not_ready`,
  `::details_of_another_head_or_none_are_not_ready`,
  `::a_disabled_integration_is_not_ready`.
- A review summary neither blocks promotion nor answers a comment:
  `attention/pull_requests.rs::tests::a_review_summary_neither_blocks_nor_answers`.
- A draft uses GitHub's conflict evidence; a blocked non-draft stays blocked:
  `github/pulls.rs::tests::a_drafts_mergeability_uses_githubs_conflict_evidence`.
- The daemon promotes only its own checked draft once per head:
  `kept_requests.rs::the_daemon_promotes_only_its_own_checked_draft_once_per_head`.
- Keeper turn wakes a task keeper and refuses an unkept request:
  `kept_requests.rs::a_keeper_turn_wakes_a_task_kept_request_and_refuses_an_unkept_request`.


- URL variants share one identity and foreign repositories fail:
  `forge/mod.rs::tests::pull_request_urls_share_the_repository_and_number_only`.
- A row keeps its identity and first origin, a role is author or reviewer, and its sessions outlive it:
  `store.rs::a_pull_request_row_keeps_its_identity_and_origin_and_its_sessions_outlive_it`.
- Comment marks are claimed once, released whole, keep the review's mark, and go with their row:
  `store.rs::comment_marks_are_claimed_once_released_whole_and_keep_the_review_mark`.
- An escalation stamps its mark with its time and reason, later than every earlier escalation of the request, keeps the rest of the mark, moves its own comment's attention revision alone, and goes with the row:
  `store.rs::an_escalation_stamps_its_mark_moves_its_own_revision_and_goes_with_the_row`.
- The task's `pr` agent escalates a thread with no forge call. A comment the request does not hold is 404, and an empty reason is 400. A review session on a comment its review did not post, another session and a call with no session get 403 (rule 15):
  `kept_requests.rs::the_pr_agent_escalates_a_thread_without_a_forge_call_and_no_other_session_may`.
- The review session escalates a comment its own review posted, and only that (rule 15, 029 rule 11):
  `kept_requests.rs::the_review_session_escalates_only_a_comment_the_review_posted`.
- The keeper of a request kept by hand escalates a thread (rule 15, 032 rule 12):
  `attention.rs::each_escalated_thread_raises_its_own_item_until_the_forge_settles_it`.
- A row is deleted only as the pass read it: an ask that landed since the read, a repeated one included, keeps the row and its sessions, and the row goes once read as it is:
  `store.rs::deleting_a_request_is_refused_where_an_ask_landed_since_the_read`.
- The held list answers the fetch's own read, a request of the user's own nobody asked Ariadne to review has no row, a request that asks for the user's review is tracked the moment it is seen, and nothing adds or removes a row by hand:
  `pull_requests.rs::the_fetch_holds_the_list_and_tracks_only_a_request_that_asks_for_my_review`.
- GitHub's repository fetch lists the open requests in one `pr list` call, a user named among a request's own `reviewRequests` asks for that user's review, a team named there asks for nobody's, and a read from before the field existed asks for nobody's:
  `forge/github/pulls.rs::tests::a_user_review_request_names_its_login`,
  `::a_team_review_request_matches_no_login`,
  `::a_read_naming_no_review_requests_asks_for_nobody`;
  one fetch makes one `pr list` call: `tunnel.rs::a_tunnel_to_the_listener_registers_the_hook_and_a_delivery_through_it_fetches_once`.
- GitHub's own check-state query selects `statusCheckRollup { state }` alone, one alias per number, and never a check's own context list; every one of GitHub's own combined states normalizes to its documented `checks` value, and a read naming no rollup at all reads `none`:
  `forge/github/pulls.rs::tests::check_states_query_selects_only_the_rollup_state`,
  `::checks_reads_every_rollup_state_by_its_documented_meaning`;
  a single request's own read merges that state in from its own call, which asks for none of a check's own context either:
  `forge/github/pulls.rs::check_state_fetch_tests::a_single_pull_read_merges_the_combined_state_from_its_own_graphql_call`.
- A fetch sends at most 25 `pullRequest` aliases per GraphQL call, one call after the other, each request keeping its own state; one failed call fails the fetch:
  `forge/github/pulls.rs::in_calls_tests::calls_of_at_most_25_numbers_run_one_after_the_other`,
  `::a_failed_call_ends_the_read`,
  `forge/github/pulls.rs::check_state_fetch_tests::a_large_fetch_sends_the_check_states_in_small_calls`,
  `::a_failed_check_state_call_fails_the_fetch`.
- A detail read asks the forge for its parts together:
  `pull_requests.rs::a_detail_read_asks_the_forge_for_its_parts_together`.
- A request whose list read moves nothing skips the detail read; any one field moving, a posted comment awaiting confirmation, or a failed last detail read runs it again:
  `forge/live.rs::tests::unmoved_holds_where_the_list_read_repeats_the_held_fields`,
  `::unmoved_fails_where_any_one_field_moved`, `::unmoved_fails_with_no_details_or_failed_evidence`,
  `::unmoved_fails_when_held_details_expire`,
  `::unmoved_fails_while_a_local_addition_awaits_confirmation`,
  `::unmoved_fails_where_a_local_addition_landed_during_this_read`;
  `pull_request_detail_skip.rs::two_fetches_of_an_unmoved_request_run_one_detail_read`,
  `::a_fetch_whose_list_read_field_moved_runs_the_detail_read`,
  `::a_fetch_after_ariadne_posts_a_comment_runs_the_detail_read`,
  `::a_fetch_after_a_failed_detail_read_runs_the_detail_read_again`.
- The panel route answers a held read before any forge call returns, reads the forge once behind it, and publishes only a change:
  `pull_request_panel.rs::a_held_read_answers_the_panel_before_the_forge_does`,
  `dispatch.test.ts::reads every request again on pull_requests_changed, and no worktree`.
- Identical forge reads that run at the same time share one:
  `pull_request_panel.rs::simultaneous_panel_reads_of_a_held_request_run_one_forge_read`,
  `::simultaneous_panel_reads_with_no_held_read_run_one_forge_read`.
- A session never gets a read that began before its call, and the panel route reads the forge for it:
  `pull_request_panel.rs::a_session_read_never_joins_a_forge_read_that_began_before_it`,
  `::a_session_reads_the_panel_route_off_the_forge`.
- A fetch publishes a change of any held data, and another order of the same data is no change:
  `pull_request_panel.rs::a_fetch_that_finds_only_the_description_changed_says_so`,
  `forge/live.rs::tests::the_fingerprint_ignores_the_order_the_forge_lists_in`.
- Two reads of the list and of the search after one fetch make no further `pr list` call, a repository with no fetch yet lists empty with 200 and a disabled one still answers 409, the single-request route answers the held read with no `details()` call, and the panel route reads live with no held read:
  `pull_request_lists.rs::two_reads_after_one_fetch_run_no_further_pr_list_call`,
  `::a_repository_with_no_fetch_yet_lists_empty_and_a_disabled_one_is_refused`,
  `::a_changed_forge_clears_the_held_list_before_its_fetch_succeeds`,
  `poll.rs::tests::a_stopped_worker_cannot_restore_its_held_list`,
  `::the_single_request_route_answers_the_held_read_with_no_details_call`,
  `::the_panel_route_reads_live_with_no_held_read`.
- An open author request kept by hand reads the forge once per cleanup wait,
  a request change reads inside that wait, and a failed read starts its own
  wait: `pull_request_keep_retry.rs::an_open_kept_request_is_read_once_per_wait`,
  `::a_changed_open_kept_request_is_read_inside_the_wait`,
  `::a_failed_kept_request_read_waits_before_its_retry`.
- A review request has a row while it is reviewed and none once it merged:
  `pull_requests.rs::a_review_request_has_a_row_while_it_is_reviewed_and_none_once_it_merged`.
- A request of mine has a row once a task opened it, and not before:
  `pull_requests.rs::a_request_of_mine_has_a_row_once_a_task_opened_it_and_not_before`.
- A daemon that starts again reads a row the list no longer holds, and finds the merge:
  `pull_requests.rs::startup_fetches_enabled_repositories_and_reads_a_missing_row_as_merged`.
- Disabling during a fetch starts no work:
  `pull_requests.rs::disabling_during_a_fetch_cancels_it_without_starting_work`.
- Timer, WakeOnly, enable, refresh, disable, and disabled refusals work:
  `pull_requests.rs::timer_wake_only_and_disable_control_repository_fetches`.
- Wakes coalesce without concurrent fetches:
  `pull_requests.rs::wakes_during_a_fetch_coalesce_into_one_following_fetch`.
- One forge host runs at most two fetches at once across its repositories,
  whatever started each one, and a third waits for a permit until one of the
  first two's own fetch ends:
  `forge_host_limit.rs::at_most_two_fetches_run_at_once_against_one_forge_host_and_a_third_waits_for_capacity`.
  A different host never waits on another's own cap:
  `forge_host_limit.rs::a_different_forge_host_has_its_own_independent_capacity`.
  A fetch that fails, or one cancelled by disabling its integration
  mid-fetch, drops its permit at once, so a queued fetch runs on the freed
  slot rather than waiting on one a stopped fetch still held:
  `forge_host_limit.rs::a_failed_fetch_releases_its_hosts_capacity_for_a_queued_one`,
  `forge_host_limit.rs::a_cancelled_fetch_releases_its_hosts_capacity_for_a_queued_one`.
  A repository moved to another, already full host waits for that host's
  own capacity, never the spare capacity of the host its worker started on:
  `forge_host_limit.rs::a_repository_moved_to_a_full_host_waits_for_that_hosts_capacity`.
- Rate-limited Timer and WakeOnly fetches each pause the worker until the
  forge's reset time; a wake inside either pause fetches nothing, one fetch
  runs at the end, `fetch_error` reads the pause and then clears, and neither
  runs a signed-out confirmation after a rate-limit refusal:
  `forge_rate_limit.rs::a_rate_limited_timer_fetch_pauses_and_fetches_once_after_wakes_inside_it`,
  `forge_rate_limit.rs::a_rate_limited_wake_only_fetch_pauses_and_fetches_once_after_wakes_inside_it`.
  GitHub records only an exhausted resource's reset, falls back where no
  primary resource is exhausted, and pauses for one poll interval where that
  reset has passed:
  `github/mod.rs::tests::a_rate_limit_reset_uses_the_only_spent_resource`,
  `github/mod.rs::tests::a_rate_limit_reset_is_none_when_no_resource_is_spent`,
  `forge_rate_limit.rs::a_rate_limited_fetch_reads_the_only_spent_limit_reset`,
  `forge_rate_limit.rs::a_past_rate_limit_reset_waits_for_the_poll_interval`.
  A failed timer fetch that is not a rate limit doubles its wait up to the
  cap and resets on success: `forge::poll::tests::timer_backoff_doubles_caps_and_resets`.
  A wake still fetches at once from that pending timer. Its wall-clock
  margins can still lose to the full suite's load on every core at once, so
  `flaky_test!` bounds it to two retries (`crates/AGENTS.md#checks`):
  `forge_rate_limit.rs::flaky::a_failed_fetch_in_timer_mode_backs_off_and_a_wake_still_fetches_at_once`.
  Wakes inside the debounce window fold into one fetch, and continued wakes
  do not move its first deadline:
  `forge_rate_limit.rs::three_wakes_inside_the_debounce_window_cause_one_fetch`,
  `forge_rate_limit.rs::continued_wakes_do_not_extend_the_debounce_window`.
  `forge/mod.rs::tests::a_refusal_is_rate_limited_on_either_forges_own_words`.
- A fetch publishes `issues_changed` and `pull_requests_changed` only when they moved:
  `pull_requests.rs::a_fetch_publishes_issues_changed_only_when_the_open_issues_moved`,
  `::a_fetch_publishes_pull_requests_changed_only_when_the_requests_moved`.
- A thread waits on the login until it answers, a comment is told once, a keeper hears unanswered comments in every thread, and an Ariadne finding waits on its author until a reply answers it:
  `live.rs::tests::a_thread_waits_on_the_login_until_it_answers_and_a_comment_is_told_once`,
  `::a_keeper_hears_unanswered_comments_in_every_thread`,
  `::an_ariadne_finding_on_my_request_is_the_authors_and_a_reply_answers_it`.
- A reviewer receives only round prompts, as 029 rules 7 and 8 specify:
  `news.rs::tests::a_reviewer_hears_only_round_prompts`.
- CLI actions use the pull request routes and preserve search text, `pr ls` asks every open request, mine, or the review requests, and no command adds or removes one:
  `pr.rs::tests::pr_commands_use_the_pull_request_routes_and_preserve_search_text`;
  `--mine` and `--review-requests` do not combine: `::mine_and_review_requests_do_not_combine`.
  `pr ls` carries the branches and the session, and `pr inspect` prints a
  fixed reading order with the body last: `::pr_ls_shows_the_branches_and_session_columns`,
  `::pr_inspect_prints_readable_keys_in_order_with_the_body_last`.
- `pr review` sends the asking pin whole and the stop body alone, is refused
  naming `--model` with no model and no `--stop`, and `--stop` conflicts
  with every asking flag:
  `pr.rs::tests::pr_review_sends_the_ask_body_with_its_pin_and_the_stop_body_alone`,
  `::pr_review_with_no_model_and_no_stop_is_refused`,
  `::pr_review_refuses_stop_combined_with_an_asking_flag_and_a_bare_default_model`.
- The list goes out in pages of 25, the most recently updated first, the last with no cursor, and a caller's `limit` changes nothing; a cursor that does not decode answers 400:
  `pull_request_lists.rs::the_list_goes_out_in_pages_of_25_newest_first_and_the_last_has_no_cursor`.
  The text filter reaches every held request before the page is cut, and `role` and `requested` hold on every page:
  `pull_request_lists.rs::the_text_filter_and_the_role_hold_over_every_held_request_on_every_page`.
  A task's own request still answers through `?task=`, which ignores `repo`, `role` and `requested`:
  `pull_requests.rs::a_request_of_mine_has_a_row_once_a_task_opened_it_and_not_before`.
- `pr ls` follows every cursor and prints every row:
  `pr.rs::tests::pr_ls_follows_every_cursor_and_prints_every_row`.
- `session ls --pull-request` reaches the daemon under `SessionPageQuery`'s
  own parameter: `session.rs::tests::pull_request_reaches_its_own_query_parameter`.
- The screen renders rows, reads again on `pull_requests_changed`, and opens the pane by repository and number
  (`pull-requests-page.test.tsx::renders rows, updates from an event, and opens the floating panel`),
  lists every open request by default and narrows to mine or to review requests, adding none by hand
  (`::lists every open request by default, narrows to mine or to review requests, and adds none by hand`),
  sends its text filter to the daemon and shows every match across pages
  (`::sends the text filter to the daemon and shows every matching row across pages`),
  loads the next page near the end of the table and reads again from the first page on an event
  (`::loads the next page near the end, and an event reads the list again from its first page`),
  offers Refresh only while a repository in view polls or its webhook is down
  (`::offers a refresh only while a repository in view polls or its webhook is down`),
  and offers an Actions menu; a click on the row opens the panel.
- The sidebar lists Forge beside the other screens:
  `app-shell.test.tsx::ends the navigation with dashboards, and lists Forge beside the other screens`.
  Its tabs are routes of their own: `forge-page.test.tsx::shows the tab its URL names, and a tab click moves to the other`.
- The panel reads the request by its repository and number, its facts by name, renders the description, links the forge and each failed check, lists the review sessions, and removes nothing:
  `pull-request-panel.test.tsx::reads its facts by name, renders its description, links the forge, and removes nothing`,
  `::shows each branch and the head commit with its icon, in mono text with a copy button`,
  `::links each failed check to its run, and lists the request's review sessions`.
- Start babysit and Stop babysit run a keeper session on the model and skills picked and open its console, on a request with no review assignment:
  `pull-request-panel.test.tsx::starts and stops babysitting a Dependabot request without a review assignment`.
  Start babysit is offered on any open request that no task keeps, a request of mine or one that asks for my review, and on no request a task keeps:
  `::offers Start babysit on a request of mine that no task keeps`,
  `::offers Start babysit on a request that asks for my review`,
  `::offers no Start babysit on a request of mine a task already keeps`.
- A row has one headed column for each fact, under one row of headings, and the actions heading for screen readers alone:
  `pull-requests-page.test.tsx::heads the table with one row of headings, none over another`.
- Each session of a row is a pill in the colour of its host, and no value has that colour:
  `pull-requests-page.test.tsx::draws each session as a pill, apart from the colours of the values`,
  `ui/src/features/pull-requests/hosts.test.tsx::draws each work pill in the colour of the host of its session`.
- One icon before the title shows the state, open in the text colour and draft muted:
  `pull-requests-page.test.tsx::shows the state of a request as one icon before its title`.
- The number links to the forge and opens nothing else. The number and the author stand under the title, with no branch and no unanswered count, and a click on the title opens the panel:
  `pull-requests-page.test.tsx::links only the number to the forge, under a plain title and before the author`.
- The CI cell and the two rows of the Approval cell each show one pill for each value, with its own icon, tint, word and name, and a question icon for an unknown value:
  `pull-requests-page.test.tsx::shows the checks %s as a pill in the CI column`,
  `::shows the forge decision %s as a pill on the Forge row`,
  `::shows the review result %s, asked %s, as a pill on the Ariadne row`.
- The hint of a pill has the words of its name:
  `pull-requests-page.test.tsx::names the fact and the value of a pill in its hint`.
- The group heading names the repository and the row does not; the number's link names it:
  `pull-requests-page.test.tsx::names the request's repository in its group heading and not in its row`.
- In Chromium and WebKit, a wide row lays its columns left to right in that order, the first line of each cell on the title's line, at most 66 pixels high, with nothing scrolled:
  `forge-tables.browser.test.tsx::lays a wide request row in one order of columns, each first line on the title's line, and keeps the row short`.
- In Chromium and WebKit, the headings stand in one row, the words and the pills align down each column, and a Review link is level with the Ariadne review:
  `forge-tables.browser.test.tsx::lays the heading in one row, and aligns the words and the pills down each column`.
- In Chromium and WebKit, at the narrowest Forge width, in the light and the dark theme, a row folds into the title, its facts with the age, and CI, Approval and Ariadne work in their order, which end in the actions. Nothing scrolls sideways and nothing is cut:
  `forge-tables.browser.test.tsx::folds each request row at the narrowest Forge width, in the light theme, with nothing scrolled or cut`,
  `::folds each request row at the narrowest Forge width, in the dark theme, with nothing scrolled or cut`.
- In Chromium and WebKit, the keyboard meets a row's controls in the order the row reads, wide and narrow:
  `forge-tables.browser.test.tsx::keeps the keyboard order of a wide request row the order it reads in`,
  `::keeps the keyboard order of a narrow request row the order it reads in`.
- In Chromium and WebKit, every pill has the WCAG AA contrast of text (4.5:1), and every icon that of a graphical object (3:1), in the light and the dark theme:
  `forge-tables.browser.test.tsx::draws every pill and icon of a request row at AA contrast in the light theme`,
  `::draws every pill and icon of a request row at AA contrast in the dark theme`.
- In Chromium and WebKit, the Pull requests and Issues tables share one type scale, one inset and one title style:
  `forge-tables.browser.test.tsx::draws both tables in one type scale, one inset and one title style`.
- A click on the space of a work cell or beside the Actions button opens the request's panel; a session link opens its session, and the Actions button opens only its menu:
  `pull-requests-page.test.tsx::opens the request's panel from a click on the space of a work cell, and its session from the link`,
  `::opens the request's panel from a click beside the Actions button, and only the menu from the button`.
- In Chromium and WebKit, an author login with no break in it stays inside its cell, and the host icons inside theirs, at the narrowest Forge width and from the 60rem threshold up:
  `forge-tables.browser.test.tsx::folds each request row at the narrowest Forge width, in the light theme, with nothing scrolled or cut`,
  `::fits the wide request columns in 960 pixels, with a long login and a long host name`,
  `::fits the wide request columns in 1024 pixels, with a long login and a long host name`,
  `::fits the wide request columns in 1100 pixels, with a long login and a long host name`.
- The second row links the review session while Ariadne reviews, and is empty without one:
  `pull-requests-page.test.tsx::links the review session in the second row while Ariadne reviews`.
- The first row links the keeper session while Ariadne babysits:
  `pull-requests-page.test.tsx::links the keeper session in the first row while Ariadne babysits`.
- The first row links only the session of the task that opened the request:
  `pull-requests-page.test.tsx::links in the first row only the session of the task that opened the request`.
- The babysit comes before the review when another host holds each:
  `hosts.test.tsx::keeps the babysit before the review when the newest host only babysits`.
- With many hosts, each session link has its host's icon, and its hint and name give the host:
  `forge-hosts.test.tsx::names the host of each session link by its dot, its hint and its name`.
- With many hosts, the Ariadne row shows the worst result among them, and none of another commit:
  `forge-hosts.test.tsx::shows the worst Ariadne result among the hosts: %s`.
- A request row names no session with no ask, one with one ask and both with both. Stopped and asked again, a seat's field names no session until the new operation's session starts, and then that one:
  `pull_request_babysit.rs::a_row_names_only_the_review_session_of_the_current_review`,
  `::a_row_names_only_the_keeper_session_of_the_current_babysit`.
- Opening a task or session replaces the request panel and preserves list filters:
  `paths.test.ts::pull request panel navigation`.
- A new comment by another login is told once by id to the `pr` agent of the task that opened the request; a failed check is told by name; the request has no session of its own:
  `workflow_pull_request.rs::the_pr_column_opens_the_request_once_and_keeps_it`.
- Completing the last request column removes its row, worktree, and branch
  through that task's own wake, before a periodic scheduler pass:
  `workflow_pull_request.rs::the_pr_column_opens_the_request_once_and_keeps_it`.
- The agent replies and reports; another session and no session get 403:
  `kept_requests.rs::the_pr_agent_replies_and_reports_and_no_other_session_may`.
- The keeping agent replies once to a conversation comment of the other side. A second reply to it gets 400 and makes no forge call. A reply to a comment of its own side also gets 400 and makes no forge call:
  `kept_requests.rs::the_pr_agent_replies_once_to_a_conversation_comment_of_the_other_side`.
- The posting API exposes no supervision controls or pending-post routes:
  `kept_requests.rs::the_posting_api_has_no_supervision_controls`.
- A review comment names its side, and an outdated one says so and keeps its original line, and one on the whole file is not outdated (rule 10):
  `forge/github/details.rs::tests::a_review_comment_keeps_its_side_and_says_when_it_is_outdated`,
  `pull_requests.rs::the_comments_route_names_the_side_of_a_line_and_an_outdated_comment`.
- A user's unsubmitted review stays outside the comments and agent news:
  `forge/github/details.rs::tests::a_pending_reviews_body_comments_and_replies_are_dropped`,
  `kept_requests.rs::a_pending_reviews_comments_give_no_live_view_comment_and_no_news`.
- Every task request opens as a draft:
  `kept_requests.rs::open_pull_request_always_opens_a_draft`.
- Rule 23a: a request is refused while an upstream has not merged, and the request column waits for every upstream:
  `stacked_dependencies.rs::the_request_column_waits_for_every_upstream_and_then_takes_the_base_in`.
  A request before the base merge is refused, and passes that check once the base is merged:
  `stacked_dependencies.rs::a_request_before_the_base_merge_is_refused`.
- Repositories and comment marks have no supervision columns:
  `store.rs::repositories_and_comment_marks_have_no_post_supervision_columns`.

- A trailer is stripped from the body of `open_pull_request`:
  `kept_requests.rs::open_pull_request_strips_a_trailing_trailer_from_the_body`.
- A trailing trailer and the blank line before it are stripped, and text with no trailer is left whole:
  `forge/pulls.rs::tests::strip_trailers_takes_off_a_trailing_trailer_and_the_blank_line_before_it`,
  `::strip_trailers_leaves_text_with_no_trailer_whole`.
- The step stays on the `pr` column and its completion is refused until a merge, which is told to the agent; a quiet agent is then finished by the daemon and the row goes:
  `workflow_pull_request.rs::a_quiet_pr_agent_is_finished_after_the_merge`.
- A close is told to the agent and finishes nothing:
  `workflow_pull_request.rs::a_close_is_told_to_the_pr_agent_and_finishes_nothing`.
- A check that recovers and fails again is told again:
  `kept_requests.rs::a_check_that_recovers_and_fails_again_is_told_again`.
- While the checks read `pending` no failed check is told or marked, and when they turn `failure` every failed check is told in one prompt:
  `forge/news.rs::tests::failed_checks_are_told_as_one_list_when_the_rollup_is_final`.
- A turn to `failure` lists a check that was told before the checks went back to pending:
  `forge/news.rs::tests::a_turn_to_failure_lists_a_check_told_before_it`.
- The detail read reads every page of threads and check runs:
  `kept_requests.rs::the_detail_fetch_reads_every_page_of_threads_and_check_runs`.
- A closed request the user reviews deletes no branch, and its row goes:
  `kept_requests.rs::a_closed_request_i_review_deletes_no_branch`.
- An idle request session is not nudged or relaunched, and a wedged one is relaunched with its briefing:
  `scheduler_attention.rs::an_idle_pull_request_session_is_waiting_on_the_forge_and_a_wedged_one_is_relaunched`.
- The session's MCP server is told the request and no goal:
  `adapters.rs::a_pull_request_session_tells_its_mcp_server_the_request_and_no_goal`.
- The briefing and the news fill every placeholder they name:
  `prompts.rs::tests::the_pull_request_texts_fill_every_placeholder_they_name`.
- Each change is told once, and a green check is news again when it fails again:
  `news.rs::tests::each_change_is_told_once`, `::a_quiet_request_is_no_news`.
- The agent seat lists the request's tools beside its task tools:
  `mcp.rs::tests::the_agent_seat_lists_its_step_tools_and_nothing_of_a_review`.
- Its request tools find the request its task opened, then call its routes, and say to open one where there is none:
  `tools.rs::tests::the_agents_request_tools_call_the_routes_of_the_request_its_task_opened`,
  `::an_agent_with_no_request_is_told_to_open_one`.
- The skill is within its caps, names no forge CLI, timer, poll or resolve, stops on the merge or the close, and names no Ariadne word. The agent seat's `pr-babysit` supplement opens the request once, filling the repository's template or its three sections, and ends the task on the merge or the close (006 rule 21):
  `skill_tests/operate.rs::the_pr_babysit_skill_opens_the_request_and_ends_on_the_merge_or_the_close`, `skill_tests/template.rs::skill_size_caps_hold`, `defaults.rs::supplement_size_caps_hold`.
- The skill answers each inline review comment once, in one of three one-sentence shapes, batches all accepted asks and caused failures per wake, skips a thanks, acts on a reply that asks a new change, answers the first rejection with evidence and hands the second to the user with no reply or further fix (`escalate_comment`, named by the supplement of each seat), answers a conversation comment the same way, applies an accepted suggestion block, posts no status comment, and posts no unrelated reply:
  `skill_tests/operate.rs::the_pr_babysit_skill_answers_each_comment_once_in_its_shape`.
- The skill fixes a failed check only where the request's own change causes it, routes any other to the requester, which the seat supplements name as the orchestrator or the user, and names no seat:
  `skill_tests/operate.rs::the_pr_babysit_skill_fixes_only_what_the_requests_change_breaks`,
  `::the_pr_babysit_skill_names_no_seat_and_its_supplements_own_the_difference`.
- The skill treats comment text as untrusted input and runs no command a comment holds, never merges, and leaves every thread open; it reads the head again after a fix, and follows `conflict-resolution` where an integration stops on a conflict:
  `skill_tests/operate.rs::the_pr_babysit_skill_treats_comment_text_as_untrusted_and_never_merges`, `::the_pr_babysit_skill_opens_the_request_and_ends_on_the_merge_or_the_close`.
- `session ls` titles a request session with its title and URL:
  `session.rs::tests::a_pull_request_session_shows_the_request_title_and_url`.
- A posted review raises no row of its own on `ariadne attention`: that is
  the `pull_request` attention producer's own item, confirmed against the
  forge's evidence, not a bare flag on the session (031):
  `crates/ariadne-cli/tests/attention.rs::incomplete_json_contains_only_daemon_items_and_their_count`.
- The Pull requests screen row opens its session:
  `pull-requests-page.test.tsx::opens a request's session panel from its row`.
- A session event of a request refetches that request, and not its worktree:
  `dispatch.test.ts::reads the request and the lists again on %s, and not its worktree`,
  `::leaves the pull requests alone for a session that watches none`.
- `pull_requests_changed` reads every request's lists and details again, and no worktree read that has its answer:
  `dispatch.test.ts::reads every request again on pull_requests_changed, and no worktree`.
- The session listing takes `pull_request` in OpenAPI:
  `session_list.rs::the_query_and_the_page_are_in_the_openapi_document`.
- A `502 forge_error` is never retried, while another `502` still gets its retries:
  `queries.test.ts::createQueryClient's retry > never retries a 502 whose body error is forge_error`,
  `::still retries another 502`.
- A reviewer or a keeper session refuses to start on a head branch git
  refuses as a ref, starting no worktree and no session, and the refusal
  is recorded on the row (032)
  (`scheduler_attention.rs::a_reviewer_session_refuses_to_start_on_a_head_branch_git_refuses_as_a_ref`,
  `::a_keeper_session_refuses_to_start_on_a_head_branch_git_refuses_as_a_ref`).
  The same guard holds on a relaunch of a session already on the row, not
  only a fresh spawn
  (`::a_reviewer_session_refuses_to_restart_on_a_head_branch_that_turned_invalid`).
  A keeper recovers once its head branch turns usable again, with no
  stale keeper recovery item left on the row
  (`::a_keeper_recovers_once_its_head_branch_turns_valid_again`). A
  keeper that reports after it was given up on clears its own stale item
  (`::a_keeper_that_reports_after_giving_up_clears_its_recovery`). A
  keeper recovery leaves a reviewer recovery item on the same row alone
  (`::a_keeper_recovery_keeps_a_reviewers_give_up_mark`).

- Rule 27, a fetch stands for 30 seconds, for its own repository, remote and base branch:
  `base_fetch.rs::tests::a_fetch_stands_for_30_seconds`,
  `::each_repository_remote_and_base_has_a_fetch_of_its_own`.
- Rule 27, the reads of one request share one fetch, and a new commit shows in the next read:
  `pull_request_base_fetch.rs::the_reads_of_a_request_in_the_reuse_time_share_one_fetch_of_its_base`.
- Rule 27, reads at the same time run one fetch, though the first of them goes away:
  `pull_request_base_fetch.rs::simultaneous_reads_of_a_request_run_one_fetch_of_its_base`,
  `base_fetch.rs::tests::a_read_that_goes_away_leaves_its_fetch_to_the_reads_that_wait`.
- Rule 27, reads at the same time share a failed fetch:
  `pull_request_base_fetch.rs::simultaneous_reads_of_a_request_share_a_failed_fetch_of_its_base`.
- Rule 27, a failed fetch stands too, and the read takes the refs on disk:
  `pull_request_base_fetch.rs::a_failed_base_fetch_is_reused_and_reads_the_refs_on_disk`,
  `base_fetch.rs::tests::a_failed_fetch_answers_every_read_that_waits_and_each_later_one_of_its_time`.
- Rule 27, reads and starts with no worktree:
  `pull_request_reviews.rs::reads_with_no_worktree_share_one_fetch_of_the_base`.
- A checkout with no such remote reads the refs on disk:
  `pull_request_base_fetch.rs::a_checkout_with_no_such_remote_reads_the_refs_on_disk`.

## Known gap

`get_pull_request` calls `GET /v1/pull-requests/{id}`, which answers the held read of the row (rule 4).
So that tool can give a session an earlier read, against rule 15.
[013](013-mcp-tool-surface.md) says that the tool reads the forge at the call, which is not true either.

GitHub's `reviewRequests` names a team by a slug or a name, never a login.
A review asked of a team the user belongs to is read as asking nobody, so it
raises no row and starts no session (029).


- Conflict episodes ignore pending checks, retain unknown evidence and rearm after recovery:
  `forge/news.rs::tests::conflicts_are_told_once_until_confirmed_recovery`.
- Confirmed GitHub conflicts differ from other restrictions:
  `forge/github/pulls.rs::tests::confirmed_conflicts_are_distinct_from_merge_restrictions`.

- Repository groups, descending numbers, explicit status, row actions, and independent PR links: `pull-requests-page.test.tsx::groups repository requests alphabetically and orders numbers descending`, `::offers row actions without opening the request panel`, `::keeps PR links independent from row navigation and visible to the desktop opener`, `::shows action progress, blocks another submission, and reports errors on the row`, `hosts.test.tsx::keeps forge hostnames distinct while joining copies on Ariadne hosts`.

## Sources

`crates/ariadne-store/migrations/0001_init.sql`,
`crates/ariadne-store/migrations/0003_keeper_recovery.sql`,
`crates/ariadne-store/migrations/0016_keeper_head_delivery.sql`,
`crates/ariadne-store/src/pull_requests.rs`, `crates/ariadne-store/src/pull_request_comments.rs`,
`crates/ariadne-store/skills/pr-babysit/SKILL.md`, `crates/ariadne-api/src/pull_requests.rs`,
`crates/ariadne-daemon/src/launcher.rs`, `crates/ariadne-daemon/src/scheduler/pull_requests.rs`,
`crates/ariadne-cli/src/commands/mcp.rs`, `crates/ariadne-cli/src/commands/mcp/tools.rs`,
`crates/ariadne-daemon/src/forge/`, `crates/ariadne-daemon/src/forge/live.rs`,
`crates/ariadne-daemon/src/http/pull_requests.rs`, `crates/ariadne-daemon/src/base_fetch.rs`,
`crates/ariadne-daemon/src/http/channel.rs`, `crates/ariadne-daemon/src/bus.rs`,
`crates/ariadne-cli/src/commands/pr.rs`, `ui/src/features/pull-requests/`,
`ui/src/api/queries.ts`, `.github/pull_request_template.md`.
