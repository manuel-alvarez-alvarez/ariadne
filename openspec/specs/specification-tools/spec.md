# specification-tools Specification

## Purpose

The specification tool of a repository: the program and the format in which the
agents of a task write, validate and close its specification. Ariadne knows one
tool, OpenSpec, and each part of the flow reaches it through one seam: the
`specification` option of the repository and the skill of the same name.

In scope:

- the entry of a tool, and `openspec` as the only one
- the skill of a tool, and the agents that the daemon gives it to
- the pinned version of OpenSpec and its command
- the initialization of a repository that has no specification yet
- the validation and the close of a specification with the tool
- the check of `ariadne doctor` for what the pinned command needs
- the skill, the pinned command and Node on a worker host

Out of scope:

- the `specification` option itself (`repositories-branches-and-worktrees`)
- the steps that write, review and validate (`workflows`, `planning-a-goal`)
- the skills `spec-writing`, `spec-review` and `validation`
  (`skills-and-staffed-agents`)
- the script that this repository uses for its own OpenSpec
  (`install-service-and-release`, "Pinned OpenSpec CLI")

Known gaps, unbuilt on purpose:

- a second specification tool
- a repository with no specification tool

## Requirements

### Requirement: Specification tool of a repository
The specification tool of a task SHALL be the tool that the `specification`
option of its repository names (`repositories-branches-and-worktrees`,
"Specification option of a repository"). Each agent that writes, reviews, splits
or validates a specification works with that tool, and with no other.

#### Scenario: A repository on openspec
- **GIVEN** a repository whose `specification` is `openspec`
- **WHEN** the agent of `specify` of a task in it writes the specification
- **THEN** the specification is an OpenSpec change on the branch of the task

### Requirement: One entry for each tool
Ariadne SHALL know each specification tool by one entry: its name, which is a
value of the `specification` option, and its skill, which has the same name.
`openspec` is the only entry. No shipped workflow and no other shipped skill
names a tool, so a later tool is one more entry.

#### Scenario: The flow names no tool
- **WHEN** a reader checks the two shipped workflows and the skills
  `spec-writing`, `spec-review`, `validation`, `orchestration`, `coding` and
  `code-review`
- **THEN** none names OpenSpec, a command of it or a folder of it

#### Scenario: The values of the option
- **WHEN** a reader compares the entries with the values that the
  `specification` option accepts
- **THEN** they are the same set, which is `openspec` alone

### Requirement: Skill of a specification tool
The daemon SHALL add the skill of the specification tool of the repository to
each agent that holds `spec-writing`, `spec-review`, `validation` or
`orchestration`, after the skills of its step and the skill of its landing
(`workflows`, "Skill of a landing step"). An agent that holds it already holds
it once. No other agent gets it from the daemon.

#### Scenario: The agents of a task on specification
- **GIVEN** a task on `specification` in a repository on `openspec`, staffed
  with no skills named
- **THEN** the agent of `specify` holds `spec-writing`, then `merge` or
  `pr-babysit`, then `openspec`
- **AND** the agents of `review-spec`, `plan` and `validate` each hold the skill
  of their step and then `openspec`

#### Scenario: The agents of a subtask
- **WHEN** a subtask of `plan` is staffed with no skills named
- **THEN** neither its develop agent nor its review agent holds `openspec`

#### Scenario: A staffing that names the skill
- **WHEN** a staffing names `spec-writing` and `openspec` for an agent
- **THEN** the agent holds `openspec` one time

### Requirement: The openspec skill
Ariadne SHALL ship the skill `openspec`, which says in plain words how a
specification is an OpenSpec change: a folder with the proposal, the deltas of
the capabilities, a design where the change needs one, and `tasks.md`, which is
the work list. The user can edit and reset it as each other shipped skill.

#### Scenario: The parts of a specification
- **WHEN** a reader checks `openspec`
- **THEN** it names the proposal, the deltas, the design and `tasks.md`, and it
  says that `tasks.md` is the work list

#### Scenario: A finished item
- **WHEN** a reader checks `openspec`
- **THEN** it says that an item of the work list is done when it is `- [x]` in
  `tasks.md`

#### Scenario: An edit of the user
- **WHEN** a user edits `openspec`
- **THEN** the next agent that holds it reads the new text

