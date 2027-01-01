# Spec Delta

## MODIFIED Requirements

### Requirement: Permission mode of a session
The ACP permission mode SHALL be the repository's
(`repositories-branches-and-worktrees`), read at launch: a task's sessions take
its repository's, an orchestrator its goal's repository's, and a PR session
its request's repository's.

#### Scenario: An orchestrator of a goal
- **GIVEN** a goal whose repository is set to `ask`
- **WHEN** its orchestrator launches
- **THEN** the session runs in `ask`

#### Scenario: An orchestrator of a goal with two repositories
- **GIVEN** a goal that had two repositories before the upgrade, and the one that
  it kept is set to `ask`
- **WHEN** its orchestrator launches
- **THEN** the session runs in `ask`
