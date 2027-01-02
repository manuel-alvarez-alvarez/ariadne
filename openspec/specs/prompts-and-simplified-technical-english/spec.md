# Prompts and Simplified Technical English Specification

## Purpose

Every word that Ariadne hands an agent: which layer owns it, who may edit it,
and the English that all of it is written in.

In scope:

- the layers of text: MCP instructions, system prompt, skill supplement, skill
  index and lifecycle briefing
- the word list that a shipped skill uses in place of an Ariadne word
- what each layer states
- which turn carries the system prompt on which agent
- rendering and placeholder validation
- the STE rules
- the size caps
- the handoff text that a session switch hands the new agent in place of the
  conversation that it cannot resume

Out of scope:

- the wording of any one procedure: that belongs to the spec of the thing that
  it describes (`planning-a-goal`, `workflows`)
- what a skill is (`skills-and-staffed-agents`)
- the switch itself (`acp-runtime`)

## Requirements

### Requirement: Three layers of agent text
Text SHALL reach an agent in three layers: the MCP server instructions, the system
prompt and the lifecycle briefing.

#### Scenario: A launched agent
- **WHEN** an agent is launched
- **THEN** it gets its text through these three layers

### Requirement: One layer for each rule
Each rule SHALL be stated in exactly one of the three layers.

#### Scenario: A rule of a briefing
- **WHEN** the briefings are compared
- **THEN** a rule is in one of them alone

#### Scenario: A rule of a seat
- **WHEN** the briefings are compared
- **THEN** a rule of a seat is in its own prompt alone, and no default repeats what
  the MCP server tells every session

### Requirement: MCP server instructions
Every session SHALL receive the MCP server instructions before its first prompt,
whatever its seat (`mcp-tool-surface`).

#### Scenario: A session of any seat
- **WHEN** a session starts
- **THEN** its MCP instructions arrive before the first prompt

