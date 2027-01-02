# Spec Delta

## RENAMED Requirements

- FROM: `### Requirement: Create goal from an issue`
- TO: `### Requirement: Create task from an issue`

- FROM: `### Requirement: Model of an issue goal`
- TO: `### Requirement: Agents of a task from an issue`

## ADDED Requirements

### Requirement: Issue URL of a task
A task with no parent MAY store an `issue_url`, and SHALL NOT be required to
have one. A create of a subtask with an `issue_url` is refused: the issue
belongs to the task at the top of its tree.

#### Scenario: A task with no issue
- **WHEN** a task is created with no `issue_url`
- **THEN** it is no error

#### Scenario: A task from an issue
- **WHEN** a task with no parent is created with an `issue_url`
- **THEN** the task stores it

#### Scenario: A subtask
- **WHEN** a create of a subtask has an `issue_url`
- **THEN** it is refused

### Requirement: Issue URL in the task answer
The answer of a task SHALL carry its `issue_url`, or null where it has none.

#### Scenario: A task from an issue
- **WHEN** a task with an `issue_url` is read
- **THEN** the answer has the URL

### Requirement: Issue in the first briefing
The briefing of the first agent of a task with an `issue_url` SHALL name the
issue.

#### Scenario: A task on the specification workflow
- **GIVEN** a task from an issue on `specification`
- **WHEN** the agent of `specify` is briefed
- **THEN** the briefing names the issue

#### Scenario: A later step
- **WHEN** the agent of a later step of that task is briefed
- **THEN** its briefing has no issue line of its own

### Requirement: Closes line of the landing
The first briefing of a task from an issue SHALL require the line `Closes <url>`
in the landing of the task: in the body of its request, or in the message of its
squash commit where the task lands by a merge.

#### Scenario: A landing by a request
- **GIVEN** a task from an issue in a repository whose `landing` is `pr`
- **WHEN** its first agent is briefed
- **THEN** the briefing asks for the `Closes` line in the body of the request

#### Scenario: A landing by a merge
- **GIVEN** a task from an issue in a repository whose `landing` is `merge`
- **WHEN** its first agent is briefed
- **THEN** the briefing asks for the `Closes` line in the message of the squash
  commit

#### Scenario: A request of a subtask
- **WHEN** a subtask of that task lands on the branch of its parent
- **THEN** no `Closes` line is asked of it

### Requirement: Task from an issue on the command line
`ariadne task create --from-issue <url>` SHALL read the issue detail and use its
title and body when `--title` and `-d` are absent.

#### Scenario: A task with no title
- **WHEN** `task create --from-issue` runs with no `--title` and no `-d`
- **THEN** the task takes the issue's title and body through the route

#### Scenario: The flags
- **WHEN** `task create` and `issue ls` get their issue flags
- **THEN** the CLI accepts them

#### Scenario: A subtask
- **WHEN** a user gives `--from-issue` and `--parent`
- **THEN** it is a usage error, and nothing is sent

### Requirement: Issue URL of a task inspect
`ariadne task inspect` SHALL print the issue URL of a task that has one.

#### Scenario: A task from an issue
- **WHEN** `task inspect` runs on a task from an issue
- **THEN** it prints the issue URL

### Requirement: No title field for an issue
The New dialog SHALL show no title field for an issue.

#### Scenario: A task from an issue
- **WHEN** the dialog is filled from an issue
- **THEN** it has no title field

### Requirement: Issue link of the task panel
The task panel SHALL link to the issue of the task.

#### Scenario: A task from an issue
- **WHEN** the panel of a task from an issue is open
- **THEN** it links to the issue

## MODIFIED Requirements

### Requirement: Order of an issue row
A row SHALL read in one order: Issue, Labels, Assignees, Updated, then the
shared row menu (`desktop-app`, "Row menu of an application table"), which
offers Create task.

#### Scenario: A wide row
- **WHEN** a wide issue row renders, in Chromium and in WebKit
- **THEN** its columns are left to right in this order, with nothing scrolled
  and every part inside its cell

#### Scenario: The keyboard
- **WHEN** the keyboard moves through a row
- **THEN** it meets the controls in the order it reads

### Requirement: Create task from an issue
Create task in an issue's row menu SHALL open the New dialog (`desktop-app`,
"Issue in the create of the New dialog") with the issue's body, repository and
host.

#### Scenario: A chosen issue
- **WHEN** Create task is chosen on an issue
- **THEN** the New dialog opens filled from it

### Requirement: Title and URL of the create
The create SHALL send the issue's title and URL.

#### Scenario: A send
- **WHEN** a task from an issue is created
- **THEN** the request has the issue's title and URL

### Requirement: Agents of a task from an issue
The agents of a task from an issue SHALL come from the choices of the last
create on the same workflow, where the host of the issue has their models
(`desktop-app`, "Agent rows of the New dialog").

#### Scenario: A saved model
- **WHEN** a task is filled from an issue, and the host has the saved models
- **THEN** each row has its saved model and effort

#### Scenario: A host with no saved model
- **WHEN** the issue's host does not have the saved model of a row
- **THEN** the model of that row is empty

### Requirement: Issue cell
Issue SHALL show the title, a link to the issue named by its number and title.
Under it, one muted line shows the number, the repository and the dot of each
host that lists it (`desktop-app`, "Host on a row of a list over all hosts").

#### Scenario: An issue on two hosts
- **WHEN** two hosts list one issue
- **THEN** the issue is merged and shows a dot of each host

## REMOVED Requirements

### Requirement: Issue URL of a goal
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Issue URL of a task".

### Requirement: Issue URL in the goal answer
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Issue URL in the task answer".

### Requirement: Issue in the orchestrator briefing
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Issue in the first briefing".

### Requirement: Closes line of each request
**Reason**: No orchestrator briefs the authors of a goal. The first agent of a
task from an issue gets the line, and the landing of the task closes the issue.

**Migration**: See "Closes line of the landing", and
`prompts-and-simplified-technical-english`, "Closes line of a task from an
issue".

### Requirement: Goal from an issue on the command line
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Task from an issue on the command line".

### Requirement: Issue URL of an inspect
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Issue URL of a task inspect".

### Requirement: No title field for an issue goal
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "No title field for an issue".

### Requirement: Link of the goal panel
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Issue link of the task panel".
