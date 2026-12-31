# Babysitting a request by hand Specification

## Purpose

An open request that no task opened gets a keeper session once the user asks
Ariadne to keep it: a session on a seat of its own, in a worktree on a branch of
its own, that commits a fix and pushes it as the briefing says.

In scope:

- which requests can be asked for
- the ask route
- the task it makes
- the seat
- the worktree and its branch
- the briefing
- the news
- the tools
- the attention this raises

Out of scope:

- the request a task opens and the agent of its `pr` column that keeps it
  (`workflows`)
- the reviewer seat and the review it posts (`reviewing-a-request`)
- the rows Ariadne keeps and the forge reads behind them (`pull-requests`)

## Requirements

### Requirement: Requests that can be asked for
Any open request that no task keeps SHALL be able to be asked for, regardless of
whether its author is the user, another person or a bot.

#### Scenario: A request of Ariadne's and of a bot
- **WHEN** the user asks for a request of their own, a Dependabot request or
  another person's request
- **THEN** a keeper starts, receives comments and failing-check news, and cleans
  up on the merge
- **AND** a request of Ariadne's maps to the `author` role, the others to
  `reviewer`

### Requirement: Task-kept request refused
A request a task already keeps (`origin_task_id`) SHALL be refused with 409, to
avoid competing keepers.

#### Scenario: An ask on a task-kept request
- **WHEN** the user asks to keep a request that a task keeps
- **THEN** the answer is 409, and no work starts

### Requirement: Push permissions of the head repository
Git push permissions SHALL still apply to the head repository.

#### Scenario: No push permission
- **WHEN** the user cannot push to the head repository
- **THEN** a push of the keeper is refused by git

### Requirement: Keeper seat
The session SHALL sit on the request alone, on a new seat, `keeper`. It is the
session of the one agent of a babysit operation's task (see "Babysit task of an
ask"), so it carries that task and agent and no goal, the same as a reviewer
session does (`reviewing-a-request`, "Session of a review task").

#### Scenario: A new keeper
- **WHEN** a keeper session starts
- **THEN** its seat is `keeper`, and it carries the task and agent and no goal

#### Scenario: The five seats
- **WHEN** the seats are read
- **THEN** they are the orchestrator, the agent, the reviewer, the keeper and the
  explainer, each with the word that the wire spells it with

### Requirement: Keeper from before operation tasks
A keeper from before operation tasks SHALL have no task: its `task_id` and
`task_agent_id` are NULL.

#### Scenario: An old keeper
- **WHEN** a keeper from before operation tasks is read
- **THEN** it has no task and no agent

### Requirement: Worktree and branch of a keeper
The worktree SHALL be `worktree_root/pr-<id>-keep`, on a local branch
`ariadne/keep-<id>`, cut from the request's head.

#### Scenario: A started keeper
- **WHEN** a keeper starts
- **THEN** its worktree is on `ariadne/keep-<id>`

### Requirement: Fetch of the head for a keeper
The head branch SHALL be fetched from the repository's remote (or the head
repository of a fork, as a reviewer's detached worktree is), and the branch is cut
at that fetched head, or at the commit the checkout already holds where it does.

#### Scenario: A request of a fork
- **WHEN** the request comes from a fork
- **THEN** the head is fetched from the head repository of the fork

### Requirement: Keeper branch never moved by a push
Unlike a reviewer's worktree, a later push SHALL never move it: the keeper commits
there, so only the keeper moves its own branch.

#### Scenario: A later push
- **WHEN** another push moves the head of the request
- **THEN** the keeper's worktree stays

### Requirement: Push target of a keeper
The push target SHALL be `<remote> HEAD:<head_branch>`: the keeper pushes its local
branch onto the request's own head branch, on the repository's remote.

#### Scenario: A request on the same repository
- **WHEN** a keeper keeps a request on the same repository
- **THEN** it pushes through the configured remote

#### Scenario: A request of a fork
- **WHEN** a keeper keeps a request of a fork
- **THEN** it is told to push to the fork's own repository