#### Scenario: Plain words
- **WHEN** a reader checks `openspec`
- **THEN** it names no Ariadne word (`skills-and-staffed-agents`, "No Ariadne
  word in a shipped skill")

### Requirement: Pinned OpenSpec
Ariadne SHALL run OpenSpec at one pinned version, through `npx`, so that a host
needs Node and no global install. One constant holds the version. The command
with that version is in the supplement of the `openspec` skill, the same text
for the `agent` seat and for the `orchestrator` seat, and in no other text.

#### Scenario: The supplement
- **WHEN** an agent that holds `openspec` reads its supplement
- **THEN** it has the `npx` command with the pinned version

#### Scenario: A new version
- **WHEN** a release changes the constant
- **THEN** the supplement of both seats has the new version, and no other text
  changed

#### Scenario: The skill document
- **WHEN** a reader checks the `openspec` skill
- **THEN** it names no version

### Requirement: Command of the repository
The `openspec` skill SHALL say that a command of the repository's own wins over
the pinned one: where the rules of the repository name a command for OpenSpec,
such as a script, the agent uses that command for each call.

#### Scenario: A repository with a script
- **GIVEN** a repository whose rules say to call OpenSpec as
  `scripts/openspec.sh`
- **WHEN** an agent that holds `openspec` validates a change
- **THEN** it runs `scripts/openspec.sh`, and not the pinned command

#### Scenario: A repository with no command
- **WHEN** the rules of the repository name no command for OpenSpec
- **THEN** the agent runs the pinned command of its supplement

### Requirement: Telemetry of the pinned OpenSpec
Each session of an agent that holds `openspec` SHALL have `OPENSPEC_TELEMETRY=0`
in its environment, so that no call of the tool sends telemetry.

#### Scenario: A session with the skill
- **WHEN** the agent of `specify` starts in a repository on `openspec`
- **THEN** its environment has `OPENSPEC_TELEMETRY=0`

### Requirement: Initialization of a repository
Where the repository has no `openspec/` folder, the `openspec` skill SHALL say
to initialize it with the command of the tool before the specification is
written, on the branch of the task, with no question to the user. The commit of
the specification holds the result, and the repository is changed in no other
place.

#### Scenario: A repository with no folder
- **GIVEN** a repository with no `openspec/` folder
- **WHEN** the agent of `specify` commits the specification of a task
- **THEN** the branch of the task has the `openspec/` folder with that
  specification
- **AND** the base branch has no `openspec/` folder until the task lands

#### Scenario: A repository with the folder
- **WHEN** the repository has an `openspec/` folder
- **THEN** the agent initializes nothing

### Requirement: Validation before a pass
The `openspec` skill SHALL say to validate the change with the strict validation
of the tool, and to correct each refusal, before the agent passes the work: the
writer before its commit, and the reviewer and the validator as one of their
checks.

#### Scenario: A refused change
- **WHEN** the strict validation refuses a change that the agent of `specify`
  wrote
- **THEN** the agent corrects it before it commits

#### Scenario: A review
- **WHEN** the agent of `review-spec` follows the skill
- **THEN** its report names the validation command and its result

### Requirement: Close of a specification
The close of a specification SHALL be the archive of the tool: it writes the
deltas into the capabilities and moves the folder of the change to the archive.
The `openspec` skill says to read the work list first, to archive only where
each item is done, and then to validate the whole tree.

#### Scenario: A close
- **GIVEN** a change whose items are all `- [x]`
- **WHEN** the agent of `validate` closes it
- **THEN** the capabilities hold its deltas, and its folder is in the archive
- **AND** the strict validation of the whole tree passes

#### Scenario: An open item
- **GIVEN** a change with an item that is `- [ ]`
- **WHEN** the agent of `validate` follows the skill
- **THEN** it archives nothing

### Requirement: Node check of doctor
`ariadne doctor` SHALL check `node` and `npx`, on this PATH and on that of the
daemon. It reports a host that lacks one as a warning, and not as a failure: the
warning says that the pinned OpenSpec cannot run there.

#### Scenario: A host with no Node
- **WHEN** a user runs `doctor` on a host with no `node`
- **THEN** the report has one warning that names `node` and the pinned OpenSpec
- **AND** the exit code is that of a report with no failure

#### Scenario: A daemon with another PATH
- **GIVEN** a shell that finds `npx`, and a daemon whose PATH lacks it
- **WHEN** a user runs `doctor`
- **THEN** the report warns for the daemon, and not for the shell

#### Scenario: A host with Node
- **WHEN** both are found on both paths
- **THEN** the report has no such warning

### Requirement: Skill of the tool on a worker host
An agent of a far task SHALL hold the skill of the specification tool by the
same rule as an agent on the source (see "Skill of a specification tool"). The
draft carries the name of the skill with the other skills of the agent, and the
session reads the document that its own host has.

#### Scenario: A tree on a worker
- **WHEN** a task on `specification` is created on `box`
- **THEN** its agents of `specify`, `review-spec`, `plan` and `validate` hold
  `openspec` there

#### Scenario: A far subtask
- **WHEN** a subtask of `plan` runs on `box`
- **THEN** neither its develop agent nor its review agent holds `openspec`

#### Scenario: An edit of the user
- **GIVEN** a user who edits `openspec` on the source
- **WHEN** host sync ends
- **THEN** the next agent on `box` that holds it reads the new text

### Requirement: Pinned command on a worker host
The supplement of an agent on a worker SHALL hold the pinned command of the
release that the worker runs. Host sync carries the skill document, and no
supplement and no pinned version.

#### Scenario: Two releases
- **GIVEN** a source and a worker on two releases with two pinned versions
- **WHEN** an agent that holds `openspec` starts on the worker
- **THEN** its supplement has the version of the worker

### Requirement: Node in the inspection of a host
The inspection of a host setup SHALL check `node` and `npx`. Where one is
missing, it gives a warning that names it and says that the pinned OpenSpec
cannot run there. The warning is no failure: the setup can go on, and it
installs no Node for it.

#### Scenario: A machine with no Node
- **WHEN** a user inspects a machine with no `node` and no selection that needs
  it
- **THEN** the inspection has one warning that names `node` and the pinned
  OpenSpec
- **AND** a setup of that machine can complete

#### Scenario: A selection that installs Node
- **WHEN** a selected agent makes the setup install Node.js
- **THEN** a later inspection has no such warning

### Requirement: Host with no Node
A host that lacks `node` or `npx` SHALL get tasks as each other host: neither
the check of a create nor the placement reads it.

#### Scenario: A subtask
- **GIVEN** a far host with no Node that is eligible in each other way
- **WHEN** the placement ranks the hosts for a subtask
- **THEN** that host can get it

#### Scenario: A tree on that host
- **WHEN** a create of a task on `specification` names that host
- **THEN** it is accepted
