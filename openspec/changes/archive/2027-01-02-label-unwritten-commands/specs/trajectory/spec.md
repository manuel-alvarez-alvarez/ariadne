## ADDED Requirements

### Requirement: Command that the agent still writes
A step of a call of the kind `execute` SHALL have `writing_command` true when the
agent opens the call as `pending` with an input that has no command.

#### Scenario: A call with an empty input
- **WHEN** a command call opens as `pending` with the input `{}`
- **THEN** its step has `writing_command` true

#### Scenario: Another field before the command
- **GIVEN** a call with `writing_command` true
- **WHEN** an update brings an input with a `description` and no command
- **THEN** `writing_command` stays true

#### Scenario: An agent that sends no input
- **WHEN** a command call opens as `pending` with no input
- **THEN** its step has `writing_command` false

### Requirement: End of the writing of a command
`writing_command` SHALL become false when the command arrives, when the agent
gives the call another status than `pending`, or when the agent asks for a
permission for the call.

#### Scenario: The command arrives
- **GIVEN** a call with `writing_command` true
- **WHEN** an update brings its command
- **THEN** `writing_command` is false, and the subject is the command

#### Scenario: A call that fails before its command
- **GIVEN** a call with `writing_command` true
- **WHEN** the call ends as `failed`
- **THEN** `writing_command` is false
