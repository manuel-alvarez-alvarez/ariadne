# Explanations Specification

## Purpose

An explanation is a guided walkthrough of one change. A fresh agent session reads
the change and submits the steps. The daemon checks, stores and reports them.

In scope:

- the life of an explanation
- the model it runs on
- the kept ones
- the `explainer` seat and its skill
- the shapes
- the routes
- the event
- the check of the anchors

Out of scope:

- how a client shows an explanation (`desktop-app`, "One control for the
  explanation")
- the tree and file routes (`http-api-event-stream-and-usage`)
- forge comments

Known gaps:

- The source does not read an explanation again after a lost stream that does
  not resume (`daemon-link`, "No resume"). A client shows the end of that
  explanation at its next read.
- The daemon does not end an explainer that hangs inside its turn. The user can
  kill the session.

## Requirements

### Requirement: No forge comment from an explanation
An explanation SHALL never write a forge comment.

#### Scenario: A finished explanation
- **WHEN** an explanation ends
- **THEN** it wrote no comment on the forge

### Requirement: Subject of an explanation
An explanation SHALL be of a task's change or of a pull request's change.

#### Scenario: Two subjects
- **WHEN** an explanation is read
- **THEN** its subject is a task or a pull request

### Requirement: Start of a task explanation
`POST /v1/tasks/{id}/explanations` SHALL start an explanation of a task.

#### Scenario: A task
- **WHEN** the route is posted
- **THEN** an explanation of the task starts

### Requirement: Start of a request explanation
`POST /v1/pull-requests/{id}/explanations` SHALL start an explanation of a pull
request.

#### Scenario: A request
- **WHEN** the route is posted
- **THEN** an explanation of the request starts

### Requirement: Answer of a start
Each start SHALL answer `202` with the `ExplanationDto`, in status `running` and
with its `session_id`, except on a kept key (see "Start on a kept key").

#### Scenario: A new start
- **WHEN** a start is accepted
- **THEN** it answers `202` with a running explanation and its session

### Requirement: One running explanation for a subject
One explanation SHALL run for a subject at a time. A start while one runs
answers `409`, on a kept key too.

#### Scenario: A second start
- **GIVEN** a running explanation of a task
- **WHEN** the user starts another
- **THEN** it answers `409`

### Requirement: Turns of two starts
Two starts of one subject SHALL take turns, from the read of what is kept to the
row of the new session.

#### Scenario: Overlapping starts
- **GIVEN** a start that is under way
- **WHEN** a second start of the subject arrives
- **THEN** it waits for the first

### Requirement: Answer of an overlapping start
The second of two overlapping starts of one subject SHALL read what the first
one left. It answers `409` where an explanation runs, and `200` where its key
holds a `done` one.

#### Scenario: A running first
- **WHEN** the first start leaves a running explanation
- **THEN** the second answers `409`

### Requirement: No worktree of an overlapping start
Where the second of two overlapping starts of one subject answers `409` or
`200`, it SHALL cut no worktree.

#### Scenario: A refused second
- **WHEN** the second start answers `409`
- **THEN** no worktree is cut

### Requirement: No session of an overlapping start
Where the second of two overlapping starts of one subject answers `409` or
`200`, it SHALL start no session.

#### Scenario: A refused second
- **WHEN** the second start answers `409`
- **THEN** no session starts

### Requirement: Overlapping start after another outcome
Where no explanation runs and its key holds no `done` one, such as after a first
start that failed, the second of two overlapping starts SHALL go on as a start
of its own.

#### Scenario: A failed first
- **WHEN** the first start fails
- **THEN** the second goes on as its own start

### Requirement: Stored ended explanation
An explanation that ended SHALL stay stored.

#### Scenario: An ended one
- **WHEN** an explanation ends
- **THEN** it stays stored

### Requirement: Start by the user only
Only the user SHALL start an explanation. A call from a session answers `403`.

#### Scenario: A session call
- **WHEN** a session posts a start
- **THEN** it answers `403`

### Requirement: Session start of a far task
For a task on another host, the source SHALL refuse a session's start call
before it sends it.

#### Scenario: A far task
- **GIVEN** a task on another host
- **WHEN** a session posts a start on the source
- **THEN** the source refuses it and sends nothing

### Requirement: Worktree of a task explainer
The explainer of a task SHALL run in the task's worktree, where that one is on
disk.

#### Scenario: A worktree on disk
- **GIVEN** a task with a worktree
- **WHEN** its explanation starts
- **THEN** the explainer runs in it

### Requirement: Cut worktree of a task
Where the task's worktree is absent, the daemon SHALL cut a detached worktree at
the pinned head, under `worktree_root`.

#### Scenario: A landed task
- **GIVEN** a landed task with no worktree
- **WHEN** its explanation starts
- **THEN** a detached worktree is cut at its head

### Requirement: Explainer in the cut worktree
Where the daemon cuts a worktree, the explainer SHALL run in it.

#### Scenario: A cut
- **WHEN** the explainer starts
- **THEN** it runs in the cut

### Requirement: Cut worktree in the briefing
The briefing of an explainer in a cut worktree SHALL name it.

#### Scenario: A cut
- **WHEN** the explainer is briefed
- **THEN** the briefing names the path

### Requirement: Cut worktree not recorded on the task
The task row SHALL never record the cut worktree.

#### Scenario: A cut
- **WHEN** a worktree is cut for a task
- **THEN** the task keeps no worktree

### Requirement: Failed cut
A start that cannot cut the worktree SHALL answer `409` with the reason.

#### Scenario: A cut that fails
- **WHEN** the cut fails
- **THEN** it answers `409` with the reason

### Requirement: No worktree after a failed cut
A start that cannot cut the worktree SHALL leave no worktree.

#### Scenario: A cut that fails
- **WHEN** the cut fails
- **THEN** no worktree is left

### Requirement: Task with no change
A start for a task with no branch and no merge commit SHALL answer `409`
(`http-api-event-stream-and-usage`).

#### Scenario: No change
- **WHEN** the task has no change
- **THEN** nothing starts and it answers `409`

### Requirement: Task with no known range
A start for a review or babysit task whose range is not known
(`reviewing-a-request`, "Range error") SHALL answer `409` with the reason.

#### Scenario: A review task
- **GIVEN** a review task whose range is not known
- **WHEN** its explanation starts
- **THEN** it answers the range error

#### Scenario: A known range
- **GIVEN** a review task with a known range
- **WHEN** its explanation starts
- **THEN** it reads the change of its request

### Requirement: Worktree of a request explainer
The explainer of a request SHALL run in the request's `pr-<id>` worktree
(`reviewing-a-request`).

#### Scenario: A request under review
- **GIVEN** a request with a `pr-<id>` worktree
- **WHEN** its explanation starts
- **THEN** the explainer runs there on the picked model

### Requirement: Task worktree for a request explainer
Where the `pr-<id>` worktree is absent, the explainer of a request SHALL run in
the worktree of the task that opened the request.

#### Scenario: A request of a task
- **GIVEN** a request of a task with no `pr-<id>` worktree
- **WHEN** its explanation starts
- **THEN** it runs in the task's worktree

### Requirement: Directory with no checkout
A directory that is no Git checkout any more SHALL count as absent.

#### Scenario: A lost checkout
- **GIVEN** neither the `pr-<id>` worktree of a request nor the worktree of its
  task is a Git checkout
- **WHEN** its explanation starts
- **THEN** a new worktree is cut

### Requirement: Cut worktree of a request
With neither the `pr-<id>` worktree nor the worktree of the task that opened the
request on disk, the daemon SHALL fetch the head and the base of the request. It
then cuts a detached worktree at that head, as it does for a task.

#### Scenario: No worktree
- **GIVEN** a request of a task with no worktree, or whose review stopped
- **WHEN** its explanation starts
- **THEN** it is explained in a worktree cut at its head

### Requirement: Failed fetch, range or cut of a request
A start that cannot fetch the head, tell the range (`reviewing-a-request`,
"Range error"), or cut the worktree, SHALL answer `409` with the reason.

#### Scenario: A base that cannot be had
- **WHEN** the base cannot be fetched, or there is no common commit
- **THEN** the request is not explained

#### Scenario: A worktree that cannot be cut
- **WHEN** the cut fails
- **THEN** the answer says why

### Requirement: No worktree after a failed request start
A request start that cannot fetch the head, tell the range, or cut the worktree
SHALL leave no worktree.

#### Scenario: Any failed start
- **WHEN** a start fails
- **THEN** no cut worktree is left

### Requirement: Pick of the model and the effort
The user SHALL pick the model and, optionally, the effort.

#### Scenario: A pick
- **WHEN** the user starts with a model and effort
- **THEN** the explainer runs on them

#### Scenario: An empty first column
- **GIVEN** a task with nobody on its first column
- **WHEN** the user starts it with a model
- **THEN** it is explained

### Requirement: Required model of a start
`model` SHALL be required, as `<agent>:<model>`.

#### Scenario: A model
- **WHEN** a start names `<agent>:<model>`
- **THEN** it is taken

### Requirement: Optional effort of a start
The user MAY send no `effort`. An absent effort, `null` and `default` SHALL be
the agent's own.

#### Scenario: No effort
- **WHEN** a start names no effort
- **THEN** the agent's own effort is used

### Requirement: Refused picks
A start with no model SHALL be refused, and so is one that this host cannot run:
an agent that is unknown or not installed, or an effort that the model does not
have.

#### Scenario: Each refusal
- **WHEN** a start misses the model or names what the host cannot run
- **THEN** it is refused

### Requirement: Reason of a refused pick
The answer of a refused pick SHALL have the reason.

#### Scenario: A refusal
- **WHEN** a pick is refused
- **THEN** the answer says why

### Requirement: Status of a refused pick
The answer of a refused pick SHALL be `422` for a body with no `model`, and
`400` for every other refusal.

#### Scenario: No model
- **WHEN** the body has no `model`
- **THEN** it answers `422`

#### Scenario: An unknown agent
- **WHEN** the agent is unknown
- **THEN** it answers `400`

### Requirement: Model that the catalog does not list
The daemon SHALL hand an installed agent a model that its catalog does not list,
as for any other pin (`models-effort-and-pins`).

#### Scenario: An unlisted model
- **WHEN** a start names it for an installed agent
- **THEN** the agent gets it

### Requirement: Wait for the pick
The agent has the last word. A start SHALL wait until the agent took the model
and the effort.

#### Scenario: A taken pick
- **WHEN** the agent takes the pick
- **THEN** the start answers

### Requirement: Pick that the agent does not take
Where the agent refuses the model or the effort, or settles on another value,
the start SHALL answer `400` with the reason.

#### Scenario: Another value
- **WHEN** the agent settles on another model
- **THEN** the start answers `400` and says why

### Requirement: No turn after a refused pick
After a pick that the agent does not take, the explainer SHALL get no turn.

#### Scenario: A refused pick
- **WHEN** the agent refuses it
- **THEN** the explainer is given no turn

### Requirement: Failed explanation of a refused pick
After a pick that the agent does not take, its explanation SHALL be `failed`
with that reason.

#### Scenario: A refused pick
- **WHEN** the agent refuses it
- **THEN** the explanation is `failed` with the reason

### Requirement: Cut worktree of a refused pick
After a pick that the agent does not take, a worktree cut for the explanation
SHALL be removed.

#### Scenario: A cut
- **GIVEN** a cut worktree
- **WHEN** the agent refuses the pick
- **THEN** the worktree goes

### Requirement: No fallback model
For an explainer, the daemon SHALL NOT fall back to the agent's own model
(`acp-runtime`, "Explainer pin that does not land"). So a kept explanation
always ran on the pick of its key.

#### Scenario: A kept one
- **WHEN** a kept explanation is read
- **THEN** its model is the one of its key

### Requirement: Model of an AI gateway
For a model of an AI gateway, the daemon sees no refusal or other value from an
agent, so the gateway SHALL list the model (`ai-gateways`).

#### Scenario: A gateway model
- **WHEN** a start names a gateway model
- **THEN** the gateway must list it

### Requirement: Meaning of the 202 answer
A `202` SHALL say that the agent took the pick (see "Agent that does not start"
for one that does not answer).

#### Scenario: An accepted start
- **WHEN** a start answers `202`
- **THEN** the agent has taken the pick

### Requirement: No pin of a task or a review
For an explanation, the daemon SHALL read no pin of a task or of a review.

#### Scenario: A pinned task
- **GIVEN** a task whose column has a pinned model
- **WHEN** the user starts with another model
- **THEN** the explainer runs on the user's pick

### Requirement: Pinned commits of a start
The start SHALL pin two commits: the head, and the merge base of the base and
the head.

#### Scenario: A start
- **WHEN** an explanation starts
- **THEN** its head and merge base are pinned

### Requirement: Change of a task
The change of a task SHALL be the change that "Range of an unmerged task" in
`http-api-event-stream-and-usage` gives.

#### Scenario: A task
- **WHEN** a task is explained
- **THEN** it is the change of that rule

### Requirement: Change of a request
The change of a request SHALL be from its base to the `HEAD` of the worktree, or
to its own head for a cut (see "Cut worktree of a request").

#### Scenario: A request in a worktree
- **WHEN** a request is explained in a worktree
- **THEN** the change ends at the worktree's `HEAD`

### Requirement: Base of a request
The base of a request SHALL be the one of its diff read, with the shared fetch
(`pull-requests`, "One shared fetch of the base").

#### Scenario: A recent fetch
- **WHEN** a request is started soon after a read
- **THEN** they share one fetch of the base

#### Scenario: A merged request
- **WHEN** a merged request is explained
- **THEN** it is explained against what its merge landed on

### Requirement: Pinned commits that do not move
A later commit SHALL move neither pinned commit.

#### Scenario: A new commit
- **GIVEN** a running explanation
- **WHEN** a commit is made
- **THEN** neither the diff nor the anchor check moves

### Requirement: Agent that does not start
A start whose agent does not start SHALL answer `409`.

#### Scenario: An agent that dies
- **WHEN** the agent dies before it is ready
- **THEN** the start answers `409` and says why

### Requirement: Failed explanation of an agent that does not start
The explanation of an agent that does not start SHALL be `failed`, with the
reason.

#### Scenario: No start
- **WHEN** the agent does not start
- **THEN** the explanation is `failed` with the reason

### Requirement: Agent that does not confirm the pick
A start whose agent does not confirm the pick SHALL answer `409`, and its
explanation SHALL be `failed` with the reason: the agent ends before it is
ready, asks the user to sign in, or needs more than 60 seconds.

#### Scenario: No confirmation
- **WHEN** the pick is not confirmed
- **THEN** the start answers `409` and the explanation is `failed`

### Requirement: End of an unconfirmed agent
The daemon SHALL end an agent that does not confirm the pick.

#### Scenario: A slow agent
- **WHEN** the agent needs more than 60 seconds
- **THEN** it is ended

### Requirement: Cut worktree of an unconfirmed agent
The daemon SHALL remove a worktree cut for an agent that does not confirm the
pick.

#### Scenario: A slow agent
- **GIVEN** a cut worktree
- **WHEN** the agent does not confirm
- **THEN** the cut worktree is removed

### Requirement: Start after the client closes
A client that closes its request SHALL stop neither the start nor its failure
handling: the start runs to its end.

#### Scenario: A closed client
- **GIVEN** a start whose agent is not ready
- **WHEN** the client hangs up
- **THEN** the daemon still ends the agent

### Requirement: Wait of the source for a far start
For a task on another host, the source SHALL wait for the start answer 30
seconds longer than the host does.

#### Scenario: A late start
- **GIVEN** a far task whose start is late
- **WHEN** the source waits
- **THEN** it outlasts an ordinary call to the host

### Requirement: New explainer session
The session of an explanation SHALL be new and have seat `explainer`. It has no
earlier conversation.

#### Scenario: A start
- **WHEN** an explanation starts
- **THEN** its session is new, with seat `explainer`

### Requirement: Subject named by the session
The explainer session SHALL name its task or its request.

#### Scenario: A task
- **WHEN** a task is explained
- **THEN** the session names the task

### Requirement: No column agent
The explainer SHALL be no agent of a column, a review or a babysit.

#### Scenario: A task with agents
- **WHEN** its explainer runs
- **THEN** it is none of them

### Requirement: Explainer skill only
The daemon SHALL load the skill `explainer` onto the explainer, and no other.

#### Scenario: A start
- **WHEN** an explainer starts
- **THEN** it has the skill `explainer` alone

### Requirement: Edit of the explainer skill
An edit of the `explainer` skill SHALL reach the next start.

#### Scenario: An edit
- **GIVEN** an edited skill
- **WHEN** the next explainer starts
- **THEN** it has the edit

### Requirement: Reset of the explainer skill
A reset of the `explainer` skill SHALL restore the shipped text
(`skills-and-staffed-agents`, "Reset of a shipped document", "Reset of a shipped
skill").

#### Scenario: A reset
- **WHEN** the skill is reset
- **THEN** the shipped text is back

### Requirement: Content of the explainer skill
The skill SHALL say how to read and explain a change.

#### Scenario: The skill
- **WHEN** the explainer reads its skill
- **THEN** it says how to read and explain

### Requirement: Text of the explainer seat
The seat text SHALL say only that the session explains the change the user
picked, and when it ends.

#### Scenario: The seat text
- **WHEN** the seat text is read
- **THEN** it says these two things word for word as agreed

### Requirement: Supplement of the explainer seat
The supplement of the seat SHALL name `get_diff` and `submit_explanation`
(`prompts-and-simplified-technical-english`, "Calls of an explainer").

#### Scenario: The supplement
- **GIVEN** the `explainer` skill and seat
- **WHEN** the supplement is picked
- **THEN** it names both tools

### Requirement: No question from the explainer
The explainer SHALL ask the user nothing.

#### Scenario: The supplement
- **WHEN** the explainer is briefed
- **THEN** it is told to ask nothing

### Requirement: One briefing as the first turn
The first turn of the explainer SHALL be its one briefing.

#### Scenario: A start
- **WHEN** the explainer starts
- **THEN** its first turn is the briefing

### Requirement: Content of the briefing
The briefing SHALL name the change, the worktree and the two commits.

#### Scenario: A briefing
- **WHEN** the briefing is filled
- **THEN** it names each, with every placeholder filled

### Requirement: Instruction of the briefing
The briefing SHALL say: explain this change, then end the turn. The skill says
the rest.

#### Scenario: A briefing
- **WHEN** the explainer reads it
- **THEN** it is told to explain and then end

### Requirement: Fenced fields of a request
In the explainer briefing, the title, URL and body of a request SHALL be fenced
(`prompts-and-simplified-technical-english`, "Values that are fenced").

#### Scenario: A request
- **WHEN** a request is briefed
- **THEN** its title, URL and body are fenced

### Requirement: Fenced fields of a review task
In the explainer briefing, the title and description of a review or babysit
task, which hold forge values, SHALL be fenced.

#### Scenario: A review task
- **WHEN** a review task is briefed
- **THEN** its title and description are fenced

### Requirement: Tools of the explainer
The MCP tools of the explainer SHALL be `get_diff` and `submit_explanation`
(`mcp-tool-surface`, "Two tools of the explainer seat"), and no other.

#### Scenario: The tools
- **WHEN** the explainer lists its tools
- **THEN** it has the two only

### Requirement: Refused calls of the explainer
The daemon SHALL also refuse the explainer's calls on the task and on the
request.

#### Scenario: A call on the task
- **WHEN** the explainer acts on its task
- **THEN** it is refused

### Requirement: Diff of the pinned commits
The diff routes SHALL answer an explainer the diff of the two pinned commits.

#### Scenario: A diff read
- **WHEN** the explainer reads the diff
- **THEN** it gets the diff of the pinned commits

### Requirement: Other change refused
An explainer that asks for another change SHALL get `403`.

#### Scenario: Another task
- **WHEN** the explainer reads another task's diff
- **THEN** it gets `403`

### Requirement: Submission route
`PUT /v1/explanations/{id}` SHALL take `{steps}`, in reading order.

#### Scenario: A submission
- **WHEN** the explainer puts its steps
- **THEN** they are taken in order

### Requirement: Submission from another caller
The submission route SHALL answer `403` unless the caller is the session of the
explanation.

#### Scenario: Another caller
- **WHEN** another caller puts steps
- **THEN** it gets `403`

### Requirement: Submission to an ended explanation
The submission route SHALL answer `409` unless the explanation runs.

#### Scenario: A done one
- **GIVEN** a done explanation
- **WHEN** steps are put
- **THEN** it answers `409`

### Requirement: Check of the anchors
The daemon SHALL check each anchor against the two pinned commits.

#### Scenario: A submission
- **WHEN** anchors are put
- **THEN** each is checked against the pinned commits

### Requirement: Anchor path not in the change
The daemon SHALL answer `400` and name each anchor whose path is not in the
change.

#### Scenario: An unknown path
- **WHEN** two anchors name paths outside the change
- **THEN** it answers `400` and names both

### Requirement: Old path of a renamed file
The old path of a renamed file SHALL count as in the change.

#### Scenario: A rename
- **WHEN** an anchor names the old path
- **THEN** it is accepted

### Requirement: Invalid line range of an anchor
A line range that starts before 1 or ends before its start SHALL answer `400`
and name the anchor.

#### Scenario: A backward range
- **WHEN** an anchor ends before it starts
- **THEN** it answers `400` and names it

### Requirement: Walkthrough with no step
A walkthrough with no step SHALL answer `400`.

#### Scenario: No step
- **WHEN** an empty list is put
- **THEN** it answers `400`

### Requirement: Explanation after a refused submission
A refused submission SHALL leave the explanation `running`.

#### Scenario: A refusal
- **WHEN** a submission is refused
- **THEN** the explanation still runs

### Requirement: Accepted submission
An accepted submission SHALL store the steps.

#### Scenario: Accept
- **WHEN** a submission is accepted
- **THEN** the steps are stored

### Requirement: Status after an accepted submission
An accepted submission SHALL set status `done`.

#### Scenario: Accept
- **WHEN** a submission is accepted
- **THEN** the status is `done`

### Requirement: End of the session after a submission
The session SHALL end after its turn that submitted.

#### Scenario: After the turn
- **WHEN** the explainer's turn ends after a submission
- **THEN** the session ends

### Requirement: Failed explanation of a turn with no submission
A turn of an explainer that ends with no submission SHALL set status `failed`.

#### Scenario: No submission
- **WHEN** the explainer ends its turn with no submission
- **THEN** the explanation is `failed` and nothing else starts

### Requirement: Failed explanation of a dead session
An explainer session that dies SHALL set status `failed`.

#### Scenario: A dead session
- **WHEN** the session dies
- **THEN** the explanation is `failed`

### Requirement: Error of a failed explanation
`error` SHALL hold the reason, and the last error of the session where it has
one.

#### Scenario: A session error
- **GIVEN** a session with an error
- **WHEN** the explanation fails
- **THEN** `error` holds the reason and that error

### Requirement: No resume of an explainer
The daemon SHALL never resume, relaunch or switch an explainer.

#### Scenario: A dead session
- **WHEN** its session dies
- **THEN** it is not resumed

### Requirement: Refused resume and switch by the user
A resume and a switch of an explainer by the user SHALL be refused.

#### Scenario: A resume
- **WHEN** the user resumes an explainer
- **THEN** it is refused

### Requirement: Explanations of gone processes at a restart
A daemon that starts again SHALL fail each running explanation whose process is
gone.

#### Scenario: A restart
- **GIVEN** a running explanation with no process
- **WHEN** the daemon starts again
- **THEN** the explanation is `failed`

### Requirement: Explainer past the end of its task
An explainer SHALL outlive the end of its task while its worktree stays.

#### Scenario: A failed task
- **GIVEN** a failed task with its worktree
- **WHEN** it is explained
- **THEN** the explainer runs

### Requirement: Removal of the worktree
The removal of the worktree SHALL end the explainer.

#### Scenario: A cleanup
- **WHEN** the task's cleanup removes the worktree
- **THEN** the explainer ends

### Requirement: Running explanation at a removal
An explanation that still runs at the removal of its worktree SHALL then be
`failed`.

#### Scenario: A running one
- **GIVEN** a running explanation
- **WHEN** the worktree is removed
- **THEN** it is `failed`

### Requirement: Cleanup of a task with a cut worktree
The cleanup of a task or of a request SHALL leave a cut worktree (see "Cut
worktree of a task" and "Cut worktree of a request").

#### Scenario: A cleanup
- **GIVEN** a cut worktree
- **WHEN** the task is cleaned up
- **THEN** the cut stays

### Requirement: Cut worktrees at a restart
A daemon that starts again SHALL remove each cut worktree that has no running
explanation.

#### Scenario: A restart
- **GIVEN** a cut worktree with no running explanation
- **WHEN** the daemon starts
- **THEN** it is removed, also where its repository is gone

### Requirement: Running explainer of a removed subject
A running explainer of a removed subject SHALL be ended.

#### Scenario: A removed request
- **GIVEN** a running explainer
- **WHEN** the request row is removed
- **THEN** the explainer ends

### Requirement: Read of the last explanation
`GET /v1/tasks/{id}/explanation` and `GET /v1/pull-requests/{id}/explanation`
SHALL answer the explanation that the user asked for last. That is the last one
started, or the kept one that a later start answered (see "Start on a kept
key").

#### Scenario: The last start
- **GIVEN** two explanations of a task
- **WHEN** the read route is asked
- **THEN** it answers the last one asked for

### Requirement: Read with no explanation
The read routes SHALL answer `404` where there is no explanation.

#### Scenario: None
- **WHEN** a task with no explanation is read
- **THEN** it answers `404`

### Requirement: Session id of a far explanation
For a task on another host, the start and the read SHALL answer `session_id` as
the `far~` id of "Far session IDs" in `hosts`.

#### Scenario: A far task
- **WHEN** the source answers a start
- **THEN** `session_id` is a `far~` id

### Requirement: Open of a far explainer session
The `far~` id SHALL open the session at the source.

#### Scenario: Open
- **WHEN** a client opens the `far~` id on the source
- **THEN** it gets the explainer session

### Requirement: Explanation update event
Each change of an explanation SHALL emit `explanation_updated` with the
`ExplanationDto` (`http-api-event-stream-and-usage`).

#### Scenario: A change
- **WHEN** an explanation changes
- **THEN** the event has the whole explanation

### Requirement: Event of a far explanation
For a task on another host, the source SHALL emit the event of the host again,
with the `far~` id as `session_id`.

#### Scenario: A far end
- **WHEN** a far explanation ends
- **THEN** the source emits it from the link stream

#### Scenario: An old host
- **WHEN** an old host ends a far explanation
- **THEN** the source still gets the end

### Requirement: Fields of an explanation
`ExplanationDto` SHALL have `id`, `subject_kind`, `subject_id`, `head_sha`,
`session_id`, `model`, `effort`, `status`, `steps`, `error`, `created_at` and
`ended_at`.

#### Scenario: An explanation
- **WHEN** an explanation is read
- **THEN** it has these fields

### Requirement: Fields of a step
`StepDto` SHALL have `title`, `body` (Markdown) and `anchors`.

#### Scenario: A step
- **WHEN** a stored step is read
- **THEN** it has these fields

### Requirement: Fields of an anchor
`AnchorDto` SHALL have `path`, `start_line`, `end_line` and `side`.

#### Scenario: An anchor
- **WHEN** an anchor is read
- **THEN** it has these fields

### Requirement: Body of a start request
Each start route SHALL take the body `StartExplanationRequest`: `{model,
effort}` (see "Required model of a start" and "Optional effort of a start").

#### Scenario: A request body
- **WHEN** a start is sent with a model and an effort
- **THEN** its body has `model` and `effort`
- **AND** the explanation runs on them

### Requirement: Model and effort that an explanation ran on
`model` and `effort` of an explanation SHALL be what it ran on. `effort` is
`null` for the agent's own.

#### Scenario: A run
- **WHEN** a started explanation is read
- **THEN** it shows the model and effort it ran on

#### Scenario: An upgrade
- **GIVEN** kept explanations from before these fields
- **WHEN** the store upgrades
- **THEN** each gets the model and effort of its session
- **AND** the sessions, their events and the triggers are kept

### Requirement: Explanation of an old host
A host from before the `model` and `effort` fields sends neither, and its
explanation SHALL read with an empty `model`.

#### Scenario: An old host
- **WHEN** its explanation is read
- **THEN** `model` is empty

### Requirement: Subject kinds
`subject_kind` SHALL be `task` or `pull_request`.

#### Scenario: A task explanation
- **WHEN** it is read
- **THEN** `subject_kind` is `task`

### Requirement: Explanation statuses
`status` SHALL be `running`, `done` or `failed`.

#### Scenario: A new one
- **WHEN** it is read after the start
- **THEN** the status is `running`

### Requirement: Sides of an anchor
`side` SHALL be `old` or `new`: the file at the pinned base or at `head_sha`.

#### Scenario: An old side
- **WHEN** an anchor has side `old`
- **THEN** it names the file at the pinned base

### Requirement: Step name in the OpenAPI document
The OpenAPI document SHALL name the step `ExplanationStepDto`, because `StepDto`
there is a trajectory step (`trajectory`).

#### Scenario: The document
- **WHEN** the OpenAPI document is read
- **THEN** the step is `ExplanationStepDto`

### Requirement: Key of an explanation
The key of an explanation SHALL be its subject, its model, its effort and its
two pinned commits.

#### Scenario: Another effort or head
- **GIVEN** a `done` explanation
- **WHEN** a start has another effort, or the head moved
- **THEN** it is another explanation

### Requirement: Absent effort in the key
An absent effort SHALL be one value of the key.

#### Scenario: No effort
- **GIVEN** a `done` explanation with no effort
- **WHEN** a start names no effort
- **THEN** the key matches

### Requirement: Start on a kept key
A start on a key that holds a `done` explanation SHALL answer `200` with that
explanation.

#### Scenario: A kept key
- **GIVEN** a `done` explanation of the key
- **WHEN** the same start runs
- **THEN** it answers `200` with that explanation

### Requirement: No session for a kept key
A start on a kept key SHALL start no session.

#### Scenario: A kept key
- **WHEN** the start answers `200`
- **THEN** no session starts

### Requirement: No worktree for a kept key
A start on a kept key SHALL cut no worktree.

#### Scenario: A kept key
- **WHEN** the start answers `200`
- **THEN** nothing is cut

### Requirement: Read answer after a kept start
After a start answers a kept explanation, that explanation SHALL become the one
that the read routes answer.

#### Scenario: An older kept one
- **GIVEN** a newer explanation of the subject
- **WHEN** a start answers an older kept one
- **THEN** the read route answers the kept one

### Requirement: Event of a kept start
After a start answers a kept explanation, the daemon SHALL emit
`explanation_updated` with it.

#### Scenario: A kept start
- **WHEN** a start answers `200`
- **THEN** the event carries it

### Requirement: Failed explanation is no entry
A `failed` explanation SHALL be no entry of the kept ones. The same start runs
again and answers `202`.

#### Scenario: A failed one
- **GIVEN** a `failed` explanation of a key
- **WHEN** the same start runs
- **THEN** it answers `202` with a new explanation

### Requirement: Body of a far start
For a task on another host, the source SHALL pass the body to that host.

#### Scenario: A far start
- **WHEN** a start with a model is posted on the source
- **THEN** the worker gets the model

### Requirement: Status of a far start
For a task on another host, the source SHALL answer with the host's status.

#### Scenario: A far refusal
- **WHEN** the host refuses the start
- **THEN** the source answers with that status

### Requirement: Rules on the host of a far task
The rules of this spec SHALL hold on the host of the task.

#### Scenario: A far task
- **WHEN** the host starts the explanation
- **THEN** it follows these requirements

### Requirement: Shipped explainer skill
The shipped skill `explainer` SHALL say how to write the walkthrough.

#### Scenario: The skill
- **WHEN** the skill is read
- **THEN** it states how to explain a change

### Requirement: Template of the explainer skill
The shipped `explainer` skill SHALL follow the skill template
(`skills-and-staffed-agents`, "Template of a shipped skill").

#### Scenario: Every skill
- **WHEN** the shipped skills are checked
- **THEN** each obeys the template and names no Ariadne word

### Requirement: Whole diff read
The skill SHALL say that the explainer reads the whole diff and the files around
it.

#### Scenario: A walkthrough
- **WHEN** the explainer works
- **THEN** it reads the diff and the files around it

### Requirement: Read without writes
The skill SHALL say that the explainer's session writes nothing.

#### Scenario: The skill
- **WHEN** the explainer reads its skill
- **THEN** it is told to write nothing

### Requirement: Overview step
The skill SHALL say that step 1 is an overview with no anchor: what the change
does, why, and the reading order.

#### Scenario: Step 1
- **WHEN** a walkthrough is written
- **THEN** its first step is the overview with no anchor

### Requirement: Later steps
The skill SHALL say that each later step has one idea, in the order that is
easiest to follow. Its body says what the lines do and why. It names a risk
where there is one.

#### Scenario: A later step
- **WHEN** a step is written
- **THEN** it has one idea, what and why, and any risk

### Requirement: Number of steps
The skill SHALL say that the change sets the number of the steps: one for each
behavior change. Renames, generated files and lock files share one step. A test
gets a step where it proves a claim.

#### Scenario: A lock file
- **WHEN** a change has a rename and a lock file
- **THEN** they share one step

### Requirement: Size limits of a step
The skill SHALL say that a title has at most 60 characters, and a body at most
120 words. An anchor is the fewest lines that show the idea, and at most 40.

#### Scenario: A step
- **WHEN** a step is written
- **THEN** its title, body and anchors are within the limits

### Requirement: Places named in a step body
The skill SHALL say that a body names another place as `path:line`.

#### Scenario: Another place
- **WHEN** a body points to another place
- **THEN** it names it as `path:line`

### Requirement: No copied code in a step body
The skill SHALL say that a body copies no code that the diff shows.

#### Scenario: Shown code
- **WHEN** a body speaks of code in the diff
- **THEN** it does not copy the code

### Requirement: Limits of the skill not checked
The limits of a step's title, body and anchors are limits of the skill. The
daemon SHALL NOT check them (see "Check of the anchors").

#### Scenario: A long title
- **WHEN** a submission has a title over 60 characters
- **THEN** the daemon accepts it

### Requirement: Removal of the worktree of a cut
The daemon SHALL remove a cut worktree after the explanation ends, in `done` or
`failed`, and its agent is gone.

#### Scenario: A done one
- **GIVEN** a landed task explained in a cut
- **WHEN** the explanation ends and the agent is gone
- **THEN** the cut is removed

#### Scenario: A failed one
- **WHEN** the explanation of a cut fails
- **THEN** the cut goes

#### Scenario: A deleted parent
- **WHEN** the parent of the task of a cut is deleted, and the task with it
- **THEN** the cut goes with it

### Requirement: Explanation removed with its subject
An explanation SHALL go with its task and with its pull request row.

#### Scenario: A deleted parent
- **WHEN** a task is deleted with its subtasks (`goal-and-task-lifecycle`,
  "Deletion of a task with subtasks")
- **THEN** the explanation of each of those subtasks is removed
