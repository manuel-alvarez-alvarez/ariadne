# Issues and goals Specification

## Purpose

In scope:

- reading issues from enabled forge repositories
- creating a task from an issue

Out of scope:

- forge detection and enablement (`forge-integration`)
- the flow of a task on `specification` (`planning-a-goal`)
- the landing procedure
- the CLI and desktop conventions (`command-line-interface`, `desktop-app`)

## Requirements

### Requirement: Open issues of a repository
`GET /v1/repositories/{id}/issues` SHALL read open issues from the forge each
time.

#### Scenario: Every page
- **WHEN** the route is called for a repository on an enterprise host
- **THEN** it reads every page of the open issues from the forge

### Requirement: Assignment filter of the issue list
`assigned=me` SHALL be the default and filter by the stored forge login.
`assigned=all` reads all open issues.

#### Scenario: Assigned to me
- **WHEN** the list is asked with no `assigned`, or with `assigned=me`
- **THEN** the login is passed to the forge

#### Scenario: All issues
- **WHEN** the list is asked with `assigned=all`
- **THEN** it reads all open issues

### Requirement: No local store of issues
No issue SHALL be stored locally.

#### Scenario: A second read
- **WHEN** the issues are asked for again
- **THEN** they are read from the forge again

### Requirement: One issue of a repository
`GET /v1/repositories/{id}/issues/{number}` SHALL read one issue.

#### Scenario: A read by number
- **WHEN** the route is called with a number
- **THEN** it answers that issue

### Requirement: Integration off
Both routes SHALL refuse a repository whose forge integration is off with 409.

#### Scenario: A disabled integration
- **WHEN** a route is called for a repository whose integration is off
- **THEN** the answer is 409

### Requirement: Fields of an issue
Each issue SHALL have its number, title, body, URL, labels, assignees and update
time.

#### Scenario: An issue
- **WHEN** an issue is read
- **THEN** it has these fields

### Requirement: Issue reads through gh
The issues SHALL be read through `gh api` on the integration's own host, every
page of them, a hundred a page:
`gh api --paginate repos/<owner>/<name>/issues?state=open` (with `assignee`),
leaving out the pull requests that endpoint lists too.

```
The forge CLI's own `issue list` reads one page and, without a host, the default
one.
```

#### Scenario: A list with a pull request
- **WHEN** the forge's list holds a pull request
- **THEN** it is left out

#### Scenario: An enterprise host
- **WHEN** the integration is on an enterprise host
- **THEN** `gh api --hostname` reads every page of its issues

### Requirement: Read of one issue through gh
One issue SHALL be read from `.../issues/<number>`.

#### Scenario: One issue
- **WHEN** one issue is read
- **THEN** the call is on `.../issues/<number>`

### Requirement: Issue list command
`ariadne issue ls --repo <id|path> [--all]` SHALL read the issue list.

#### Scenario: A repository and a filter
- **WHEN** `ariadne issue ls` runs with `--repo` and `--all`
- **THEN** it reads that repository's issues with that filter

### Requirement: Issues tab of the Forge screen
The Issues tab of the Forge screen, at `#/forge/issues`, SHALL list issues from
enabled repositories.

#### Scenario: The list
- **WHEN** the Issues tab opens
- **THEN** it lists each issue with its facts

### Requirement: Repository filter of the Issues tab
The tab SHALL filter by repository, and the filter is kept in the URL.

#### Scenario: A picked repository
- **WHEN** a repository is picked
- **THEN** the URL keeps it and only its issues show

### Requirement: Assigned to me toggle
The tab SHALL have an Assigned to me toggle, on by default and kept in the URL.

#### Scenario: The toggle off
- **WHEN** the toggle is turned off
- **THEN** every open issue is asked for

#### Scenario: The default
- **WHEN** the tab opens
- **THEN** the issues assigned to me are asked for first

### Requirement: Form of the toggle
The toggle SHALL be one button with its text inside, at the height of the other
filters.

#### Scenario: The toggle
- **WHEN** the filters show
- **THEN** the toggle is one button at their height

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

### Requirement: Issue cell
Issue SHALL show the title, a link to the issue named by its number and title.
Under it, one muted line shows the number, the repository and the dot of each
host that lists it (`desktop-app`, "Host on a row of a list over all hosts").

#### Scenario: An issue on two hosts
- **WHEN** two hosts list one issue
- **THEN** the issue is merged and shows a dot of each host

### Requirement: Host of a dot
The hint and the accessible name of each dot SHALL give the host.

#### Scenario: A dot
- **WHEN** a host dot is read
- **THEN** its hint and accessible name give the host