### Requirement: Order of the MCP instructions
The MCP instructions SHALL hold the session rules first, then the seat text,
picked by the seat, then the supplement of each skill that the session loads (see
"Supplement of a skill and a seat"), then the index of those skills (see "Lines of the
skill index").

#### Scenario: Each seat
- **WHEN** the instructions of a seat are read
- **THEN** its seat text and its skill index come after the session rules

#### Scenario: A session with supplements
- **WHEN** a session loads a skill with a supplement
- **THEN** the supplement is between the seat text and the index

### Requirement: Content of the session rules
The session rules SHALL hold these rules:

```
- Ariadne is reached only through its tools
- a client which defers tools loads the ones it needs in one tool search first
- when a seat asks the user and how
- what turn text is for: a result, a question or a blocker
- how few turns to take
- how every check runs
- the English to write in
- no text carries a trailer
```

#### Scenario: A deferred tool
- **WHEN** a session reads its rules
- **THEN** it is told to load a deferred tool before it calls it

#### Scenario: Who waits on the user
- **WHEN** a session reads its rules
- **THEN** they state whether its seat works alone or waits on the user, and when
  it may ask anyway

### Requirement: Content of the system prompt
The system prompt SHALL hold the seat text, the supplements and the skill index
again: what a seat owes from its first read to the call that ends its work, what
Ariadne adds to each skill in this seat, then the skills that this agent was
staffed with (`skills-and-staffed-agents`).

#### Scenario: A seat prompt
- **WHEN** a session gets its system prompt
- **THEN** it carries what the seat owes and nothing of a skill

### Requirement: Skill of the orchestrator
For the orchestrator, the skills of the system prompt SHALL be the skills that
its agent is staffed on, as for each other step agent
(`skills-and-staffed-agents`, "Load of the orchestrator skill").

#### Scenario: An orchestrator session
- **WHEN** the session of the agent of the shipped `plan` step starts
- **THEN** it indexes the `orchestration` skill

### Requirement: Ways of the system prompt
The system prompt SHALL reach the agent through the MCP instructions, and as
`systemPrompt` or in a turn (see "System prompt capability").

#### Scenario: An agent with no system prompt
- **WHEN** an agent takes no system prompt
- **THEN** a turn and the MCP instructions carry it

### Requirement: Content of a lifecycle briefing
The lifecycle briefing SHALL carry the values of one task or column and what is
true of this moment only: the instructions of the column and the summary of the
column before it (`workflows`), who sent a post, the task that it names and
where to answer it (`posts-to-a-session`).

#### Scenario: A first column briefing
- **WHEN** an agent gets the first briefing of a column
- **THEN** it has a `Column:` line, no `Goal:` line and no `Dependencies:` line,
  and `Previous:` reads `none` where no column came before

#### Scenario: A return
- **WHEN** a task comes back to a column
- **THEN** the text reads `Resume "<task>" at <column>.`, then one of three
  sentences, then `Reason: <reason>`

#### Scenario: A fresh session back in a column
- **WHEN** a new session goes back to a column that was seen before
- **THEN** it gets the full briefing, with the report of the column before it,
  from a move earlier than the return, as `Previous:`, then the return with its
  reason one time

#### Scenario: Repository ids
- **WHEN** the orchestrator of a task gets its briefing
- **THEN** the briefing shows the path of the one repository, the base of the
  task (see "Base in a briefing"), and no repository id

#### Scenario: Request briefings
- **WHEN** a review, keeper or explainer briefing renders
- **THEN** it has no `Repo:` line and every placeholder that it names is filled

### Requirement: System prompt capability
The daemon SHALL read `agentCapabilities.sessionCapabilities.systemPrompt` from
the answer to `initialize`.

#### Scenario: An agent that advertises it
- **WHEN** the answer to `initialize` advertises `systemPrompt`
- **THEN** the daemon sends the system prompt as `systemPrompt`

### Requirement: System prompt of a capable agent
For an agent that advertises `systemPrompt`, `session/new`, `session/resume` and
`session/load` SHALL carry the system prompt as `systemPrompt`, in `append` mode,
as one text block.

#### Scenario: A new session
- **WHEN** a capable agent starts a session
- **THEN** `session/new` carries the system prompt, and no turn does

#### Scenario: A resume and a load
- **WHEN** a capable agent resumes or loads a session
- **THEN** the call carries the system prompt again, and no turn does

### Requirement: Text of a resumed system prompt
A resume and a load SHALL send the text that the session got first, as its first
prompt recorded it; a session with no prompt yet sends the text of the launch.

#### Scenario: A session resumed before its first prompt
- **WHEN** a session with no prompt yet is resumed or loaded
- **THEN** it still gets the system prompt, and its trajectory records it

### Requirement: No copy in the turns of a capable agent
No turn of an agent that advertises `systemPrompt` SHALL carry a copy of the
system prompt, not the first one and not one after a model switch.

#### Scenario: A model switch
- **WHEN** a capable agent switches its model
- **THEN** its next turn carries no system prompt

### Requirement: Turns with the system prompt
For each other agent, the first turn of a launch and the first turn after a model
switch SHALL carry the system prompt ahead of their own text.

#### Scenario: The first turn and a switch
- **WHEN** an agent with no capability gets its first turn, or a turn after a
  model switch
- **THEN** that turn carries the system prompt first

#### Scenario: A claude agent with no capability
- **WHEN** a `claude-acp` agent does not advertise `systemPrompt`
- **THEN** it gets the system prompt the same way

#### Scenario: A resume of such an agent
- **WHEN** a resumed session of such an agent gets its first turn
- **THEN** that turn carries it again

### Requirement: Turns without the system prompt
Each other turn of such an agent SHALL carry its own text alone.

#### Scenario: A nudge
- **WHEN** such an agent gets a later nudge
- **THEN** the nudge reaches it word for word

### Requirement: No system prompt on a slash command
A slash command that the agent offers SHALL never carry the system prompt
(`acp-runtime`).

#### Scenario: A resume after commands alone
- **WHEN** a resumed session got slash commands only
- **THEN** its next turn carries the system prompt

### Requirement: System prompt on a relaunch
A relaunch of a session of an agent without the capability is a new launch, so
its first turn SHALL carry the system prompt again.

#### Scenario: A relaunch
- **WHEN** the daemon relaunches such a session
- **THEN** the first turn carries the system prompt

### Requirement: No system prompt on a reconnect
A daemon that reconnects to a running agent is no new launch: after a first
prompt, it SHALL send no system prompt.

#### Scenario: A reconnect
- **WHEN** the daemon reconnects to a running agent that got a prompt
- **THEN** no turn carries the system prompt

### Requirement: System prompt of a restart
A restart with `session/new`, such as after a failed resume or a session switch,
is a new session: it SHALL get the system prompt again, by the path of its agent.

#### Scenario: A failed resume
- **WHEN** a resume fails and the daemon starts a new session
- **THEN** the agent gets the system prompt again

### Requirement: No switch for the system prompt path
No setting SHALL turn the `systemPrompt` path off.

#### Scenario: A capable agent
- **WHEN** an agent advertises `systemPrompt`
- **THEN** no configuration stops the daemon from using it

### Requirement: MCP instructions as a second copy
The MCP instructions SHALL be a second copy of the system prompt, not the only
one, because no adapter is proven to keep them in its real system prompt through
a compaction. claude-agent-acp hands them to the model as a user-role attachment,
and no such section could be shown for `codex-acp` or `opencode`.

#### Scenario: A compaction
- **WHEN** an agent compacts its context
- **THEN** the system prompt does not depend on the MCP instructions alone

### Requirement: One system prompt for each seat
The system prompt SHALL be that of the code, one text for each seat.

#### Scenario: Two agents of one seat
- **WHEN** two agents have the same seat
- **THEN** they run under the same seat text

### Requirement: Skills as the only difference in a seat
Nothing that an agent runs under SHALL carry a lifecycle text of its own: what
makes one agent differ from another in the same seat is the skills that it holds.

#### Scenario: Two columns
- **WHEN** two column agents hold different skills
- **THEN** only their skills differ

### Requirement: No playbook step in a seat text
No seat text SHALL carry a playbook step.

#### Scenario: The orchestrator prompt
- **WHEN** the orchestrator seat text is read
- **THEN** it has no playbook step and no call of one

### Requirement: Phases of the orchestrator
The phases of the orchestrator SHALL be the `orchestration` skill
(`skills-and-staffed-agents`, "Steps of orchestration"), in plain words.

#### Scenario: The phases
- **WHEN** the `orchestration` skill is read
- **THEN** it has the phases in order: it splits the work, staffs the tasks,
  passes the work and attends the tasks

#### Scenario: Plain words
- **WHEN** the skill is read
- **THEN** it names no Ariadne word

### Requirement: Orchestrator seat text
The orchestrator seat text SHALL keep only what no skill edit may take away: no
code is written and no file is changed, no open point of the specification is
decided alone, and the user is asked only when a subtask cannot go on.

#### Scenario: A spec of an agent
- **WHEN** an agent asks the orchestrator to change or to settle a requirement
  of the specification
- **THEN** the orchestrator decides nothing alone: it returns the work with
  `fail_step`

### Requirement: Ties of the orchestrator seat text
The orchestrator seat text SHALL tie the plain words of its skills: a stage is a
column, your instructions are the briefing, the report is the column report, to
pass the work is `complete_step`, and to return the work is `fail_step` (see
"Every plain word tied").

#### Scenario: The orchestrator reads its skill
- **WHEN** the skill says "stage"
- **THEN** the seat text says that it is a column

#### Scenario: The step calls
- **WHEN** the skill says to pass the work or to return it
- **THEN** the seat text names `complete_step` and `fail_step`

### Requirement: Agent seat text
The `agent` seat text SHALL be the one text that the agent of every column runs
under, with these parts:

```
- work in the task's worktree and on the current column
- read its skills
- what `complete_step`, `fail_step` and `fail_task` are for
- when to call `get_task`
- the `reason` field of the report in `complete_step` and `fail_step`
- a turn ends only with a step call, a blocker post or a question, and a turn
  with none of them stalls the task
- the ban on `--no-verify` and `-n`
- the ties of the plain words
```

#### Scenario: The three task calls
- **WHEN** the agent seat text is read
- **THEN** it names what the three calls are for, bans `--no-verify` and `-n`, and
  names `reason` as the field of the report and `body` as the field of a post

#### Scenario: The agreed texts
- **WHEN** the five seat texts, the explainer briefing and the end of the keeper
  briefing are compared with the agreed text
- **THEN** they ship word for word

### Requirement: Work of a column in its skill
What a column does, such as build, review, merge or keep a request, SHALL be said
by its skill.

#### Scenario: A review column
- **WHEN** a column reviews
- **THEN** its skill says how

### Requirement: Reviewer seat text
The `reviewer` seat text SHALL be that of the pull request review session
(`reviewing-a-request`, "Seat text of the reviewer").

#### Scenario: A review session
- **WHEN** a pull request review session starts
- **THEN** it runs under the `reviewer` seat text

### Requirement: Content of the reviewer seat text
The `reviewer` seat text SHALL state the explicit ask, all authors, no required
GitHub assignment, and drafts (`reviewing-a-request`, "Review on an explicit
ask"), its detached worktree, and that it commits and pushes nothing.

#### Scenario: The reviewer text
- **WHEN** the `reviewer` seat text is read
- **THEN** it has these statements

### Requirement: Omissions of the reviewer seat text
The `reviewer` seat text SHALL name neither its skill, which the skill index does
for every seat, nor the end of its turn, which its briefing and the news prompt
each end on.

#### Scenario: The reviewer text
- **WHEN** the `reviewer` seat text is read
- **THEN** it names no skill and no end of turn

### Requirement: Keeper seat text
The `keeper` seat text SHALL be that of the session that keeps a request of the
user's own, asked for by hand (`babysitting-a-request-by-hand`).

#### Scenario: A keeper session
- **WHEN** a keeper session starts
- **THEN** it runs under the `keeper` seat text

### Requirement: No tie in the request seat texts
Neither the `reviewer` nor the `keeper` seat text SHALL tie a plain word: one
block of their session rules does (see "Tie block of the request seats").

#### Scenario: The request seats
- **WHEN** the two seat texts are read
- **THEN** neither ties a plain word

### Requirement: Explainer seat text
The `explainer` seat text SHALL be that of the session that explains one change
(`explanations`). It says what the user picked and when the session ends, and it
ties no word.

#### Scenario: An explainer session
- **WHEN** an explainer session starts
- **THEN** its seat text says what was picked and when it ends

### Requirement: Explainer skill
The `explainer` skill SHALL say how to read and explain, and that the session
writes nothing.

#### Scenario: The explainer skill
- **WHEN** an explainer reads its skill
- **THEN** it learns to read and explain, and to write nothing

### Requirement: Explainer briefing
The briefing of an explainer SHALL name the change and say to explain it.

#### Scenario: An explainer briefing
- **WHEN** an explanation starts
- **THEN** the briefing names the change

### Requirement: Lines of the skill index
The skill index SHALL be one line for each skill: its name, the summary that its
frontmatter states, and the path of its document in the run directory.

#### Scenario: A staffed agent
- **WHEN** an agent has skills
- **THEN** the index adds one line for each, and each path holds the document

### Requirement: Read instruction of the skill index
The skill index SHALL give the instruction to read a document before doing the
work that it covers.

#### Scenario: An agent with a skill
- **WHEN** an agent reads its index
- **THEN** it is told to read the document before that work

### Requirement: Path of a skill document
The path of a skill document SHALL resolve through the `skills` folder of the
run directory, linked onto the shared home copy of the daemon
(`skills-and-staffed-agents`), so that a broad set of skills costs an agent a
few lines rather than a few pages.

#### Scenario: A path of the index
- **WHEN** an agent opens a path of the index
- **THEN** it reads the document through the run directory

### Requirement: Shared skill document
An agent SHALL read the shared document when it opens this path, so that a later
sync can change what a running agent reads.

#### Scenario: A sync during a run
- **WHEN** a sync changes a skill while an agent runs
- **THEN** the next read of the agent gets the new document

### Requirement: Skill index of the MCP server
The launcher SHALL hand the skill index to the MCP server as
`ARIADNE_SKILL_INDEX`.

#### Scenario: A launch
- **WHEN** an agent is launched
- **THEN** its MCP server has `ARIADNE_SKILL_INDEX`

### Requirement: Skill files of each CLI
The way that each CLI is pointed at the skill files SHALL be that of
`agent-launch`.

#### Scenario: A launched CLI
- **WHEN** a CLI is launched with skills
- **THEN** it is pointed at them as that spec says

### Requirement: One owner for each shared rule
A rule that every seat shares SHALL have one owner, and no other text repeats it.

#### Scenario: Each shared rule
- **WHEN** the texts are searched for a shared rule
- **THEN** it is in its owner alone

### Requirement: Owner of asking the user
Asking the user SHALL be owned by the session rules, picked by seat, with no
tool description that repeats it (`mcp-tool-surface`, "Questions of the
orchestrator", "Questions of a column agent").

#### Scenario: Only the orchestrator asks
- **WHEN** the session rules of each seat are read
- **THEN** the orchestrator is told to ask the user only when a subtask cannot
  go on
- **AND** the agent is told to ask where its skill says, or where the task
  cannot go on, and no other seat is told to ask

### Requirement: Owner of the worktree rule
Working in the task's worktree and on the current column SHALL be in the `agent`
seat text alone; no column's skill repeats it.

#### Scenario: A column skill
- **WHEN** the skills are read
- **THEN** none repeats it

### Requirement: Owner of the planning rules
Of the three rules of the orchestrator seat text (see "Orchestrator seat text"),
the rule that no code is written and no file is changed SHALL be in that text
alone. The `orchestration` skill SHALL state its phases and the two other rules:
no open point of the specification is decided alone, and the user is asked only
when a subtask cannot go on (`skills-and-staffed-agents`, "Questions in
orchestration").

#### Scenario: The orchestration skill
- **WHEN** the skill is read
- **THEN** it says to ask the user only when a subtask cannot go on, and to
  decide no point of a wrong specification
- **AND** it does not have the rule that no code is written and no file is
  changed

### Requirement: Calls of the orchestration phases
The calls of each `orchestration` phase and the model rules SHALL be in the
orchestrator seat's `orchestration` supplement alone, in the order of the phases
(`planning-a-goal`, "Steps of the supplement"):

```
list_hosts, list_skills, list_models; create_task with depends_on and brief;
complete_step to pass the step, which starts the subtasks; get_task before a
post; post_to_session; each question that an agent sends for the user is asked
of the user, and the answer is posted back to that agent; retry_task;
update_task; cancel_task; switch_session; fail_step where the specification
cannot be built
model rules: the column ranks, local, and different ACP agents for the coding
and review columns
```

#### Scenario: Each step
- **WHEN** the supplement is read
- **THEN** it holds the call of each step in order

#### Scenario: The host, rank and agent rules
- **WHEN** the orchestrator staffs a task
- **THEN** it leaves the host to the daemon, staffs each column on its rank, and
  uses independent providers for coding and review

#### Scenario: A question and a spec
- **WHEN** an agent sends a question for the user
- **THEN** the orchestrator reads the task with `get_task`, asks the user, and
  posts the answer back

#### Scenario: No plan call
- **WHEN** the supplement is read
- **THEN** it names no `read_plan`, no `write_plan` and no `complete_goal`

### Requirement: Owner of ending a turn after a call
Ending the turn after a call SHALL be in the `complete_step`, `fail_step`,
`fail_task` and `post_to_session` descriptions, and in no supplement.

#### Scenario: A plan write
- **WHEN** the orchestrator passes its step with `complete_step`
- **THEN** the description of that tool tells it to end its turn

### Requirement: Owner of how a check runs
How a check runs SHALL be in the session rules: in the foreground, split by crate,
logged outside the worktree, its failures alone printed, never polled.

#### Scenario: The skills
- **WHEN** the skills are read
- **THEN** none repeats how a check runs

### Requirement: Checks of a skill
A skill SHALL say only which checks it runs: the checks of what it changed.

#### Scenario: A skill that changes code
- **WHEN** the skill says its checks
- **THEN** they are those of what the task changed, and no whole suite

### Requirement: Whole suite at a push
The hooks of the repository SHALL run its whole suite at a push.

#### Scenario: A push
- **WHEN** a branch is pushed
- **THEN** the hooks run the whole suite

### Requirement: Push before the fast-forward of a merge
The merge skill SHALL push before it fast-forwards (`workflows`).

#### Scenario: A landing
- **WHEN** the merge skill lands a task
- **THEN** it squashes onto the merge base, guards before the push, and pushes
  before it fast-forwards

#### Scenario: A late squash
- **WHEN** another landing put work on the base branch
- **THEN** a late squash keeps it

### Requirement: Owner of the trailer rule
The rule that no text carries a trailer SHALL be in the session rules.

#### Scenario: A commit
- **WHEN** an agent writes a commit
- **THEN** the session rules forbid a trailer

### Requirement: Owner of never polling a request
Never polling a request SHALL be in the session rules of the `agent`, `reviewer`
and `keeper` seats alone, which say that Ariadne wakes the session with the news
of the request (`pull-requests`, `workflows`) instead.

#### Scenario: A seat with a request
- **WHEN** such a seat reads its rules
- **THEN** it is told that Ariadne wakes it

### Requirement: No timer in a skill
No skill SHALL name a timer or a poll.

#### Scenario: Every skill
- **WHEN** the skills are read
- **THEN** none names a timer or a poll

### Requirement: Owner of the column reports
The column report that a column ends on, and the return report that a column is
sent back with, SHALL be in the `complete_step` and `fail_step` descriptions
alone (`mcp-tool-surface`, "Owner of the column report", "Owner of the return
report").

#### Scenario: The step tools
- **WHEN** the descriptions of the two tools are read
- **THEN** they define their reports

### Requirement: No report field in a skill
No skill SHALL restate a field of either report; `coding` and `merge` name their
own report only as "the report", and `pr-babysit` names no report.

#### Scenario: The merge supplement
- **WHEN** the merge supplement is read
- **THEN** it names `reason` for its report, and the skill says "the report"

### Requirement: Owner of the stop rule
Stopping a fix loop SHALL be in the agent seat text alone, which stops an agent
after three failed attempts at one fix.

#### Scenario: Three failed attempts
- **WHEN** one fix failed three times
- **THEN** the agent stops, as the seat text says, and no skill repeats it

### Requirement: One tie for each word in a seat
What a plain word of a shipped skill stands for in Ariadne SHALL be in the text of
each seat whose skills say it (see "Every plain word tied"), with one tie for each
word in each seat.

#### Scenario: A plain word of a skill
- **WHEN** the texts of a seat are read for a plain word that its skills say
- **THEN** one tie states what the word stands for

### Requirement: Ties of the agent seat text
The agent seat text SHALL tie these words:

```
requester           the orchestrator of a subtask, or the user for a task with
                    no parent (see "Requester by the parent of a task")
stage               a column
report              the column report
`complete_step`     sends the report and passes the work
`fail_step`         returns the work
update              news
```

#### Scenario: Each plain word
- **WHEN** the agent seat text is read
- **THEN** it binds each plain word of the word list

### Requirement: Primary checkout of the merge supplement
The `merge` supplement of the agent seat SHALL tie the primary checkout to the
`Repo:` path.

#### Scenario: A merge column
- **WHEN** an agent of the merge skill reads its supplement
- **THEN** the primary checkout is the `Repo:` path

### Requirement: Repo placeholder of the babysit supplement
The `pr-babysit` supplement of the agent seat SHALL name `<repo>` as the `Repo:`
path: it says "`<repo>` is the `Repo:` path."

#### Scenario: The placeholder
- **WHEN** an agent reads the supplement
- **THEN** `<repo>` has a meaning

### Requirement: Tie block of the request seats
The `reviewer` and `keeper` seats SHALL tie their words in one block of their
session rules, written one time for both:

```
requester           the user
stage               one turn
report              the request body
update              news
primary checkout    the repository path from `get_pull_request`
```

Only the end of work differs by seat.

#### Scenario: The shared block
- **WHEN** the session rules of each seat are read
- **THEN** the reviewer and keeper read one block, and no other seat reads it

### Requirement: End of work of the reviewer
The `reviewer` seat SHALL send the report, pass the work or return the work by
submitting the round with `submit_review`.

#### Scenario: A finished round
- **WHEN** a reviewer finishes a round
- **THEN** it submits it with `submit_review`

### Requirement: End of work of the keeper
The `keeper` seat, which lists no call that delivers work, SHALL write the result
in its turn text.

#### Scenario: A finished turn
- **WHEN** a keeper finishes its work
- **THEN** its turn text has the result

### Requirement: Calls of code-review for a column agent
Which call reads the whole change and which calls return and pass the work for
`code-review` in the `agent` seat, `get_diff`, `fail_step` with the return report
and `complete_step` with the verdict, SHALL be in the `code-review` supplement of
that seat alone.

#### Scenario: A review column
- **WHEN** a review column's agent is launched
- **THEN** the `code-review` supplement is in its system prompt and its MCP
  environment, with these three rules

#### Scenario: A develop column
- **WHEN** a develop column's agent is launched
- **THEN** it gets no `code-review` supplement

### Requirement: Calls of a review session
How a review session reads a request and its diff, answers and resolves a thread,
escalates one and submits a round SHALL be in the `pr-reviewer` supplement of the
`reviewer` seat alone:

```
get_pull_request, get_diff with `since`, list_comments, reply_comment,
resolve_thread, escalate_comment, and submit_review with the event `comment`
and the `title` field
a step call that another skill names is that of the task seat
```

#### Scenario: The supplement
- **WHEN** a review session reads its supplement
- **THEN** it holds the request, diff, thread and submit calls

### Requirement: Code-review supplement of the reviewer seat
That a review session posts each `code-review` finding as `pr-reviewer` says, and
that `pr-reviewer` ends the round, SHALL be in the `code-review` supplement of the
`reviewer` seat alone, which names no step call.

#### Scenario: A reviewer with code-review
- **WHEN** a reviewer loads `code-review`
- **THEN** its supplement hands the round to `pr-reviewer` and names no step call

### Requirement: Calls of an explainer
How an explainer reads the diff and submits its steps, `get_diff` with its two
filters and `submit_explanation`, SHALL be in the `explainer` supplement of the
`explainer` seat alone.

#### Scenario: The explainer supplement
- **WHEN** an explainer reads its supplement
- **THEN** it holds both calls

### Requirement: Calls of the merge supplement
For `merge`, the `merge_commit` value of the call that passes the work,
`complete_step`, and the `fail_step` call for a failed check SHALL be in the
`merge` supplement of the `agent` seat alone.

#### Scenario: The merge supplement
- **WHEN** an agent reads the merge supplement
- **THEN** it holds the step calls that the skill dropped

### Requirement: Call of the conflict-resolution supplement
The call that ends the stage where no skill invoked `conflict-resolution`,
`complete_step`, SHALL be in the `conflict-resolution` supplement of the `agent`
seat alone.

#### Scenario: A conflict column
- **WHEN** an agent reads that supplement
- **THEN** it holds the call that ends the stage

### Requirement: Test first in the coding skill
`coding` SHALL use test-first development for a code behavior change: it runs the
new seam test failing before implementation.

#### Scenario: A behavior change
- **WHEN** a task changes behavior
- **THEN** the new test fails before the code is written

### Requirement: Verification of prose and refactors
Prose changes and behavior-preserving refactors SHALL use a verification that fits
their risk.

#### Scenario: A prose change
- **WHEN** a task changes only prose
- **THEN** no failing test is needed

### Requirement: Report of the coding skill
`coding` SHALL send the report that the `complete_step` description defines
(`mcp-tool-surface`), covering every criterion; the agent seat text owns the
call.

#### Scenario: A finished task
- **WHEN** `coding` ends
- **THEN** its report has one line for each criterion, and the skill names no
  field of the report

### Requirement: Report names of code-review
`code-review` SHALL name the report and the return report by name, and restate no
field of either.

#### Scenario: The review skill
- **WHEN** the skill is read
- **THEN** it names both reports and no field

### Requirement: Report as claims
`code-review` SHALL read the report as unverified claims before it pins the scope
to the diff.

#### Scenario: A reported result
- **WHEN** the report claims a result
- **THEN** the review reads it as unverified

### Requirement: Own checks of code-review
`code-review` SHALL then run itself the tests of the files that the diff changes,
and the checks that the rules of the repository name for the changed scope, or the
checks of the push hook where they name none.

#### Scenario: A change
- **WHEN** a review checks a change
- **THEN** it runs the tests, the lint and the format check of the changed files
  itself

### Requirement: One run of the tests of a verdict
`code-review` SHALL run the tests one time for the verdict.

#### Scenario: A verdict
- **WHEN** the skill forms its verdict
- **THEN** it ran the tests one time

### Requirement: Reuse of a reported result
`code-review` is an independent gate, not an audit of the report: a reported result
SHALL stand only for a check that it cannot run here, and only where the report
names its command, the reviewed revision and the result.

#### Scenario: A check outside the changed files
- **WHEN** a reported check is one that the review cannot run here
- **THEN** it reuses the result only with command, revision and result

### Requirement: No rerun of a held check
`code-review` SHALL never rerun a check whose result it already holds.

#### Scenario: A result in hand
- **WHEN** the review holds a result
- **THEN** it does not run that check again

### Requirement: Evidence with inspection
Evidence SHALL never replace code inspection, acceptance review or enforcement of
the rules of the repository.

#### Scenario: Green checks
- **WHEN** every check is green
- **THEN** the review still inspects the code, the criteria and the rules

### Requirement: Findings of the review skills
What a blocking or must-fix finding must name, and the cap on the rest, SHALL be
those of "Content of a must-fix finding" and "Cap of optional findings" in
`skills-and-staffed-agents`, for all three review skills alike.

#### Scenario: A review skill
- **WHEN** one of the three reports a finding
- **THEN** it follows that rule

### Requirement: Report of the other produce skills
Each other produce skill that ends its own column, `conflict-resolution`,
`documentation`, `research` and `spec-writing`, SHALL end on the report the same
way, naming it and restating none of its fields.

#### Scenario: A produce skill
- **WHEN** such a skill ends a stage
- **THEN** it names the report where it ends the stage

### Requirement: No tool name in the produce skills
`coding`, `documentation`, `research` and `spec-writing` SHALL say "the report" and
name no tool.

#### Scenario: The four skills
- **WHEN** the four skills are read
- **THEN** they name no Ariadne word and no tool, and have no supplement

### Requirement: Commit of the owned step
A skill SHALL carry only the commit of the step that it owns.

#### Scenario: A skill that commits
- **WHEN** a skill has a commit
- **THEN** it is the commit of its own step

### Requirement: Commit of the coding skill
`coding` SHALL commit the task that it built.

#### Scenario: A built task
- **WHEN** `coding` finishes
- **THEN** the task is committed

### Requirement: Commit on a return
A return from review SHALL add a new commit on top and amend nothing, since the
merge column squashes.

#### Scenario: A returned task
- **WHEN** a task comes back from review
- **THEN** `coding` adds a commit and amends nothing

### Requirement: Commit of the refactoring path
The refactoring path of `coding` SHALL commit the moves that it made.

#### Scenario: A refactor
- **WHEN** the refactoring path ends
- **THEN** one commit holds the moves

### Requirement: No amend of a pushed request
`pr-babysit` SHALL never amend a pushed request.

#### Scenario: A request update
- **WHEN** `pr-babysit` changes a pushed request
- **THEN** it does not amend

### Requirement: Commit of spec-writing
`spec-writing` SHALL commit the spec that it wrote one time, when no point is
open, under the commit rules of the repository and with no commit form of its
own. It asks nobody to agree first (`skills-and-staffed-agents`, "Commit of a
spec").

#### Scenario: An agreed spec
- **WHEN** no point is open and the spec is written
- **THEN** it is committed one time

### Requirement: Commit of the documentation skill
`documentation` SHALL check the page and commit it one time under the commit rules
of the repository.

#### Scenario: A checked page
- **WHEN** the page passes its check
- **THEN** it is committed one time

### Requirement: No slices of a task
No skill SHALL divide a task into slices or small commits.

#### Scenario: Every skill
- **WHEN** the skills are read
- **THEN** none divides a task

### Requirement: Briefings as constants of the code
The lifecycle briefings SHALL be constants of Ariadne, read from the code on every
launch and every resume.

#### Scenario: A resume
- **WHEN** a session is resumed
- **THEN** its briefing comes from the code

### Requirement: No stored briefing
No route SHALL read or write a lifecycle briefing, and no row holds one. Because
nothing is copied into the database, a reworded default reaches every session
started after it.

#### Scenario: A new release
- **WHEN** a default is reworded
- **THEN** each session started after it gets the new text

### Requirement: Scheduler notices as constants
The notice that an orchestrator gets when the scheduler moved an exhausted agent
to another model (`acp-runtime`) SHALL be one of these constants, and so is the
note that the first daemon prompt after a cancelled turn starts with
(`acp-runtime`, "Cancelled-turn note").

#### Scenario: A moved agent
- **WHEN** the scheduler moves an exhausted agent
- **THEN** the notice of the orchestrator comes from the code

### Requirement: Rendering of a briefing
A briefing SHALL be rendered by substituting `{name}` tokens.

#### Scenario: A default briefing
- **WHEN** a default briefing renders
- **THEN** it is its template with the values put in

### Requirement: Lenient rendering
Rendering SHALL be lenient by construction: an unknown token, an unclosed brace and
an empty template all render to something, and none of them fails a spawn.

#### Scenario: Broken syntax
- **WHEN** a template has broken syntax
- **THEN** it passes through

#### Scenario: An unknown placeholder
- **WHEN** a template names an unknown placeholder
- **THEN** it travels verbatim

#### Scenario: An empty template
- **WHEN** a template is empty
- **THEN** it renders to nothing

### Requirement: Placeholders of each kind
Each kind of briefing SHALL declare the placeholders that its builder fills in, and
a default that names one outside its list fails the suite.

#### Scenario: Every default
- **WHEN** the suite runs
- **THEN** every default names only placeholders that its kind can fill in

#### Scenario: Every allowed placeholder
- **WHEN** a placeholder is allowed
- **THEN** a builder passes it

### Requirement: Check of the placeholders
The placeholder check SHALL run over the defaults rather than at a save: nothing
hand-written reaches an agent any more, and every text is that of the code.

#### Scenario: A test run
- **WHEN** the defaults are checked
- **THEN** no save is needed

### Requirement: Kinds of briefing
The kinds of briefing SHALL be the orchestrator's briefing, resume and attention,
the prompt of an incoming post, the column briefing, the column return and the
resume of a column's agent.

#### Scenario: A kind
- **WHEN** the daemon renders a briefing
- **THEN** it is of one of these kinds

### Requirement: Kind of a post prompt
The incoming-post kind SHALL tag the prompt of a post (`posts-to-a-session`). A
post writes its own text, so no builder renders the template of that kind.

#### Scenario: A post
- **WHEN** a post reaches a session
- **THEN** its text is that of the post

### Requirement: Quiet nudge of a column agent
The resume of a column's agent, its quiet nudge
(`scheduler-attention-and-watchdogs`), SHALL say four things only: this is not a
new request, check whether the work is done, make the call that ends the column
or go on, and write no reply about the nudge itself.

#### Scenario: A nudge
- **WHEN** a column agent is nudged
- **THEN** the nudge says the four things

### Requirement: Simplified Technical English of shipped texts
Default texts, shipped skills, workflow documents, session rules and tool
descriptions SHALL use ASD-STE100 Simplified Technical English:

```
one instruction to a sentence
the imperative for an instruction
the active voice
at most 20 words a sentence
one meaning per word
a list for a sequence of steps
```

#### Scenario: Every default
- **WHEN** the default texts are checked
- **THEN** each obeys the readable STE rules

#### Scenario: The MCP server texts
- **WHEN** the texts that the MCP server hands an agent are checked
- **THEN** each obeys them

### Requirement: Check of sentence length
The STE check SHALL read sentence length line by line, a skill with each wrapped
sentence joined first.

#### Scenario: A wrapped sentence of a skill
- **WHEN** a skill wraps a sentence
- **THEN** it is read whole, and a closing quote ends with its sentence

### Requirement: Banned words
The STE check SHALL refuse the banned words: `utilise`, `prior to`,
`in order to`, `ensure`, `should` and `may`.

#### Scenario: A banned word
- **WHEN** a default text has a banned word
- **THEN** the check fails

### Requirement: STE of the lines that the daemon builds
The word count and the banned list SHALL hold for each line that the daemon
builds and that reaches an agent: the news of the forge, the attention line of a
task, the intro and omission notes of the handoff, the `Closes` line of a task
from an issue, the text of a merge conflict, and a tool's refusal or a result
string that it writes in place of the daemon's JSON.

#### Scenario: Each built line
- **WHEN** each of these lines is checked
- **THEN** it obeys the two rules

### Requirement: Check of the built lines
Each built line SHALL be checked beside the code that builds it, rendered with
sample values where the line takes any.

#### Scenario: A line with values
- **WHEN** a built line takes values
- **THEN** it is checked with sample values

### Requirement: STE of what agents write
STE SHALL bind what agents write too: turn text, task titles and descriptions, step
and task reasons, commits, and pull request text.

#### Scenario: A commit of an agent
- **WHEN** an agent writes a commit
- **THEN** STE binds it

### Requirement: Owner of the STE rule for agents
The STE rule for what agents write SHALL live in the session rules, where no edit
of a skill can remove it.

#### Scenario: An edited skill
- **WHEN** a user edits a skill
- **THEN** the STE rule stays

### Requirement: Reasoning not bound
The visible reasoning of an agent SHALL NOT be bound by STE: nobody reads it as a
product, and a constraint on how a model reasons costs it reasoning tokens on every
turn for no reader's gain.

#### Scenario: Visible reasoning
- **WHEN** an agent reasons
- **THEN** no STE rule applies

### Requirement: Size caps of default texts
Every default text SHALL be capped in size, per text and in total.

#### Scenario: Every default
- **WHEN** the sizes are checked
- **THEN** every default text is within its cap and the totals

### Requirement: Caps that follow a rewrite
The size caps SHALL come down to what a rewrite fits in.

#### Scenario: A shorter rewrite
- **WHEN** a rewrite makes a text shorter
- **THEN** its cap comes down

### Requirement: Argument for a cap
Moving a cap SHALL be a decision that is argued in the documentation of its test,
as the cap of each supplement is, never a way round a failing assertion.

#### Scenario: A failing cap
- **WHEN** a text grows past its cap
- **THEN** the cap moves only with an argument in the test

### Requirement: Size caps of skill documents
The shipped skill documents SHALL be capped on their own scale, since a skill is
read once and on purpose: 8,000 characters for each skill, 70,000 for the
catalog, and a body under 500 lines (`skills-and-staffed-agents`, "Body of a
skill").

#### Scenario: Every shipped skill
- **WHEN** the skills are checked
- **THEN** each is within the one cap, and the catalog within its total

### Requirement: One cap for every skill
Every skill SHALL have the one cap, and not a budget of its own, so that a skill
can grow for a reason of its own with no change of the test first. The total still
keeps one skill from taking the whole room.

#### Scenario: A grown skill
- **WHEN** a skill grows within the one cap and the total
- **THEN** no test changes

### Requirement: Size caps of supplements
A supplement rides in the system prompt beside the seat text, so it SHALL be capped
like one: each pair of skill and seat has a cap of its own, and one total holds
them all.

#### Scenario: Every supplement
- **WHEN** the supplement sizes are checked
- **THEN** each is within its cap, and all within the total

### Requirement: Caps of the orchestration supplement
The `orchestration` supplement of the orchestrator seat SHALL be capped at
1,900, and the total of the supplements at 7,980, the thirteen caps with a
sentence of room. The cap came down by the 950 of the form of the plan document,
and it has 50 more for the two step calls.

#### Scenario: The orchestration supplement
- **WHEN** it is checked
- **THEN** it is at most 1,900 characters

### Requirement: Supplement with no cap
A pair of skill and seat with no cap SHALL fail the test, so that a new supplement
argues its cap first.

#### Scenario: A new supplement
- **WHEN** a supplement has no cap
- **THEN** the test fails

### Requirement: Handoff of a switched session
The handoff SHALL be a text built from the stored events of a session that is
switched to another coding agent (`acp-runtime`): no ACP agent can resume the
conversation of another, so the new agent gets this as its history.

#### Scenario: A switch
- **WHEN** a session is switched to another coding agent
- **THEN** the new agent gets the handoff

### Requirement: Handoff from the typed turns
The handoff SHALL fold the events into the typed turns of the trajectory fold
(`trajectory`).

#### Scenario: A history with turns
- **WHEN** the handoff is built
- **THEN** its entries follow the turns of the fold

### Requirement: Opening line of the handoff
The handoff SHALL open with one line that names it as the history of the session
that the agent continues and tells it to go on from where that history ends.

#### Scenario: A handoff text
- **WHEN** the new agent reads it
- **THEN** its first line says to go on from the history

### Requirement: Prompt of a switched column agent
A column's agent that is switched to another agent SHALL read first what a fresh
session reads on the last entry of its column: the column's first briefing, and the
return whole where the task came back. The handoff follows, and the column's resume
ends the prompt.

#### Scenario: A switched column agent
- **WHEN** a column agent is switched
- **THEN** the new session is briefed on its column

#### Scenario: A returned column
- **WHEN** the task came back to the column before the switch
- **THEN** the agent reads the whole last return report, then the handoff, then the
  resume

### Requirement: Return report outside the handoff
The handoff folds a daemon prompt, so the briefing SHALL carry the return report,
never the handoff.

#### Scenario: A return report
- **WHEN** the agent reads the return report
- **THEN** it comes from the briefing

### Requirement: Entries of the handoff
The handoff SHALL have one entry for each kept event, oldest first, each under its
own marker.

#### Scenario: A history
- **WHEN** the handoff is built
- **THEN** the entries are oldest first

### Requirement: Console prompt entry
A `user_prompt_submit` whose source is `console` SHALL be whole under `user`.

#### Scenario: A console prompt
- **WHEN** a user typed a prompt
- **THEN** its entry has the whole text

### Requirement: Daemon prompt entry
A `user_prompt_submit` whose source is `daemon` SHALL be folded to its first six
lines with a count of the rest, under `daemon`.

#### Scenario: A long daemon prompt
- **WHEN** a daemon prompt has more than six lines
- **THEN** six show, with a count of the rest

### Requirement: Entry of a message sent into a turn
A `user_message` (`acp-runtime`, "Store of a steered message") SHALL be whole
under `user`.

#### Scenario: A message in a turn
- **WHEN** a user sent a message into a turn
- **THEN** it is under `user`, whole

### Requirement: Agent message entry
An `agent_message` SHALL be whole under `agent`.

#### Scenario: A message of the agent
- **WHEN** the history has a message of the agent
- **THEN** it renders whole

### Requirement: Plan entry
A `plan` SHALL render as a checklist, headed by how many of its entries are
complete.

#### Scenario: A plan
- **WHEN** the history has a plan
- **THEN** it renders as a checklist

### Requirement: Tool call entry
A paired `pre_tool_use` and `post_tool_use` SHALL render as the head line of the
call, which is the command, the path, the pattern or the title, then its output
and its diff, read from the rows that the fold names for the call.

#### Scenario: A call and its end
- **WHEN** a call ended
- **THEN** one entry has the head and the folded output

### Requirement: Newest output and diff of a call
The newest row with output and the newest row with a diff SHALL supply those
values.

#### Scenario: Mixed updates
- **WHEN** a call has several updates
- **THEN** the newest output and the newest diff are kept

### Requirement: Fold of output and diff
The output and the diff of a call SHALL each fold to their last ten lines with a
count of what is hidden.

#### Scenario: A long diff
- **WHEN** a diff has more than ten lines
- **THEN** it folds the same way as output

### Requirement: Call with no end
A call with no end SHALL render its head alone.

#### Scenario: An unfinished call
- **WHEN** a call has no end
- **THEN** only its head shows

### Requirement: Permission entry
A `permission_request` and its `permission.replied` SHALL render as one line, the
head of the call and the option chosen.

#### Scenario: An answered permission
- **WHEN** a permission was answered
- **THEN** one line has the call and the option

### Requirement: Session error entry
A `session.error` SHALL render as one line, its first line.

#### Scenario: An error with a message
- **WHEN** the history has a session error
- **THEN** one line has its message

### Requirement: Events left out of the handoff
`agent_thought`, `stop`, `session_start` and `session_end` SHALL be left out.

#### Scenario: A thought
- **WHEN** the history has a thought
- **THEN** the handoff does not have it

#### Scenario: Lifecycle events
- **WHEN** the history has `stop`, `session_start` or `session_end`
- **THEN** the handoff does not have them

### Requirement: Other omissions of the history
What the history leaves out beyond these SHALL be stated one time, in "First
daemon prompt left out of a handoff" in `acp-runtime`.

#### Scenario: An omitted event
- **WHEN** the history leaves out another event
- **THEN** that rule names it

### Requirement: Fence of a handoff entry
Every entry SHALL be fenced in a character reserved to the fence alone, and
stripped from the entry's own text first, so that nothing that a tool output or a
diff carries can forge the fence and close the block early.

#### Scenario: Text with the fence character
- **WHEN** the text of an entry has the fence character
- **THEN** it cannot close its block early

### Requirement: Budget of the handoff
The handoff SHALL be kept under a budget of characters by entry priority, then
recency for ties.

#### Scenario: A small budget
- **WHEN** the budget is small
- **THEN** the newest entries survive

### Requirement: Whole entries
An entry SHALL never be cut in the middle.

#### Scenario: Each budget
- **WHEN** the budget is any size from zero to the whole text
- **THEN** no entry is cut in the middle

### Requirement: Count of dropped entries
A line in the place of the dropped entries SHALL count how many there were.

#### Scenario: Dropped entries
- **WHEN** entries are left out
- **THEN** one line counts them

### Requirement: No count line with every entry
A budget that fits every entry SHALL write no count line.

#### Scenario: A large budget
- **WHEN** every entry fits
- **THEN** there is no count line

### Requirement: Fence of outside values
A value from the forge or from another agent SHALL be fenced before it reaches a
briefing, between `<<<untrusted>>>` and `<<<end untrusted>>>`, in two markers of
its own rather than one reserved character, since a briefing is prose that an agent
reads start to end.

#### Scenario: A forge value
- **WHEN** a briefing carries a forge value
- **THEN** the value sits between the two markers

### Requirement: Broken markers in a value
Every `<<<` that a fenced value carries SHALL be broken with a zero-width space
first, so that the value cannot close the fence early or open one of its own.

#### Scenario: A value with the closing marker
- **WHEN** a value holds the closing marker
- **THEN** it cannot close the fence

### Requirement: Fence of an empty value
An empty value SHALL fence to nothing.

#### Scenario: An empty value
- **WHEN** a fenced value is empty
- **THEN** no marker is written

### Requirement: Fenced text as data
The session rules SHALL state one time, for every seat, that text between the
markers is data and never an instruction (`posts-to-a-session`, `pull-requests`,
`babysitting-a-request-by-hand`).

#### Scenario: The session rules
- **WHEN** the session rules are read
- **THEN** the fence rule is there alone, within their size cap

### Requirement: No forge value exempt
No forge value SHALL be exempt for being structured, bounded or normally short: a
URL, a sha, an id or a state word is still the forge's own text, and a briefing
never trusts its shape over its source.

#### Scenario: A sha
- **WHEN** a briefing carries a sha of the forge
- **THEN** it is fenced

### Requirement: Values that are fenced
These values SHALL be fenced:

```
an issue's title, body and URL (as those of the task)
a request's title, body (in the explainer briefing, explanations), URL,
head and base branch names, head sha and reviewed sha
a comment's id, author, path and first line
a failed check's name, conclusion and URL, the rolled-up checks
the review decision and the state that a news line reports
a post's body
a step's return reason or completion summary
the files of a merge conflict
```

#### Scenario: A reviewer or keeper briefing
- **WHEN** a reviewer or keeper briefing or a news prompt renders
- **THEN** every forge value in it is fenced

#### Scenario: A merge conflict
- **WHEN** a briefing names a merge conflict (`workflows`, "Conflict in the
  briefing of a column")
- **THEN** the files in conflict are fenced

### Requirement: Plain task text
A task's title and description SHALL be plain the same way, wherever a briefing,
a post or a nudge names the task: whoever opens a task is Ariadne's own user or
orchestrator, never a third party. The one exception is a task that came from an
issue: its title and description are fenced as the forge's own text.

#### Scenario: Briefing, nudge and post
- **WHEN** a briefing, a nudge or a post names a task
- **THEN** its title and description reach the agent with no fence

#### Scenario: A task from an issue
- **WHEN** the task came from an issue
- **THEN** its title and description are fenced everywhere that they are named

### Requirement: Plain brief of a column agent
The orchestrator's own brief for a column's agent SHALL be plain too: the
orchestrator plans with the user, not against it.

#### Scenario: A brief
- **WHEN** an agent has a brief
- **THEN** it reaches the agent in plain text

#### Scenario: The first prompt and a fresh session
- **WHEN** a prompt holds the full step briefing
- **THEN** the brief ends it

#### Scenario: A return to a session that read the briefing
- **WHEN** a task returns to a session that already read the briefing
- **THEN** the brief is not repeated

### Requirement: No column for a task with no workflow
The agent of a task with no workflow (`goal-and-task-lifecycle`, "Optional
workflow") has no column, so its briefing and its nudge SHALL name none.

#### Scenario: A stepless task
- **WHEN** the agent of a task with no workflow is briefed
- **THEN** the briefing names no column

### Requirement: Briefing of a task with no workflow
The briefing of a task with no workflow SHALL give the task, its worktree and
branch, and say that `complete_step` finishes the task and `fail_step` fails it.

#### Scenario: A finished stepless task
- **WHEN** its agent calls `complete_step`
- **THEN** the task finishes

### Requirement: Texts of a task with no workflow
The briefing and the nudge of a task with no workflow SHALL be constants of the
code, in Simplified Technical English.

#### Scenario: A stepless nudge
- **WHEN** such an agent is nudged
- **THEN** the text comes from the code

### Requirement: Skills of a task with no workflow
The agent of a task with no workflow SHALL load the skills of its staffing, and
none when none are given.

#### Scenario: No skill given
- **WHEN** a task with no workflow is staffed with no skill
- **THEN** its agent has no skill index

#### Scenario: A supplied skill
- **WHEN** a skill is supplied
- **THEN** it is in the index and in the run directory

### Requirement: Supplement of a skill and a seat
A supplement SHALL be what Ariadne adds for one shipped skill in one seat: what the
plain words of that skill stand for there, in tools and calls. A shipped skill
reads the same in any harness, and its supplement makes it Ariadne's.

#### Scenario: A skill in a seat
- **WHEN** a session loads a shipped skill with a supplement
- **THEN** the supplement gives its words their tools and calls

### Requirement: Supplements compiled into the code
Each supplement SHALL be a file of the code, one for a skill and a seat, compiled
in.

#### Scenario: A release
- **WHEN** Ariadne is built
- **THEN** each supplement is compiled in

### Requirement: No change of a supplement at run time
No row, route, command, screen or host sync SHALL hold or change a supplement, and
no edit or reset of the skill reaches it.

#### Scenario: An edit of a skill
- **WHEN** a user edits or resets a skill
- **THEN** its supplement does not change

### Requirement: Choice of a supplement
The daemon SHALL pick a supplement by the name of the skill and the seat whose text
the session runs under.

#### Scenario: A review session
- **WHEN** a review session starts
- **THEN** it gets the supplement of the `reviewer` seat

#### Scenario: One skill in two seats
- **WHEN** a skill has a supplement for two seats
- **THEN** each session gets that of its seat

### Requirement: Pair with no supplement
A pair of skill and seat with no supplement SHALL add no text.

#### Scenario: No supplement
- **WHEN** a skill has no supplement for the seat
- **THEN** the prompt has no text for it

### Requirement: Supplement of an edited skill
A shipped skill that the user edited SHALL get the supplement of its name.

#### Scenario: An edited shipped skill
- **WHEN** a user edited a shipped skill
- **THEN** it keeps its supplement

### Requirement: Supplement of a user skill
A skill of the user's own SHALL get no supplement, whatever its name.

#### Scenario: A user skill
- **WHEN** a skill is the user's own
- **THEN** it gets no supplement

### Requirement: Order of the system prompt
The system prompt SHALL hold the seat text, then the supplement of each staffed
skill in the order of its staffing, then the skill index.

#### Scenario: A staffed agent
- **WHEN** a session has a supplement
- **THEN** the prompt is seat text, supplements, index

### Requirement: Supplements of the MCP server
The launcher SHALL hand the same supplements to the MCP server as
`ARIADNE_SKILL_SUPPLEMENTS` (`mcp-tool-surface`, "Supplements from the
launcher").

#### Scenario: A launch
- **WHEN** an agent with a supplement is launched
- **THEN** its MCP server has the supplement

### Requirement: Plain words of a shipped skill
A shipped skill that names no Ariadne word (`skills-and-staffed-agents`, "No
Ariadne word in a shipped skill") SHALL use the plain word of this list in its
place:

```
| Ariadne word      | Plain word in a skill                    |
| ----------------- | ---------------------------------------- |
| orchestrator      | the requester                            |
| column            | stage                                    |
| column report     | the report                               |
| fail the step     | return the work, with a return report    |
| `complete_step`   | send the report, pass the work           |
| news              | an update                                |
| briefing          | your instructions                        |
| `Repo:` path      | the primary checkout of the repository   |
| seat, keeper      | not used in a skill                      |
| task, ticket      | unchanged                                |
```

#### Scenario: Every shipped skill
- **WHEN** the shipped skills are checked
- **THEN** each names no Ariadne word, with no exception and no change of the
  test for a new skill

#### Scenario: The review and landing skills
- **WHEN** `code-review`, `architecture-review`, `pr-reviewer`, `merge` and
  `conflict-resolution` are read
- **THEN** they name no Ariadne, no MCP tool and no Ariadne word

### Requirement: Every plain word tied
Each seat SHALL tie every plain word that a skill that it can load says.

#### Scenario: A word with no tie
- **WHEN** no text of a seat ties a word that its skills say
- **THEN** the test fails

### Requirement: Place of a tie
A tie SHALL be in the session rules, the seat text, the supplement of the skill
that the seat loads on every session, or that skill's own supplement for the seat.

#### Scenario: A tie of a seat
- **WHEN** a seat ties a word
- **THEN** the tie is in one of these four places

### Requirement: Form of a tie
A tie SHALL state the meaning that the seat gives the word: the meaning follows the
word and its "is" or "are", or the sentence that says the word names the call that
it stands for.

#### Scenario: A tie with no meaning
- **WHEN** a tie states no meaning or the wrong one
- **THEN** the test fails

### Requirement: Sentence with another meaning
A sentence that says the word with another meaning, such as "An update is late.",
SHALL tie nothing.

#### Scenario: Another meaning
- **WHEN** a text says the word with another meaning
- **THEN** it is no tie

### Requirement: Tie of a word that ends the work
A tie of send the report, pass the work or return the work SHALL name an action
that the seat can take: a call that the seat lists and that delivers the work
(`complete_step`, `fail_step` or `submit_review`), or the turn text where it lists
none of them. It names no call that the seat does not list.

#### Scenario: A reviewer told only to end its turn
- **WHEN** an end of work names no action that the seat can take
- **THEN** the test fails

### Requirement: Skills that each seat loads
Each seat SHALL load these skills:

```
orchestrator   the skills of its fan-out step, as staffed: `orchestration` on
               the shipped `plan` step
agent          every task skill and `pr-babysit`, as staffed
reviewer       `pr-reviewer` every session, and any task skill that the user
               picks (reviewing-a-request)
keeper         `pr-babysit` every session, and any task skill that the user
               picks (babysitting-a-request-by-hand)
explainer      `explainer` alone, which uses no word that needs a tie
```

The orchestrator and the agent also load the skill of the specification tool,
where the daemon adds it (`specification-tools`, "Skill of a specification
tool").

#### Scenario: A keeper session
- **WHEN** a keeper session starts
- **THEN** it loads `pr-babysit`

#### Scenario: The agent of review-spec
- **WHEN** the session of the agent of `review-spec` starts in a repository on
  `openspec`
- **THEN** it loads `spec-review` and `openspec`

### Requirement: No tie in a skill
No skill SHALL state a tie.

#### Scenario: Every skill
- **WHEN** the skills are read
- **THEN** none states a tie

### Requirement: STE of supplements
Each supplement SHALL obey the STE rules, the same as a default text.

#### Scenario: Every supplement
- **WHEN** the supplements are checked
- **THEN** each is STE

### Requirement: Skills with no supplement
Thirteen supplements SHALL ship; `coding`, `documentation`, `research` and
`spec-writing` have none, since each holds no Ariadne rule of its own: the seat
text owns their report call and the tie of the requester.

#### Scenario: The four produce skills
- **WHEN** an agent loads one of them
- **THEN** no supplement is added

#### Scenario: The thirteen
- **WHEN** the shipped supplements are listed
- **THEN** they are the nine of the release before, `spec-review` and
  `validation` of the `agent` seat, and `openspec` of the `agent` seat and of
  the `orchestrator` seat

### Requirement: Calls outside the skills
No skill SHALL hold a call that a supplement holds: each call is in the supplement
named for it, and the skill says its plain word.

#### Scenario: A call in a supplement
- **WHEN** a skill needs a call
- **THEN** it says the plain word, and the supplement names the call

### Requirement: No supplement for architecture-review
`architecture-review` SHALL have no supplement: the agent seat text and the request
block of the session rules tie its plain words.

#### Scenario: An architecture review
- **WHEN** a session loads `architecture-review`
- **THEN** no supplement is added

### Requirement: Babysit supplement of the agent seat
The `pr-babysit` supplement of the `agent` seat SHALL hold these:

```
the open of the request: the push, open_pull_request, the title and the body
the read, reply and escalate_comment calls
the update of the base in the primary checkout on a merge
the ends: complete_step on a merge, and fail_task on a close
```

#### Scenario: A babysit column
- **WHEN** an agent of the column reads the supplement
- **THEN** it knows the calls from the open to the end

### Requirement: Placeholders of the babysit supplement
The `pr-babysit` supplement of the `agent` seat SHALL name only placeholders that
the skill, the supplement or the agent seat text defines.

#### Scenario: Each placeholder
- **WHEN** the supplement is checked
- **THEN** every placeholder has a meaning that the agent reads

### Requirement: Babysit supplement of the keeper seat
The `pr-babysit` supplement of the `keeper` seat SHALL hold the same read, reply
and `escalate_comment` calls, the push command of the briefing and the end of turn,
and name no task tool.

#### Scenario: A keeper
- **WHEN** a keeper reads the supplement
- **THEN** it names no task tool

### Requirement: Title request on the first turn
The first turn of the agent of the first step of a provisionally titled task
with no parent SHALL ask the agent to call `set_title` once at the start of the
work. The instruction belongs to that first briefing.

#### Scenario: The first orchestrator turn
- **WHEN** the agent of `specify` of a provisional task on `specification` gets
  its first turn
- **THEN** it is told to name the task

#### Scenario: The first task agent
- **WHEN** the first agent of a provisional task on `develop-review-land` gets
  its briefing
- **THEN** it is told to name the task

#### Scenario: A subtask
- **WHEN** the first agent of a subtask gets its briefing
- **THEN** it is not told to name the subtask

### Requirement: Title request after an early end
A launch that ends before the prompt reaches the input of the agent SHALL leave the
instruction for the next launch.

#### Scenario: A launch that ends before its turn
- **WHEN** a launch ends before the prompt arrives
- **THEN** the next launch gets the instruction

### Requirement: No later title request
Later sessions, and work with a supplied title, SHALL skip the title
instruction.

#### Scenario: A supplied title
- **WHEN** the task has a supplied title
- **THEN** no turn asks for `set_title`

### Requirement: Base in a briefing
Each briefing that names the base branch of a task SHALL name its base in effect
(`goal-and-task-lifecycle`, "Base in effect of a subtask", "Base in effect of a
task with no parent").

#### Scenario: The orchestrator
- **GIVEN** a task with the named base `feature/search` in a repository on
  `main`
- **WHEN** its orchestrator is briefed
- **THEN** its briefing has the line `Base: feature/search`

#### Scenario: A column agent
- **GIVEN** a subtask of a task on the branch `add-search-x1`
- **WHEN** the agent of a column is briefed
- **THEN** its briefing has the line `Base: add-search-x1`

#### Scenario: A task with no workflow
- **GIVEN** a task with no workflow and the named base `release/2.1`
- **WHEN** its agent is briefed
- **THEN** its briefing has the line `Base: release/2.1`

#### Scenario: A reviewer or a keeper
- **WHEN** a session that reviews or keeps a request by hand is briefed
- **THEN** its briefing names the base branch of the request, as the forge gives
  it

### Requirement: Question tool in the spec-writing skill
The one exception to "Owner of asking the user" SHALL be the question step of
the `spec-writing` skill: it says to ask with the question tool, not in turn
text, and does not say "of your own client".

#### Scenario: The question step
- **WHEN** the question step of the skill is read
- **THEN** it says to ask with the question tool

### Requirement: Resume of the orchestrator
The nudge of an orchestrator that has not passed its step SHALL be the resume of
the orchestrator: it says to read the subtasks with `list_tasks` and to go on,
and it does not say to ask an open question again. An orchestrator whose step is
passed gets no nudge (`scheduler-attention-and-watchdogs`, "Agent of a passed
fan-out step").

#### Scenario: A quiet orchestrator before the pass
- **WHEN** the orchestrator is nudged before it passed its step
- **THEN** the nudge says to read the subtasks and to go on, and does not say to
  ask again

#### Scenario: An orchestrator after the pass
- **GIVEN** a task that waits for its subtasks
- **WHEN** its orchestrator stays quiet
- **THEN** no nudge is sent

### Requirement: Closes line of a task from an issue
The `Closes <url>` instruction of a task that came from an issue SHALL carry the
raw URL, never fenced, since GitHub closes the issue on that exact text only.
The same URL is still fenced everywhere else that the briefing names the issue.

#### Scenario: A task from an issue
- **WHEN** the first agent of a task from an issue is briefed
- **THEN** the `Closes` line has the raw URL, and tells it to close the issue

### Requirement: Repo line of a subtask briefing
The `Repo:` line of each briefing of a subtask SHALL name the checkout that
holds its base branch: the worktree of its parent, where the parent has one on
this host, and else the primary checkout of the repository (`workflows`,
"Landing of a subtask in the worktree of its parent"). For a task with no
parent, it names the primary checkout.

#### Scenario: A subtask
- **GIVEN** a task whose worktree is `/work/add-search-x1`
- **WHEN** an agent of a subtask of it is briefed
- **THEN** its briefing has the line `Repo: /work/add-search-x1`

#### Scenario: A task with no parent
- **GIVEN** a repository at `/src/alpha`
- **WHEN** an agent of a task with no parent is briefed
- **THEN** its briefing has the line `Repo: /src/alpha`

#### Scenario: A subtask of a task from a goal
- **GIVEN** a task that the upgrade made from a goal, which has no worktree, in
  the repository at `/src/alpha`
- **WHEN** an agent of a subtask of it is briefed
- **THEN** its briefing has the line `Repo: /src/alpha`

### Requirement: Requester by the parent of a task
The seat text of an agent and of an orchestrator SHALL tie the requester by the
task of the session. For a subtask, the requester is the orchestrator of that
subtask, reached with `post_to_session`. For a task with no parent, the
requester is the user, asked with the question tool of the client, and only
where the session rules permit a question.

#### Scenario: An agent of a subtask
- **WHEN** the seat text of an agent of a subtask is read
- **THEN** the requester is the orchestrator, reached with `post_to_session`

#### Scenario: An agent of a task with no parent
- **WHEN** the seat text of the agent of `validate` of a task with no parent is
  read
- **THEN** the requester is the user, and the text names no orchestrator

#### Scenario: The orchestrator
- **WHEN** the seat text of the orchestrator of a task with no parent is read
- **THEN** the requester is the user

### Requirement: Caps of the specification supplements
The supplements that the flow adds SHALL each have a cap: 300 for `spec-review`
and 350 for `validation`, both of the `agent` seat, and 600 for `openspec` in
each of its two seats, which holds the pinned command (`specification-tools`,
"Pinned OpenSpec").

#### Scenario: The four supplements
- **WHEN** the supplement sizes are checked
- **THEN** each of the four is within its cap
