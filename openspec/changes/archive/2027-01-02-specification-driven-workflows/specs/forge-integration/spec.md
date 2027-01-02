# Spec Delta

## ADDED Requirements

### Requirement: Forge of a task's repository
A read of the repository of a task SHALL give the same `forge` as each other
read of that repository.

#### Scenario: A task in a forge repository
- **GIVEN** a task in a repository with a `forge`
- **WHEN** a client reads the repository that the `repo_id` of the task names
- **THEN** it has the same `forge`

## REMOVED Requirements

### Requirement: Forge of a goal's repository
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Forge of a task's repository".
