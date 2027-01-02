# MCP tool surface Specification

## Purpose

The only way an agent reaches Ariadne: a stdio MCP server, started per session,
that serves the tools of that session's seat and nothing else.

In scope:

- the identity and instructions of the server
- the tools of each seat
- seat filtering
- session scoping
- how a refusal reads

Out of scope:

- what an agent is told to do with each tool: that is the playbook of the seat
  (`planning-a-goal`, `workflows`) or the skill of the column
  (`skills-and-staffed-agents`)

## Requirements

### Requirement: Spawn of the MCP server
`ariadne mcp serve` SHALL be spawned by the agent, which the ACP runtime of the
daemon hands it as an MCP server on `session/new`, `session/load` and
`session/resume` (`acp-runtime`).

#### Scenario: A launch
- **WHEN** an agent is launched
- **THEN** it gets the `ariadne mcp serve` server and the session context that the
  server reads

### Requirement: Identity from the environment
The server SHALL read its identity from the environment: session, seat and, for
a task session, the task and its column.

#### Scenario: Every launch
- **WHEN** a session is launched
- **THEN** its server carries the session context

#### Scenario: An orchestrator
- **WHEN** the session of the agent of a fan-out step is launched
- **THEN** its server has the `orchestrator` seat, the task and the column of
  that step

### Requirement: Proxy to the REST API
The server SHALL proxy to the REST API of the daemon with a session header, so the
daemon enforces the scoping itself.

#### Scenario: A tool call
- **WHEN** a tool calls a route
- **THEN** the call carries the session header

### Requirement: Request sessions
A review session (`reviewing-a-request`) or a keeper session
(`babysitting-a-request-by-hand`) SHALL carry `ARIADNE_PULL_REQUEST_ID` in place
of a task, and tools act on that request.

#### Scenario: A review session
- **WHEN** a review session starts
- **THEN** its MCP server is told the request

### Requirement: Explainer sessions
An explainer session (`explanations`) SHALL carry `ARIADNE_EXPLANATION_ID`
beside the id of its task or its request.

#### Scenario: An explainer
- **WHEN** an explainer session starts
- **THEN** its server carries the explanation id

### Requirement: Header of the instructions
The instructions of the server, which every session receives before its first
prompt, SHALL open with "Ariadne tools for this {seat} session."

#### Scenario: A session
- **WHEN** a session starts
- **THEN** its instructions open with the seat

### Requirement: No id in the header
The header of the instructions SHALL name no session, task, column or pull
request id.

#### Scenario: The header
- **WHEN** the header is read
- **THEN** it names the seat and no id

### Requirement: Session rules of every seat
The instructions SHALL carry the session rules that hold for every seat alike
(`prompts-and-simplified-technical-english`).

#### Scenario: How Ariadne is reached
- **WHEN** a session starts
- **THEN** it is told how Ariadne is reached

