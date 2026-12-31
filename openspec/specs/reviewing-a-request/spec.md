# Reviewing a request Specification

## Purpose

Any open request, regardless of its author or assigned reviewers, gets a review
session once the user asks Ariadne for one — never on its own. The ask makes one
staffed task with no goal, and the review session is that task's agent. The
daemon starts rounds on a new head, a reply or an ask. The forge approval stays
the user's. Ariadne gives no forge approval of its own for a request.

In scope:

- which rows want a review session
- the manual ask on any request
- the task it makes
- its worktree
- its news
- its tools and routes
- the verdict policy
- the retired Ariadne approval
- the attention it raises

Out of scope:

- the rows Ariadne keeps, the fetch, the live reads and the PR session kind
  ([[pull-requests]])
- the skill catalog and staffing ([[skills-and-staffed-agents]])
- the tool surface as a whole ([[mcp-tool-surface]])

## Requirements

### Requirement: Review posted in the user's name
The review session SHALL post one review in the user's name.

#### Scenario: A posted round
- **WHEN** a round of a review is posted
- **THEN** it is one review in the name of the user

### Requirement: Review on an explicit ask
Any open request SHALL be able to be reviewed once explicitly asked through
"The ask route", whether its author is the user, another person or a bot, and
whether GitHub assigned the user a review.

#### Scenario: A Dependabot request with no assignment
- **WHEN** the user asks for a review of an unassigned Dependabot request
- **THEN** a reviewer starts, keeps running after the forge confirms no
  assignment, and loads the picked skills
- **AND** an explicit stop ends it

### Requirement: When a row wants a live session
The row of a request SHALL want one live session while `review_asked` holds, the
request is open, draft or not, and the forge integration is enabled.

#### Scenario: An asked open request
- **WHEN** an open request is asked for review
- **THEN** it gets one live session

### Requirement: Staffing of the review session
The review session SHALL run on `review_model` and `review_effort`, with seat
`reviewer`, `pr-reviewer` and the picked `review_skills`, on the review's task
(see "Review task of an ask").

#### Scenario: The session of an ask
- **WHEN** the session of an asked request starts
- **THEN** it runs on the review pin, with seat `reviewer`, detached at
  `head_sha`, with `pr-reviewer` indexed

### Requirement: Review request alone starts nothing
A GitHub review request SHALL still create a row on the first fetch so attention
can offer a manual start ([[pull-requests]], [[needs-attention]]); it never starts
a session by itself.

#### Scenario: A new review request
- **WHEN** a fetch first finds a request that asks for the user's review
- **THEN** it gets a row and no session

### Requirement: Draft review request creates no row
A review request on a draft SHALL create no row until it leaves draft, because a
draft is no work of its own.

#### Scenario: A draft that asks for review
- **WHEN** a fetch finds a draft that asks for the user's review
- **THEN** no row is created

### Requirement: Ask on a draft
An explicit ask on a draft SHALL start the session at once, since the ask is the
user's word that the review is wanted now.

#### Scenario: An ask on a draft
- **WHEN** the user asks for a review of a draft
- **THEN** the session starts at once

### Requirement: Draft state leaves the session
Leaving draft or going back to it SHALL neither start nor end that session.

#### Scenario: A draft that leaves draft and goes back
- **WHEN** an asked request leaves draft and goes back to draft
- **THEN** the same session runs on

