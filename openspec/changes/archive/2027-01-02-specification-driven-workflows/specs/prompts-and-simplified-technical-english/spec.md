# Spec Delta

## ADDED Requirements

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

## MODIFIED Requirements

### Requirement: Skill of the orchestrator
For the orchestrator, the skills of the system prompt SHALL be the skills that
its agent is staffed on, as for each other step agent
(`skills-and-staffed-agents`, "Load of the orchestrator skill").

#### Scenario: An orchestrator session
- **WHEN** the session of the agent of the shipped `plan` step starts
- **THEN** it indexes the `orchestration` skill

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

### Requirement: Commit of spec-writing
`spec-writing` SHALL commit the spec that it wrote one time, when no point is
open, under the commit rules of the repository and with no commit form of its
own. It asks nobody to agree first (`skills-and-staffed-agents`, "Commit of a
spec").

#### Scenario: An agreed spec
- **WHEN** no point is open and the spec is written
- **THEN** it is committed one time

### Requirement: STE of the lines that the daemon builds
The word count and the banned list SHALL hold for each line that the daemon
builds and that reaches an agent: the news of the forge, the attention line of a
task, the intro and omission notes of the handoff, the `Closes` line of a task
from an issue, the text of a merge conflict, and a tool's refusal or a result
string that it writes in place of the daemon's JSON.

#### Scenario: Each built line
- **WHEN** each of these lines is checked
- **THEN** it obeys the two rules

### Requirement: Caps of the orchestration supplement
The `orchestration` supplement of the orchestrator seat SHALL be capped at
1,900, and the total of the supplements at 7,980, the thirteen caps with a
sentence of room. The cap came down by the 950 of the form of the plan document,
and it has 50 more for the two step calls.

#### Scenario: The orchestration supplement
- **WHEN** it is checked
- **THEN** it is at most 1,900 characters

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

## REMOVED Requirements

### Requirement: Plan form in the orchestration supplement
**Reason**: No plan document exists, so the supplement holds no form of one.
**Migration**: See "Caps of the orchestration supplement", and
`planning-a-goal`, "Steps of the supplement".

### Requirement: Question tool in the orchestration skill
**Reason**: The `orchestration` skill holds no step that questions the user. The
question rules are in `spec-writing`.
**Migration**: See "Question tool in the spec-writing skill".

### Requirement: Nudge of the orchestrator
**Reason**: The rule stays, under a title and with scenarios that name no goal,
and it now ends at the pass of the fan-out step.
**Migration**: See "Resume of the orchestrator".

### Requirement: Plain goal text
**Reason**: No goal exists. The title and the description of a task are the text
of the user, and the rule for a task holds the case of an issue.
**Migration**: See "Plain task text".

### Requirement: Raw URL of the Closes line
**Reason**: The rule stays, under a title and with a scenario that name no goal.
**Migration**: See "Closes line of a task from an issue".