### Requirement: Labels cell
Labels SHALL show one tag icon, then the label names as plain muted text with a
middle dot between two names. A label has no border, no fill and no colour.

#### Scenario: Two labels
- **WHEN** an issue has two labels
- **THEN** they are plain muted text after one tag icon

### Requirement: Assignees cell
Assignees SHALL show the logins after an icon. It breaks between two logins first,
and inside a login only where the login is longer than the cell.

#### Scenario: A login with no break
- **WHEN** a login is longer than the cell
- **THEN** it breaks inside the login

### Requirement: Updated cell
Updated SHALL show the update age, right-aligned.

#### Scenario: A row
- **WHEN** a row renders
- **THEN** the update age is at the right

### Requirement: Empty labels and assignees
A row with no label or no assignee SHALL leave that cell empty.

#### Scenario: No label
- **WHEN** an issue has no label
- **THEN** its labels cell is empty

### Requirement: Look of the Issues table
The table SHALL have the look of the Pull requests table (`pull-requests`): one
heading cell, one cell inset, one title style over a line of facts, and an empty
state with an icon.

#### Scenario: Both Forge tables
- **WHEN** both Forge tables render
- **THEN** they share one type scale, one inset and one title style

### Requirement: No pill in the Issues table
The table SHALL show no pill.

#### Scenario: A row
- **WHEN** a row renders
- **THEN** it has no pill

### Requirement: Folded issue row
Below 60rem of table, a row SHALL fold into lines: the issue across the row, then
the labels, then the assignees with the age and row menu at the end of the line.

#### Scenario: A narrow table
- **WHEN** the table is narrower than 60rem, in the light or the dark theme
- **THEN** each row folds into these lines

### Requirement: Folded row with no label
A row with no label SHALL take no line for it.

#### Scenario: No label
- **WHEN** a folded row has no label
- **THEN** it has no labels line

### Requirement: Narrowest Forge width
Down to the 33.9rem the Forge screen has beside a pinned pane (`desktop-app`,
"Narrowest board of the app"), nothing SHALL scroll sideways and no cell leaves
its row.

#### Scenario: The narrowest width
- **WHEN** the rows fold at the narrowest Forge width, with a login with no break
  in it
- **THEN** nothing scrolls sideways and no cell is outside its row

### Requirement: Issues read by a repository fetch
Each repository fetch (`pull-requests`, "Open issues read by each fetch") SHALL
read the open issues too.

#### Scenario: A fetch
- **WHEN** a repository is fetched
- **THEN** its open issues are read

### Requirement: Event of moved issues
A fetch SHALL publish `issues_changed` with the repository id where the issues
moved since that fetch worker's last read (`http-api-event-stream-and-usage`).

#### Scenario: Moved and unmoved issues
- **WHEN** a fetch reads the open issues
- **THEN** it publishes `issues_changed` only when they moved

### Requirement: Webhook of an issue event
A webhook delivery of an issue event SHALL wake that fetch
(`webhooks-and-tunnel`).

#### Scenario: An issue delivery
- **WHEN** an issue event is delivered
- **THEN** the repository's fetch wakes

### Requirement: Refetch on the issues event
The desktop SHALL read that repository's issue lists again on the event, both
assignment filters; the issues of other repositories stay.

#### Scenario: One repository moved
- **WHEN** `issues_changed` names a repository
- **THEN** both assignment filters of that repository are read again, and no
  other

### Requirement: Text filter of the Issues tab
A text box SHALL narrow the Issues tab to the words of the number, title, body,
labels or assignees, kept in the URL.

#### Scenario: Words of a title
- **WHEN** words are typed in the box
- **THEN** the tab shows the issues whose text holds them

### Requirement: When Refresh shows
Refresh SHALL be offered only while a repository in view polls or its webhook is
down (`pull-requests`).

#### Scenario: All webhooks up
- **WHEN** no repository in view polls or has its webhook down
- **THEN** there is no Refresh

### Requirement: Refresh of the issues
Refresh SHALL read the issues from the forge again.

#### Scenario: A refresh
- **WHEN** Refresh is clicked
- **THEN** the issues are read again

### Requirement: Create task from an issue
Create task in an issue's row menu SHALL open the New dialog (`desktop-app`,
"Issue in the create of the New dialog") with the issue's body, repository and
host.

#### Scenario: A chosen issue
- **WHEN** Create task is chosen on an issue
- **THEN** the New dialog opens filled from it

### Requirement: Issue line of the description
The description SHALL end with a blank line and `Issue: <url>`.

#### Scenario: A filled description
- **WHEN** the dialog is filled from an issue
- **THEN** the description ends with the issue line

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
