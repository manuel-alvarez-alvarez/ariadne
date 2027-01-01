# Spec Delta

## ADDED Requirements

### Requirement: Repository of a new goal
`goal create --repo <id|path>` SHALL name the one repository of the goal.
Without it, a goal from an issue takes the repository of the issue
(`issues-and-goals`).

#### Scenario: A named repository
- **WHEN** a user gives `--repo` with a registered path
- **THEN** the CLI sends the id of that repository as `repository_id`

#### Scenario: Two repositories
- **WHEN** a user gives `--repo` two times
- **THEN** the command is a usage error and sends nothing

#### Scenario: An issue with no repository flag
- **WHEN** a user gives `--from-issue` and no `--repo`
- **THEN** the CLI sends the repository of the issue

#### Scenario: No repository
- **WHEN** a user gives no `--repo` and no `--from-issue`
- **THEN** the command fails and names `--repo`

## MODIFIED Requirements

### Requirement: Workflow of a new goal
`goal create --workflow <name>` SHALL set the workflow that the tasks of the
goal run through. It is fixed once the goal is created, and it is the default of
its repository where it is not given (`workflows`).

#### Scenario: A goal with no workflow flag
- **WHEN** a user creates a goal with no `--workflow`
- **THEN** it takes the default of its repository

#### Scenario: A named workflow
- **WHEN** a user gives `--workflow`
- **THEN** the CLI sends the name