### Requirement: Review ask read on every fetch
Whether the request still asks for the user's review SHALL be read on every fetch
and held with the live read, never stored ([[pull-requests#4]]).

#### Scenario: A daemon that restarts
- **WHEN** the daemon restarts
- **THEN** it reads again whether the request asks for review

### Requirement: Review ask on the open list
The fetch's open list SHALL say yes where it names the login among the request's
own requested reviewers ([[pull-requests#5]]).

#### Scenario: A user and a team on the list
- **WHEN** the open list names a user among a request's `reviewRequests`, or a
  team by a slug
- **THEN** the request asks for the user's review only, never for the team

### Requirement: Timeline check of a lost review ask
For an open row that asked on the last read and the list no longer names the
login, the fetch SHALL ask the forge whether the review is still requested.

#### Scenario: A login that leaves the list
- **WHEN** the list no longer names the login of a row that asked
- **THEN** the fetch asks the forge

### Requirement: Detail read keeps the cached assignment
A detail read SHALL preserve the cached assignment.

#### Scenario: A detail read
- **WHEN** a detail read runs on a request that asks for review
- **THEN** the request still asks

### Requirement: Reviewer row with no cached read
With no cached read, a held `reviewer` row SHALL still ask until a fetch checks
the list and timeline. This default starts no session without an explicit ask.

#### Scenario: A detail read before any fetch
- **GIVEN** an empty cache and a held review request
- **WHEN** a detail read runs
- **THEN** the request still asks, until the next fetch checks its timeline
- **AND** a confirmed withdrawal removes the row

### Requirement: Timeline of a review request
The forge check SHALL read the request's timeline: the last review request or
removed request for the login decides, because GitHub drops the login from
`reviewRequests` once the user reviewed it, and writes no removal event for that.

#### Scenario: A reviewed request
- **WHEN** the user reviewed a request that asked for the review
- **THEN** the last event of the timeline for the login decides

### Requirement: Review decides no ask
A review SHALL decide nothing, so a review posted after a withdrawal does not ask
again.

#### Scenario: A review after a withdrawal
- **WHEN** a review is posted after the request was withdrawn
- **THEN** the request does not ask again

### Requirement: Assignment and the manual review
The review ask field SHALL control review-request attention, not the explicit
manual review: withdrawing an assignment does not stop that session.

#### Scenario: A withdrawal before a review
- **WHEN** the GitHub review request is withdrawn before a review was posted
- **THEN** the manual review goes on

#### Scenario: A withdrawal after a review
- **WHEN** the GitHub review request is withdrawn after a review was posted
- **THEN** the manual review goes on

### Requirement: Unanswered forge keeps the last read
Where the forge cannot answer, the last read SHALL stand.

#### Scenario: A failed check of the timeline
- **WHEN** the forge cannot answer the check
- **THEN** the request keeps its last state

### Requirement: Team review request not found
A review asked of a team the user belongs to SHALL never be found this way, since
GitHub names a team by a slug or a name, never a login ([[pull-requests]], Known
gaps).

#### Scenario: A team asked
- **WHEN** a review is asked of the user's team
- **THEN** it is not found

### Requirement: Worktree of a review
The worktree of a review SHALL be `worktree_root/pr-<id>`, detached at `head_sha`,
as a task reviewer's is at its branch tip ([[workflows]]).

#### Scenario: A new review session
- **WHEN** a review session starts
- **THEN** its worktree is detached at the head of the request

### Requirement: Fetch of a missing head
A head the checkout lacks SHALL be fetched into `FETCH_HEAD` from `head_repo`,
else from the integration's remote: the head branch may share its name with a
branch of the checkout.

#### Scenario: A head the checkout lacks
- **WHEN** the checkout does not have the head of the request
- **THEN** it is fetched into `FETCH_HEAD`

### Requirement: No local branch written
The review worktree SHALL write no local branch.

#### Scenario: A review start
- **WHEN** a review starts
- **THEN** no local branch is written

### Requirement: Fetch of the base branch
The base branch SHALL be fetched from the integration's remote into
`refs/remotes/<remote>/<base_branch>` alone, never `FETCH_HEAD`, where the
checkout has that remote.

#### Scenario: A checkout with the remote
- **WHEN** the worktree of a review is made
- **THEN** the tracking ref of the base branch has the fetched commit

### Requirement: Failed fetch keeps the tracking ref
A failed fetch SHALL leave the tracking ref it had.

#### Scenario: A remote that does not answer
- **WHEN** the fetch of the base branch fails
- **THEN** the tracking ref stays as it was

### Requirement: Content of the review briefing
The briefing SHALL name the repository, the worktree and its head, the branches,
the login, and the last `reviewed_sha`, or `none`.

#### Scenario: A first briefing
- **WHEN** the briefing of a request with no review is built
- **THEN** it fills every placeholder that it names, with `none` as the last
  reviewed sha

### Requirement: Seat text of the reviewer
The seat text SHALL state:

```
You review one open pull or merge request that the user explicitly asks Ariadne
to review.
The author can be the user, another person or a bot. The user needs no GitHub
review assignment.
The request can be a draft. Work only in your worktree, detached at the head of
the request.
Commit nothing and push nothing.
```

#### Scenario: The agreed seat text
- **WHEN** the seat text of the reviewer is read
- **THEN** it is this text, word for word

### Requirement: Resume of a lost review session
A review session that went away SHALL be resumed on its own row and
conversation, unless the pin moved since it started.

#### Scenario: A lost session with the same pin
- **WHEN** a review session went away and the pin did not move
- **THEN** it is resumed on its conversation

### Requirement: Fresh session on a new pin
A new model or effort SHALL be a fresh session on it, because a conversation
keeps the model it started on.

#### Scenario: A moved pin
- **WHEN** the model or the effort moved since the session started
- **THEN** the next session is a fresh one

### Requirement: Told head of a session
`told_head_sha` SHALL be the head the session was last told of. Each start and
resume writes it to `head_sha`, since the briefing names that head.

#### Scenario: A resume
- **WHEN** a review session is resumed
- **THEN** `told_head_sha` is the head of the request

### Requirement: Round prompts alone
A reviewer SHALL receive only round prompts.

#### Scenario: A prompt to a reviewer
- **WHEN** a reviewer session gets a prompt for news
- **THEN** it is a round prompt

### Requirement: Replies that wake the reviewer
Replies from the other side in threads with a `from_review` comment SHALL wake the
reviewer.

#### Scenario: A reply to a finding
- **WHEN** another side replies in a thread of the review
- **THEN** the reviewer gets a round

### Requirement: News that never wakes the reviewer
Other comments, checks and review decisions SHALL never wake the reviewer.

#### Scenario: A failed check
- **WHEN** a check fails or a review decision moves
- **THEN** the reviewer gets nothing

### Requirement: Threads read by each round
Each round SHALL read its threads with `list_comments`.

#### Scenario: A round
- **WHEN** a round runs
- **THEN** it reads its threads with `list_comments`

### Requirement: Initial briefing round
The initial briefing SHALL ask for a round on the current head.

#### Scenario: A first session
- **WHEN** a review session starts
- **THEN** its briefing asks for a round on the current head

### Requirement: Review again line
Each later `PULL_REQUEST_NEWS` SHALL contain one line starting `- Review again:`
that names the reason: new head, thread reply, forge re-request or user ask.

#### Scenario: A later round
- **WHEN** a later round is sent
- **THEN** its news has one `- Review again:` line with the reason

### Requirement: Fenced heads of a round
The head and last reviewed sha of a round SHALL each be fenced as data; an absent
reviewed sha reads `none`.

#### Scenario: A round with no reviewed sha
- **WHEN** a round is sent with no reviewed sha
- **THEN** the reviewed sha reads `none`, fenced as data

### Requirement: Round on a changed head
A changed head SHALL start a round immediately on both `author` and `reviewer`
requests.

#### Scenario: A push to an idle session
- **WHEN** a push reaches a request with an idle review session
- **THEN** a round starts without a wait

#### Scenario: Told once with the last reviewed sha
- **WHEN** a push moves the head
- **THEN** the worktree moves, and the reviewer is told once with the last
  reviewed sha

### Requirement: No cool-down for review pushes
No review push cool-down SHALL apply.

#### Scenario: A push just after a round
- **WHEN** a push comes just after a round
- **THEN** the next round starts with no wait for a cool-down

### Requirement: Round on a thread reply
A reply from the other side after a `from_review` comment in the same thread SHALL
also start a round.

#### Scenario: One reply in a review thread
- **WHEN** one reply comes in a review thread
- **THEN** one round starts

#### Scenario: The author answers a review
- **WHEN** the author answers in a thread of a review on a kept request
- **THEN** the answer reaches the review

### Requirement: Threads that start no round
The conversation and other threads SHALL start no round.

#### Scenario: A conversation comment
- **WHEN** a comment arrives on the conversation
- **THEN** no round starts

### Requirement: Delivery mark of a reply to the reviewer
Delivery SHALL mark each reply in `reviewer_told_at`, separately from the keeper's
`told_at`.

#### Scenario: A delivered reply
- **WHEN** a reply is delivered to the reviewer
- **THEN** its `reviewer_told_at` is set and `told_at` stays

### Requirement: One delivery for each seat
Each seat SHALL receive a human reply once; one seat's delivery never consumes the
other seat's news.

#### Scenario: A reply to both seats
- **WHEN** a human reply concerns the keeper and the reviewer
- **THEN** each gets it once

### Requirement: Forge re-request round
A reviewer-role request that the forge's open list names again after session
start, and did not name on the last read, SHALL queue a forge re-request round,
even where `review_requested` stayed true after a completed review.

#### Scenario: Named again
- **WHEN** the open list names the login again after it did not
- **THEN** a forge re-request round is queued

### Requirement: Re-request round after the read is kept
The fetch SHALL queue the forge re-request round only after it keeps the read of
that request. The round then names the head of that read and runs on it.

#### Scenario: A re-request with a new head
- **WHEN** a forge re-request comes with a new head
- **THEN** the round waits for the read of that head

### Requirement: No round for an assignment at session start
An assignment already present at session start SHALL queue nothing more.

#### Scenario: A request already assigned
- **WHEN** a session starts on a request that already names the login
- **THEN** no re-request round is queued

### Requirement: Round on a user ask
A user ask through
`POST /v1/repositories/{id}/pull-requests/{number}/review-round` SHALL queue a
round immediately.

#### Scenario: A user asks for a round
- **WHEN** the user asks for a round while a review is asked
- **THEN** a round runs on the current head

### Requirement: Answer of the round route
The round route SHALL take an empty body and answer 202.

#### Scenario: An accepted ask
- **WHEN** the route gets an empty body while a review is asked
- **THEN** the answer is 202

### Requirement: Round route with no ask
Without `review_asked`, the round route SHALL answer 409.

#### Scenario: No review asked
- **WHEN** the route is called for a request with no review asked
- **THEN** the answer is 409

### Requirement: Round route in OpenAPI
OpenAPI SHALL include the round route.

#### Scenario: The OpenAPI document
- **WHEN** the OpenAPI document is read
- **THEN** it has the round route

### Requirement: Queued rounds wait for idle
Each queued round SHALL wait until the session is idle.

#### Scenario: A round during a turn
- **WHEN** a round is queued while the session runs
- **THEN** it waits until the session is idle

### Requirement: Worktree moved before a round
The daemon SHALL move the detached worktree to the current head before sending the
prompt of a round.

#### Scenario: A round after a push
- **WHEN** a round is sent after a push
- **THEN** the worktree is at the current head

### Requirement: Shared round for pending asks
Multiple pending asks MAY share one round, and SHALL NOT be required to have one
each.

#### Scenario: Two pending asks
- **WHEN** two asks wait for one idle session
- **THEN** one round for both is no error

### Requirement: No round on a resolved thread
A reply in a resolved thread (`resolved` on the comment) SHALL start no round.

#### Scenario: A reply in a resolved thread
- **WHEN** a reply comes in a resolved thread
- **THEN** it is no round news

### Requirement: Resolved state after a resolve
`POST /v1/pull-requests/{id}/comments/{comment_id}/resolve` SHALL read the thread
resolved in the last read.

#### Scenario: Only the comments of the thread
- **WHEN** a thread is resolved
- **THEN** only the comments of that thread are marked resolved

### Requirement: Resolve kept against an older fetch
The thread SHALL stay resolved across any fetch that began before the resolve, a
reply that fetch read included, even where a newer fetch landed first.

#### Scenario: A fetch that began before the resolve
- **WHEN** a fetch that began before the resolve ends after it
- **THEN** the thread stays resolved

### Requirement: End of the resolve mark
The mark of a resolve SHALL end when a fetch that began after the resolve shows the
thread open again.

#### Scenario: A thread opened again
- **WHEN** a later fetch shows the thread open
- **THEN** the thread is open

### Requirement: Reply marks of a resolved thread
The resolve route SHALL also mark each comment the thread holds after the forge
resolved it in `reviewer_told_at`, so no `thread reply` round starts on it.

#### Scenario: A resolve of the review's own finding
- **WHEN** the review resolves its fixed finding
- **THEN** each comment of the thread has `reviewer_told_at`, and `told_at` stays

### Requirement: Read after a reply by another session
A reply from a session other than the review SHALL release the reply lock after it
posts and records the reply, then read the request again off the forge.

#### Scenario: A keeper replies
- **WHEN** a keeper replies on a thread
- **THEN** the request is read again before the scheduler is woken

### Requirement: Wakes after a reply read
After a reply, the daemon SHALL wake the forge poll, and wake the scheduler only
after that read succeeds, so a push the poll has not read is never judged on the
stale head.

#### Scenario: A read that works
- **WHEN** the read after a reply works
- **THEN** the poll and then the scheduler are woken

### Requirement: Reply with a failed read
Where the read after a reply fails, the route SHALL still answer 201 and wake the
poll alone.

#### Scenario: A read that fails
- **WHEN** the read after a keeper's reply fails
- **THEN** the answer is 201, the poll is woken and the scheduler is not

### Requirement: End of a review session
A request that turns merged or closed, or whose manual ask is stopped, SHALL have
its reviewer session killed and its detached worktree removed.

#### Scenario: A merged request
- **WHEN** a reviewed request merges
- **THEN** its session ends and its worktree goes

### Requirement: Review task of an ended request
A merge SHALL finish the review's task, a close fail it, and a stop cancel it
(see "Review task of an ask").

#### Scenario: A merge
- **WHEN** a reviewed request merges
- **THEN** the review task is finished

#### Scenario: A close
- **WHEN** a reviewed request closes
- **THEN** the review task fails

### Requirement: Stop of one operation
Stopping review SHALL preserve an active keeper or task; stopping a keeper
preserves an asked review.

#### Scenario: A review stopped beside a keeper
- **WHEN** a review stops while a keeper runs
- **THEN** the keeper runs on

### Requirement: Row removed with no work left
The request's row SHALL be removed when no work or outstanding review-request
attention remains.

#### Scenario: A stop with nothing left
- **WHEN** a review stops and nothing else asks for the row
- **THEN** the row goes

### Requirement: Assignment changes stop no review
GitHub assignment changes alone SHALL never stop an explicitly asked review.

#### Scenario: An assignment removed
- **WHEN** GitHub removes the review assignment
- **THEN** the asked review goes on

### Requirement: The ask route
`PUT /v1/repositories/{id}/pull-requests/{number}/ariadne-review` SHALL take
`{asked, model, effort, skills}`. Asking starts Ariadne's work on the request and
writes `review_asked`, the pin `review_model` and `review_effort`, and
`review_skills`.

#### Scenario: A request of the user
- **WHEN** the user asks on a request of their own, with a pin and skills
- **THEN** the work starts, and the review runs on the pin, with the skills,
  detached at its head

### Requirement: Model of an ask
`model` SHALL be required to ask and is checked against the catalog as any pin is;
a missing or unknown one answers 400.

#### Scenario: A model the catalog does not hold
- **WHEN** an ask has no model or an unknown one
- **THEN** the answer is 400, and no work starts

### Requirement: Skills of an ask
Each skill of an ask SHALL be one a task agent is staffed on
([[skills-and-staffed-agents]]), else 400.

#### Scenario: A skill no task agent has
- **WHEN** an ask names a skill that no task agent is staffed on
- **THEN** the answer is 400, and no work starts

### Requirement: Playbook skills in an ask
`pr-reviewer` SHALL be loaded anyway and is not stored, and `pr-babysit` is a
keeper's playbook, so it answers 400 too.

#### Scenario: A keeper's playbook
- **WHEN** an ask names `pr-babysit`
- **THEN** the answer is 400

### Requirement: Rank of the review model
The `model` of an ask MUST have a rank the fixed `review` column allows
([[workflows#11]]): an unranked model, or one of another rank, answers 400 naming
the band — the band of the open task's snapshot where one is open, else of the
fixed column.

#### Scenario: A model outside the band
- **WHEN** an ask names a model outside the band of the `review` column
- **THEN** the answer is 400, and no task starts

### Requirement: Answer of an ask
The ask route SHALL answer the request, and wake the fetch and the scheduler.

#### Scenario: An accepted ask
- **WHEN** an ask is accepted
- **THEN** the answer is the request, and the fetch and the scheduler are woken

### Requirement: No authorship limit on an ask
Authorship and GitHub review assignments SHALL NOT restrict the ask.

#### Scenario: A request that asks for the user's review
- **WHEN** an ask comes on a request that asks for the user's review
- **THEN** it is taken, the same as on a request of the user

#### Scenario: A review started from the panel
- **WHEN** the user starts an Ariadne review of any open request in the desktop's
  request panel, on the model and skills picked in its dialog, with
  `pr-reviewer` always on and nothing else picked to start with
- **THEN** the dialog closes, and the panel opens the new review session's
  console once the daemon starts it
- **AND** the panel can stop it, regardless of its author

#### Scenario: A resumed review in the panel
- **WHEN** a review is resumed on its last session
- **THEN** the panel opens that console the same way

#### Scenario: A manual start on a review request
- **WHEN** a request asks for the user's review, on every repository
- **THEN** the panel offers the same manual start as on a request of the user's
  own

### Requirement: Role kept by an ask
The row SHALL keep its actual authorship role: `author` for the integration login,
otherwise `reviewer`; starting a session does not invent a GitHub assignment.

#### Scenario: A request of another author
- **WHEN** an ask starts a session on a request of another author
- **THEN** the role stays `reviewer` and no assignment is made

### Requirement: Second ask moves the pin
Asking a second time on a request that already has an ask SHALL move its pin and
its skills onto the new ask, rather than refusing it.

#### Scenario: A second ask
- **WHEN** a request with an ask gets a new ask
- **THEN** the pin and the skills are the new ones

### Requirement: Ask on an ended request
Asking on an ended request SHALL be refused with 409.

#### Scenario: A merged request
- **WHEN** an ask comes on a merged request
- **THEN** the answer is 409

### Requirement: Stop of an ask
`asked: false` SHALL clear the pin and the skills and take the session down.

#### Scenario: A stop
- **WHEN** the user stops the asking
- **THEN** the review ends, the row goes, and its session is let go of it

### Requirement: Review command of the CLI
`pr review <repo> <number> --model AGENT:MODEL [--effort E] [--skill S]...
[--attach]` and `pr review <repo> <number> --stop` SHALL call the ask route from
the CLI ([[command-line-interface]]), on any request.

#### Scenario: An ask and a stop
- **WHEN** `pr review` runs with a pin, and later with `--stop`
- **THEN** it sends the pin it is given, then `asked: false` alone

### Requirement: Model flag of the review command
`--model` SHALL be required with neither `--stop` nor `--again`, since there is no
repository pin to fall back to any more, and the error names the flag when it is
missing.

#### Scenario: No model and no stop
- **WHEN** `pr review` has no `--model`, no `--stop` and no `--again`
- **THEN** it is refused, naming `--model`

### Requirement: Attach flag of the review command
`--attach` SHALL wait for the review session this starts and open its console.

#### Scenario: An attach
- **WHEN** `pr review` runs with `--attach`
- **THEN** the console opens when the session starts

### Requirement: Again flag of the review command
`pr review <repo> <number> --again` SHALL call the round route of "Round on a user
ask".

#### Scenario: Another round
- **WHEN** `pr review` runs with `--again`
- **THEN** the round route is called

### Requirement: Conflicts of the again flag
`--again` SHALL conflict with `--model`, `--effort`, `--skill`, `--attach` and
`--stop`.

#### Scenario: Stop with a flag
- **WHEN** `--stop` or `--again` comes with a conflicting flag
- **THEN** the command is refused

### Requirement: New review turn in the panel
The request panel SHALL offer **New review turn** after **Stop review** in its menu
while review is asked ([[desktop-app#50]]).

#### Scenario: An asked review
- **WHEN** a review is asked and the user opens the menu
- **THEN** it offers **New review turn** after **Stop review**

### Requirement: Refusal of a new review turn
The panel SHALL show the daemon's refusal text of a new review turn.

#### Scenario: A refused turn
- **WHEN** the daemon refuses a new turn
- **THEN** the panel shows its text

### Requirement: Review task of an ask
A review ask SHALL make one task of the review operation, with no goal, and a stop
or an end finishes it.

#### Scenario: A first ask
- **WHEN** the user asks for a review
- **THEN** one task with no goal and no orchestrator is made
- **AND** the task and the request name each other

### Requirement: Shared lifecycle of PR operations
The lifecycle of an operation task SHALL be shared by every PR operation; the
babysit operation applies the same one ([[babysitting-a-request-by-hand#7b]]).

#### Scenario: A babysit ask
- **WHEN** a babysit is asked
- **THEN** its task follows the same lifecycle

### Requirement: Request named by a task
The task SHALL name its request by value (`operation`, `repository_id`, `number`,
`url`): the request's own row goes when Ariadne stops working on it, and the task
stays as history.

#### Scenario: A request that Ariadne lets go of
- **WHEN** the row of a reviewed request goes
- **THEN** the task still names the request

### Requirement: One open task per request and operation
One task per request and operation SHALL be the open one (`open`), which a unique
index keeps. A finished or cancelled task stops being the open one; a failed one
stays it until a stop or the next ask.

#### Scenario: A failed task
- **WHEN** a review task failed because the request closed
- **THEN** it stays the open one until the next start

### Requirement: Column of a review task
The task SHALL belong to no goal, with the fixed `review` column
([[workflows#11]]) as its one column, snapshotted as a goal-less task's columns
are, and `pr-review` as its workflow name.

#### Scenario: The task of a review
- **WHEN** a review task is read
- **THEN** it has no goal, the column `review` and the workflow `pr-review`

### Requirement: Agent of a review task
The task SHALL be `in_progress` on that column at once, with one agent: the pin of
the ask and the column's skills with the picked ones.

#### Scenario: A new review task
- **WHEN** the task is made
- **THEN** it is in progress with one agent, whose session is the review

### Requirement: No orchestrator or task pass for a review
No orchestrator SHALL plan the task, and no task pass runs it: the request's own
pass starts, resumes and watches its session (see "When a row wants a live
session").

#### Scenario: A scheduler pass
- **WHEN** a scheduler pass runs on an asked request
- **THEN** the request's pass starts and watches the session

### Requirement: Session of a review task
The session SHALL carry the task and the agent, so the board, the task panel, the
session panel, its history and its usage read it as any goal-less task's.

#### Scenario: The board
- **WHEN** the board shows a review task
- **THEN** it reads the session as that of any goal-less task

### Requirement: Repeated ask keeps the task
A repeated ask SHALL keep the open task and its agent, and move the pin and skills
onto the agent. The live session runs on, and the next start uses the new pin.

#### Scenario: A repeated ask
- **WHEN** an ask is repeated on a request with an open task
- **THEN** the task stays, its agent has the new pin and the session runs on

### Requirement: End of a review task
A merge SHALL finish the task; a close fails it; a stop, a task whose ask is gone,
or an integration turned off cancels it.

#### Scenario: A stop
- **WHEN** a review is stopped
- **THEN** its task is cancelled

#### Scenario: An integration turned off
- **WHEN** the integration is turned off
- **THEN** the review task is cancelled

### Requirement: New task after a stop or close
The next ask after a stop or a close SHALL make a new task and a new session.

#### Scenario: An ask after a stop
- **WHEN** a review is asked again after a stop
- **THEN** a new task and a new session are made

### Requirement: Session left over from another task
A session SHALL belong to the task it started under, and one left over from
another task, or from before operation tasks, is ended and not adopted.

#### Scenario: A leftover session
- **WHEN** a session of another task is found on the request
- **THEN** it is ended and not adopted

### Requirement: One lock per request
One lock per request SHALL serialize a start, a stop and the part of a scheduler
pass that acts on the task.

#### Scenario: A pass during a start
- **WHEN** a scheduler pass runs between a start's task and its ask
- **THEN** it waits for the start

#### Scenario: A stop and a start at once
- **WHEN** a stop and a start run at once
- **THEN** one whole state is left

### Requirement: Row read under the lock
The pass SHALL reread the row under the lock, so it never reads a start whose task
is made and whose ask is not, nor a stop half done.

#### Scenario: A start in progress
- **WHEN** the pass gets the lock after a start
- **THEN** it reads both the task and the ask

### Requirement: Write order of a start and a stop
A start SHALL write the task and then the ask; a stop clears the ask and then
cancels the task, so no pass starts a session for an ask nobody owns.

#### Scenario: A stop
- **WHEN** a review is stopped
- **THEN** the ask is cleared before the task is cancelled

### Requirement: Task ended after a failed write
A pass SHALL still end a task whose ask is gone, that was ended by hand, or whose
request ended, so a failed write converges. Starting twice at once makes one task.

#### Scenario: A task with no ask
- **WHEN** a pass finds a task whose ask is gone
- **THEN** it ends the task

#### Scenario: Two starts at once
- **WHEN** two starts run at once
- **THEN** one task is made

### Requirement: Cancel of a review task
Cancelling the task (`POST /v1/tasks/{id}/cancel`) SHALL be a stop: it clears the
ask and cancels the task under the same lock, so Forge shows the review stopped
and no session starts afterwards.

#### Scenario: A cancelled task
- **WHEN** the user cancels a review task
- **THEN** the review stops for good

### Requirement: Cancel of a replaced task
The task SHALL be read again under the lock: one a stop and a new start replaced
while the cancel waited answers 409, and the replacement stays.

#### Scenario: A replaced task
- **WHEN** a cancel of a replaced task runs
- **THEN** the answer is 409, and the new task stays

### Requirement: Only the user cancels an operation task
The stop SHALL be the user's alone: an orchestrator or a column, review or keeper
session that cancels an operation's task answers 403, and the task, its ask and its
session stay.

#### Scenario: A review session cancels its own task
- **WHEN** the review session cancels its own task
- **THEN** the answer is 403, and the task stays

### Requirement: Operation fields of the DTOs
`TaskDto.operation` and `PullRequestDto.operations` SHALL name the operation and
the open task of each; a review task's `pr_url` names its request.

#### Scenario: A review task in a DTO
- **WHEN** a review task is read
- **THEN** `operation` names the review, and `pr_url` names the request

### Requirement: Task link in the panel and the CLI
The desktop's request panel SHALL link the task, and `pr show` prints it.

#### Scenario: A reviewed request
- **WHEN** the panel shows a reviewed request
- **THEN** it links the task

### Requirement: Upgrade of operation goals
The upgrade to this shape SHALL turn each review or babysit goal from before into
its task: the task keeps its column, workflow name, sessions and history, loses its
goal, and is the open one where the goal was still active; the goals and the
`goals.pr_*` columns go.

#### Scenario: An upgrade with operation goals
- **WHEN** the database is upgraded
- **THEN** each review and babysit goal is its goal-less task, and ordinary goals
  stay as they were

### Requirement: Tools of the reviewer seat
The reviewer PR seat SHALL list `get_pull_request`, `get_diff`, `list_comments`,
`get_comment`, `reply_comment`, `escalate_comment`, `resolve_thread` and
`submit_review`, and no task tool and no message tool ([[mcp-tool-surface]]).

#### Scenario: The tools of the reviewer seat
- **WHEN** the tools of the reviewer seat are listed
- **THEN** it has its tools, no task or message tool, and calls the routes of the
  session's request

#### Scenario: One seat with escalation
- **WHEN** the tools of every seat are listed
- **THEN** the reviewer seat lists `escalate_comment` beside its request tools,
  and no other seat gains it

### Requirement: User reaches the reviewer through the console
The user SHALL reach the session through its console
([[sessions-terminals-and-logs]]).

#### Scenario: A running review
- **WHEN** the user opens the console of a review session
- **THEN** the user reaches the session

### Requirement: Comments a review session escalates
`escalate_comment` SHALL take a `comment_id` of a comment the review posted alone:
a `from_review` comment of the integration login.

#### Scenario: Its own comment
- **WHEN** the review session escalates a comment its review posted
- **THEN** the answer is 200, nothing is posted on the forge, and the comment is
  marked
- **AND** the tool calls the escalate route of the session's request

### Requirement: Other comments refused to a review session
The escalate route SHALL refuse any other comment of a review session with 403
([[pull-requests#15]]).

#### Scenario: A comment of another
- **WHEN** a review session escalates another comment
- **THEN** the answer is 403, and no mark is made

### Requirement: Escalated thread of a review in Needs attention
The thread a review session escalates SHALL reach Needs attention as the keeping
agent's escalation does ([[needs-attention#17]]).

#### Scenario: A review session's escalation
- **WHEN** a review session escalates a thread
- **THEN** it raises the same item as a keeper's

### Requirement: Diff route of a request
`GET /v1/pull-requests/{id}/diff?since=&stat=&path=` SHALL answer
`git diff <base>...<head>` where "Source of the tree and the diff" reads the
change, or `git diff <since>..<head>` only where `since` is an ancestor of that
head.

#### Scenario: A diff with an ancestor since
- **WHEN** `since` is an ancestor of the head
- **THEN** the diff is `since` to the head

### Requirement: Base of a live session's diff
For a live session, the base SHALL be `<remote>/<base_branch>`, fetched from the
remote first (see "Fetch of the base branch"), so the diff matches the forge's
base. A recent fetch stands for a new one ([[pull-requests#The fetch of the base branch: 27]]).

#### Scenario: A remote that moved
- **WHEN** a live session reads the diff after the base moved on the remote
- **THEN** the diff reads the fetched base, and no local branch is written

### Requirement: Base with no such remote
A checkout with no such remote SHALL use the tracking ref it holds, else the local
base branch.

#### Scenario: No remote
- **WHEN** the checkout has no such remote and no tracking ref
- **THEN** the base is the local base branch

### Requirement: Base after a failed fetch
Where the remote exists and the fetch fails, the existing tracking ref SHALL
stand.

#### Scenario: A failed fetch with a kept ref
- **WHEN** the fetch fails and a tracking ref is kept
- **THEN** the diff reads that ref

### Requirement: Session read with no tracking ref
Where the fetch fails and there is no tracking ref, the call of a session SHALL
answer the range error (see "Range error").

#### Scenario: A failed fetch with no ref
- **WHEN** the fetch fails and no tracking ref exists
- **THEN** the call of a session answers 502 with code `range_unknown`

### Requirement: Sessionless call after a failed fetch
A call with no session SHALL then read as with no live session.

#### Scenario: A user read
- **WHEN** the fetch fails with no tracking ref and the call has no session
- **THEN** it reads as with no live session

### Requirement: Diff with no live session
With no live session, the read SHALL fetch nothing: the base is the tracking ref
that the repository holds, else the local base branch.

#### Scenario: A read with no live session
- **WHEN** the repository holds a base
- **THEN** the read fetches nothing

### Requirement: Base the repository lacks
Only a repository that holds neither SHALL fetch the base. No other base stands in
for it.

#### Scenario: A missing base that can be fetched
- **WHEN** the repository holds no base
- **THEN** the read fetches it

### Requirement: Failed fetch of a lacking base
Where that fetch fails, the diff and the tree SHALL answer the range error and
name the base.

#### Scenario: A base that cannot be fetched
- **WHEN** the fetch of a lacking base fails
- **THEN** the refusal names the base

### Requirement: Base of a task's request with no read
Where the forge does not answer and the daemon holds no read of the request, a
request that a task opened SHALL have the base branch of its repository.

#### Scenario: A task's request
- **WHEN** the forge does not answer for a request that a task opened
- **THEN** it is read from the branch of the task, against the base branch of the
  repository

### Requirement: Unknown base of other requests
The base of any other request SHALL then be not known, because it is held in memory
alone ([[pull-requests#4]]). The diff and the tree answer the range error.

#### Scenario: Another request with no read
- **WHEN** the forge does not answer for another request with no held read
- **THEN** the diff answers the range error

### Requirement: Start of the change
The change SHALL start at the commit that the head and the base have in common.

#### Scenario: A branch behind its base
- **WHEN** the base has new commits
- **THEN** the diff shows only the commits of the request

### Requirement: No common commit in a shallow checkout
The whole tree SHALL never stand in for the change: where a shallow checkout lacks
the common commit, the diff and the tree answer the range error.

#### Scenario: A shallow checkout
- **WHEN** a shallow checkout has no common commit
- **THEN** no change is shown

### Requirement: Range error
The range error SHALL be 502 with code `range_unknown` and the reason. It says
that the range of a request is not known.

#### Scenario: A range error
- **WHEN** the diff cannot know the range
- **THEN** the answer is 502 `range_unknown` with the reason

### Requirement: Refusal with no commit held
A 409 SHALL say that no commit of the request is held (see "Read with no commit
held").

#### Scenario: No commit
- **WHEN** the repository holds no commit of the request
- **THEN** the answer is 409

### Requirement: Base of a merged request
The base of a merged request SHALL be the first parent of its merge commit, where
the repository holds that commit, with a live session too.

#### Scenario: A merged request
- **WHEN** a merged request is read
- **THEN** it is read against what its merge landed on

### Requirement: Since that is no ancestor
A `since` that is not a hex sha of a commit in the repository, or is not an
ancestor, SHALL answer 400 so rewritten history receives the full diff.

#### Scenario: An unrelated revision
- **WHEN** `since` is present in the repository but not an ancestor
- **THEN** the answer is 400

### Requirement: Stat and path of a diff
`stat=true` SHALL add `--stat`, and `path` adds the path after `--`, so a leading
`-` is data, to either diff; a large diff is read as its stat and then file by
file.

#### Scenario: A stat and a path
- **WHEN** the diff has `stat` and `path`, with or without `since`
- **THEN** it reads the stat of that path

### Requirement: Diff with no stat or path
Omitting both `stat` and `path` SHALL leave the full unified diff.

#### Scenario: A plain diff
- **WHEN** the diff has no `stat` and no `path`
- **THEN** it is the full unified diff

### Requirement: Refused paths of a diff
A `path` that is blank, absolute or has a `..` part SHALL answer 400.

#### Scenario: A path with `..`
- **WHEN** the diff has a blank, absolute or `..` path
- **THEN** the answer is 400

### Requirement: Tree and file routes of a request
`GET /v1/pull-requests/{id}/tree` SHALL answer `WorktreeTreeDto` and
`GET /v1/pull-requests/{id}/files?path=` answers `FileContentsDto`, with the limits
of the task reads ([[http-api-event-stream-and-usage]]).

#### Scenario: A file of a request
- **WHEN** a file of a request is read
- **THEN** the answer is the file contents at its head

### Requirement: Source of the tree and the diff
The tree, the file and the diff routes SHALL read the first of these that exists:

```
- The worktree of the request's live reviewer session, else of its live keeper:
  a keeper session of the request, or the current agent of the task that opened
  it ([[workflows]]).
- The worktree that an ended session of the same kind left on disk, the
  reviewer's first.
- The first of these commits that the repository holds:
  - The forge's head.
  - A head that a session was told of or reviewed.
  - The branch of the task that opened the request.
```

#### Scenario: A reviewer worktree
- **WHEN** a live reviewer session exists
- **THEN** the tree and a file are read at the head of its worktree

#### Scenario: A task-kept request
- **WHEN** a request is kept by a task
- **THEN** the reads use the worktree of the current agent

#### Scenario: An ended session with a worktree left
- **WHEN** no session is live and an ended one left its worktree
- **THEN** that worktree is read

#### Scenario: A request with no worktree
- **WHEN** a request has no worktree
- **THEN** it is read from its commits

#### Scenario: A request of a task
- **WHEN** the repository holds none of the other commits
- **THEN** the branch of the task is read

### Requirement: Head of a worktree alone
A worktree SHALL give its head alone. The commits are then read in the repository,
so a worktree that goes during the read refuses nothing.

#### Scenario: A worktree that goes during the read
- **WHEN** the worktree is removed during the read
- **THEN** its head is still read

### Requirement: Worktree with no checkout
A worktree directory that is no Git checkout any more SHALL be passed over.

#### Scenario: A worktree that lost its checkout
- **WHEN** a worktree directory is no checkout
- **THEN** the read takes the next source

### Requirement: No head fetched by the reads
No head SHALL be fetched by these reads, with one exception: the repository holds
the merge commit of the request and not its head. The read then fetches
`refs/pull/<number>/head`, because a squash and a rebase look the same there, so
the merge does not prove the range that landed.

#### Scenario: A merged request with its head gone
- **WHEN** the repository holds the merge commit and not the head
- **THEN** the head ref is fetched and the request is read whole

### Requirement: Failed fetch of a merged head
Where that fetch fails and no older head is held, the read SHALL answer the range
error.

#### Scenario: A head that is gone
- **WHEN** the fetch of the head ref fails and no older head is held
- **THEN** the read is refused with the range error

### Requirement: File read with no forge answer
Where the forge does not answer, a file SHALL be read at a commit that Ariadne
kept.

#### Scenario: A forge that does not answer
- **WHEN** the forge does not answer and a commit was kept
- **THEN** the file is read at that commit

### Requirement: File read with no kept commit
With no kept commit, the read SHALL answer the range error with the reason of the
forge.

#### Scenario: No kept commit
- **WHEN** the forge does not answer and no commit was kept
- **THEN** the range error has the forge's reason

### Requirement: Tracking ref of a head branch name
A tracking ref with the name of the head branch SHALL NOT be read: another change
can have used that name.

#### Scenario: A reused branch name
- **WHEN** a tracking ref has the name of the head branch
- **THEN** it is not read

### Requirement: Read with no commit held
A repository that holds none of these commits SHALL answer 409 with
`the repository holds no commit of pull request <id>`.

#### Scenario: No commit at all
- **WHEN** the repository holds no commit of the request
- **THEN** the answer is 409 with that text

### Requirement: Worktree of a calling session
A session that names the request SHALL read its own worktree, else the commits.

#### Scenario: A session of the request
- **WHEN** a session of the request reads the tree
- **THEN** it reads its own worktree

### Requirement: Session of another request
A session of another request SHALL get 403 from these reads.

#### Scenario: Another request's session
- **WHEN** a session of another request reads the change
- **THEN** the answer is 403, and it reads none of the change

### Requirement: No explainer worktree for the reads
An explainer ([[explanations]]) SHALL lend no worktree to these reads.

#### Scenario: An explainer on the request
- **WHEN** an explainer has a worktree of the request
- **THEN** the reads do not use it

### Requirement: Head and base of the file reads
There SHALL be no copy of the task's reads: `head_sha` is the head read, and the
base is the one "Diff route of a request" picks.

#### Scenario: The base of a tree read
- **WHEN** the tree of a request is read
- **THEN** it takes the base that the diff picks

### Requirement: File read with no base
The file read SHALL need no base. In a worktree it reads no forge and fetches no
remote.

#### Scenario: A file in a worktree
- **WHEN** a file is read in a worktree
- **THEN** it needs no base and no forge

### Requirement: Review submission route
`POST /v1/pull-requests/{id}/reviews` SHALL take `event`, a round `body`, and
`comments` of `path`, `line`, `title`, `body` and `priority` (`P0`, `P1` or `P2`).
One call is one round of the review.

#### Scenario: A round with findings
- **WHEN** a round is posted with findings and a body
- **THEN** it posts the body and the inline findings

### Requirement: Inline comment of a new finding
`comments` SHALL be the round's new findings, each one inline comment on the line
of its defect, posted as `**[P0] Title**`, a blank line, then its body: what goes
wrong and how to fix it.

#### Scenario: A finding
- **WHEN** a finding is posted
- **THEN** it is an inline comment titled `[Pn] Title`, ordered by priority

### Requirement: Trailer stripped from a finding
A trailer an agent's skill appends to a finding body SHALL be stripped first
([[pull-requests#16]]).

#### Scenario: A finding with a trailer
- **WHEN** a finding body ends with an agent trailer
- **THEN** it is stripped before the comment is signed

### Requirement: Body with the review marker
The daemon SHALL post `body` above the round's inline findings with the review
marker. The marker preserves its identity when the forge returns it.

#### Scenario: A posted round
- **WHEN** a round with a body is posted
- **THEN** the body carries the review marker

### Requirement: Rounds that write a body
Each round with a new finding SHALL write its own body. A round with no new
finding writes a body on the first round of the request, and when it resolved the
last open must-fix thread and the request is not approved.

#### Scenario: A first round with no finding
- **WHEN** the first round finds nothing new
- **THEN** it posts its own body

#### Scenario: The last must-fix resolved
- **WHEN** a round resolves the last must-fix thread of an unapproved request
- **THEN** it posts a body

### Requirement: Quiet round
Any other round with no new finding SHALL be quiet: it submits an empty `body` and
no `comments`, and the daemon makes no forge call, writes `reviewed_sha` (see
"Reviewed head written by a submission") and answers 201 with no comment.

#### Scenario: A quiet submit
- **WHEN** a submit has an empty body and no comments
- **THEN** `reviewed_sha` is the checkout head, no forge call runs and the answer
  is 201

#### Scenario: The tool description
- **WHEN** the description of `submit_review` is read
- **THEN** it names the quiet submit

### Requirement: Parts of a round body
The body SHALL have three parts, in order. Its first line is `Reviewed <sha>.`
Then one short prose paragraph describes the defects, with no bullet, no table, no
line per finding and no line per check. One closing sentence states whether the
author must change the code.

```
Changes required: fix the P1 before this lands.
No change required.
```

#### Scenario: A round body
- **WHEN** the reviewer skill writes a body
- **THEN** it has the reviewed sha, one prose paragraph and a closing sentence

### Requirement: Body written before the submit
The reviewer skill SHALL write this body before calling `submit_review`, and
submit every round with `event` `comment`.

#### Scenario: A round of the skill
- **WHEN** the skill submits a round
- **THEN** the body is written first, with `event` `comment`

### Requirement: Events of the route
The review route SHALL still take both events, `comment` and `request_changes`.

#### Scenario: A change request with blockers
- **WHEN** a round posts `request_changes` for active P0 or P1 findings
- **THEN** the route accepts it

### Requirement: Historical summary comments
Historical summary comments SHALL remain untouched and recognisable.

#### Scenario: An old summary comment
- **WHEN** a new round is posted on a request with an old summary comment
- **THEN** the summary comment stays as it is

### Requirement: Refused comments and change requests
A comment with no path, no line from 1, no title or no body SHALL answer 400, and
so does a `request_changes` with no P0 or P1 among its comments and none of the
review's still open: a change request shows its blockers on their lines.

#### Scenario: A comment with no title
- **WHEN** a comment has no title
- **THEN** the answer is 400

#### Scenario: A change request with no P0 inline
- **WHEN** a `request_changes` has no P0 or P1 and none is open
- **THEN** the answer is 400

### Requirement: Comment off the diff refused
A comment on a line the change does not show SHALL answer 400 too, naming the path
and the line, before anything reaches the forge.

#### Scenario: A comment off the diff
- **WHEN** a comment names a line that the change does not show
- **THEN** the answer is 400, and nothing is posted

### Requirement: Lines a comment can name
The shown lines SHALL be those `get_diff` shows on its new side, read from the
same diff against the same base ([[pull-requests#The fetch of the base branch: 27]]).

```
A forge takes an inline comment nowhere else — GitHub refuses one on a submitted
review, which would end the round half held.
```

#### Scenario: A line of the new side
- **WHEN** a comment names a line that `get_diff` shows on the new side
- **THEN** it is accepted

#### Scenario: A content line that looks like a header
- **WHEN** an added line reads like a `+++` header
- **THEN** it stays hunk content

### Requirement: Quoted paths in the diff
A path that `git diff` quotes in C style (spaces, quotes, backslashes, control
escapes, octal UTF-8 escapes) SHALL be read as the file's own name.

#### Scenario: A quoted path
- **WHEN** `git diff` quotes a path
- **THEN** it reads back unquoted

### Requirement: Listing of off-diff comments
The 400 SHALL list every such comment, not the first: each entry says the path is
not in the diff, has no new-side lines, or lists the file's shown new-side ranges,
such as `10-14, 41`.

```
A file has no new-side lines where the change empties, deletes or renames it with
no edit, or where it is a binary one.
```

#### Scenario: Several off-diff comments
- **WHEN** several comments are off the diff
- **THEN** each is listed with its shown ranges or an absent path

#### Scenario: An emptied file
- **WHEN** a comment names a file that the change empties
- **THEN** the file is present with no shown lines

#### Scenario: A pure rename
- **WHEN** a file is renamed with no edit
- **THEN** its destination is named

### Requirement: Comments of a session with no worktree
A session with no worktree left has no diff to check against, and its comments
SHALL go on unchecked.

#### Scenario: A lost worktree
- **WHEN** a session with no worktree submits comments
- **THEN** they are not checked against a diff

### Requirement: Retry after an off-diff refusal
When the submit refuses a comment so, the reviewer skill SHALL move it to a shown
new-side line, or drop a finding with no shown line, and submit again.

#### Scenario: A refused location
- **WHEN** a submit is refused for a path or line outside the diff
- **THEN** the round calls again with corrected locations, as the reviewer
  supplement and the `submit_review` description allow

### Requirement: Other failed submit
Any other failed call SHALL be reported and posted no other way.

#### Scenario: A forge refusal
- **WHEN** the submit fails for another reason
- **THEN** the skill says the failure and posts no other way

### Requirement: Review call on GitHub
On GitHub, a round SHALL be one `gh api repos/<owner>/<name>/pulls/<n>/reviews`
call with `REQUEST_CHANGES` or `COMMENT`, the head as `commit_id`, every inline
comment and the round body.

#### Scenario: One call
- **WHEN** a round is posted to GitHub
- **THEN** one call carries the event, the head, the comments and the body

### Requirement: Retry of an empty GitHub body
An older caller that leaves the body empty SHALL take a retry when the forge says
it lacks a body. The retry uses the hidden review mark alone,
`<!-- ariadne:review -->`, so the retry still shows the reader nothing.

#### Scenario: A refusal for no body
- **WHEN** GitHub refuses a review for having no body
- **THEN** it is retried with the hidden review mark alone, never visible text

### Requirement: Forge refusal of a review
A forge that refuses SHALL answer 502 with its own reason — GitHub's
`{"message", "errors"}` beside the CLI's line — so the session can act on it.

#### Scenario: A refused review
- **WHEN** GitHub refuses a review
- **THEN** the answer is 502 with GitHub's reason

### Requirement: Comments read back after a review
The daemon SHALL then read the review's comments back.

#### Scenario: A posted review
- **WHEN** a review is posted
- **THEN** the daemon reads its comments back

### Requirement: Comments of a review marked
The daemon SHALL mark the posted comments `from_review` ([[pull-requests#10]]), as
it marks a review session's replies, hold them beside the last read until the next
fetch reads them back, and answer them with 201.

#### Scenario: An accepted review
- **WHEN** a review with comments is accepted
- **THEN** the answer is 201 with the comments, each marked `from_review`

### Requirement: Findings on a kept request
On a request of the user's own, or one with a keeper, a `from_review` comment
SHALL count as another login's: it is told once to the task's author or keeper,
as "by the Ariadne review", and waits on it until that agent replies
([[pull-requests#12]], [[pull-requests#13]], [[pull-requests#14]],
[[pull-requests#15]], [[pull-requests#16]]).

#### Scenario: A finding on a kept request
- **WHEN** a review comments on a request with a keeper
- **THEN** the keeper is told once, and it waits on the keeper until a reply

### Requirement: No status comment of a review
No separate status comment SHALL be posted: each finding is already inline.

#### Scenario: A round with findings
- **WHEN** a round posts findings
- **THEN** it posts no status comment

### Requirement: Human answers in a review thread
A comment under the login that no review posted — the author's answer, or the
user's — in a thread a review opened SHALL be the review session's news, so the
answer to a finding reaches its reviewer.

#### Scenario: An answer in a review thread
- **WHEN** the user answers in a thread the review opened
- **THEN** the review session gets it

### Requirement: Round body and the conversation
A round body SHALL NOT answer an earlier conversation comment.

#### Scenario: A comment before a round
- **WHEN** a round body is posted after a conversation comment
- **THEN** the comment still waits for an answer

### Requirement: Review of the user's own request
On a request of the user's own the review SHALL be a comment whatever its `event`:
no forge takes a change request from a request's own author.

#### Scenario: A change request on the user's own request
- **WHEN** a review of the user's own request has `request_changes`
- **THEN** it is posted as a comment

### Requirement: Events the route accepts
Every `event` but `request_changes` and `comment` SHALL answer 400 before the
forge sees a call.

#### Scenario: Another event
- **WHEN** the route gets another `event`
- **THEN** the answer is 400 with no forge call

### Requirement: Refused forge approval
A forge approval SHALL be refused above all: the user gives it.

#### Scenario: An approval
- **WHEN** a round asks to approve
- **THEN** it is refused

### Requirement: No route approves or merges
No route SHALL approve on the forge or merge.

#### Scenario: The routes
- **WHEN** the routes of a review are read
- **THEN** none approves or merges

### Requirement: Reviewed head written by a submission
`submit_review` SHALL write `reviewed_sha` from the head of the checkout the round
reviewed, and post the review on that head, not on a live forge head fetched
since.

#### Scenario: A forge head that moved
- **WHEN** the forge head moved since the checkout
- **THEN** the submit stores the checkout head

### Requirement: Reviewed head of a quiet submit
A quiet submit, an empty `body` with no `comments`, SHALL write `reviewed_sha` from
that checkout head and make no forge call.

#### Scenario: A quiet submit
- **WHEN** a quiet submit runs
- **THEN** `reviewed_sha` is the checkout head, with no forge call

### Requirement: No readiness report of a review
No session SHALL report readiness. The daemon decides from forge evidence
([[pull-requests#CLI and desktop: 27]]).

#### Scenario: A reviewed request
- **WHEN** a review finds nothing
- **THEN** the session reports no readiness

### Requirement: Title field of a finding
The `pr-reviewer` skill SHALL give the title apart from the body; the reviewer
seat's `pr-reviewer` supplement names that the `title` field of `submit_review`
holds it.

#### Scenario: A finding of the skill
- **WHEN** the skill writes a finding
- **THEN** the title goes in the `title` field

### Requirement: No title in a finding body
The body of a finding SHALL repeat no title, because the daemon posts
`**[Pn] Title**` from the title field (see "Inline comment of a new finding").

#### Scenario: A posted finding
- **WHEN** a finding is posted
- **THEN** its title appears once

### Requirement: Description and reproduction of a finding
The body of a finding SHALL open with a concise description and have
`To reproduce:` steps where needed.

#### Scenario: A finding that needs steps
- **WHEN** a finding needs steps
- **THEN** its body has `To reproduce:` steps

### Requirement: Form of a reproduction
A reproduction SHALL be a code block of at most 10 lines, or prose steps. A longer
reproduction becomes prose steps.

#### Scenario: A long reproduction
- **WHEN** a reproduction has more than 10 lines
- **THEN** it becomes prose steps

### Requirement: No local file in a finding
A comment SHALL name no local file: no file under `/tmp`, no worktree path and no
scratch file.

#### Scenario: A comment
- **WHEN** a finding comment is written
- **THEN** it names no local file

### Requirement: Proof code of a reviewer
Proof code SHALL still go under `/tmp` for the reviewer's own run.

#### Scenario: Proof of a finding
- **WHEN** the reviewer writes code to prove a finding
- **THEN** it writes it under `/tmp`

### Requirement: No Ariadne approval
Ariadne SHALL give no forge approval of its own for a request. The user gives
approval.

#### Scenario: A clean review
- **WHEN** a review finds nothing
- **THEN** Ariadne gives no approval

### Requirement: No tool approves or merges
No tool SHALL approve or merge.

#### Scenario: The tools of a review
- **WHEN** the tools of the reviewer seat are listed
- **THEN** none approves or merges

### Requirement: Reads open to the user
The reads of "Diff route of a request" and "Tree and file routes of a request"
SHALL be open to a call with no session, as the user's.

#### Scenario: A read with no session
- **WHEN** a call with no session reads the diff
- **THEN** it is accepted

### Requirement: Writes of a review from its own session
Reviews, replies, resolves and escalates SHALL be accepted from the request's own
session alone. Another session, or a call with no session, gets 403.

#### Scenario: A submit with no session
- **WHEN** a call with no session submits a review
- **THEN** the answer is 403

#### Scenario: The diff of its own worktree
- **WHEN** the review session reads the diff
- **THEN** it reads the worktree against its base, and `since` narrows it

### Requirement: Resolve of a review thread
`POST /v1/pull-requests/{id}/comments/{comment_id}/resolve` SHALL resolve the
thread of that comment on the forge, and fetch the repository again, which reads it
back resolved.

#### Scenario: A verified fix
- **WHEN** the review session resolves its own fixed finding
- **THEN** the thread is resolved with `resolveReviewThread`

### Requirement: Threads a review session resolves
Only the request's review session SHALL call the resolve route, and only on a
thread whose first comment is by the integration login: a thread anyone else opened
answers 403, and so does the author of the task that opened the request.

#### Scenario: A thread of another
- **WHEN** a resolve names a thread that someone else opened
- **THEN** the answer is 403 with no forge mutation

#### Scenario: Another session
- **WHEN** another session calls the resolve route
- **THEN** it is refused with no forge mutation

### Requirement: Resolve of a resolved thread
A resolved thread SHALL answer as it is, with no forge call.

#### Scenario: A second resolve
- **WHEN** a resolved thread is resolved again
- **THEN** no forge call runs

### Requirement: Resolve on GitHub
On GitHub, the resolve SHALL use `resolveReviewThread` through `gh api graphql`,
on the thread's node id.

#### Scenario: A GitHub resolve
- **WHEN** a thread is resolved on GitHub
- **THEN** `resolveReviewThread` gets the thread's node id

### Requirement: Threads read before a resolve
A comment posted since the last detail fetch has its own id for a thread, so the
request's threads SHALL be read for it first.

#### Scenario: A new comment
- **WHEN** the comment was posted after the last detail fetch
- **THEN** the threads are read before the resolve

### Requirement: No resolve on the conversation
The conversation is no thread, and nothing SHALL resolve it.

#### Scenario: A conversation comment
- **WHEN** a resolve names a conversation comment
- **THEN** nothing is resolved

### Requirement: Comment event of every round
`pr-reviewer` SHALL post every round as a `comment` review (the supplement names
the event), and never name `request_changes`: the closing sentence of the round
body says whether the author must change the code.

#### Scenario: A round with a blocker
- **WHEN** a round finds a P1
- **THEN** it submits `comment`, and its closing sentence asks for the change

#### Scenario: The skill as a whole
- **WHEN** the reviewer skill is read
- **THEN** it is within its caps, names the three priorities, names no approval,
  never gives a forge approval or lands a request, and reuses its evidence only
  for the reviewed revision

### Requirement: Priority levels of a finding
The priorities SHALL be: P0, a critical risk to behavior, data or security; P1, a
proven defect, unmet requirement, or written repository-rule violation; P2, an
optional improvement.

#### Scenario: A proven defect
- **WHEN** a defect is proven
- **THEN** it is at least a P1

### Requirement: Priority from severity
A finding SHALL keep the priority of its severity: a missing proof makes it no P2.

#### Scenario: A failed reproduction
- **WHEN** a severe finding cannot be reproduced
- **THEN** it keeps its priority

### Requirement: Rules of a must-fix finding
What a finding must name to stand at P0 or P1, the downgrade of a finding with no
trigger and the cap on optional findings, the diff as scope, and the verdict
written first SHALL be as [[skills-and-staffed-agents#11]] states them, for
`pr-reviewer` as for the other review skills.

#### Scenario: A finding with no trigger
- **WHEN** a finding names no trigger
- **THEN** the review skills' rules decide its priority

### Requirement: Only new inline findings
The reviewer SHALL post only new inline findings. It creates no summary, status
table, summary comment, or summary draft.

#### Scenario: A later round
- **WHEN** a later round runs
- **THEN** it posts only its new findings

### Requirement: Record of the reviewed revision
The reviewer SHALL record the reviewed revision and evidence that covers its
current head.

#### Scenario: A round
- **WHEN** a round ends
- **THEN** it records the revision it reviewed

### Requirement: No forge approval by the reviewer
The reviewer SHALL never give a forge approval, and Ariadne gives no forge
approval of its own (see "No Ariadne approval").

#### Scenario: A clean round
- **WHEN** a round finds nothing
- **THEN** no approval is given

### Requirement: Order of a round
A round SHALL read the ask, diff, checks, owned threads, hunt, self-disproof pass,
then post.

#### Scenario: A round
- **WHEN** the skill runs a round
- **THEN** it runs the checks of the changed files before it settles its threads,
  and settles them before it hunts

### Requirement: Ask read before the diff
The ask is the request body's purpose and linked issue or ticket, which SHALL be
read before the diff.

#### Scenario: A request with a ticket
- **WHEN** the request links a ticket
- **THEN** the round reads it before the diff

### Requirement: Claims prove nothing
Claims in descriptions, commits and replies SHALL prove nothing.

#### Scenario: A claim of a fix
- **WHEN** a reply claims a fix
- **THEN** the round verifies it at the head

### Requirement: Checks at the reviewed sha
A check SHALL pass only in this round at the reviewed sha.

#### Scenario: An old pass
- **WHEN** a check passed on an earlier revision
- **THEN** it does not count for this round

### Requirement: Checks of the changed files
The round SHALL run the changed files' tests, lint and format checks; forge checks
stand for the rest.

#### Scenario: A changed module
- **WHEN** a round reviews a changed module
- **THEN** it runs that module's tests, lint and format checks

### Requirement: Failed forge check as a finding
A failed forge check SHALL be a P1 only after the diff is shown to cause it.

#### Scenario: A check the diff does not cause
- **WHEN** a forge check fails for another reason
- **THEN** it is no P1

### Requirement: Areas of the hunt
The round SHALL hunt behavior, errors, races, boundaries, security, data loss,
tests and required behavior.

#### Scenario: A round
- **WHEN** the round hunts
- **THEN** it looks at each of these areas

### Requirement: Weakened tests
The round SHALL check deleted, skipped or weakened tests, removed negative cases,
weak assertions and tests that mock the defective seam.

#### Scenario: A skipped test
- **WHEN** the diff skips a test
- **THEN** the round checks it

### Requirement: Regression tests
A regression test MUST fail when the defect returns.

#### Scenario: A test that passes with the defect
- **WHEN** a regression test passes although the defect returns
- **THEN** it is a gap

### Requirement: Unrequested change as a finding
An unrequested change SHALL need a concrete consequence to become a finding.

#### Scenario: A harmless extra change
- **WHEN** an extra change has no concrete consequence
- **THEN** it is no finding

### Requirement: Reproduction at the reviewed sha
The round SHALL try reproduction at the reviewed sha, with scratch code under
`/tmp`.

#### Scenario: A candidate defect
- **WHEN** the round has a candidate defect
- **THEN** it tries to reproduce it with code under `/tmp`

### Requirement: Quoted text defects
For text defects, the round SHALL quote the conflicting lines.

#### Scenario: Two documents that disagree
- **WHEN** a finding is about text
- **THEN** it quotes the conflicting lines

### Requirement: Refutation before posting
The round SHALL refute each candidate with a code citation before posting, and drop
refuted candidates.

#### Scenario: A refuted candidate
- **WHEN** the code refutes a candidate
- **THEN** the candidate is not posted

### Requirement: Unverified finding
A failed reproduction SHALL keep severity and state `Unverified:` with its cause.

#### Scenario: A reproduction that fails
- **WHEN** a reproduction fails
- **THEN** the finding keeps its priority and opens `Proof:` with `Unverified:`

### Requirement: Line of a finding
Each finding SHALL be one inline comment on a shown new-side line.

#### Scenario: A finding
- **WHEN** a finding is posted
- **THEN** it is on a shown new-side line

### Requirement: Content of a finding
The title, body and reproduction rules of a finding are those of "Title field of a
finding" and "Form of a reproduction". A finding SHALL include the trigger, rule,
expected behavior, observed failure, evidence and needed change.

#### Scenario: A finding body
- **WHEN** a finding is written
- **THEN** it has all six parts, in four labelled paragraphs

### Requirement: Causal line of an elsewhere defect
For defects elsewhere, the finding SHALL use the shown causal line, naming the real
file and line.

#### Scenario: A defect on a line not shown
- **WHEN** the diff causes a defect on a line that it does not show
- **THEN** the comment sits on the shown line that causes it

### Requirement: Unrelated defects
The round SHALL report unrelated defects only in the turn result.

#### Scenario: An unrelated defect
- **WHEN** the round finds a defect the diff did not cause
- **THEN** it goes in the turn result and in no comment

### Requirement: Suggestion block for a one-line fix
The finding of a one-line fix SHALL use a suggestion block.

#### Scenario: A small local fix
- **WHEN** a fix is one line
- **THEN** the finding carries a `suggestion` block

### Requirement: Opening of the round body
The body of a round of the skill SHALL open `Reviewed <short sha>.`.

#### Scenario: A body
- **WHEN** the skill writes a body
- **THEN** it opens with the reviewed short sha

### Requirement: Sentences of the round body
The body SHALL add at most two sentences on the change and main risk, then one
sentence per new finding.

#### Scenario: Two new findings
- **WHEN** a round has two new findings
- **THEN** the body has one sentence for each

### Requirement: Closing sentence of the round body
The body SHALL close with `Changes required: <what>.` while a must-fix finding
remains open, else `No change required.`

#### Scenario: No open must-fix
- **WHEN** no must-fix finding remains open
- **THEN** the body closes `No change required.`

### Requirement: No check line or finding list
The body SHALL have no check line or finding list.

#### Scenario: A body
- **WHEN** the body is written
- **THEN** it has no line per check or finding

### Requirement: When a skill round is quiet
A round with no new finding SHALL be quiet, and post no body, when the request's
`review_decision` is `approved`, when the last body of the skill closed with
`No change required.`, or while each earlier must-fix thread of the skill stays
open and unfixed.

#### Scenario: An approved request
- **WHEN** a round with no new finding runs on an approved request
- **THEN** it posts no body

#### Scenario: After a clean body
- **WHEN** the last body closed with `No change required.`
- **THEN** it posts no body

#### Scenario: Open must-fix threads
- **WHEN** the must-fix threads stay open and unfixed
- **THEN** it posts no body
- **AND** the supplement names `submit_review`, the empty body and
  `review_decision`

### Requirement: First round not quiet
The first round of a request SHALL never be quiet.

#### Scenario: A first round
- **WHEN** the first round finds nothing
- **THEN** it posts its body

### Requirement: Body after the last must-fix resolves
A round that resolved the last open must-fix thread of an unapproved request SHALL
post `No change required.`.

#### Scenario: The last thread resolved
- **WHEN** a round resolves the last must-fix thread
- **THEN** it posts `No change required.`

### Requirement: Body with a new finding after approval
A round with a new finding SHALL post the finding and its body, also after an
approval.

#### Scenario: A finding after approval
- **WHEN** an approved request gets a new finding
- **THEN** the finding and its body are posted

### Requirement: No Ariadne word in the skill
The skill SHALL name no Ariadne word for this; the reviewer supplement names
`submit_review`, the empty body and `review_decision`.

#### Scenario: The skill text
- **WHEN** the skill is read
- **THEN** it names no Ariadne tool, and the supplement does

### Requirement: One-time thread replies
The one-time thread replies SHALL stay: `Still there:`, the answer to a question,
`Withdrawn:`, escalation and resolve.

#### Scenario: A thread
- **WHEN** a round settles a thread
- **THEN** it uses one of these replies or actions

### Requirement: Owned threads read each round
The round SHALL read owned threads each round, verify `Fixed in <short sha>:` at
the head and resolve silently when fixed, else reply once
`Still there: <what the head shows>.`.

#### Scenario: A claimed fix that holds
- **WHEN** a claimed fix verifies
- **THEN** the thread is resolved with no reply

#### Scenario: A claimed fix that fails
- **WHEN** a claimed fix fails verification
- **THEN** the reviewer replies `Still there: <why>.` once

### Requirement: Fix outside the worktree revision
For fixes outside the worktree revision, the round SHALL await push news.

#### Scenario: A fix not yet pushed
- **WHEN** a reply names a revision that the worktree does not have
- **THEN** the reviewer waits for the push news

### Requirement: Rejected P2
A `Not changed:` reply on a P2 SHALL resolve it.

#### Scenario: A rejected optional finding
- **WHEN** the author answers `Not changed:` on a P2
- **THEN** the thread is resolved with no reply back

### Requirement: First rejection of a must-fix finding
On the first P0 or P1 rejection, the reviewer SHALL reply once with a current-head
reproduction, or withdraw and resolve.

#### Scenario: A first rejection
- **WHEN** a P1 is rejected one time
- **THEN** one reply with a reproduction at the head, or a withdrawal

### Requirement: Second rejection of a must-fix finding
On the second rejection, the reviewer SHALL call `escalate_comment` on the first
comment and post nothing more.

#### Scenario: One evidence exchange
- **WHEN** a disputed thread is rejected again after one exchange of evidence
- **THEN** the skill escalates it and posts nothing in it, and its `Thread` line
  accepts `escalated`

### Requirement: Reason of an escalation
The reviewer SHALL give a one-sentence reason, and escalate again only after a new
dispute.

#### Scenario: A repeated rejection
- **WHEN** no new dispute follows an escalation
- **THEN** it does not escalate again

### Requirement: Disagreement without proof
Plain disagreement without proof SHALL also count as rejection.

#### Scenario: A bare no
- **WHEN** the author disagrees with no proof
- **THEN** it counts as a rejection

### Requirement: Withdrawn finding
Where the disproof holds after a check, the reviewer SHALL reply
`Withdrawn: <why>.` and resolve.

#### Scenario: A finding proven wrong
- **WHEN** the check shows that the finding is wrong
- **THEN** it is withdrawn and resolved

### Requirement: Questions answered once
The reviewer SHALL answer each question once in one sentence.

#### Scenario: A question
- **WHEN** the author asks a question
- **THEN** it gets one answer

### Requirement: No reply to thanks
Thanks and unanswered threads SHALL get no reply.

#### Scenario: A thanks
- **WHEN** a reply only thanks
- **THEN** the reviewer does not answer

### Requirement: Threads of another login
The reviewer SHALL leave threads another login opened.

#### Scenario: A thread of another
- **WHEN** another login opened a thread
- **THEN** the reviewer does not settle it

### Requirement: Escalated threads in Needs attention
Escalated threads SHALL reach Needs attention ([[needs-attention#17]]).

#### Scenario: An escalated thread
- **WHEN** a thread is escalated
- **THEN** it reaches Needs attention

### Requirement: Round of a draft
A draft SHALL get the same round.

#### Scenario: A draft
- **WHEN** a round runs on a draft
- **THEN** it follows the same steps

### Requirement: Update to the reviewed head
An update of a head equal to the reviewed revision SHALL need no call.

#### Scenario: A head already reviewed
- **WHEN** the head equals the reviewed revision
- **THEN** no submit call is needed

### Requirement: Head that moves during a round
Where the head moves during a round, the daemon SHALL record the revision the round
reviewed.

#### Scenario: A push during a round
- **WHEN** a push lands during a round
- **THEN** `reviewed_sha` is the reviewed revision

### Requirement: Result text of a round
The round SHALL end on one result in the turn text, in a literal shape:
`Reviewed <sha>: comment with <n> findings.`, with `0` for a round with no new
finding, then one line per finding, ending `unverified` where its reproduction
failed, settled thread, check, failed tool call and defect outside the diff.

#### Scenario: A quiet round
- **WHEN** a round posts nothing
- **THEN** the turn text is all the user reads of it

### Requirement: Round ends on the submit
The round SHALL end on `submit_review` alone.

```
The reviewer seat's `pr-reviewer` supplement
([[prompts-and-simplified-technical-english#21]]) states that a step call
another skill names — `complete_step` or `fail_step` in a picked `code-review` or
`documentation` — is the task seat's, and that this seat has none, since the seat
lists neither tool (see "Tools of the reviewer seat").
```

#### Scenario: A picked skill with a step call
- **WHEN** a picked skill names `complete_step`
- **THEN** the reviewer does not call it

### Requirement: No notification of a posted review
A review posted SHALL notify nobody by itself: the approval and the merge stay the
user's to give in their own time, and nothing in Needs attention says that a
request is ready to merge ([[needs-attention#15]]).

#### Scenario: A posted review
- **WHEN** a review is posted
- **THEN** nothing says that the request is ready to merge

### Requirement: No attention for a completed review
A pr-reviewer session's own completed review SHALL raise no notification, no
attention row and no badge increment of any kind.

#### Scenario: A completed review
- **WHEN** a review session ends its round and waits
- **THEN** no row, toast or badge is raised, and its `waiting_user` carries no
  reason that the board, the strip or the sessions filter reads

### Requirement: Result of a submitted review
A submitted review MAY carry `result` and `reviewed_sha`, and SHALL NOT be
required to. The result is `no_changes_required`, `findings`, or `incomplete`.

#### Scenario: A submit with a result
- **WHEN** a submit carries a result and the reviewed sha
- **THEN** the daemon stores them for that commit

### Requirement: Condition of a clean result
A clean result SHALL require a completed review without active findings.

#### Scenario: A clean result with a finding
- **WHEN** a finding stays active
- **THEN** the result cannot be `no_changes_required`

### Requirement: Check of the supplied commit
The daemon SHALL check the supplied commit against the reviewed checkout.

#### Scenario: Another commit
- **WHEN** the supplied commit is not the reviewed checkout
- **THEN** the daemon does not take the result for it

### Requirement: Legacy submissions
Legacy submissions SHALL establish no clean result.

#### Scenario: A submit with no result
- **WHEN** a submit has no result
- **THEN** no clean result is set

### Requirement: Result cleared by a new round
A new review or round SHALL clear the result.

#### Scenario: A new round
- **WHEN** a new round starts
- **THEN** the result is cleared

### Requirement: Result of the current commit only
The API SHALL expose a stored result only for the current commit.

#### Scenario: A new head
- **WHEN** the head moves past the commit of a result
- **THEN** the API does not show it

### Requirement: Session end is no result
Session termination SHALL establish no result.

#### Scenario: A session that ends
- **WHEN** a review session ends with no submit
- **THEN** there is no result

### Requirement: Forge approval apart from the result
Forge approval SHALL remain the forge's own decision, including retained approval
after a push.

#### Scenario: The table
- **WHEN** the Pull requests table shows a result for the newest commit
- **THEN** it is on the Ariadne row of the Approval cell, apart from the forge
  approval on the Forge row ([[pull-requests]])
