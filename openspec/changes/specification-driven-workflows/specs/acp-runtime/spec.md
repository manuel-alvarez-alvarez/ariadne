# Spec Delta

## ADDED Requirements

### Requirement: Permission mode by repository
The ACP permission mode SHALL be the repository's
(`repositories-branches-and-worktrees`), read at launch: each session of a task
takes the mode of the repository of that task, the session of its orchestrator
included, and a PR session its request's repository's. The daemon puts no
session in the plan mode of its agent.

#### Scenario: An orchestrator
- **GIVEN** a task whose repository is set to `ask`
- **WHEN** the agent of its fan-out step launches
- **THEN** the session runs in `ask`

#### Scenario: The agent of specify
- **GIVEN** a task on `specification` whose repository is set to `auto`
- **WHEN** the agent of `specify` launches
- **THEN** the session runs in `auto`, and it gets no `plan` mode call

#### Scenario: A resume and a switch
- **WHEN** a session of a task resumes, or switches to another agent
- **THEN** it gets no `plan` mode call

### Requirement: Permission mode of every tool
Every tool of every session SHALL get the answer of the permission mode of its
repository: a tool of Ariadne's MCP server, a tool of another server and the
agent's own `ExitPlanMode` alike. The daemon answers no permission request by
the step or the status of a task.

#### Scenario: An Ariadne tool
- **GIVEN** the agent of `specify` in a repository that is set to `ask`
- **WHEN** it calls an Ariadne tool that asks for a permission
- **THEN** the permission mode answers it

#### Scenario: ExitPlanMode
- **WHEN** a session asks for `ExitPlanMode`
- **THEN** the permission mode answers it as any other tool
- **AND** no event has `decided_by` `plan`

## MODIFIED Requirements

### Requirement: Kept options and modes
The runtime SHALL keep the configuration options and the ACP session modes that
the answer to the open carries, for the pins (see "Model option") and the
default mode (see "Call that sets the default mode").

#### Scenario: Modes in the answer
- **GIVEN** an agent whose `session/new` answer carries session modes
- **WHEN** the runtime sets the default mode
- **THEN** it uses the modes of that answer