### Requirement: Block of the plain words of a skill
The reviewer and keeper seats SHALL also get one block that ties the plain words
of a skill (`prompts-and-simplified-technical-english`, "Every plain word
tied").

#### Scenario: A reviewer
- **WHEN** a reviewer session starts
- **THEN** its instructions hold the block

### Requirement: Order of the instructions
After the session rules SHALL come the own text of the seat, picked by the seat,
then the supplement of each skill that the session loads, then the index of
those skills (`prompts-and-simplified-technical-english`).

#### Scenario: The order
- **WHEN** the instructions of a seat are read
- **THEN** they hold the seat text and the skill index after the session rules,
  with the supplements between the two

### Requirement: Supplements from the launcher
The launcher SHALL hand the server the skill supplements as
`ARIADNE_SKILL_SUPPLEMENTS` (`prompts-and-simplified-technical-english`,
"Supplements of the MCP server").

#### Scenario: A review column
- **WHEN** the agent of a review column is launched
- **THEN** it gets the `code-review` supplement

### Requirement: Skill index from the launcher
The launcher SHALL hand the server the index of the skills as
`ARIADNE_SKILL_INDEX` (`prompts-and-simplified-technical-english`).

#### Scenario: A launch with skills
- **WHEN** a session with skills is launched
- **THEN** its server has the index

### Requirement: No supplement
A session whose skills have no supplement SHALL be told none.

#### Scenario: No supplement
- **WHEN** no skill of a session has a supplement
- **THEN** its instructions hold none

### Requirement: Load of deferred tools
The rules SHALL tell every seat, in words that name no client, to load the tools
that it needs in one tool search first. A client can defer the tools of a server:
Claude Code lists only their names until the agent loads one with its tool search.

#### Scenario: A session
- **WHEN** any session starts
- **THEN** it is told to load a deferred tool before it calls it

### Requirement: Check block
The rules of the agent, reviewer and keeper seats SHALL say how every check runs;
the rules of the orchestrator and the explainer carry no such block.

#### Scenario: Checking seats
- **WHEN** the instructions of each seat are read
- **THEN** only the agent, reviewer and keeper seats get the check block

### Requirement: STE and trailer line
The rules SHALL say in one line that STE holds for every text, and that no text
carries a trailer.

#### Scenario: The owner of the rule
- **WHEN** the texts are read
- **THEN** the trailer rule is written in its owner alone

### Requirement: No repeat of the shared rules
No skill and no tool description SHALL repeat any of the shared rules.

#### Scenario: One owner
- **WHEN** the texts are read
- **THEN** asking the user, the end of a turn, the check block and the trailer
  rule are each written in their owner alone

#### Scenario: Size of the rules
- **WHEN** the shared rules are read
- **THEN** they stay small

#### Scenario: Language of the texts
- **WHEN** the instructions and tool descriptions are read
- **THEN** they are Simplified Technical English

### Requirement: Question rule by seat
Whether anyone answers a question SHALL be the one rule picked by seat.

#### Scenario: The seats
- **WHEN** the instructions of two seats differ
- **THEN** the rule of the question is the one that differs by seat

### Requirement: Questions of the orchestrator
The orchestrator SHALL be told to ask the user only when a subtask cannot go on
without an answer of the user (`planning-a-goal`, "Question of the
orchestrator"). The user answers in the console.

#### Scenario: A question of the orchestrator
- **WHEN** the session rules of the orchestrator are read
- **THEN** they say to ask the user only when a subtask cannot go on

### Requirement: Questions of a column agent
The agent of a column SHALL work alone, and ask the user only where its skill
says to ask, or where the task cannot go on without the answer.

#### Scenario: A column agent
- **WHEN** a column agent is told of questions
- **THEN** it is told to work alone, and to ask only where its skill says or
  where the task cannot go on

#### Scenario: The agent of specify
- **WHEN** the agent of `specify` follows `spec-writing`, which says to ask each
  open point
- **THEN** its session rules permit those questions

### Requirement: Questions of a keeper
A keeper SHALL ask only where the request cannot go on without the answer.

#### Scenario: A keeper
- **WHEN** a keeper session starts
- **THEN** it is told to ask only for the request

### Requirement: Questions of the explainer
The explainer SHALL ask nothing: its rule is that one sentence, and the rest of the
question rule is not for it.

#### Scenario: An explainer
- **WHEN** an explainer session starts
- **THEN** it is told to ask nothing

### Requirement: No channel in the question rule
The question rule SHALL name no channel: the own playbook of the seat already says
how to ask.

#### Scenario: The rule
- **WHEN** the rule is read
- **THEN** it names no channel

### Requirement: Question tool of the client
Every seat that asks SHALL be told to ask the user with the question tool of its
own client.

#### Scenario: A seat that asks
- **WHEN** a seat other than the explainer starts
- **THEN** it is told to ask with the question tool

### Requirement: Question tool of the orchestrator
The orchestrator, and an agent whose skill says to ask the user, SHALL be told
to ask every question with that tool and never to ask a question in its turn
text where the client has the tool.

#### Scenario: The orchestrator
- **WHEN** the instructions of the orchestrator are read
- **THEN** they say to ask with the question tool, and not in turn text

### Requirement: Turn-text fallback
Every other seat, where it has no such tool, SHALL ask in its turn text and end the
turn after the question.

#### Scenario: A seat with no question tool
- **WHEN** a column agent has no question tool
- **THEN** it asks in its turn text

### Requirement: Answer as a tool result
A seat with the question tool SHALL get its answer as the tool result, and is never
told to end the turn after it.

#### Scenario: A seat with the tool
- **WHEN** the seat asks with its tool
- **THEN** no text tells it to end the turn after the answer

### Requirement: No names in the question rules
The question rules SHALL name no client and no Ariadne tool.

#### Scenario: A conversation
- **WHEN** the texts of any session are read
- **THEN** no session is told of a conversation

### Requirement: Form of the recommended option
The question rules SHALL tell the seat to put the recommended option first, to end
its label with "(Recommended)" and to give the reason in its description.

#### Scenario: The options
- **WHEN** a seat that asks is told of options
- **THEN** it is told of the recommended option first

### Requirement: No hint or withdrawal
The question rules SHALL say nothing of a hint, a withdrawal or a call that keeps a
question open.

#### Scenario: The rules
- **WHEN** the rules are read
- **THEN** they name none of the three

### Requirement: No conversation tools
`wait_for_user`, `withdraw_wait_for_user`, `send_message` and `read_messages`
SHALL NOT be MCP tools: no seat lists one.

#### Scenario: A call of a removed tool
- **WHEN** an agent calls one of them
- **THEN** it is refused by name

#### Scenario: The listing
- **WHEN** a seat lists its tools
- **THEN** `read_messages` is not there

### Requirement: No shipped text names a removed tool
No shipped rule, prompt, skill or tool description SHALL name a removed
conversation tool.

#### Scenario: The texts
- **WHEN** the shipped texts are read
- **THEN** none names one of the four tools

### Requirement: Conversation routes stay
The routes, tables and views behind the conversation tools SHALL stay
(`posts-to-a-session`, `needs-attention`).

#### Scenario: A client of the routes
- **WHEN** the tools are removed
- **THEN** the routes, tables and views stay

### Requirement: Seat filtering
Tools SHALL be filtered by seat both in the listing and on the call, so a tool that
a seat may not use is one that it never sees.

#### Scenario: The listing
- **WHEN** a seat lists its tools
- **THEN** it has the tools that its playbook names and no others

#### Scenario: The router
- **WHEN** a seat allows a tool
- **THEN** the router serves it

### Requirement: Five seats
There SHALL be five seats: orchestrator, agent, pull request reviewer, pull
request keeper and explainer.

#### Scenario: A session
- **WHEN** a server starts
- **THEN** it serves one of the five seats

### Requirement: Tools of the orchestrator seat
The orchestrator seat SHALL list these tools, `post_to_session` among them
(`posts-to-a-session`):

```
get_task, create_task, update_task, list_models, list_hosts, list_skills,
list_tasks, retry_task, cancel_task, move_task, switch_session, complete_step,
fail_step, post_to_session
```

#### Scenario: The orchestrator listing
- **WHEN** the orchestrator lists its tools
- **THEN** `switch_session` and `list_hosts` are offered to it alone

#### Scenario: The post tool
- **WHEN** the orchestrator lists its tools
- **THEN** it has `post_to_session`

#### Scenario: The step calls
- **WHEN** the orchestrator lists its tools
- **THEN** it has `complete_step` and `fail_step`, and no `fail_task`

#### Scenario: The removed tools
- **WHEN** the orchestrator lists its tools
- **THEN** it has no `read_plan`, no `write_plan` and no `complete_goal`

### Requirement: Staffing of create_task
`create_task` SHALL staff the subtask with `agents`, one per step of the subflow
of the fan-out step and none for a step with `session:` (`workflows`, "No agent
for a session column").

#### Scenario: A workflow task
- **WHEN** a subtask is created for the `plan` step of `specification`
- **THEN** it has one agent for `develop` and one for `review`, and none for
  `land`

### Requirement: Fields of a staffed agent
Each agent of `create_task` SHALL name its `step`, its `skills` (the own skills of
the column where empty) and its `model`, and an `effort` and a `brief` where it
wants them.

#### Scenario: A named pin
- **WHEN** the orchestrator names the pin of an agent
- **THEN** the created task is pinned to what it named

### Requirement: Model of every agent
Every agent SHALL name its model (`models-effort-and-pins`).

#### Scenario: An agent without a model
- **WHEN** an agent of a task names no model
- **THEN** the call is refused

### Requirement: Staffing replacement by update_task
`update_task` SHALL replace the staffing whole through `agents`.

#### Scenario: An edit
- **WHEN** `update_task` gets `agents`
- **THEN** they replace the whole staffing

### Requirement: Default model refused by update_task
`update_task` SHALL refuse `default` as a model: a model is required, and `default`
stays legal for the effort alone.

#### Scenario: Default as a model
- **WHEN** an edit names `default` as a model
- **THEN** it is refused

#### Scenario: Default as an effort
- **WHEN** an edit names `default` as an effort
- **THEN** it is accepted

### Requirement: Catalog of list_models
`list_models` SHALL hold only the models that it can staff an agent on.

#### Scenario: The catalog
- **WHEN** an agent reads the catalog
- **THEN** it holds only models that can be staffed

#### Scenario: Words of the description
- **WHEN** the description of `list_models` is read
- **THEN** it says "an agent", not "a slot"

### Requirement: Fields of a listed model
Each listed model SHALL have its `agent_id`, its efforts and the user-set `rank`
that the staffing ladder reads, with `rank_meaning` beside it, the sentence of
that rank (`models-effort-and-pins`, "Use of the rank sentence"); neither field
where the user set no rank.

#### Scenario: Efforts
- **WHEN** the catalog reaches the orchestrator
- **THEN** it has the efforts

#### Scenario: Ranks
- **WHEN** a model has a rank
- **THEN** its rank and meaning are given, and the description names the two ends
  of the ladder

### Requirement: Narrowing of list_models
`list_models` SHALL narrow to one `agent_id` on request
(`models-effort-and-pins`).

#### Scenario: One agent
- **WHEN** a caller gives an `agent_id`
- **THEN** only the models of that agent are listed

### Requirement: Models of a host
With a `host`, `list_models` SHALL give the models of that host (`hosts`,
"list_models with a host").

#### Scenario: A host
- **WHEN** a caller gives a `host`
- **THEN** the models of that host are read

### Requirement: list_hosts of the orchestrator alone
`list_hosts` SHALL be the tool of the orchestrator alone.

#### Scenario: Another seat
- **WHEN** another seat lists its tools
- **THEN** `list_hosts` is not among them

### Requirement: Fields of list_hosts
`list_hosts` SHALL give these fields of each host, and no other field:

```
name, status, sync.state, sync.missing_repositories, stats,
pressure (its worst level), held, held_reason
```

#### Scenario: A listing
- **WHEN** the orchestrator lists the hosts
- **THEN** each has those fields and nothing else

### Requirement: Order of list_hosts
`list_hosts` SHALL keep the order of `GET /v1/hosts`.

#### Scenario: Several hosts
- **WHEN** the hosts are listed
- **THEN** the order is that of the route

### Requirement: Empty values of list_hosts
In `list_hosts` a `null` and an empty `missing_repositories` SHALL stay, an
exception to the compact results (see "Left-out empty fields").

#### Scenario: A host with no missing repository
- **WHEN** a host misses no repository
- **THEN** the empty list stays

### Requirement: Input of move_task
`move_task` SHALL take a `task_id` and an optional `host`, sent to
`POST /v1/tasks/{id}/move` with these rules:

```
hosts, "Move route", "Movable tasks", "Checks of the new host", "Worker draft of
  a move", "Mark of a move off a worker", "Swap of the owner", "Move back to an
  earlier worker", "move_task tool"
```

#### Scenario: A move
- **WHEN** a task is moved to a host
- **THEN** the host goes to the move route

### Requirement: Answer of move_task
`move_task` SHALL answer the `id`, `host` and `status` of the task.

#### Scenario: A moved task
- **WHEN** a task moves
- **THEN** the answer has its new host

### Requirement: switch_session
`switch_session` SHALL move a session, named by the `session_id` that `get_task`
carries beside its agent, to the model or agent that it is given.

#### Scenario: A switch
- **WHEN** the orchestrator switches a session
- **THEN** the pin goes to the switch endpoint of the session

### Requirement: Default model refused by switch_session
`switch_session` SHALL refuse `default` as a model the way `update_task` does.

#### Scenario: Default as a model
- **WHEN** a switch names `default` as a model
- **THEN** it is refused

### Requirement: Description of switch_session
The description of `switch_session` SHALL say what each switch does: a switch to
another agent starts a new session on a briefing, a handoff of the old conversation
and a resume, and a switch on the same agent keeps the conversation.

#### Scenario: The description
- **WHEN** the orchestrator reads the description
- **THEN** it learns both switches

### Requirement: Supervision tools
The orchestrator SHALL supervise its subtasks, before and after the pass of its
step (`planning-a-goal`), with `list_tasks`, `retry_task`, `cancel_task`,
`move_task` and `switch_session`.

#### Scenario: A plan under way
- **WHEN** the subtasks of a task run
- **THEN** the orchestrator has these five tools

#### Scenario: The tasks of list_tasks
- **WHEN** the orchestrator calls `list_tasks`
- **THEN** it gets the subtasks of its own task, and no other task

### Requirement: Tools of the agent seat
The agent seat SHALL list these tools, `post_to_session` among them
(`posts-to-a-session`):

```
get_task, complete_step, fail_step, fail_task, get_diff, open_pull_request,
get_pull_request, list_comments, get_comment, reply_comment, escalate_comment,
post_to_session
```

#### Scenario: The agent listing
- **WHEN** the agent seat lists its tools
- **THEN** it has its seventeen step tools and nothing of a review

#### Scenario: Post body
- **WHEN** the `body` text of `post_to_session` is read
- **THEN** it is "The whole post. Write it so that the recipient needs no
  follow-up question."

### Requirement: Twelve tools of the agent seat
The agent seat SHALL have twelve tools.

#### Scenario: The count
- **WHEN** the agent seat lists its tools
- **THEN** there are twelve

### Requirement: open_pull_request
`open_pull_request` SHALL take a title and a body; the daemon runs the own CLI
of the forge and answers the URL that it opened, rather than the agent
(`workflows`).

#### Scenario: Words of the description
- **WHEN** the description is read
- **THEN** it says that the tool "returns" the URL, not "answers" it

### Requirement: get_pull_request
`get_pull_request` SHALL give the record of the request, its description, failed
checks and `behind_base`, read off the forge at the call, plus the worktree, the
repository path and the login.

#### Scenario: A read
- **WHEN** an agent reads its request
- **THEN** it gets these fields

### Requirement: list_comments
`list_comments` SHALL read off the forge at the call; `unanswered_only` narrows it
to the threads that wait on the login.

#### Scenario: Unanswered threads
- **WHEN** a caller sets `unanswered_only`
- **THEN** only the threads that wait on the login come back

### Requirement: get_comment
`get_comment` SHALL take one `comment_id` and read it off the forge at the call.

#### Scenario: One comment
- **WHEN** a caller names a comment
- **THEN** it is read from the forge

### Requirement: reply_comment
`reply_comment` SHALL take one `comment_id` and a `body`, which the daemon posts.

#### Scenario: A reply
- **WHEN** a caller replies to a comment
- **THEN** the daemon posts the body

### Requirement: Column of a task agent
The agent seat SHALL work one workflow column on its task, and its instructions
name the task and the column.

#### Scenario: A column agent
- **WHEN** a column agent starts
- **THEN** its instructions name the task and the column

### Requirement: complete_step
`complete_step` SHALL move to the next column, or end the task from the last.

#### Scenario: The bodies
- **WHEN** `complete_step` is called
- **THEN** its body goes to the complete route

#### Scenario: No change
- **WHEN** the agent does not set `no_change`
- **THEN** `complete_step` does not send it

### Requirement: fail_step
`fail_step` SHALL move to the previous column, or fail the task from the first.

#### Scenario: A return
- **WHEN** `fail_step` is called
- **THEN** its body goes to the fail route

### Requirement: End of the turn after a step call
`complete_step`, `fail_step` and `fail_task` SHALL end the turn (`workflows`).

#### Scenario: A step call
- **WHEN** an agent calls one of them
- **THEN** its turn ends

### Requirement: Owner of the column report
The description of `complete_step` SHALL be the one owner of the column report that
a column ends on: the outcome in one line, the revision checked, each check with its
command and result, each assumption made and each open concern, fifteen lines at
most.

#### Scenario: The description
- **WHEN** the description is read
- **THEN** it names the five fields in order and the line cap

### Requirement: Owner of the return report
The description of `fail_step` SHALL be the one owner of the return report that a
column is sent back with: each must-fix finding, with its file, its failure and the
fix wanted.

#### Scenario: The description
- **WHEN** the description of `fail_step` is read
- **THEN** it names the fields of a finding, and its `no_change` field says when
  nothing is left to land and asks for the base commit that holds the work

### Requirement: No restated report fields
No skill SHALL restate a field of either report; `coding` names the report by
its name alone, and so does the `code-review` supplement of the agent seat,
which maps the return of the work by the skill to `fail_step`
(`prompts-and-simplified-technical-english`, "Calls of code-review for a column
agent").

#### Scenario: The skills
- **WHEN** the skills are read
- **THEN** none restates a report field

### Requirement: Live request reads
Nothing that the forge holds SHALL be stored, so each request read is the
current forge state (`pull-requests`).

#### Scenario: A later read
- **WHEN** the forge changed
- **THEN** the next read shows the change

### Requirement: Lookup of the request
Each request tool SHALL find the request through
`GET /v1/pull-requests?task=<id>&role=author`.

#### Scenario: A request tool of an agent
- **WHEN** the task opened a request
- **THEN** the tool finds it and calls its routes

### Requirement: No request yet
Where there is no request, a request tool SHALL say to call `open_pull_request`
first.

#### Scenario: No request
- **WHEN** an agent has no request
- **THEN** it is told to open one

### Requirement: Kept request id
The server SHALL keep the id of the first lookup that finds a request, and later
request tools make no lookup.

#### Scenario: A second request tool
- **WHEN** the request was found
- **THEN** no later tool looks it up

### Requirement: Empty lookup
A lookup that finds none SHALL keep nothing.

#### Scenario: A lookup with no request
- **WHEN** a lookup finds nothing
- **THEN** it is made again

### Requirement: No lookup in a request session
A session with `ARIADNE_PULL_REQUEST_ID` SHALL make no lookup.

#### Scenario: A review or keeper session
- **WHEN** a request tool is called there
- **THEN** it calls the routes of the request of the session

### Requirement: Only the id kept
The server SHALL keep only the id: every read of the request stays live.

#### Scenario: A kept id
- **WHEN** a request is read a second time
- **THEN** it is read again from the daemon

### Requirement: Reads of get_pull_request
`get_pull_request` SHALL read the request first, then the repository and the session
at the same time.

#### Scenario: The order
- **WHEN** `get_pull_request` is called
- **THEN** the last two reads start before either is answered

### Requirement: No thread resolution by agents
No agent tool SHALL resolve a thread.

#### Scenario: The agent seat
- **WHEN** the agent seat lists its tools
- **THEN** it has no resolve tool

### Requirement: Tools of the pull request reviewer seat
A session with `ARIADNE_PULL_REQUEST_ID` set and seat `reviewer`
(`reviewing-a-request`) SHALL list these tools:

```
get_pull_request, get_diff, list_comments, get_comment, reply_comment,
escalate_comment, submit_review, resolve_thread
```

#### Scenario: A review session
- **WHEN** a review session has a task in its environment
- **THEN** the seat still decides its tools and gives it no task tool

#### Scenario: The reviewer listing
- **WHEN** the pull request reviewer seat lists its tools
- **THEN** it has its eleven tools and no task or message tool

### Requirement: Eight tools of the reviewer seat
The pull request reviewer seat SHALL have eight tools.

#### Scenario: The count
- **WHEN** the reviewer seat lists its tools
- **THEN** there are eight

### Requirement: Diff of a request
`get_diff` on a request SHALL read `/v1/pull-requests/{id}/diff`.

#### Scenario: A diff
- **WHEN** a reviewer reads the diff
- **THEN** the call goes to that route

### Requirement: Diff since a commit
`since` SHALL narrow the diff of a request to the commits after that sha.

#### Scenario: A later round
- **WHEN** a reviewer gives `since`
- **THEN** the diff holds only the later commits

### Requirement: Diff statistics of a request
`stat` SHALL give the changed files with their line counts.

#### Scenario: Statistics
- **WHEN** a caller sets `stat`
- **THEN** it gets files and line counts

### Requirement: Diff of one file
`path` SHALL read the diff of one file.

#### Scenario: One file
- **WHEN** a caller gives `path`
- **THEN** it gets the diff of that file

### Requirement: URL encoding of the diff query
The query of the diff SHALL be URL-encoded.

#### Scenario: A path with special characters
- **WHEN** `path` holds such a character
- **THEN** the query is encoded

### Requirement: submit_review
`submit_review` SHALL take one round: an `event` of `request_changes` or `comment`,
and the new inline `comments` of the round, each with `path`, `line`, `body` and a
`priority` of `P0`, `P1` or `P2`.

#### Scenario: A review
- **WHEN** a reviewer submits a round
- **THEN** the call goes to the route of the request of the session

### Requirement: resolve_thread
`resolve_thread` SHALL take one `comment_id` of a thread that the seat opened, once
a push fixed it.

#### Scenario: A fixed thread
- **WHEN** a push fixed a thread
- **THEN** the reviewer resolves it

### Requirement: No task or message tool of the reviewer
The pull request reviewer seat SHALL have no task tool and no message tool: the
task that a review operation gives the session is that of the daemon
(`reviewing-a-request`, "Session of a review task"), so the session has no step
or task to write to, and the user reaches it through its console.

#### Scenario: The listing
- **WHEN** the reviewer lists its tools
- **THEN** it has no task or message tool

### Requirement: No approval or merge tool
No tool SHALL approve or merge: the user does.

#### Scenario: A review
- **WHEN** a review is submitted
- **THEN** it approves and merges nothing

### Requirement: Addition of a reviewer tool
A tool SHALL be added to the reviewer seat by naming it in the tool list of that
seat beside its tool definition.

#### Scenario: A new tool
- **WHEN** a tool is not in the list of the seat
- **THEN** the seat does not see it

### Requirement: Routes of the reviewer tools
Each reviewer tool SHALL call a route under `/v1/pull-requests/{id}` that the daemon
accepts from the own sessions of the request alone.

#### Scenario: The routes
- **WHEN** the reviewer reads the diff, submits a review, reports, resolves or
  escalates
- **THEN** each call goes to the request of the session

### Requirement: Tools of the pull request keeper seat
A session with `ARIADNE_PULL_REQUEST_ID` set and seat `keeper`
(`babysitting-a-request-by-hand`), on a request of the user's own asked for by
hand, SHALL list these tools:

```
get_pull_request, get_diff, list_comments, get_comment, reply_comment,
escalate_comment
```

#### Scenario: The keeper listing
- **WHEN** the keeper lists its tools
- **THEN** it has six request tools

### Requirement: Six tools of the keeper seat
The pull request keeper seat SHALL have six tools.

#### Scenario: The count
- **WHEN** the keeper seat lists its tools
- **THEN** there are six

### Requirement: No task or message tool of the keeper
The keeper seat SHALL have no task tool and no message tool, the same as the
reviewer: it has no task or staffed agent to write to, and the user reaches it
through its console.

#### Scenario: The listing
- **WHEN** the keeper lists its tools
- **THEN** it has no task or message tool

### Requirement: No resolve or review of the keeper
The keeper seat SHALL resolve no thread and submit no review: those stay with the
reviewer seat alone.

#### Scenario: The listing
- **WHEN** the keeper lists its tools
- **THEN** it has no resolve or review tool

### Requirement: Tools of the explainer seat
A session of seat `explainer` (`explanations`), on a task or on a request, SHALL
list `get_diff` and `submit_explanation` (`steps`, each a `title`, a `body` and
its `anchors` of `path`, `start_line`, `end_line` and `side`).

#### Scenario: An explanation
- **WHEN** the explainer reads its change and submits
- **THEN** its steps go to the daemon

### Requirement: Two tools of the explainer seat
The explainer seat SHALL have two tools.

#### Scenario: The count
- **WHEN** the explainer lists its tools
- **THEN** there are two

### Requirement: Supplement of the explainer
The supplement of the explainer SHALL name both of its tools.

#### Scenario: The supplement
- **WHEN** the explainer gets its supplement
- **THEN** it names both calls

### Requirement: Explanation skill left out of list_skills
`list_skills` SHALL never list the skill of the explainer
(`skills-and-staffed-agents`, "Skills that list_skills leaves out").

#### Scenario: The catalog
- **WHEN** the skill catalog is read
- **THEN** the explainer skill is not in it

### Requirement: Diff statistics on a task
`get_diff` SHALL take `stat` and `path` on a task as well.

#### Scenario: A task diff
- **WHEN** an agent gives `stat` or `path` on a task
- **THEN** the tool takes them

### Requirement: Refusal of a tool outside the seat
A call to a tool outside the list of the seat SHALL be refused by name rather than
forwarded.

#### Scenario: A foreign tool
- **WHEN** an agent calls a tool of another seat
- **THEN** it is refused by name

### Requirement: STE of refusals
The wording of that refusal, and the own refusal or built result string of a
tool, SHALL hold to the two readable STE rules
(`prompts-and-simplified-technical-english`, "Simplified Technical English of
shipped texts").

#### Scenario: The strings
- **WHEN** each refusal and result string is read
- **THEN** it is Simplified Technical English

### Requirement: Own task by default
A tool with no task in scope SHALL take the own task of the session.

#### Scenario: No task argument
- **WHEN** a tool is called with no task
- **THEN** it takes the task of the session

### Requirement: No task to take
Where there is no task argument and no task of the session, a tool SHALL refuse with
an instruction to pass one.

#### Scenario: A session with no task
- **WHEN** neither is there
- **THEN** the tool asks for a task

### Requirement: Refusal of the daemon
A 4xx refusal of the daemon, such as a transition that the task cannot make or a
column that a session is not the agent of, SHALL come back as bad parameters that
carry the sentence of the daemon, not as a server failure.

#### Scenario: A refused call
- **WHEN** the daemon refuses a call
- **THEN** the agent gets the words of the daemon

### Requirement: Cache hints of the listing
The tool listing SHALL carry cache hints (fresh for 0 ms, private to this session),
because clients of protocol 2026-07-28 reject a listing without them and the tools
then silently never load.

#### Scenario: A listing
- **WHEN** a client lists the tools
- **THEN** the listing carries the hints

### Requirement: Skills of list_skills
`list_skills` SHALL list only skills that can staff a task agent.

#### Scenario: Seat skills
- **WHEN** the catalog is read
- **THEN** it leaves out the orchestrator and review session skills

### Requirement: Fields of a listed skill
`list_skills` SHALL give the name and the one-line summary of each skill and nothing
else. The document is what the agent staffed on the skill reads; an orchestrator
that chooses between skills reads the line.

#### Scenario: A listing
- **WHEN** the catalog is read
- **THEN** each skill has a name and a summary only

### Requirement: Seat skills in the API and CLI
The own skill of the orchestrator and that of the review session SHALL stay
available through the API and CLI, but are not a task staffing choice.

#### Scenario: The API
- **WHEN** a user reads the skills through the API
- **THEN** both skills are there

### Requirement: Babysit skill in the list
`pr-babysit` SHALL list beside the others, since it is a task skill.

#### Scenario: The catalog
- **WHEN** the catalog is read
- **THEN** `pr-babysit` is in it

### Requirement: Skill with no document
`list_skills` SHALL leave out a skill with no document, shipped, written, or
blank space only: the row of a dropped skill stays for the old staffing that
still names it (`skills-and-staffed-agents`, "Staffing of an ended task on a
dropped skill") and reads as empty, and the catalog never offers it as a fresh
choice.

#### Scenario: An empty document
- **WHEN** a skill has no document or one of blank space only
- **THEN** it is not listed

### Requirement: Skill with a document
A skill with a document, shipped or written, SHALL still list.

#### Scenario: A real document
- **WHEN** a skill has a written document
- **THEN** it is listed

### Requirement: Route of read_messages
The route behind `read_messages` SHALL NOT exist: it is gone
(`posts-to-a-session`).

#### Scenario: A client of the route
- **WHEN** a client calls the route that was behind `read_messages`
- **THEN** there is no such route

### Requirement: Writes between seats
`post_to_session` SHALL write between the seats (`posts-to-a-session`).

#### Scenario: A post
- **WHEN** a seat writes to another seat
- **THEN** it uses `post_to_session`

### Requirement: Offered values are taken
A value that the schema offers SHALL be a value that the tool takes. The schema that
an agent reads is derived from the parameter types, and the value that it sends back
is deserialized from them, so a spelling set on one of the two alone offers a word
and then refuses it.

#### Scenario: An offered value
- **WHEN** an agent sends a value from the schema
- **THEN** the tool takes it

### Requirement: No readiness tools
Readiness and draft promotion SHALL have no seat tools: the daemon owns both
(`pull-requests`, "No draft mark tool").

#### Scenario: A seat listing
- **WHEN** any seat lists its tools
- **THEN** it has no tool that marks a request ready

#### Scenario: Readiness in the seat lists
- **WHEN** the seat lists are read
- **THEN** they include readiness for agents and keepers alone

### Requirement: Compact results
Every tool result SHALL be compact JSON on one line.

#### Scenario: A result
- **WHEN** a tool answers
- **THEN** the JSON is one compact line

#### Scenario: A read of a task
- **WHEN** `get_task` answers
- **THEN** it has `steps` and no `usage`, `created_at` or `updated_at`

### Requirement: Left-out empty fields
A result SHALL leave out each object field whose value is `null`, an empty array or
an empty object, at every depth; `false`, `0` and a string stay.

#### Scenario: Nested empty fields
- **WHEN** a result has empty fields at any depth
- **THEN** they are dropped

#### Scenario: A null field of a task
- **WHEN** `pr_url`, `reason` or `merge_commit` is `null`
- **THEN** it is no field

### Requirement: Short write acknowledgement
A write SHALL answer a short acknowledgement, not the full task.

#### Scenario: A write
- **WHEN** a tool writes
- **THEN** it answers its short acknowledgement

### Requirement: Answer of step and retry writes
`complete_step`, `fail_step`, `fail_task`, `retry_task` and `cancel_task` SHALL
answer the `id`, `status` and `step` of the task.

#### Scenario: A retry
- **WHEN** a task is retried
- **THEN** the answer has those three fields

### Requirement: Answer of staffing writes
`create_task` and `update_task` SHALL answer the same three fields, and for each
agent its `step`, `model`, `effort` and `skills`.

#### Scenario: A created task
- **WHEN** a task is created
- **THEN** the answer has its standing and staffing

### Requirement: Host in the answer of create_task
`create_task` SHALL add the `host` of the task: the one that it names, or the one
that the daemon picked.

#### Scenario: A picked host
- **WHEN** the daemon picked a host
- **THEN** the answer has it

### Requirement: Answer of open_pull_request
`open_pull_request` SHALL answer the `id`, `status`, `step` and `pr_url` of the
task.

#### Scenario: An opened request
- **WHEN** the request opens
- **THEN** the answer has its URL

### Requirement: Answer of submit_explanation
`submit_explanation` SHALL answer the `status` of the explanation.

#### Scenario: A submission
- **WHEN** the steps are submitted
- **THEN** the answer has the status

### Requirement: Empty fields in descriptions
A tool description that names an empty field SHALL say that it is left out: a model
with no rank has no `rank` field.

#### Scenario: A model with no rank
- **WHEN** a model has no rank
- **THEN** it has no `rank` field

### Requirement: Order of a tool description
Every tool description SHALL say, in this order and only where the tool needs it:
what the tool does, when to call it and when not, the field that the agent fills by
name, and what the result holds.

#### Scenario: A description
- **WHEN** a description is read
- **THEN** its parts are in that order

### Requirement: Length of a tool description
A tool description SHALL stay under 300 characters, since five seats read their
listing on every session and small local models read it too.

#### Scenario: All descriptions
- **WHEN** the descriptions are read
- **THEN** none runs past 300 characters

### Requirement: Text of a parameter
A parameter text SHALL say what the value is and where it comes from. These rules of
the descriptions came from the refusals that real sessions got: `complete_step` with
no `reason`, `get_comment` with no `comment_id`, `get_pull_request` on a task with
no request.

#### Scenario: A parameter
- **WHEN** a parameter text is read
- **THEN** it says the value and its source

### Requirement: Reason in the step descriptions
`complete_step` and `fail_step` SHALL say "in `reason`".

#### Scenario: The descriptions
- **WHEN** both descriptions are read
- **THEN** each says it

### Requirement: Comment id in the comment descriptions
`get_comment`, `reply_comment` and `resolve_thread` SHALL say "by its
`comment_id`".

#### Scenario: The descriptions
- **WHEN** the three descriptions are read
- **THEN** each says it

### Requirement: Condition of get_pull_request
The description of `get_pull_request` SHALL say to call it on a task only after
`open_pull_request`.

#### Scenario: The description
- **WHEN** an agent reads it
- **THEN** it learns the condition

### Requirement: Every round in submit_review
The description of `submit_review` SHALL say to call it once every round, and that a
round with nothing new sends an empty `body` and no `comments`, so nothing is
posted.

#### Scenario: A quiet round
- **WHEN** the description is read
- **THEN** it names the quiet submit

#### Scenario: Start of the body
- **WHEN** the `body` text of `submit_review` is read
- **THEN** it starts "Start with `Reviewed <sha>.` on its own line."

### Requirement: Corrected call of submit_review
The description of `submit_review` SHALL say that a call refused for a path or line
outside the diff is corrected and called again.

#### Scenario: A refused path
- **WHEN** a comment names a line outside the diff
- **THEN** the reviewer corrects it and calls again

### Requirement: End of the turn in step descriptions
`complete_step`, `fail_step` and `fail_task` SHALL end their description on "End
your turn after this call."

#### Scenario: The descriptions
- **WHEN** the three are read
- **THEN** each ends on that sentence

### Requirement: Result named by writes
Every write of the short acknowledgements (see "Short write acknowledgement") SHALL
name what it returns.

#### Scenario: A write description
- **WHEN** a write description is read
- **THEN** it names its result

### Requirement: Result fields of reads
`get_task`, `list_tasks`, `get_pull_request` and `list_comments` SHALL name the
fields of their result.

#### Scenario: list_tasks
- **WHEN** the description of `list_tasks` is read
- **THEN** it says "as a summary"

#### Scenario: A task list
- **WHEN** `list_tasks` answers
- **THEN** it reads every page of `GET /v1/tasks?parent=<task id>` with the id
  of its own task, then each subtask on `GET /v1/tasks/{id}`, and returns
  `steps`, the subflow of its step, once and the subtasks, oldest first, each
  with `id`, `title`, `status`, `step`, `depends_on`, `branch`, `pr_url`,
  `reason`, `stalled` and `agents`, with each agent as `get_task` gives it

#### Scenario: Fields a task list leaves out
- **WHEN** `list_tasks` answers
- **THEN** it holds no `description`, `usage`, timestamps or steps of each
  subtask

### Requirement: Ticket format of create_task
The ticket format SHALL stay that of the `orchestration` skill: `create_task` points
to "the ticket your skill lays out" and restates no section.

#### Scenario: The description
- **WHEN** `create_task` is read
- **THEN** it restates no section

### Requirement: Ranks in the Priority text
The text of `Priority` SHALL carry the three ranks of the `pr-reviewer` skill in its
words.

#### Scenario: The text
- **WHEN** the text is read
- **THEN** it says "The rank: P0 is a critical risk to behavior, data or security.
  P1 is a proven defect, an unmet requirement or a rule violation. P2 is an optional
  improvement."

### Requirement: Input of escalate_comment
`escalate_comment` SHALL take a `comment_id`, `rc-<n>` or `ic-<n>`, and a short
`reason`.

#### Scenario: An escalation
- **WHEN** a caller escalates a comment
- **THEN** it names the comment and a reason

### Requirement: Call of escalate_comment
`escalate_comment` SHALL post the trimmed reason to `POST
/v1/pull-requests/{id}/comments/{comment_id}/escalate` (`pull-requests`,
"Escalation tool").

#### Scenario: A reason
- **WHEN** a caller gives a reason with spaces around it
- **THEN** the trimmed reason goes to the escalate route of the comment

### Requirement: Empty escalation reason
`escalate_comment` SHALL refuse an empty reason before any call.

#### Scenario: An empty reason
- **WHEN** the reason is empty
- **THEN** it is refused with no call

### Requirement: No comment on the forge
The escalate call SHALL post no comment on the forge.

#### Scenario: An escalation
- **WHEN** a comment is escalated
- **THEN** the forge gets no new comment

### Requirement: Seats of escalate_comment
The agent seat, the keeper seat and the reviewer seat SHALL list `escalate_comment`
beside their request tools.

#### Scenario: The listings
- **WHEN** the three seats list their tools
- **THEN** each has `escalate_comment`

### Requirement: No escalate_comment of the orchestrator
The orchestrator seat SHALL NOT list `escalate_comment`.

#### Scenario: The orchestrator
- **WHEN** it lists its tools
- **THEN** `escalate_comment` is not there

### Requirement: Threads of the reviewer
The reviewer seat SHALL call `escalate_comment` on a thread that its own review
opened.

#### Scenario: A disputed thread
- **WHEN** the keeping agent disputes a thread of the review
- **THEN** the reviewer escalates it

### Requirement: Refusal of other comments
The daemon SHALL refuse the escalation of any other comment by the reviewer
(`pull-requests`, "Escalation of another comment by a reviewer",
`reviewing-a-request`, "Other comments refused to a review session").

#### Scenario: A foreign comment
- **WHEN** the reviewer escalates a thread that it did not open
- **THEN** the daemon refuses

### Requirement: Escalation in Needs attention
The user SHALL see the escalated thread in Needs attention (`needs-attention`,
"Item for an escalated thread").

#### Scenario: An escalation
- **WHEN** a thread is escalated
- **THEN** it shows in Needs attention

### Requirement: Host of create_task
`create_task` SHALL take an optional `host`: `local` or the `name` of a `ready`
host. An orchestrator whose own task is a far one gives none: each subtask runs
where its parent runs (`hosts`, "Named host under a far task").

#### Scenario: The schema
- **WHEN** `create_task` is read
- **THEN** it offers `host`

#### Scenario: An orchestrator on a worker
- **GIVEN** a task that runs on `box` for another daemon
- **WHEN** its orchestrator calls `create_task` with the name of another host
- **THEN** it gets the refusal of the daemon, and no subtask is made

### Requirement: Host sent to the daemon
`create_task` SHALL send that host as the `host` field of the create request
(`goal-and-task-lifecycle`, "Far task on a named host").

#### Scenario: A given host
- **WHEN** a host is given
- **THEN** it is sent to the daemon

### Requirement: No host given
A call with no `host` SHALL send none, so the daemon places the task when it can
start, and the answer gives no host name until then. The placement follows these
rules:

```
hosts, "Placement of a task that names no host", "Eligible host", "Ranking of eligible
  hosts", "Active tasks of a host", "Create that no host can run", "Host pending
  flag", "Inputs of a placement"
```

#### Scenario: No host
- **WHEN** no host is given
- **THEN** none is sent

### Requirement: Refusal of a named host
The daemon SHALL refuse a named host that cannot run the task (`hosts`, "Host
check before a far task", "Skill that the far host lacks", "Model that the far
host does not list", "Effort that the far host lacks").

#### Scenario: A host that cannot run the task
- **WHEN** the named host cannot run it
- **THEN** the create is refused

### Requirement: Refusal when no host can run
The daemon SHALL refuse a create that no host can run (`hosts`, "Create that no
host can run").

#### Scenario: No eligible host
- **WHEN** no host can run the task
- **THEN** the create is refused

### Requirement: Host refusal in the tool
The tool SHALL give the refusal of the daemon.

#### Scenario: A refused create
- **WHEN** the daemon refuses
- **THEN** the agent gets that refusal

### Requirement: Writes to legacy mirrors
For legacy mirrors, the daemon SHALL route `update_task`, `retry_task`, `cancel_task`
and `switch_session` for a sent far task to its host.

#### Scenario: A far write
- **WHEN** a far task is retried
- **THEN** the daemon sends it to the host of the task

### Requirement: Host not ready
A host that is not `ready` SHALL refuse the write by name and status.

#### Scenario: An offline host
- **WHEN** the host of a far task is not ready
- **THEN** the refusal names the host and its status

### Requirement: Columns of a remote task
`get_task` of a remote task SHALL read its saved workflow columns from the task
context (`http-api-event-stream-and-usage`), and requires no read of its parent.

#### Scenario: A remote task
- **WHEN** a remote task is read
- **THEN** its saved steps are `steps`, with no fetch of the parent

### Requirement: Tools on remote tasks
Existing source MCP task tools SHALL also operate through references for new remote
tasks, by these rules:

```
hosts, "Protocol of new remote tasks", "Conditions of an authorization",
  "Failure request for a failed dependency", "Referenced tasks in source views",
  "Worker resolution by daemon ID", "Freshness of references", "No stored agent
  messages", "Cancel intent", "Usage of far subtasks"
```

#### Scenario: A source tool
- **WHEN** the source uses a task tool on a remote task
- **THEN** it works through the reference

### Requirement: Ids in tool addresses
Tool addresses SHALL retain the task ID and the staffing IDs of the worker.

#### Scenario: A remote task
- **WHEN** a tool names a remote task
- **THEN** it uses the same ids

### Requirement: Source dependency failures
Source dependency control failures SHALL remain visible through source reads.

#### Scenario: A failed dependency
- **WHEN** a dependency control fails
- **THEN** a source read shows it

### Requirement: Task with no workflow
The agent of a task with no workflow SHALL call `complete_step` and `fail_step`
with no column (`goal-and-task-lifecycle`, "Optional workflow").

#### Scenario: A finish
- **WHEN** the agent of such a task calls `complete_step`
- **THEN** the task finishes

#### Scenario: A retry
- **WHEN** a failed task with no workflow is retried
- **THEN** it runs again

### Requirement: set_title seats
The orchestrator and task agent seats SHALL offer `set_title`.

#### Scenario: The listings
- **WHEN** the two seats list their tools
- **THEN** each has `set_title`

### Requirement: Input of set_title
`set_title` SHALL take a `title` and infer the task ID from the session.

#### Scenario: A title
- **WHEN** an owning seat sets a title
- **THEN** the title goes to the subject of the session

### Requirement: Route of set_title
`set_title` SHALL call the corresponding title route
(`http-api-event-stream-and-usage`) and return the ID and title of the item.

#### Scenario: The answer
- **WHEN** the title is set
- **THEN** the answer has the id and the title

### Requirement: Title replacement
The daemon SHALL enforce which title the session can replace.

#### Scenario: A title that the session cannot replace
- **WHEN** the daemon refuses
- **THEN** the title stays

### Requirement: Posts of a task with no parent
`post_to_session` SHALL refuse an orchestrator recipient for an agent of a task
with no parent, which has no orchestrator (`posts-to-a-session`, "Orchestrator
of a post"). The refusal says that the task has no orchestrator.

#### Scenario: A post to an orchestrator
- **WHEN** the agent of `validate` of a task with no parent posts to
  `orchestrator`
- **THEN** it is refused, and the refusal says that the task has no orchestrator

#### Scenario: A post of a subtask
- **WHEN** an agent of a subtask posts to `orchestrator`
- **THEN** the agent of the fan-out step of its parent gets the post

### Requirement: create_task creates a subtask
MCP `create_task` SHALL create a subtask of the task of the calling
orchestrator, for its fan-out step, and nothing else (`goal-and-task-lifecycle`,
"Creation of a subtask"). It takes no parent and no workflow: the session gives
the first, and the subflow of the step gives the steps.

#### Scenario: A create
- **WHEN** the orchestrator of a task on its `plan` step calls `create_task`
- **THEN** the new task is a subtask of that task, for `plan`

#### Scenario: A parent that is on another step
- **GIVEN** a task that went back from `plan` to `review-spec`
- **WHEN** the agent of `plan` calls `create_task`
- **THEN** it is refused, and the refusal names the step that the task is on

### Requirement: Steps of a task in get_task
`get_task` SHALL read the steps of a task from the task itself (`workflows`,
"Saved steps of a task"): the subflow of its fan-out step for a subtask, and its
own saved steps for a task with no parent. No read of another record is needed
for them.

#### Scenario: A subtask
- **WHEN** an agent of a subtask of `plan` calls `get_task`
- **THEN** the steps are `develop`, `review` and `land`

#### Scenario: A task with no parent
- **WHEN** the agent of `validate` calls `get_task`
- **THEN** the steps are the five steps of `specification`