### Requirement: Quoted push command
The remote and the head branch SHALL each be quoted into one argument, since the
keeper runs this line in its own shell (`pull-requests`, "No shell over a branch
name").

```
git's own ref rules let a branch name hold `$`, `(`, `;`, `|`, `&` or a backtick,
none of which the quoting leaves the shell to read as its own.
```

#### Scenario: A branch with shell characters
- **WHEN** a shell reads the quoted remote and head branch back
- **THEN** each is the exact value, one argument, whatever it holds
- **AND** a branch with shell metacharacters stays one argument of the line a
  request is actually kept on

### Requirement: Content of the keeper briefing
The briefing SHALL name the request, the worktree, its local branch, the base, the
login and the push command.

#### Scenario: A keeper briefing
- **WHEN** the briefing of a keeper is built
- **THEN** it fills every placeholder that it names

### Requirement: Fenced values of the keeper briefing
The title, the URL and the base branch name SHALL be fenced, the same as a
reviewer's own (`pull-requests`, "Forge values fenced as data"); the worktree
path, the login and the local branch — Ariadne's own name, `ariadne/keep-<id>` —
are not.

#### Scenario: The fenced values
- **WHEN** the briefing has a title, a URL and a base branch name
- **THEN** each of them is fenced

### Requirement: No plain title treatment for a keeper
The task of a keeper session is the daemon's own and carries the request's
title, so the plain-text treatment of a task's title
(`prompts-and-simplified-technical-english`, "Plain task text") SHALL never
apply here: the title, the URL and the base branch name stay the forge's own,
fenced regardless.

#### Scenario: A title with instructions
- **WHEN** the request's title holds instructions
- **THEN** it reaches the keeper fenced as data

### Requirement: Head branch refused for a keeper
A keeper session SHALL refuse to start on a head branch git itself refuses as a
ref, the same refusal a reviewer session's own spawn makes (`pull-requests`,
"Head branch that git refuses").

#### Scenario: A refused branch
- **WHEN** git refuses the head branch as a ref
- **THEN** the keeper session does not start

### Requirement: Own recovery mark of a keeper
The keeper's recovery mark SHALL be separate from a reviewer mark on the same
request, and its recovery clears only that keeper mark, whether a new session
starts or its keeper reports again.

#### Scenario: A branch that turns valid
- **WHEN** the head branch turns valid again
- **THEN** the keeper recovers, and no stale keeper mark stays

#### Scenario: A keeper that reports again
- **WHEN** a keeper reports after it was given up on
- **THEN** it clears its own mark

#### Scenario: A reviewer mark beside it
- **WHEN** a keeper recovers on a row with a reviewer mark
- **THEN** the reviewer mark stays

### Requirement: Seat text of a keeper
The seat text SHALL say what the keeper owes: keep one open request the user asked
it to keep, work only in the worktree on its branch, commit a fix and push it as
the briefing says, and that Ariadne ends it on the merge or the close.

#### Scenario: The agreed seat text
- **WHEN** the seat text of the keeper is read
- **THEN** it is the agreed text, word for word

### Requirement: Closing line of the keeper briefing
The briefing SHALL end "Keep this request. End your turn."

#### Scenario: The end of a briefing
- **WHEN** the briefing is read
- **THEN** its last line is "Keep this request. End your turn."

### Requirement: Skills of a keeper session
The session SHALL load what its agent was staffed with: `pr-babysit` — the same
skill the `pr` column of a task stages — through the fixed `babysit` column
(`workflows`, "Column of a babysit operation"), and the skills the user picked
when asking, each one a task agent is staffed on.

#### Scenario: A keeper with picked skills
- **WHEN** a keeper starts
- **THEN** it has `pr-babysit` indexed and the picked skills

#### Scenario: The catalog
- **WHEN** the workflow catalog is read
- **THEN** it holds no pull request operation workflow, a babysit runs on its fixed
  `babysit` column, and no ordinary goal or repository default names `pr-babysit`

### Requirement: Skills of an old keeper
A keeper from before operation tasks SHALL load `pr-babysit` and the skills stored
on its request row.

#### Scenario: An old keeper
- **WHEN** an old keeper resumes
- **THEN** it loads `pr-babysit` and the stored skills

### Requirement: Comment and branch rules of a keeper
The keeper's comment batching, branch-update and review-scope rules SHALL be
those of "One batch for each wake" and "Branch update" in `workflows`.

#### Scenario: The skill of a keeper
- **WHEN** the keeper's skill is read
- **THEN** it fixes only what the request's own change breaks, and names no seat

### Requirement: The babysit ask route
`PUT /v1/repositories/{id}/pull-requests/{number}/ariadne-babysit` SHALL take
`{asked, model, effort, skills}`, the shape of `AskReviewRequest`
(`reviewing-a-request`).

#### Scenario: The ask and its answer
- **WHEN** an ask is sent
- **THEN** it takes those fields

### Requirement: Model of a babysit ask
`model` SHALL be required to ask and is checked against the catalog as any pin is;
a missing or unknown one answers 400.

#### Scenario: No model or an unknown one
- **WHEN** an ask has no model or an unknown one
- **THEN** the answer is 400, and no work starts

### Requirement: Rank of the babysit model
`model` MUST also have a rank the fixed `babysit` column allows (`workflows`,
"Ranks and gate of the operation columns"): an unranked model, or one of another
rank, answers 400 naming the band — the band of the open task's snapshot where
one is open, else of the fixed column.

#### Scenario: A model outside the band
- **WHEN** an ask names a model outside the `babysit` column's band
- **THEN** the answer is 400, and no task starts

### Requirement: Skills of a babysit ask
Each skill of a babysit ask SHALL be one a task agent is staffed on, else 400;
`pr-babysit` is loaded anyway and is not stored.

#### Scenario: A skill no task agent loads
- **WHEN** an ask names such a skill
- **THEN** the answer is 400, and no work starts

### Requirement: Work started by a babysit ask
Asking an open request SHALL start Ariadne's work on it, make the babysit task
(see "Babysit task of an ask"), and write `babysit_asked`, the pin `babysit_model`
and `babysit_effort`, and `babysit_skills`.

#### Scenario: An accepted ask
- **WHEN** an ask on an open request is accepted
- **THEN** the pin and the skills are written

### Requirement: Ask on a request that is not open
A request that is not open SHALL answer 409.

#### Scenario: A merged request
- **WHEN** an ask comes on a request that is not open
- **THEN** the answer is 409, and no work starts

### Requirement: Second babysit ask
Asking a second time SHALL move the pin and the skills onto the new ask.

#### Scenario: A second ask
- **WHEN** a request with a babysit ask gets a new one
- **THEN** the pin and the skills are the new ones

### Requirement: Stop of a babysit ask
`asked: false` SHALL clear the pin and the skills, cancel the babysit task and take
the keeper session down.

#### Scenario: A stop
- **WHEN** the user stops the asking
- **THEN** every ask field is cleared, and the keeper session ends

### Requirement: Babysit task of an ask
A babysit ask SHALL make one task of the babysit operation, with no goal, and a
stop or an end finishes it.

#### Scenario: A first ask
- **WHEN** the user asks to babysit a request
- **THEN** one task with no goal and no orchestrator is made

### Requirement: Lifecycle of the babysit task
The babysit task SHALL have the lifecycle that "Shared lifecycle of PR
operations" in `reviewing-a-request` states for every PR operation, applied to
the keeper.

#### Scenario: A merge
- **WHEN** a babysat request merges
- **THEN** its task is finished

### Requirement: Column and agent of a babysit task
The task SHALL belong to no goal, run on the fixed `babysit` column, snapshotted
as a goal-less task's columns are, with `pr-babysit` as its workflow name, and be
`in_progress` on it at once, with one agent: the pin of the ask and the column's
skills with the picked ones.

#### Scenario: A new babysit task
- **WHEN** the task is made
- **THEN** it is in the `babysit` column with one agent, whose session is the
  keeper

#### Scenario: A changed column definition
- **GIVEN** a babysit task
- **WHEN** the definition of the column changes
- **THEN** the task keeps the column that it took

### Requirement: Session of a babysit task
The request's own pass SHALL start, resume and watch the keeper session (see "One
live keeper per asked row"), and the session carries the task and the agent, so
the board, the task panel, the session panel, its history and its usage read it as
any goal-less task's.

#### Scenario: The board
- **WHEN** the board shows a babysit task
- **THEN** it reads the session as that of any goal-less task

### Requirement: Keeper behavior unchanged by the task
Nothing about the keeper's worktree, branch, push target, permissions or news
SHALL change.

#### Scenario: A keeper with a task
- **WHEN** a keeper runs under a babysit task
- **THEN** it has the same worktree, branch, push target, permissions and news

### Requirement: Repeated babysit ask keeps the task
A repeated ask SHALL keep the open task and its agent and move the pin and skills
onto the agent; the keeper restarts on the new pin as "Resume of a lost keeper"
says, on the same session row where it can.

#### Scenario: A repeated ask
- **WHEN** an ask is repeated
- **THEN** the task and the agent stay, with the new pin

### Requirement: End of a babysit task
A merge SHALL finish the task; a close fails it; a stop, a task whose ask is gone,
or an integration turned off cancels it. The next ask after a stop makes a new
task.

#### Scenario: A close
- **WHEN** a babysat request closes
- **THEN** its task fails

#### Scenario: A stop and a new ask
- **WHEN** a babysit is stopped and asked again
- **THEN** the old task is cancelled, and a new one is made

### Requirement: Keeper of an old session not adopted
A session SHALL belong to the task it started under: a keeper from before
operation tasks is not adopted and runs on as it did, with no task, until the user
asks again, and that ask makes the task and puts a new session under it on the same
worktree and branch, so nothing unpushed is lost.

#### Scenario: An old keeper and a new ask
- **WHEN** an old keeper runs and the user asks again
- **THEN** a new session under a new task takes the same worktree

### Requirement: Babysit and review as separate tasks
The task of one operation SHALL never block the other: a babysit and a review of
the same request are two tasks, and stopping one leaves the other. A request a task
keeps is refused (see "Task-kept request refused").

#### Scenario: A babysit and a review
- **WHEN** both are asked for one request
- **THEN** they are two tasks, and stopping one leaves the other

#### Scenario: A Dependabot request with both
- **WHEN** the user stops the review or the babysit
- **THEN** the other goes on, and stopping both removes the request row

### Requirement: One open babysit task per request
At most one babysit task SHALL be open per request; a repeat reuses it.

#### Scenario: A repeat
- **WHEN** a babysit is asked again while its task is open
- **THEN** the open task is used

### Requirement: Lock of a request for a babysit
The start, the stop and the part of a scheduler pass that acts on the task SHALL
hold the one lock of the request (`reviewing-a-request`, "One lock per
request"), so two asks at once make one task, and the task and the ask always
stand together.

#### Scenario: Two asks at once
- **WHEN** two babysit asks run at once
- **THEN** one task is made

### Requirement: Task and ask after a restart
The task and the ask SHALL stand together across a daemon restart too: the task
names the request by value, and the pass finds it again.

#### Scenario: A restart
- **WHEN** the daemon restarts with an asked babysit
- **THEN** the pass finds the task by the request it names

### Requirement: Cancel of a babysit task
Cancelling the task (`POST /v1/tasks/{id}/cancel`) SHALL be a stop
(`reviewing-a-request`, "Cancel of a review task").

#### Scenario: A cancelled task
- **WHEN** the user cancels the babysit task
- **THEN** the babysit stops and stays stopped

### Requirement: Babysit command of the CLI
`ariadne pr babysit <repo> <number> --model AGENT:MODEL [--effort E] [--skill
S]... [--attach]` and `ariadne pr babysit <repo> <number> --stop` SHALL call the
ask route from the CLI, mirroring `pr review` (`command-line-interface`).

#### Scenario: An ask and a stop
- **WHEN** `pr babysit` runs with a pin, and later with `--stop`
- **THEN** it sends the ask body with its pin, then the stop body alone

#### Scenario: A listed babysit
- **WHEN** `pr ls` lists a request with a babysit and a review
- **THEN** its `ariadne` column names both, and a task's own keeping wins over both

#### Scenario: An inspected request
- **WHEN** `pr inspect` reads an asked request
- **THEN** it prints the ask

### Requirement: Model flag of pr babysit
The ask form of `pr babysit`, with no `--stop`, SHALL require `--model`, and a
usage error names the flag when it is missing.

#### Scenario: No model and no stop
- **WHEN** `pr babysit` has no `--model`, no `--stop` and no `--again`
- **THEN** it is refused, naming `--model`

#### Scenario: Stop with an asking flag
- **WHEN** `--stop` comes with an asking flag
- **THEN** the command is refused

#### Scenario: A bare default model
- **WHEN** `pr babysit` has `--model default` and no `--stop`
- **THEN** the command is refused

### Requirement: Attach flag of pr babysit
`--attach` SHALL wait for the keeper session this starts and open its console.

#### Scenario: An attach
- **WHEN** `pr babysit` runs with `--attach`
- **THEN** the console opens when the keeper starts

### Requirement: One live keeper per asked row
A row with `babysit_asked` SHALL want one live keeper session while the request is
open: started or resumed on the pin asked directly on its own row, in the worktree
of "Worktree and branch of a keeper".

#### Scenario: A comment of another login
- **WHEN** a keeper is live and another login comments
- **THEN** the comment reaches it once

### Requirement: Resume of a lost keeper
A session that went away on its own SHALL be resumed on its own row and
conversation, unless the pin moved since it started, the same as a reviewer
session is (`reviewing-a-request`, "Resume of a lost review session").

#### Scenario: A lost keeper
- **WHEN** a keeper went away and the pin did not move
- **THEN** it is resumed on its conversation

### Requirement: News of a keeper
The keeper SHALL receive the same immediate comment and new-head news as a task
agent (`pull-requests`, "Comments reach the agent at once").

#### Scenario: A new head
- **WHEN** another person pushes a new head
- **THEN** the keeper is told at once

#### Scenario: A push of the keeper and an external push
- **WHEN** the keeper pushes or another person pushes
- **THEN** the reviewer's head delivery is independent

### Requirement: Head mark of a keeper
The keeper's head mark SHALL be independent of the reviewer mark.

#### Scenario: Both seats
- **WHEN** a review and a babysit run on one request
- **THEN** each seat keeps its own head mark

### Requirement: End of babysitting
Babysitting SHALL end on an explicit stop, merge or close: the babysit task ends
(see "Babysit task of an ask"), the keeper session is killed, and its worktree and
its local branch are removed.

#### Scenario: A merge
- **WHEN** a babysat request merges
- **THEN** its session ends, and its worktree and its branch are gone

### Requirement: Request let go after babysitting
At the end of babysitting, Ariadne SHALL stop working on the request, unless a
review is still asked of it.

#### Scenario: No review asked
- **WHEN** babysitting ends and no review is asked
- **THEN** the row is gone

### Requirement: New keeper on a later ask
Asking again on a later open request SHALL start a fresh keeper session.

#### Scenario: A new ask
- **WHEN** the user asks again after babysitting ended
- **THEN** a fresh keeper session starts

### Requirement: Ask during a stop of work
An ask that lands while a pass is stopping work on a request nobody asked
anything of SHALL NOT be lost: the row goes only as the pass read it
(`pull-requests`, "Row deleted only as the pass read it"), so the ask stays and
the pass it wakes starts the keeper session.

#### Scenario: An ask during the removal
- **WHEN** an ask lands during the removal of a row
- **THEN** the row stays, and a keeper starts

### Requirement: Tools of the keeper seat
The keeper seat SHALL list `get_pull_request`, `get_diff`, `list_comments`,
`get_comment`, `reply_comment`, `escalate_comment`, the same six request tools the
agent of a task's `pr` column has, and no task tool and no message tool.

#### Scenario: The tools of the keeper seat
- **WHEN** the tools of the keeper seat are listed
- **THEN** it has the six request tools and no task or message tool

### Requirement: User reaches the keeper through the console
The user SHALL reach the keeper session through its console, as a reviewer's.

#### Scenario: A running keeper
- **WHEN** the user opens the console of a keeper
- **THEN** the user reaches the session

### Requirement: No thread resolution or review by a keeper
No tool of the keeper SHALL resolve a thread and none submits a review: those
stay the reviewer seat's alone (`reviewing-a-request`).

#### Scenario: A keeper's tools
- **WHEN** the tools of the keeper seat are listed
- **THEN** none resolves a thread or submits a review

### Requirement: Escalation by a keeper
`escalate_comment` SHALL hand a disputed thread to the user (`pull-requests`,
"When the keeping agent escalates"): the escalate route accepts the keeper of
this row (the `keeper` seat) and posts nothing on the forge.

#### Scenario: An escalation
- **WHEN** the keeper escalates a thread of the row it keeps
- **THEN** it is accepted, and nothing is posted on the forge

### Requirement: Attention item of a keeper's escalation
The `pull_request` producer SHALL raise one item for the escalated thread until
a human settles it (`needs-attention`, "Item for an escalated thread").

#### Scenario: A thread's item
- **WHEN** the keeper escalates a thread
- **THEN** the thread's item appears until the forge settles it

### Requirement: Inline replies of a keeper
`reply_comment` from the keeper SHALL follow the keeping agent's own rule
(`pull-requests`, "Inline replies of the column agent"): it answers an inline
review comment, the thread of the defect, and a comment of the other side in the
conversation, once.

#### Scenario: A keeper reply
- **WHEN** the keeper replies to a comment of the other side
- **THEN** the reply is posted once

### Requirement: Comments a keeper does not answer
The keeper SHALL NOT answer a comment of its own side, nor one its own side
already answered in the conversation.

#### Scenario: Its own comment
- **WHEN** the keeper replies to a comment of its own side
- **THEN** it is refused

### Requirement: Keeper seat accepted for replies
The daemon SHALL accept the keeper seat for this the same way it accepts a task's
column agent: a request a task keeps is refused the ask (see "Task-kept request
refused"), so no row ever carries both, and the seat alone tells the two apart.

#### Scenario: A keeper reply
- **WHEN** the daemon gets a reply from the keeper seat
- **THEN** it accepts it as from a task's column agent

### Requirement: No readiness report of a keeper
No keeper SHALL report readiness. The daemon decides from forge evidence
(`pull-requests`, "Draft marked ready from evidence").

#### Scenario: A ready request
- **WHEN** a hand-kept request is ready
- **THEN** the keeper reports nothing, and the daemon reads the evidence

### Requirement: No attention item for a ready hand-kept request
A hand-kept request that is ready to merge SHALL raise no attention item, as a
task-kept one raises none (`needs-attention`, "Request that is ready to merge").

#### Scenario: A ready request
- **WHEN** a hand-kept request is ready to merge
- **THEN** no attention item is raised

### Requirement: Babysit actions in the panel menu
The Pull requests panel SHALL offer Start babysit and Stop babysit in its
three-dot menu, More pull request actions (`desktop-app`, "Babysit actions of
the request menu"), on any open request that no task keeps.

#### Scenario: Open requests
- **WHEN** the panel shows an open request that no task keeps, of the user or
  asking for their review
- **THEN** the menu offers Start babysit

#### Scenario: A task-kept request
- **WHEN** a task keeps the request
- **THEN** the panel offers no Start babysit

### Requirement: Babysit dialog of the panel
The dialog SHALL ask the model, the effort and the skills beside `pr-babysit`,
which is always loaded and cannot be turned off.

#### Scenario: A start
- **WHEN** the user starts babysitting a Dependabot request with no review
  assignment
- **THEN** the keeper runs on the picked model and skills

### Requirement: Keeper console after a start
Starting SHALL close the dialog and, once the daemon has the keeper session up,
open its console in the panel, the same way starting a review does
(`reviewing-a-request`).

#### Scenario: A started babysit
- **WHEN** the daemon has the keeper session up
- **THEN** its console opens in the panel, and a stop ends it

### Requirement: Babysitting pill of the panel
An "Ariadne babysitting" pill SHALL mark the panel header while a babysit is asked,
beside "Ariadne reviewing".

#### Scenario: An asked babysit
- **WHEN** a babysit is asked
- **THEN** the header has the pill

### Requirement: Babysit link of the table row
The table row SHALL link the keeper session with its Babysit link instead
(`pull-requests`).

#### Scenario: A babysat request
- **WHEN** Ariadne babysits a request by hand
- **THEN** its row links the keeper session

### Requirement: Babysit task in the panel
The panel SHALL link the babysit's task as **Babysit task**.

#### Scenario: A babysat request
- **WHEN** the panel shows a babysat request
- **THEN** it links **Babysit task**

### Requirement: Keeper session in the Sessions tab
The panel's Sessions tab SHALL list the keeper session beside a review's, since
both carry the request's id.

#### Scenario: Both sessions
- **WHEN** a request has a review and a keeper session
- **THEN** the Sessions tab lists both

### Requirement: Batch, reply and dispute rules of a keeper
The keeper SHALL follow the batch, reply and dispute rules of "One batch for
each wake" and "Replies after a batch" in `workflows`.

#### Scenario: The keeper's supplement
- **WHEN** the keeper seat's `pr-babysit` supplement is read
- **THEN** it names the push command of the briefing and the end of turn on a
  merge or a close, names no task tool, and the session rules name the user as
  the requester (`prompts-and-simplified-technical-english`, "Babysit supplement
  of the keeper seat")

### Requirement: No draft mark by a keeper
The keeper SHALL mark no draft.

#### Scenario: A draft
- **WHEN** the keeper works on a draft request
- **THEN** it does not mark it ready

### Requirement: No status comment of a keeper
The keeper SHALL post no status comment.

#### Scenario: A round of the keeper
- **WHEN** the keeper finishes a turn
- **THEN** no status comment is posted

### Requirement: Threads a keeper leaves open
The keeper SHALL leave every thread open.

#### Scenario: An answered thread
- **WHEN** the keeper answers a thread
- **THEN** the thread stays open

### Requirement: Failures the request did not cause
The keeper SHALL ask the user once about failures the request did not cause and
fix none.

#### Scenario: A failure of the base
- **WHEN** a check fails for a reason the request did not cause
- **THEN** the keeper asks the user once and fixes nothing

### Requirement: End of the keeper's turn
The keeper SHALL end its turn on a merge or close.

#### Scenario: A merge
- **WHEN** the request merges
- **THEN** the keeper ends its turn

### Requirement: Draft promotion of a hand-kept request
The daemon SHALL promote drafts kept by hand under "Draft marked ready from
evidence" in `pull-requests`. No seat has a draft-mark tool.

#### Scenario: A hand-kept draft
- **WHEN** a hand-kept draft is ready
- **THEN** the daemon marks it ready

#### Scenario: One mark per head
- **WHEN** the daemon reads its own checked draft again
- **THEN** it promotes it once per head

### Requirement: Keeper turn route
`POST /v1/repositories/{id}/pull-requests/{number}/keeper-turn` SHALL accept an
empty body and return 202.

#### Scenario: A keeper turn of a task-kept request
- **WHEN** a keeper turn is posted for a request a task keeps
- **THEN** the answer is 202

### Requirement: Wake of a keeper turn
A keeper turn SHALL wake a task's keeper or a keeper by hand with untold news
immediately. With no news, it asks the keeper to read the request again.

#### Scenario: No news
- **WHEN** a keeper turn finds no news
- **THEN** the keeper is asked to read the request again

### Requirement: Keeper turn with no keeper
A keeper turn with no keeper SHALL return 409.

#### Scenario: An unkept request
- **WHEN** a keeper turn is posted for a request that no one keeps
- **THEN** the answer is 409

### Requirement: Again flag of pr babysit
`pr babysit <repo> <number> --again` SHALL call the keeper turn route, including on
task-kept requests.

#### Scenario: A keeper turn from the CLI
- **WHEN** `pr babysit` runs with `--again`
- **THEN** it sends an empty keeper-turn request

### Requirement: Conflicts of the again flag of pr babysit
`--again` SHALL conflict with `--model`, `--effort`, `--skill`, `--attach` and
`--stop`.

#### Scenario: A conflicting flag
- **WHEN** `--again` comes with a start or stop flag
- **THEN** the command is refused

### Requirement: Babysit actions by request state
The menu of the panel SHALL hold the babysit actions of an open request
(`desktop-app`, "Babysit actions of the request menu"): **Start babysit** when
no keeper runs, **Stop babysit** with **New babysit turn** while a babysitter
runs, and only **New babysit turn** on a task-kept request.

#### Scenario: A task-kept request
- **WHEN** the menu of a task-kept request is open
- **THEN** it has only **New babysit turn**

### Requirement: New babysit turn action
**New babysit turn** SHALL call the keeper-turn route.

#### Scenario: A refused turn
- **WHEN** the user asks for a new turn on a task-kept request and the daemon
  refuses
- **THEN** the panel sends the turn and shows the refusal