### Requirement: Opening state of a launch
A launch SHALL write the modes and the options that the session opened with,
after the pins (see "Model option") and the default mode (see "Call that sets
the default mode").

#### Scenario: A new launch
- **WHEN** a launch opens a session
- **THEN** the display state starts from its modes and options

### Requirement: Default mode of Claude
A session of `claude-acp` SHALL run in its agent's `default` mode, whatever mode
the user's Claude settings name. In `auto`, where Claude's agent starts without
such a setting, it approves calls itself, and the repository's permission mode
(see "Permission mode by repository") never sees them.

#### Scenario: Settings that name auto
- **GIVEN** Claude settings that name `auto`
- **WHEN** a `claude-acp` session launches
- **THEN** it runs in `default`

### Requirement: Call that sets the default mode
For `claude-acp`, after the pins (see "Model option") and before the first
prompt, the runtime SHALL set `default` on a spawn and on a resume, where the
agent offers it and runs in another mode. It sets it with
`session/set_config_option` on a configuration option of category `mode`, else
with `session/set_mode`.

#### Scenario: A launch and a resume
- **GIVEN** Claude in another mode
- **WHEN** it launches, and later resumes
- **THEN** it is put in `default` each time

#### Scenario: A session mode
- **GIVEN** Claude with session modes and no mode option
- **WHEN** it launches
- **THEN** it is put in `default`

#### Scenario: Already in default
- **GIVEN** Claude that runs in `default`
- **WHEN** it launches
- **THEN** it gets no mode change

### Requirement: Event of a refused default mode
A refused or failed call that sets `default` SHALL NOT stop the launch: the
session runs in the agent's own mode. A `session.pin_fallback` event names the
option `mode`, the value `default`, the mode the agent runs in, and the reason.

#### Scenario: A refusal
- **GIVEN** an agent that refuses `default`
- **WHEN** the launch goes on
- **THEN** the refusal is recorded

## REMOVED Requirements

### Requirement: Ariadne tool of a planning orchestrator
**Reason**: No agent works in plan mode. The agent of `specify` writes the
specification and commits it, and each session has the permission mode of its
repository from its first turn.
**Migration**: See "Permission mode by repository" and "Permission mode of every
tool", and `planning-a-goal`, "No plan document and no plan mode".

### Requirement: Record of a planning answer
**Reason**: No agent works in plan mode. The agent of `specify` writes the
specification and commits it, and each session has the permission mode of its
repository from its first turn.
**Migration**: See "Permission mode by repository" and "Permission mode of every
tool", and `planning-a-goal`, "No plan document and no plan mode".

### Requirement: Plan mode of a planning orchestrator
**Reason**: No agent works in plan mode. The agent of `specify` writes the
specification and commits it, and each session has the permission mode of its
repository from its first turn.
**Migration**: See "Permission mode by repository" and "Permission mode of every
tool", and `planning-a-goal`, "No plan document and no plan mode".

### Requirement: No setting for plan mode
**Reason**: No agent works in plan mode. The agent of `specify` writes the
specification and commits it, and each session has the permission mode of its
repository from its first turn.
**Migration**: See "Permission mode by repository" and "Permission mode of every
tool", and `planning-a-goal`, "No plan document and no plan mode".

### Requirement: Detection of plan mode
**Reason**: No agent works in plan mode. The agent of `specify` writes the
specification and commits it, and each session has the permission mode of its
repository from its first turn.
**Migration**: See "Permission mode by repository" and "Permission mode of every
tool", and `planning-a-goal`, "No plan document and no plan mode".

### Requirement: Launches with plan mode
**Reason**: No agent works in plan mode. The agent of `specify` writes the
specification and commits it, and each session has the permission mode of its
repository from its first turn.
**Migration**: See "Permission mode by repository" and "Permission mode of every
tool", and `planning-a-goal`, "No plan document and no plan mode".

### Requirement: Launches without plan mode
**Reason**: No agent works in plan mode. The agent of `specify` writes the
specification and commits it, and each session has the permission mode of its
repository from its first turn.
**Migration**: See "Permission mode by repository" and "Permission mode of every
tool", and `planning-a-goal`, "No plan document and no plan mode".

### Requirement: Order of the plan mode call
**Reason**: No agent works in plan mode. The agent of `specify` writes the
specification and commits it, and each session has the permission mode of its
repository from its first turn.
**Migration**: See "Permission mode by repository" and "Permission mode of every
tool", and `planning-a-goal`, "No plan document and no plan mode".

### Requirement: Call that sets plan mode
**Reason**: No agent works in plan mode. The agent of `specify` writes the
specification and commits it, and each session has the permission mode of its
repository from its first turn.
**Migration**: See "Permission mode by repository" and "Permission mode of every
tool", and `planning-a-goal`, "No plan document and no plan mode".

### Requirement: Agent without plan mode
**Reason**: No agent works in plan mode. The agent of `specify` writes the
specification and commits it, and each session has the permission mode of its
repository from its first turn.
**Migration**: See "Permission mode by repository" and "Permission mode of every
tool", and `planning-a-goal`, "No plan document and no plan mode".

### Requirement: Refused plan mode
**Reason**: No agent works in plan mode. The agent of `specify` writes the
specification and commits it, and each session has the permission mode of its
repository from its first turn.
**Migration**: See "Permission mode by repository" and "Permission mode of every
tool", and `planning-a-goal`, "No plan document and no plan mode".

### Requirement: Event of a refused plan mode
**Reason**: No agent works in plan mode. The agent of `specify` writes the
specification and commits it, and each session has the permission mode of its
repository from its first turn.
**Migration**: See "Permission mode by repository" and "Permission mode of every
tool", and `planning-a-goal`, "No plan document and no plan mode".

### Requirement: ExitPlanMode of a planning orchestrator
**Reason**: No agent works in plan mode. The agent of `specify` writes the
specification and commits it, and each session has the permission mode of its
repository from its first turn.
**Migration**: See "Permission mode by repository" and "Permission mode of every
tool", and `planning-a-goal`, "No plan document and no plan mode".

### Requirement: Record of a refused ExitPlanMode
**Reason**: No agent works in plan mode. The agent of `specify` writes the
specification and commits it, and each session has the permission mode of its
repository from its first turn.
**Migration**: See "Permission mode by repository" and "Permission mode of every
tool", and `planning-a-goal`, "No plan document and no plan mode".

### Requirement: ExitPlanMode out of planning
**Reason**: No agent works in plan mode. The agent of `specify` writes the
specification and commits it, and each session has the permission mode of its
repository from its first turn.
**Migration**: See "Permission mode by repository" and "Permission mode of every
tool", and `planning-a-goal`, "No plan document and no plan mode".

### Requirement: Mode after the approval
**Reason**: No plan mode ends at an approval. The approval of a step changes the
mode of no session.
**Migration**: See "Permission mode by repository", and `workflows`, "Approval
of a step".

### Requirement: Mode call of an approval
**Reason**: No plan mode ends at an approval. The approval of a step changes the
mode of no session.
**Migration**: See "Permission mode by repository", and `workflows`, "Approval
of a step".

### Requirement: Approval during a launch
**Reason**: No plan mode ends at an approval. The approval of a step changes the
mode of no session.
**Migration**: See "Permission mode by repository", and `workflows`, "Approval
of a step".

### Requirement: Planning orchestrator after the approval
**Reason**: No plan mode ends at an approval. The approval of a step changes the
mode of no session.
**Migration**: See "Permission mode by repository", and `workflows`, "Approval
of a step".

### Requirement: Chosen mode after the approval
**Reason**: No plan mode ends at an approval. The approval of a step changes the
mode of no session.
**Migration**: See "Permission mode by repository", and `workflows`, "Approval
of a step".

### Requirement: Permission mode of a session
**Reason**: The rule stays, under a title and with scenarios that name the task
of the orchestrator.
**Migration**: See "Permission mode by repository".

### Requirement: Permission mode of every other tool
**Reason**: No tool has an answer by the step of a task, so the rule holds for
every tool of every session.
**Migration**: See "Permission mode of every tool".

### Requirement: Name of an Ariadne tool
**Reason**: Only the answers to a planning orchestrator told an Ariadne tool
from another tool. Each tool now gets the answer of the permission mode.
**Migration**: See "Permission mode of every tool".
