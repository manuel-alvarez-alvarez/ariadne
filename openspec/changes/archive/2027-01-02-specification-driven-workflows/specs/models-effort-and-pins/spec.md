# Spec Delta

## ADDED Requirements

### Requirement: Split of a pin at launch
The launch SHALL split the pin again at the first `:`, and hand the agent the
model half.

#### Scenario: A launch
- **WHEN** an agent is launched on a pin
- **THEN** it gets the model half

#### Scenario: A discovered id
- **WHEN** a discovered catalog id pins agents through the API
- **THEN** it reaches the command of the registry

#### Scenario: A task with a model for its first step
- **WHEN** a task is created with a model for the agent of `specify`
- **THEN** that agent writes the specification on it

## MODIFIED Requirements

### Requirement: Pin of the orchestrator
The pin of an orchestrator SHALL be the pin of its staffed agent, the agent of
the fan-out step of its task, as for each other step agent.

#### Scenario: An orchestrator respawn
- **WHEN** the orchestrator is launched again
- **THEN** it stays on the pin of its staffed agent

### Requirement: Switch moves the pin
A switch SHALL move the pin of the seat, which is the pin of the staffed agent
for a column agent and for an orchestrator alike.

#### Scenario: A column agent
- **WHEN** a column agent is switched
- **THEN** its staffed pin moves and a new session is briefed on its column

#### Scenario: An orchestrator
- **WHEN** the orchestrator is switched
- **THEN** the pin of its staffed agent moves

## REMOVED Requirements

### Requirement: Split at launch
**Reason**: The rule stays, under a title and with scenarios that name no goal.
**Migration**: See "Split of a pin at launch".
