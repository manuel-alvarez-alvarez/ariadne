# Spec Delta

## MODIFIED Requirements

### Requirement: Workflow of a goal
A goal SHALL take its named workflow, else the default of its repository, which
is `develop-review-merge` where none was set.

#### Scenario: A goal with no workflow
- **GIVEN** a repository with a default workflow
- **WHEN** a goal is created with no workflow
- **THEN** it takes the default of its repository

## REMOVED Requirements

### Requirement: First repository of a goal
**Reason**: A goal has exactly one repository, so there is no first one.

**Migration**: The default comes from the one repository of the goal ("Workflow
of a goal"). The upgrade keeps the repository that was the first one
(`goal-and-task-lifecycle`, "Repository of a goal at an upgrade").
