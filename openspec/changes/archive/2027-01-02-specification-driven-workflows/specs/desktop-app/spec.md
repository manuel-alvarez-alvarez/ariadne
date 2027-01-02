# Spec Delta

## RENAMED Requirements

- FROM: `### Requirement: Status tabs of the goals board`
- TO: `### Requirement: Status tabs of the tasks board`

- FROM: `### Requirement: Status filter of the goals board as tabs`
- TO: `### Requirement: Status filter of the tasks board as tabs`

- FROM: `### Requirement: Model of each staffing row before the submit`
- TO: `### Requirement: Model of each agent row before the submit`

- FROM: `### Requirement: Saved fold of a goal`
- TO: `### Requirement: Saved fold of a parent`

- FROM: `### Requirement: Goals board of the selected hosts`
- TO: `### Requirement: Tasks board of the selected hosts`

- FROM: `### Requirement: Host on a goal task card`
- TO: `### Requirement: Host on a task card`

- FROM: `### Requirement: Unreachable host in the label of a goal task card`
- TO: `### Requirement: Unreachable host in the label of a task card`

- FROM: `### Requirement: Unreachable host in the description of a goal task card`
- TO: `### Requirement: Unreachable host in the description of a task card`

- FROM: `### Requirement: Long host name on a goal task card`
- TO: `### Requirement: Long host name on a task card`

- FROM: `### Requirement: Full host name in the description of a goal task card`
- TO: `### Requirement: Full host name in the description of a task card`

- FROM: `### Requirement: Live host label of a goal task card`
- TO: `### Requirement: Live host label of a task card`

- FROM: `### Requirement: Goals board with no goal and no task`
- TO: `### Requirement: Tasks board with no task`

- FROM: `### Requirement: Columns of a task with no goal`
- TO: `### Requirement: Steps of the task panel`

- FROM: `### Requirement: One repository of a task with no goal`
- TO: `### Requirement: One repository of a new task`

- FROM: `### Requirement: Dependencies of a new task with no goal`
- TO: `### Requirement: No dependencies in the New dialog`

- FROM: `### Requirement: Host list of a new session and a new task`
- TO: `### Requirement: Host list of a new task`

- FROM: `### Requirement: Models of a new session and a new task`
- TO: `### Requirement: Models of a new task`

- FROM: `### Requirement: Model and effort at a host change of a new session or task`
- TO: `### Requirement: Model and effort at a host change of a new task`

- FROM: `### Requirement: Source of the repositories and workflows of a new session or task`
- TO: `### Requirement: Source of the repositories and workflows of a new task`

- FROM: `### Requirement: Repository and workflow at a host change of a new session or task`
- TO: `### Requirement: Repository and workflow at a host change of a new task`

- FROM: `### Requirement: Daemon of a new session and a new task`
- TO: `### Requirement: Daemon of a new task`

- FROM: `### Requirement: Host in the request of a new session or task`
- TO: `### Requirement: Host in the request of a new task`

- FROM: `### Requirement: Values of a new goal`
- TO: `### Requirement: Chosen host that goes down`

- FROM: `### Requirement: Repository of Create goal`
- TO: `### Requirement: Repository of Create task`

- FROM: `### Requirement: Goal column of the board`
- TO: `### Requirement: Parent column of the board`

- FROM: `### Requirement: Session title before its goal and task`
- TO: `### Requirement: Session title before its task`

- FROM: `### Requirement: Issue link in the goal facts`
- TO: `### Requirement: Issue link in the task facts`

- FROM: `### Requirement: Session facts inside a goal or a task`
- TO: `### Requirement: Session facts inside a task`

- FROM: `### Requirement: Controls of the Goals header`
- TO: `### Requirement: Controls of the Tasks header`

- FROM: `### Requirement: Unpin of a goal panel on another screen`
- TO: `### Requirement: Unpin of a task panel on another screen`

- FROM: `### Requirement: Goals board without a frame`
- TO: `### Requirement: Tasks board without a frame`

- FROM: `### Requirement: State as an icon on the goals board`
- TO: `### Requirement: State as an icon on the tasks board`

- FROM: `### Requirement: Next page of tasks on the goals board`
- TO: `### Requirement: Next page of tasks on the tasks board`

- FROM: `### Requirement: Empty state of the goals board with pages`
- TO: `### Requirement: Empty state of the tasks board with pages`

- FROM: `### Requirement: Warning for failed tasks on the goals board`
- TO: `### Requirement: Warning for failed tasks on the tasks board`

- FROM: `### Requirement: Tree lines of the goals board`
- TO: `### Requirement: Tree lines of the tasks board`

- FROM: `### Requirement: One row for each task of the goals board`
- TO: `### Requirement: One row for each task of the tasks board`

## ADDED Requirements

### Requirement: First focus in a pane
The pane SHALL open on the first control of its panel, and not on a control of
the frame.

#### Scenario: A panel with a button
- **GIVEN** a panel whose first control is a button below its header
- **WHEN** its pane opens
- **THEN** that button has the focus, and Pin, Expand and Close do not

#### Scenario: A subtask with a parent
- **WHEN** the pane of a subtask opens
- **THEN** the breadcrumb to its parent has the focus
- **AND** it shows the same focus ring as the other controls of the app

### Requirement: One panel at a time in the pane
The pane SHALL hold one panel at a time. A subtask opened from its parent
replaces the panel of the parent and does not stack on it.

#### Scenario: A subtask from the session view of its parent
- **GIVEN** a pane that shows a session of a task
- **WHEN** the user opens a subtask of that task
- **THEN** the pane has the panel of the subtask alone
- **AND** the session view of the parent is not in the page

### Requirement: Breadcrumb from a subtask to its parent
The panel of a subtask SHALL have a breadcrumb to its parent, which opens the
panel of the parent in the place of the subtask.

#### Scenario: Back to the parent
- **GIVEN** a subtask that the user opened from the task `Ship the widget`
- **WHEN** the user clicks the breadcrumb `Ship the widget`
- **THEN** the pane shows that task in the place of the subtask

#### Scenario: A subtask of a subtask
- **GIVEN** a subtask whose parent is also a subtask
- **WHEN** the user opens its panel
- **THEN** the breadcrumb names its own parent alone

### Requirement: Outright close of the pane
Escape inside the pane, or the close control of the pane, SHALL close the pane
outright. It never goes back to a parent that a subtask replaced, also not from
a URL that names a session of a task.

#### Scenario: Escape on a subtask from its parent
- **GIVEN** a subtask that replaced its parent in the pane
- **WHEN** the user presses Escape in the pane
- **THEN** the pane is closed, and the parent does not come back

#### Scenario: A URL with a task and a session
- **GIVEN** the first page of the app, `#/tasks?task=t1&tab=sessions&session=s1`
- **WHEN** the user closes the pane
- **THEN** the URL has no `?task=` and no `?session=`

#### Scenario: Escape in an expanded pane
- **WHEN** the user presses Escape in an expanded pane
- **THEN** the pane closes

#### Scenario: Escape outside the pane
- **WHEN** the user presses Escape while a control of the board has the focus
- **THEN** the pane stays open

### Requirement: Focus inside a replacement panel
A panel that replaces another one SHALL keep the focus inside the new pane.

#### Scenario: A subtask opened from its parent
- **GIVEN** a task that the user opened from the board
- **WHEN** the user opens one of its subtasks
- **THEN** the focus is in the pane of the subtask

### Requirement: Focus of a control that disappears
If a focused control disappears, the focus SHALL return to the pane itself,
unless another control already has the focus. This includes the controls inside
the modal portals of the pane: a cancel of a task, a retry of a task, and a
collapse of the expanded console or diff.

#### Scenario: A canceled task
- **WHEN** the user confirms **Cancel task** in its dialog
- **THEN** the focus is in the pane

#### Scenario: A retried task
- **WHEN** the user picks **Retry task** in the menu of the panel
- **THEN** the focus is in the pane

#### Scenario: A collapsed console or diff
- **WHEN** the user collapses the expanded console or the expanded diff
- **THEN** the focus is in the pane

### Requirement: Pin across the panels of the pane
The pin SHALL be a lasting preference of the reader. It stays when one panel
replaces another in the open pane: a subtask replaces its parent, the breadcrumb
brings the parent back, or one row replaces another.

#### Scenario: From a parent to its subtask and back
- **GIVEN** a pinned task panel with subtasks
- **WHEN** the user opens one of its subtasks and then clicks the breadcrumb
- **THEN** the pane is pinned with the subtask, and then with its parent

#### Scenario: From row to row
- **GIVEN** a pinned task panel beside the board
- **WHEN** the user opens the row of another task
- **THEN** the pane shows that task and is pinned

### Requirement: Param of a carried task panel on the Sessions screen
On the Sessions screen, `?panel_task=` SHALL name a carried task panel.

#### Scenario: A carried task panel
- **GIVEN** a pinned pane at `#/tasks?task=t1&tab=description`
- **WHEN** the user clicks **Sessions**
- **THEN** the URL is `#/sessions?panel_task=t1&tab=description`
- **AND** the task panel is open and pinned

#### Scenario: From the Sessions screen to another one
- **GIVEN** a pinned pane at `#/sessions?panel_task=t1&task=t2`
- **WHEN** the user clicks **Skills**
- **THEN** the URL is `#/skills?task=t1`

### Requirement: No session filter from a carried panel
`?panel_task=` SHALL filter nothing.

#### Scenario: The list beside a carried task
- **WHEN** the user opens `#/sessions?panel_task=t1`
- **THEN** the list does not ask the daemon for the sessions of one task
- **AND** the header has no scope chip for a task

### Requirement: Task and tree filters of the Sessions screen
On the Sessions screen, `?task=` and `?tree=` SHALL stay the filters of the
list. `?task=` narrows it to one task, and `?tree=` to a task with its subtasks.
The URL has one of the two at most.

#### Scenario: A link with a tree filter
- **WHEN** the user opens `#/sessions?tree=t1`
- **THEN** the list shows the sessions of the task `t1` and of its subtasks
- **AND** no pane opens

#### Scenario: A link with a task filter
- **WHEN** the user opens `#/sessions?task=t1`
- **THEN** the list shows the sessions of the task `t1` alone

#### Scenario: A remembered filter beside a carried task
- **GIVEN** a Sessions screen that remembers the tree filter `t9`, and a pinned
  task panel on the board
- **WHEN** the user clicks **Sessions**
- **THEN** the URL is `#/sessions?panel_task=t1&tree=t9`
- **AND** the list shows the sessions of the tree of `t9`

#### Scenario: A close beside a filter
- **GIVEN** the URL `#/sessions?panel_task=t1&tree=t9`
- **WHEN** the user closes the pane
- **THEN** the URL is `#/sessions?tree=t9`

### Requirement: Subtask picked in a carried task panel
A subtask that the user picks or makes inside a carried task panel on the
Sessions screen SHALL take the place of that panel in `?panel_task=`. The
filters of the list stay.

#### Scenario: A new subtask in a carried panel
- **GIVEN** the URL `#/sessions?panel_task=t1&tree=t2`
- **WHEN** the user makes the subtask `t9` in the task panel
- **THEN** the URL is `#/sessions?panel_task=t9&tree=t2`

### Requirement: History entry of a subtask from a carried task panel
A subtask that the user picks inside a carried task panel on the Sessions screen
SHALL take the history entry of that panel.

#### Scenario: A subtask in the place of the panel entry
- **GIVEN** a task panel at `#/sessions?panel_task=t1`
- **WHEN** the user opens the subtask `t2` from that panel
- **THEN** the subtask takes the history entry of the task panel, and adds no
  entry

### Requirement: Command palette beside a carried panel
The command palette SHALL act on the task of a carried panel.

#### Scenario: A carried task on its fan-out step
- **GIVEN** the task `t1` on a fan-out step
- **WHEN** the user opens the palette at `#/sessions?panel_task=t1`
- **THEN** the palette offers **New subtask**

#### Scenario: A carried task
- **WHEN** the user opens the palette at `#/sessions?panel_task=t1`
- **THEN** the palette offers **Open console** and **Open web console**

### Requirement: Custom status selection of the tasks board
The icon of a status menu SHALL hold a custom selection of task statuses.

#### Scenario: Failed and pending tasks
- **WHEN** the user opens `#/tasks?status=failed,pending`
- **THEN** the button `Filter by status` has `aria-pressed` at `true`
- **AND** none of the three status tabs is selected

### Requirement: Old link to the goals board
A link to the route `#/goals` of an earlier release SHALL open the tasks board,
with a `?goal=` of it as `?task=`, since a task from a goal keeps the id of that
goal.

#### Scenario: A saved link
- **WHEN** the user opens a saved link to that route with the id `t1`
- **THEN** the app shows `#/tasks?task=t1`

### Requirement: Filter by a pick in the work column
When the user picks the seat or the task in the work column, the table SHALL
narrow to the sessions of that seat or task.

#### Scenario: The user picks a task
- **GIVEN** the sessions of two tasks in the table
- **WHEN** the user picks the first task in the work column
- **THEN** the table shows only the sessions of that task

### Requirement: Scope chip of the Sessions header
The header of the Sessions screen SHALL have one chip for a `?task=` or a
`?tree=` scope. This spec calls it the task chip in both cases.

#### Scenario: A task in the URL
- **WHEN** the URL of the Sessions screen has `?task=` with the id of a task
- **THEN** the header shows a chip for that task

#### Scenario: A tree in the URL
- **WHEN** the URL of the Sessions screen has `?tree=` with the id of a task
- **THEN** the chip names that task and says `with subtasks`

### Requirement: Subtasks in the scope of the task chip
The task chip SHALL have the control `With subtasks`, which changes `?task=` to
`?tree=` and back with the same id.

#### Scenario: The control turned on
- **GIVEN** the URL `#/sessions?task=t1`
- **WHEN** the user turns `With subtasks` on
- **THEN** the URL is `#/sessions?tree=t1`
- **AND** the list shows the sessions of `t1` and of its subtasks

### Requirement: One header component of the panels
The task and session panels, and the session drill-downs in the task panel,
SHALL share one header component. It has an optional breadcrumb row, the title
row and a dense meta row, in this order. The title row has the title first, and
then its controls (see "Title row that ends with the controls").

#### Scenario: A subtask under its parent
- **WHEN** the user opens a subtask from the panel of its parent
- **THEN** the header has the breadcrumb of the parent, then the title of the
  subtask, then its meta row

### Requirement: Target of the breadcrumb of a panel
The breadcrumb of a panel SHALL lead back to the entity that the panel is
drilled into: the parent for the panel of a subtask, and the task for one of its
sessions.

#### Scenario: Back to the parent
- **GIVEN** the panel of a subtask
- **WHEN** the user selects the breadcrumb
- **THEN** the panel of its parent opens

#### Scenario: Back to the task
- **GIVEN** a session that the user opened in the panel of its task
- **WHEN** the user selects the breadcrumb
- **THEN** the panel shows the task

### Requirement: Panels with no breadcrumb
A panel SHALL carry no breadcrumb for a task with no parent, or for a session
that the user opens on its own.

#### Scenario: A task with no parent
- **WHEN** the user opens a task with no parent
- **THEN** its header has no breadcrumb

#### Scenario: A session on its own
- **WHEN** the user opens a session on its own
- **THEN** its header has no breadcrumb

### Requirement: Cached content on a failed refresh
Every read that has content cached SHALL keep that content on the screen when a
refresh fails. This holds for the shared tables, the tasks board, the subtask
list of a task, and a task panel with its history.

#### Scenario: The tasks board
- **GIVEN** the tasks board with a cached task
- **WHEN** a refresh of the tasks fails
- **THEN** the board still shows that task

#### Scenario: An empty subtask list
- **GIVEN** a task whose cached subtask list is empty
- **WHEN** a refresh of the subtasks fails
- **THEN** the panel still shows `No subtasks yet`

#### Scenario: A task with an empty history
- **GIVEN** an open task panel on its history, which is empty
- **WHEN** a refresh of the task and its history fails
- **THEN** the panel still shows the task and `The task has not moved yet`

#### Scenario: A table with rows
- **GIVEN** a table with the cached row `alpha`
- **WHEN** a refresh of the table fails
- **THEN** the table still shows `alpha`

### Requirement: Warning over outdated content
Content whose refresh failed SHALL be under one warning, "Could not refresh …",
which marks the content as possibly outdated and has a **Retry** for that read
alone.

#### Scenario: The subtask list of a task
- **WHEN** a refresh of a cached subtask list fails
- **THEN** the warning `Could not refresh subtasks` is above the list, with
  **Retry**
- **AND** it says that the content may be outdated

#### Scenario: Two reads that failed
- **GIVEN** a task panel where the refresh of the task and of its history failed
- **WHEN** the user looks at the panel
- **THEN** it has the warnings `Could not refresh this task` and `Could not
  refresh history`, each with its own **Retry**

### Requirement: End of the warning over outdated content
The refresh warning SHALL leave with the next successful refresh.

#### Scenario: A retry that succeeds
- **GIVEN** a cached subtask list under the refresh warning
- **WHEN** the user selects **Retry** and the read succeeds
- **THEN** the warning goes away, and the list stays

#### Scenario: A retry on the tasks board
- **GIVEN** cached tasks on the board under a warning with **Retry**
- **WHEN** the user selects **Retry** and the read succeeds
- **THEN** the warning goes away, and the tasks stay

#### Scenario: A retry of each read of a task panel
- **GIVEN** a task panel with a warning for the task and one for its history
- **WHEN** the user selects **Retry** on each one and the reads succeed
- **THEN** the two warnings go away, and the content stays

### Requirement: Facts block above the tabs of a panel
The task, session and pull request panels SHALL open on a facts block above
their tabs (see "One design of the facts blocks"). The workflow section of a
stepped task is a separate section (see "Workflow section of the task panel").

#### Scenario: The panel of a task
- **WHEN** the user opens the panel of a task
- **THEN** its facts are above its tabs

### Requirement: Panels that mount the session console
The session view SHALL mount the console in the session panel, in a task and in
a pull request.

#### Scenario: The session panel
- **WHEN** the user opens the panel of a session
- **THEN** it shows the turn console

#### Scenario: A session of a task
- **WHEN** the user opens a session in the panel of a task
- **THEN** it shows the turn console

#### Scenario: A session of a pull request
- **WHEN** the user opens a session in the panel of a pull request
- **THEN** it shows the turn console

### Requirement: Attention items with no task
The choice "No task" of the task filter SHALL keep items with no task reachable.

#### Scenario: The filter No task
- **GIVEN** a drawer with an item that has no task
- **WHEN** the user picks `No task` in the task filter
- **THEN** the drawer shows the item

### Requirement: Places of the cost beside the tokens
A cost SHALL show beside the token figure in these places:
- the task row, where it has a column of its own on the tasks board (see "Cost
  cell of the board")
- the task card
- the facts of the task panel
- the facts of the session panel
- the sessions table

#### Scenario: A task card with a cost
- **GIVEN** a subtask with a cost of 1.42 dollars
- **WHEN** the panel of its parent shows its card
- **THEN** the card shows `$1.42` beside the tokens
- **AND** the description of the link of the card gives the cost in words

#### Scenario: A row of the tasks board
- **GIVEN** a task with 10 input tokens, 5 output tokens and a cost
- **WHEN** the tasks board shows its row
- **THEN** the row shows the input, the cached share and the output as its token
  figure
- **AND** the cost is beside that figure, in its own column

#### Scenario: A session with a cost
- **GIVEN** a session with a cost
- **WHEN** the user opens the sessions table or the panel of the session
- **THEN** the cost is beside the tokens of the session

### Requirement: Switch beside the session actions
Every session outside a cancelled task SHALL offer Switch beside its session
actions.

#### Scenario: A session of a task in progress
- **GIVEN** a session of a task in progress
- **WHEN** the user opens the actions of the session
- **THEN** the actions have Switch

#### Scenario: A session of a cancelled task
- **GIVEN** a session of a cancelled task
- **WHEN** the user opens the actions of the session
- **THEN** the actions have no Switch

### Requirement: Tasks heading of the tasks screen
The tasks screen SHALL have one global "Tasks" heading in the screen header,
with the number of the shown task rows, the subtasks of folded parents included.

#### Scenario: A folded parent
- **GIVEN** an unfolded parent with two subtasks, and a folded parent with one
  subtask
- **WHEN** the user opens the tasks screen with the filter All
- **THEN** the number of the heading is 5

### Requirement: One list of full-width task rows
The tasks board SHALL be one list, and each shown task is one full-width row.
The other rules of the board are these:

- the subtask rows (see "Parent form of the tasks board")
- the rows and the columns (see "Board list as a dense table")
- the widths (see "One grid of the tasks board")
- the `Group` control (see "Group control in the header")
- the `Tree` toggle (see "Place of the Tree toggle")
- the review and babysit rows (see "Review or babysit row under its original
  task")

#### Scenario: Two parents
- **GIVEN** two tasks with two shown subtasks each
- **WHEN** the user opens the tasks screen
- **THEN** the board has six task rows in one list

### Requirement: Row of a parent
A task with a subtask SHALL have its own task row, which starts with a chevron
that opens and closes the rows of its subtasks. The chevron shows at rest, with
no hover and no focus. This spec calls such a task a parent.

#### Scenario: A board at rest
- **GIVEN** a task with two subtasks
- **WHEN** the user opens the tasks screen and does not move the pointer
- **THEN** the row of the task has a chevron, its state icon and its title

#### Scenario: A task with no subtask
- **WHEN** the board shows a task with no subtask
- **THEN** its row has no chevron

### Requirement: Place of a subtask row
An open parent SHALL have the row of each shown subtask below its own row,
indented one level, oldest first. A subtask that is itself a parent has its own
chevron and its own level.

#### Scenario: Two subtasks
- **GIVEN** an open parent with two shown subtasks
- **WHEN** the board shows the parent
- **THEN** the two rows stand below its row, indented, the older one first

#### Scenario: A tree of three levels
- **GIVEN** a subtask that has a subtask of its own, and each parent is open
- **WHEN** the board shows them
- **THEN** the last row is indented two levels

### Requirement: Indentation on the narrowest board
The indentation of a subtask row SHALL take its width from the title alone, so
the other columns stay aligned.

#### Scenario: A subtask of the third level at 33.9rem
- **WHEN** the board is 33.9rem wide and shows a subtask of the third level
- **THEN** its marks, its tokens and its cost are in the columns of the other
  rows, and the board does not scroll sideways

### Requirement: Ended tasks in the Active view
Active SHALL hide the finished, the cancelled and the failed tasks: no agent
works on them.

#### Scenario: A parent with a finished subtask
- **GIVEN** a task in progress with a finished subtask and a subtask in progress
- **WHEN** the user picks Active
- **THEN** the board shows the rows of the task and of the subtask in progress
  alone

#### Scenario: A failed subtask of a task in progress
- **GIVEN** a task in progress with a failed subtask and a subtask in progress
- **WHEN** the user picks Active
- **THEN** the board shows the rows of the task and of the subtask in progress
  alone

#### Scenario: A failed task with no parent
- **GIVEN** a failed task with no parent
- **WHEN** the user picks Active, and then All
- **THEN** the board hides the row under Active
- **AND** the board shows the row under All

### Requirement: Trees that the other views show
All, Finished and the custom filters SHALL show each task with no parent whose
status matches, with every subtask of it.

#### Scenario: A cancelled subtask under All
- **GIVEN** a task in progress with a cancelled subtask
- **WHEN** the user picks All
- **THEN** the board shows the row of the cancelled subtask

### Requirement: State pill with its word in the panes
The panes SHALL keep the state pill with its word.

#### Scenario: A task in its pane
- **WHEN** the user opens the panel of a task in progress
- **THEN** the panel shows the pill "In progress"

### Requirement: Group of the rows of a parent
The rows of a parent and of its subtasks SHALL be adjacent, in a named group
(`<task>: Subtasks`).

#### Scenario: A parent with two subtasks
- **GIVEN** the task "Ship the board" with two shown subtasks
- **WHEN** the user opens the tasks screen
- **THEN** the three rows are in the group "Ship the board: Subtasks"

### Requirement: Gap between two groups
A gap SHALL separate one group of the tasks board from the next.

#### Scenario: Two parents
- **WHEN** the board shows two groups
- **THEN** a gap stands between the last row of the first and the second

### Requirement: Group of a task with no parent and no subtask
A task with no parent and no subtask SHALL be a group of one row, except a
review or babysit that stands under its original task (see "Review or babysit
row under its original task").

#### Scenario: Two such tasks
- **GIVEN** two tasks with no parent, no subtask and no `operation`
- **WHEN** the user opens the tasks screen
- **THEN** each one is a group of one row, outside each other group

### Requirement: Bands of the groups
The groups of the tasks board SHALL sort in three bands: the groups that need
the user, then the live groups, then the groups whose task with no parent is
finished or cancelled.

#### Scenario: Groups of each band
- **GIVEN** a task in progress with a subtask, a finished task with a subtask,
  and three tasks with no subtask: one failed, one in progress and one finished
- **WHEN** the user opens the tasks screen
- **THEN** the failed task is first
- **AND** the two tasks in progress come before the two finished tasks

### Requirement: Group that needs the user
A group SHALL need the user when a task of it has an attention flag on one of
its agents, waits for its approval, or failed.

#### Scenario: A failed subtask
- **GIVEN** two tasks in progress with subtasks, and a failed subtask in the one
  that changed first
- **WHEN** the user opens the tasks screen
- **THEN** the group with the failed subtask is first

#### Scenario: A task that waits for its approval
- **GIVEN** two tasks in progress, of which the one that changed first waits for
  its approval
- **WHEN** the user opens the tasks screen
- **THEN** that task is first

### Requirement: No lift for a stalled task
A stalled task alone SHALL lift neither its group nor itself in the order of the
groups, because Ariadne still tries to recover it
(`scheduler-attention-and-watchdogs`). `State` and `None` do count it (see
"Needs you section").

#### Scenario: A parent with a stalled subtask
- **GIVEN** two tasks in progress with subtasks, and a stalled subtask in the
  one that changed first
- **WHEN** the user opens the tasks screen
- **THEN** the group with the stalled subtask stays second

### Requirement: Order of the groups in a band
In a band, the group whose tasks have the newest `updated_at` SHALL be first.

#### Scenario: Two live groups
- **GIVEN** a live group with a change yesterday and a live group with a change
  today
- **WHEN** the user opens the tasks screen
- **THEN** the group with the change today is first

### Requirement: Keyboard on the row of a parent
The keyboard SHALL reach the chevron and the link of the row of a parent.

#### Scenario: Tab on the row
- **WHEN** the user presses Tab through the row of a parent
- **THEN** the focus comes to the chevron and to the link of the task

### Requirement: Parent with no shown subtask
A parent whose subtasks the status filter hides SHALL have no chevron, and its
row is as the row of a task with no subtask.

#### Scenario: A parent of finished subtasks under Active
- **GIVEN** a task in progress whose subtasks are all finished
- **WHEN** the user picks Active
- **THEN** the row of the task has no chevron, and its fan-out mark shows the
  count

### Requirement: Subtask with no loaded parent
A subtask whose parent is not on a loaded page SHALL stand as a group of its
own, with the link `Parent` to the panel of its parent in the Task cell, until
that page loads.

#### Scenario: A parent on a later page
- **GIVEN** a subtask on the first page, and its parent on the second one
- **WHEN** the board shows the first page
- **THEN** the row of the subtask has the link `Parent` to `?task=` with the id
  of its parent

#### Scenario: The page of the parent loads
- **WHEN** the reader loads the second page
- **THEN** the subtask stands below its parent, with no such link

### Requirement: Folded parent
A folded parent SHALL be its own row alone, with no row of a subtask. Its marks,
its tokens and its cost stay.

#### Scenario: A finished parent with one subtask
- **GIVEN** a finished task with one finished subtask
- **WHEN** the board shows it folded
- **THEN** the row of the task shows, and its fan-out mark has `1/1`
- **AND** the row of the subtask does not show

### Requirement: Parents that start folded
Finished and cancelled parents SHALL start folded, and each other parent starts
open.

#### Scenario: A finished parent
- **GIVEN** a finished parent that the user did not unfold
- **WHEN** the user opens the tasks screen with the filter All
- **THEN** the parent is folded

### Requirement: Folded parent with attention items
A folded parent SHALL show its own attention blocks, and none of its subtasks.

#### Scenario: A folded parent that waits
- **GIVEN** a folded parent with an item of its own, and a subtask with an item
- **WHEN** the board shows the parent
- **THEN** one block shows below its row, for its own item

### Requirement: Attention badge of a folded parent
The row of a folded parent SHALL have the attention badge of its subtasks where
the parent has none of its own.

#### Scenario: A subtask that waits for a permission
- **GIVEN** a folded parent with a subtask whose session waits for a permission
- **WHEN** the board shows the parent
- **THEN** its row has the badge "Waiting for permission"

### Requirement: Three rows of a task card
Each card in the subtask list of the task panel SHALL be three contained rows,
for every status.

#### Scenario: A task with two subtasks
- **GIVEN** a task with two subtasks
- **WHEN** the user opens the subtask list of its panel
- **THEN** the list has a card for each subtask

#### Scenario: A finished task
- **WHEN** the panel of a parent shows the card of a finished subtask
- **THEN** the card has the title row, the workflow row and the last row

### Requirement: Parallel step in the workflow section
In the workflow section, a parallel step SHALL be one node that holds one row
for each member, with the title, the state, the skills, the model and the effort
of the member, and the link to its session.

#### Scenario: A parallel step with two members
- **GIVEN** a task on a parallel step whose first member completed and whose
  second one works
- **WHEN** the user opens the panel of the task
- **THEN** the node has two rows, the first one done and the second one current

#### Scenario: A failed member
- **GIVEN** a parallel step with a failed member
- **WHEN** the user opens the panel of the task
- **THEN** the row of that member is failed, and it shows the report of the
  member

### Requirement: Fan-out step in the workflow section
In the workflow section, the node of a fan-out step SHALL show `<done>/<all>
subtasks`, where a subtask is done when it is `finished` or `cancelled`, and the
number of its failed subtasks where it is not zero.

#### Scenario: A fan-out step that waits
- **GIVEN** a task that waits for the subtasks of `Plan`, of which two are
  finished, one failed and two work
- **WHEN** the user opens the panel of the task
- **THEN** the node of `Plan` says `2/5 subtasks · 1 failed`

### Requirement: Approval in the workflow section
In the workflow section, a step with the `approved` gate SHALL show the gate on
its node, and the state `waits for you` while the task waits for its approval
there.

#### Scenario: A task that waits
- **GIVEN** a task that waits for its approval on `Review specification`
- **WHEN** the user opens the panel of the task
- **THEN** that node says `waits for you`, and it is the current node

### Requirement: Approval block of the task panel
While a task waits for its approval, its panel SHALL show one block above its
facts, with the report of the step, `Approve`, `Send back` and the link
`Changes`. An attention item of the task and its row on the board open this
panel.

#### Scenario: A task that waits for its approval
- **GIVEN** a task that waits for its approval on `Review specification`
- **WHEN** the user opens its panel
- **THEN** the block names the step and shows the report of the reviewer, with
  the two actions

#### Scenario: A task that does not wait
- **WHEN** the user opens the panel of a task that waits for no approval
- **THEN** the panel has no such block

### Requirement: Approve in the task panel
`Approve` SHALL send the approval route of the task to the host of the panel
(`http-api-event-stream-and-usage`, "Approval route"), with no confirmation. The
block leaves after the answer of the daemon.

#### Scenario: A click on Approve
- **GIVEN** the approval block of the task `t1`
- **WHEN** the user clicks `Approve`
- **THEN** the app posts to `/v1/tasks/t1/approve`
- **AND** the block goes away when the daemon answers

#### Scenario: A refused approval
- **WHEN** the daemon refuses the approval
- **THEN** the block stays and shows the reason of the daemon

### Requirement: Send back in the task panel
`Send back` SHALL open a note field in the approval block, and send the note to
the send-back route of the task. An empty note, or one of spaces alone, sends
nothing.

#### Scenario: A note
- **GIVEN** the approval block of the task `t1`
- **WHEN** the user clicks `Send back`, types `Cover the offline case` and sends
- **THEN** the app posts that note to `/v1/tasks/t1/send-back`

#### Scenario: No note
- **WHEN** the user sends the field empty
- **THEN** the app posts nothing, and the field says that a note is required

#### Scenario: A note that the daemon did not get
- **GIVEN** a note in the field
- **WHEN** the request fails
- **THEN** the field keeps the note and shows the reason

### Requirement: Changes beside the approval
`Changes` in the approval block SHALL open the Diff tab of the task, with the
approval block still in view. The user reads the specification there before the
answer.

#### Scenario: A click on Changes
- **GIVEN** the approval block of a task whose branch has a specification
- **WHEN** the user clicks `Changes`
- **THEN** the Diff tab shows the files of the specification
- **AND** `Approve` and `Send back` are still in view

### Requirement: Wait of a task in its panel
The state pill of a task that waits SHALL say the wait beside the status: `waits
for you` for its approval, and `waits for N subtasks` for the subtasks of its
fan-out step.

#### Scenario: A task that waits for three subtasks
- **GIVEN** a task in progress that waits for its subtasks, of which three have
  not ended
- **WHEN** the user opens its panel
- **THEN** the pill says `In progress · waits for 3 subtasks`

### Requirement: Subtasks tab of the task panel
The panel of a task with a fan-out step SHALL have the tab Subtasks, with one
card for each subtask (see "Three rows of a task card"), in the order of their
creation.

#### Scenario: A task with two subtasks
- **GIVEN** a task with two subtasks
- **WHEN** the user opens the tab Subtasks
- **THEN** it has two cards, and a click on one opens the panel of that subtask

#### Scenario: A task with no fan-out step
- **WHEN** the user opens the panel of a task with no fan-out step
- **THEN** it has no tab Subtasks

#### Scenario: No subtask yet
- **GIVEN** a task on its fan-out step, with no subtask
- **WHEN** the user opens the tab Subtasks
- **THEN** it says `No subtasks yet`

### Requirement: Remote task panel on its worker
On its worker, a remote task panel SHALL use its saved parent title and its
saved workflow, because the worker does not have the parent.

#### Scenario: A worker with no parent
- **GIVEN** a far subtask with the saved parent "Source parent" and the saved
  step "Saved build"
- **WHEN** the user opens the panel of the task on the worker
- **THEN** the panel shows "Source parent" and "Saved build"

#### Scenario: A session of the worker
- **GIVEN** a session of that task on the worker
- **WHEN** the user opens the Sessions screen
- **THEN** the row has the name of the saved step

### Requirement: Hosts matched by their daemon identity
The navigation to a source and the labels of the workers SHALL match the
identities of the daemons to the configured hosts.

#### Scenario: A source parent
- **GIVEN** a far subtask on the host `box`, whose source has the daemon
  identity of `local`
- **WHEN** the user follows the source parent in its panel
- **THEN** the panel of the parent opens on `local`

#### Scenario: A worker with another name in the row
- **GIVEN** a far task that names the host `gpu`, and whose execution owner has
  the daemon identity of `local`
- **WHEN** the app shows its card
- **THEN** the host label is `local`
- **AND** the link of the card stays on the source host

#### Scenario: A session of a worker
- **GIVEN** a session of a far task on the host `box`
- **WHEN** the user opens the panel of the session
- **THEN** its task link opens the task on the source host
- **AND** the app does not read the parent from `box`

#### Scenario: One task in the palette
- **GIVEN** a source and a worker that both list one far task
- **WHEN** the user searches its title in the command palette
- **THEN** the palette shows the task one time

#### Scenario: A change of a far task
- **WHEN** a `task_updated` event arrives for a far subtask
- **THEN** the app reads the usage of its source parent again

### Requirement: Agent rows of the task form
The task form SHALL show one row for each step and each member of the task that
takes an agent, prefilled with the skills of the step. The preferred rank of the
step stands beside the pin picker. A new subtask has the steps of the subflow of
its fan-out step.

#### Scenario: A subflow with two agents
- **GIVEN** a fan-out step whose subflow has "Build" with the skill `coding` and
  "Test" with the skill `testing`
- **WHEN** the user opens the form of a new subtask
- **THEN** the form has a row "Build" with `coding` and a row "Test" with
  `testing`

#### Scenario: An edit of a task with a parallel step
- **GIVEN** a pending task with a parallel step of two members
- **WHEN** the user opens its edit form
- **THEN** the form has a row for each member

### Requirement: Task form of an earlier task with no workflow
The edit form of a task that an earlier release made with no workflow SHALL have
the one row of its agent, with no step.

#### Scenario: A task with no workflow
- **GIVEN** a pending task with no workflow
- **WHEN** the user opens its edit form
- **THEN** the form has one agent row, and it names no step

### Requirement: Order of the fields of the task form
The task form SHALL start with the title and the Markdown description. Then come
the repository, the agent settings and the dependencies, in that order where
applicable. The New dialog has an order of its own (see "Settings row of the New
dialog").

#### Scenario: A new subtask
- **WHEN** the user opens the form of a new subtask
- **THEN** the title and the description come first
- **AND** the repository comes before the agents, and the agents before the
  dependencies

### Requirement: Skeleton for the step of a session row
A Skeleton SHALL stand in for the step of a row while its task loads.

#### Scenario: A task that did not answer
- **GIVEN** a Task workflow table with two rows, whose task still loads
- **WHEN** the pull request panel shows the table
- **THEN** each row shows a Skeleton in place of its step
- **AND** no row shows the id of its step

### Requirement: Step title on the Sessions screen
The Sessions screen SHALL take the title of a step from the loaded row of the
task. It shows the id of the step where the task is not loaded.

#### Scenario: A loaded task
- **GIVEN** a session with the step `review`, and a loaded row of its task that
  gives the step the title `Review`
- **WHEN** the Sessions screen shows the row
- **THEN** the row says `Review`

#### Scenario: No loaded task
- **GIVEN** a session with the step `review`, whose task is not loaded
- **WHEN** the Sessions screen shows the row
- **THEN** the row says `review`

### Requirement: New subtask in the task panel
New subtask SHALL show only while the task is in progress on a fan-out step
(`goal-and-task-lifecycle`, "Creation of a subtask"), in the menu of the panel,
in the empty list of the Subtasks tab and in the command palette.

#### Scenario: A task on its fan-out step
- **GIVEN** a task in progress on its fan-out step, with no subtask
- **WHEN** the user opens its panel
- **THEN** the menu and the empty list have New subtask

#### Scenario: A task on another step
- **GIVEN** a task in progress on the step before its fan-out step
- **WHEN** the user opens its panel, and then the command palette
- **THEN** neither one has New subtask

#### Scenario: A new subtask
- **GIVEN** a task on its fan-out step `plan`
- **WHEN** the user creates a subtask in the form
- **THEN** the app posts to `/v1/tasks` with the `parent_id` of the task

### Requirement: Title search in the URL
The search over task titles SHALL stay in the URL as `q`, beside the status. The
board shows each task whose title has the text, with the parents above it.

#### Scenario: A search on the tasks screen
- **WHEN** the user searches the tasks for `parser`
- **THEN** the URL has `q=parser`
- **AND** the board shows only the tasks whose title has `parser`, and their
  parents

#### Scenario: A search with no match
- **WHEN** the user searches for a text that no task title has
- **THEN** the screen says `No task matches this search. Clear it to see more.`

### Requirement: Live task lists after the end of a tree
A `task_updated` that ends a task with no parent SHALL read the `live` lists
again, since they leave out that task and its subtasks. A task ends as
`finished`, `cancelled` or `failed`.

#### Scenario: A parent that finishes
- **GIVEN** a cached `live` list and a cached list of every task
- **WHEN** a `task_updated` arrives with the status `finished` for a task with
  no parent
- **THEN** the app reads the `live` list again
- **AND** the app does not read the other list again

#### Scenario: A subtask that finishes
- **WHEN** a `task_updated` arrives with the status `finished` for a subtask of
  a task in progress
- **THEN** the app does not read the `live` list again, and the list keeps the
  subtask

### Requirement: Task event after the end of its tree
A later `task_updated` of a subtask of an ended task SHALL NOT put the subtask
back in the `live` lists.

#### Scenario: A subtask that is cancelled with its parent
- **GIVEN** a cancelled task, and a `live` list with no subtask of it
- **WHEN** a `task_updated` arrives for a subtask of that task
- **THEN** the `live` list and its `total` do not change

### Requirement: Host param of a panel link
The panel params `?task=`, `?session=` and `?pr=` SHALL have a `?host=` beside
them for a named host.

#### Scenario: A task of box
- **WHEN** the app links to the task `t1` of `box`
- **THEN** the link is `/tasks?task=t1&host=box`

#### Scenario: A task of local
- **WHEN** the app links to the task `t1` of `local`
- **THEN** the link is `/tasks?task=t1`, with no `?host=`

#### Scenario: A task card of a named host
- **WHEN** the board shows a card of the task `t-box` of `box`
- **THEN** the card links to `?host=box&task=t-box`

#### Scenario: A task panel on a named host
- **GIVEN** the URL `?task=t1&host=box`, where `t1` failed
- **WHEN** the user opens it and picks `Retry task`
- **THEN** the app reads the task from `box`, and sends `POST
  /v1/tasks/t1/retry` to `box`

#### Scenario: An event for the open task of a named host
- **GIVEN** the panel of the task `t1` with `?host=box`
- **WHEN** the stream of `box` sends a `task_updated` with a new title
- **THEN** the panel shows the new title

### Requirement: Host filter by the host that runs the work
The host filter SHALL select the host where a task or session runs, not the
daemon that lists it. The tasks board and the sessions screen show a row when
its run host is in the selection. Under a task chip, the sessions screen shows
every session in the scope of the chip, on each host, because the total of the
daemon counts them all.

#### Scenario: The board under the pick malvarez
- **GIVEN** a task on `local` with a subtask that runs on `malvarez`
- **WHEN** the user picks `malvarez`
- **THEN** the board shows that subtask, under its parent that lives on `local`

#### Scenario: The sessions screen under the pick malvarez
- **GIVEN** a session that runs on `local` and a session that runs on
  `malvarez`, and no task chip
- **WHEN** the user picks `malvarez`
- **THEN** the sessions screen shows only the session that runs on `malvarez`

#### Scenario: The pick local
- **GIVEN** a task that runs on `local`, with a subtask on `local` and one on
  `malvarez`
- **WHEN** the user picks `local`
- **THEN** the board shows only what runs on this machine
- **AND** the sessions screen does so too while it has no task chip

#### Scenario: A tree chip under the pick box
- **GIVEN** a task with a session on `local`, and a subtask of it with a session
  on `box`
- **WHEN** the reader has the pick `box` and the tree chip of that task
- **THEN** the sessions screen shows both sessions
- **AND** the count reads `2 of 2 sessions`

### Requirement: Host of a daemon id
The app SHALL map `host_daemon_id` to the configured host whose `daemon_id`
(`/v1/remote-tasks/protocol`) is equal. It reads no `host` name and no address
to place a row.

#### Scenario: A task that local lists
- **GIVEN** a task that `local` lists, with the daemon id of `box`
- **WHEN** the board shows its row
- **THEN** the row names the host `box`, not `local`

#### Scenario: A far task with another execution owner
- **GIVEN** a far task with the `host_daemon_id` of `box`, whose execution owner
  is `local`
- **WHEN** the board shows its row
- **THEN** the row names the host `box`

### Requirement: Parent under a host pick
A parent SHALL show when it runs on a selected host, or when a subtask of it
runs on one.

#### Scenario: A parent on local with a subtask on box
- **GIVEN** a task on `local` with a subtask that runs on `box`
- **WHEN** the user picks `box`
- **THEN** the board shows the parent with that subtask

#### Scenario: A parent of another host
- **GIVEN** a task on `box` whose subtasks run on `box`
- **WHEN** the user picks `local`
- **THEN** the board does not show the task

### Requirement: Next page of subtasks in the task panel
The Subtasks tab of a task panel SHALL load the next page when the reader
scrolls to the end or presses "Load more subtasks" there.

#### Scenario: A press in the task panel
- **GIVEN** a task panel whose first page does not have the last subtask
- **WHEN** the reader presses "Load more subtasks"
- **THEN** the list shows that subtask

### Requirement: Live tasks of the Active view
The Active view SHALL read the `live` tasks alone
(`http-api-event-stream-and-usage`). So an old task in progress is on the first
pages, and "Load more tasks" never stands there for the subtasks of ended tasks,
which that view hides.

#### Scenario: An old task and an ended parent with 650 subtasks
- **GIVEN** one old task in progress, and a finished task with 650 newer
  subtasks
- **WHEN** the board opens on the Active view
- **THEN** the board shows the old task, and the heading reads `Tasks (1)`
- **AND** there is no button "Load more tasks"

#### Scenario: A parent ends while the board is open
- **GIVEN** the Active view with a parent and its subtasks on the loaded page,
  and an older task on a page that is not loaded
- **WHEN** a `task_updated` event says that the parent is finished
- **THEN** the board shows the older task
- **AND** there is no button "Load more tasks"

#### Scenario: An event of an ended task
- **WHEN** an event says that a subtask of a task in progress is finished
- **THEN** the `live` list keeps that subtask
- **AND** an event of a cancelled task with no parent takes that task out of the
  `live` list

#### Scenario: A subtask moves after its parent ended
- **GIVEN** a parent that is cancelled or finished
- **WHEN** a subtask of it moves
- **THEN** the subtask stays out of the `live` list

### Requirement: Subtask count on the Subtasks tab
The Subtasks tab of a task panel SHALL show the `total` of the page.

#### Scenario: Five subtasks in pages of three
- **GIVEN** a task with 5 subtasks, and 3 of them loaded
- **WHEN** the task panel opens
- **THEN** the Subtasks tab shows 5

### Requirement: Every subtask page for the dependencies
The dependencies of the task form SHALL come from every page of the subtask list
of the parent.

#### Scenario: A parent with 401 subtasks
- **WHEN** the reader opens the form of a new subtask of a parent with 401
  subtasks
- **THEN** the app reads all three pages, and the form offers the subtasks of
  each page as dependencies

### Requirement: Task panel on the host of the task
The panel of a task SHALL open on the host of that task, with its subtasks and
its sessions read there.

#### Scenario: A task of a named host
- **WHEN** the reader opens `?task=<id>&host=box`
- **THEN** the app reads `/v1/tasks/<id>` from `box`

### Requirement: Host that the task dialog writes to
The task dialog SHALL write to the host of its task, and for a new subtask to
the host of its parent.

#### Scenario: A subtask of a parent on box
- **GIVEN** the dialog of a new subtask whose parent is a task of `box`
- **WHEN** the user submits it
- **THEN** the app sends the request to `box`

### Requirement: Sessions screen over the selected hosts
The sessions screen SHALL merge the sessions of the selected hosts (see "Host
filter by the host that runs the work").

#### Scenario: One session on each host
- **GIVEN** a session on `local` and a session on `box`
- **WHEN** the reader opens the sessions screen under All hosts
- **THEN** the screen has both sessions, and each row names its host
- **AND** a click opens a session on its host

#### Scenario: The pick box
- **GIVEN** the same two sessions
- **WHEN** the reader opens the screen under the pick `box`
- **THEN** the screen says "1 of 1 sessions" and names no host

#### Scenario: Two hosts with one task id
- **GIVEN** the hosts `local` and `box`, each with a session of the same task
  id, and a different title of that task on each host
- **WHEN** the screen shows both rows
- **THEN** each row has the title of the task on its own host

### Requirement: Chip under a pick of another host
A task chip SHALL apply while its host is read, even under a pick of a worker
host, since the source daemon lists the sessions of its far tasks.

#### Scenario: A task of local under the pick of a worker
- **GIVEN** a far task of `local` that runs on `box`
- **WHEN** the reader has the pick `box` and the chip of that task
- **THEN** the screen shows the sessions of the far task

### Requirement: Daemon that reads the id of a chip
The app SHALL send the id of a task chip only to the daemon of its host.

#### Scenario: A chip of box
- **GIVEN** the route `/sessions?task=<id>&task_host=box` and the pick `local`
- **WHEN** the sessions screen reads its lists
- **THEN** `box` gets `GET /v1/sessions` with `task=<id>`
- **AND** no other daemon gets that id

### Requirement: Palette entry for a new subtask
Where a task on its fan-out step is open, the command palette SHALL also offer
"New subtask", which is the form of a new subtask of that task, read on the host
of its `?host=` under any pick.

#### Scenario: A task of box under the pick local
- **GIVEN** the pick `local`, and the route `/tasks?task=<id>&host=box` of a
  task on its fan-out step
- **WHEN** the reader opens the palette
- **THEN** the palette offers "New subtask" with the title of that task

#### Scenario: A pick of the entry
- **GIVEN** an open task on its fan-out step
- **WHEN** the user picks "New subtask" in the command palette
- **THEN** the form of a new subtask of that task opens

#### Scenario: A palette with no open task
- **GIVEN** no open task
- **WHEN** the user opens the command palette
- **THEN** the palette has no "New subtask"

### Requirement: Host on a row of a list over all hosts
A row SHALL show its host when the pick is All hosts and `GET /v1/hosts` lists a
named host. A row of `local` then shows the icon of `local`. The rows of the two
Forge tables follow the same requirement (`pull-requests`, `issues-and-tasks`).

#### Scenario: The task rows of two hosts
- **GIVEN** a task on `local` and a task on `box`
- **WHEN** the tasks board shows both under All hosts
- **THEN** each task row has the icon of its host

#### Scenario: A far subtask
- **GIVEN** a subtask on `box` whose parent is on `local`
- **WHEN** the tasks board shows it under All hosts
- **THEN** its row has the icon of `box`

#### Scenario: The session rows of two hosts
- **GIVEN** a session on `local` and a session on `box`
- **WHEN** the sessions screen shows both under All hosts
- **THEN** each row has the icon of its host

### Requirement: No host on a row under one picked host
Under one picked host, `local` included, a row SHALL show no host. The attention
rows, their toasts and the palette rows are not such rows, because they come
from every reachable host under each pick (see "Host on an attention row", "Host
on an attention toast" and "Host on a palette row").

#### Scenario: The pick box on the tasks board
- **GIVEN** the hosts `local` and `box`, and the pick `box`
- **WHEN** the tasks board shows the tasks of `box`
- **THEN** no row has a host icon

#### Scenario: The pick local
- **GIVEN** the hosts `local` and `box`, and the pick `local`
- **WHEN** a screen shows a row of `local`
- **THEN** the row has no host icon

#### Scenario: A task with no parent under one pick
- **GIVEN** the pick `local`, and a task with no parent that runs on `local`
- **WHEN** the tasks board shows it
- **THEN** its row has no host icon

### Requirement: No host with only local listed
With only `local` listed, no row and no panel SHALL show a host, and no
attention row, attention toast or palette row names one.

#### Scenario: The tasks board with one host
- **GIVEN** `local` as the only listed host
- **WHEN** the tasks board shows a task and its subtask
- **THEN** no row has a host icon

#### Scenario: The task panel with one host
- **GIVEN** `local` as the only listed host
- **WHEN** the reader opens the panel of a task
- **THEN** the panel has no host icon

### Requirement: Error titles with the name of the host
For a named host, the error titles of the task panel, the session panel, the
sessions list of a panel and the session activity tab SHALL end in `on NAME`.

#### Scenario: A task that did not load
- **WHEN** the panel of a task on `box` fails to load it
- **THEN** the title is "Could not load task <id> on box"

#### Scenario: A session that did not load
- **WHEN** the panel of a session on `box` fails to load it
- **THEN** the title starts with "Could not load session" and ends in "on box"

#### Scenario: A sessions list that did not load
- **WHEN** the Sessions tab of a task on `box` fails to load its list
- **THEN** the title is "Could not load sessions on box"

#### Scenario: An activity tab that did not load
- **WHEN** the "Agent activity" tab of a session on `box` fails to load
- **THEN** the title is "Could not load agent events on box"

### Requirement: Toast of a task action on a named host
For a named host, the toast of a task action, such as a cancel or a retry, SHALL
end in `on NAME`.

#### Scenario: A cancel of a task on box
- **WHEN** the user cancels a task on `box`
- **THEN** the toast says "Task cancelled on box"

### Requirement: Row of a created task on the tasks board
A `task_created` event SHALL add a row to the tasks board with no reload, for a
subtask below its parent.

#### Scenario: A created task with no parent
- **GIVEN** a tasks board with one task
- **WHEN** a `task_created` event arrives for a task with no parent
- **THEN** the board shows the row of the new task
- **AND** the heading counts two tasks

#### Scenario: A created subtask
- **WHEN** a `task_created` event arrives for a subtask of an open parent
- **THEN** the board shows its row below the parent

### Requirement: Row of an updated task on the tasks board
A `task_updated` event SHALL change or move a row of the tasks board with no
reload.

#### Scenario: A subtask that finishes
- **GIVEN** a tasks board on All with a parent and its subtask in progress
- **WHEN** a `task_updated` event says that the subtask is finished
- **THEN** the row of the subtask has the finished icon, and the fan-out mark of
  the parent counts it

### Requirement: No breadcrumb on a task with no parent
The panel of a task with no parent SHALL have no breadcrumb.

#### Scenario: The panel of a task with no parent
- **WHEN** the user opens the panel of a task with no parent
- **THEN** the panel has no link to a parent

### Requirement: New button of the tasks board
The header of the tasks board SHALL have one "New" button, which opens the New
dialog and shows the `N` hint. It has no menu.

#### Scenario: A click on New
- **WHEN** the user clicks `New` in the header of the tasks board
- **THEN** the New dialog opens

### Requirement: New task in the command palette
The command palette SHALL have "New task", which opens the New dialog.

#### Scenario: The entry over an open task
- **GIVEN** an open task
- **WHEN** the user picks "New task" in the command palette
- **THEN** the New dialog opens, with no parent for the new task

### Requirement: One form of the New dialog
The New dialog SHALL have one form, which creates a task with no parent. It
offers no choice between a task and another kind of work.

#### Scenario: An open dialog
- **WHEN** the user opens the New dialog
- **THEN** its title is `New task`, and no control changes what it creates

#### Scenario: A job for one agent
- **GIVEN** a workflow of the user with one step
- **WHEN** the user picks it and creates
- **THEN** the task has the one agent of that step

### Requirement: Workflow picker of the New dialog
The workflow picker of the New dialog SHALL list each workflow of the catalog
with its name, its description and the titles of its steps. It has no entry for
no workflow. A workflow with an `invalid` document is disabled, with its reason.

#### Scenario: The shipped workflows
- **WHEN** the user opens the workflow picker
- **THEN** `specification` and `develop-review-land` each show their description

#### Scenario: A workflow with no description
- **GIVEN** a converted workflow with no description
- **WHEN** the user opens the workflow picker
- **THEN** its row has its name and its step titles alone

#### Scenario: A document that the daemon cannot read
- **GIVEN** a workflow whose entry has `invalid`
- **WHEN** the user opens the workflow picker
- **THEN** its row is disabled and gives the reason

### Requirement: Start of the workflow picker
The workflow picker of the New dialog SHALL start on the default workflow of the
picked repository, where no edit sets it. The workflow of the last create does not
count.

#### Scenario: A repository with a default workflow
- **GIVEN** a repository with the default workflow `specification`
- **WHEN** the user picks it
- **THEN** the workflow picker shows `specification`

#### Scenario: A last create on another workflow
- **GIVEN** that repository, and a last create in it on `develop-review-land`
- **WHEN** the user opens the New dialog
- **THEN** the workflow picker shows `specification`

### Requirement: Agent rows of the New dialog
The New dialog SHALL show one agent row for each step and each member of the
workflow that takes an agent, in their order, with a model, an effort and
skills. A step with a `session` has none, and the steps of a subflow have none,
because the agent of the fan-out step staffs each subtask.

#### Scenario: The specification workflow
- **WHEN** the user picks `specification`
- **THEN** the dialog has rows for `Specify`, `Review specification`, `Plan` and
  `Validate`
- **AND** `Land` says `Worked by the agent of Specify`, and no row names a step
  of the subflow

#### Scenario: A parallel step
- **GIVEN** a workflow with a parallel step of two members
- **WHEN** the user picks it
- **THEN** the dialog has a row for each member

### Requirement: Values of an agent row
An agent row of the New dialog SHALL start with the last choice for that step of
that workflow, where the host still has it, else with the skills of the step and
no model.

#### Scenario: A first task on a workflow
- **GIVEN** no saved choice for `specification`
- **WHEN** the user picks it
- **THEN** each row has the skills of its step and says `Choose a model`

#### Scenario: A second task on a workflow
- **GIVEN** a last create on `specification` with a model and an effort in each
  row
- **WHEN** the user opens the dialog
- **THEN** each row has the model and the effort of that create

### Requirement: Use for all steps
An agent row with a model SHALL have the action `Use for all steps`, which
copies its model and its effort to each other row whose step permits the rank of
that model. The other rows stay as they are, and the dialog names them.

#### Scenario: A model that each step permits
- **GIVEN** the model of `Specify` has the rank `frontier`, which each step of
  `specification` permits
- **WHEN** the user picks `Use for all steps` in that row
- **THEN** each row has that model and that effort

#### Scenario: A step that does not permit the rank
- **GIVEN** a model of the rank `flagship`, and a step with `ranks: [balanced]`
- **WHEN** the user picks `Use for all steps`
- **THEN** the row of that step does not change, and the dialog names it

### Requirement: Agents in the request of a new task
The New dialog SHALL send the `workflow` and one entry in `agents` for each
agent row, with its step or its member, its model, its effort and its skills.

#### Scenario: A create on specification
- **WHEN** the user creates a task on `specification` with a model in each row
- **THEN** the request has the workflow `specification` and four agents, each
  with its step

### Requirement: No landing select in the New dialog
The New dialog SHALL have no landing select: the landing of a task is the option
of its repository.

#### Scenario: The settings of a new task
- **WHEN** the user opens the New dialog
- **THEN** the dialog shows a workflow picker, and no landing select

### Requirement: Whole settings at the narrowest window
No setting of the New dialog SHALL be cut off at the narrowest window of the
app, 900 by 600 pixels.

#### Scenario: Settings row in a small window
- **GIVEN** a window of 900 by 600 pixels
- **WHEN** the user opens the dialog
- **THEN** its three settings are side by side, each one whole in the window

#### Scenario: Last agent row in a small window
- **GIVEN** a window of 900 by 600 pixels, and a task with a workflow of three
  columns
- **WHEN** the user scrolls the form
- **THEN** the last agent row comes into view

### Requirement: Last choices of the New dialog
The New dialog SHALL open on the repository and the host of the last create, and
on the agent rows of the last create on the workflow that it shows (see "Start of
the workflow picker").

#### Scenario: Two tasks in a row
- **GIVEN** a last task on the default workflow of its repository, with a model
  and the effort `high` in each row
- **WHEN** the user opens the dialog, writes a description and presses ⌘Enter
- **THEN** the new task has the same repository, workflow, models and efforts

### Requirement: Last choices across a restart
`ariadne.settings` SHALL hold the last choices of the New dialog, so that they
survive a restart. Choices that an earlier release saved for another kind of
work do not count.

#### Scenario: Restart after a create
- **GIVEN** a user who created a task
- **WHEN** the app starts again
- **THEN** the New dialog opens with the choices of that task

#### Scenario: Choices of an earlier release
- **GIVEN** an app whose saved choices are of an earlier release, for another
  kind than a task
- **WHEN** the user opens the New dialog
- **THEN** the settings have their defaults

### Requirement: Last choices after a create
The app SHALL save the last choices only after a create succeeds.

#### Scenario: Refused task
- **GIVEN** an app with no saved choice
- **WHEN** the daemon refuses the create of a task
- **THEN** the app saves no choice

### Requirement: Value of a setting of the New dialog
Each value in the New dialog SHALL be the user's own edit, else the saved
choice, else the default.

#### Scenario: Edit over a saved choice
- **GIVEN** a saved model
- **WHEN** the user picks a different model
- **THEN** the setting shows the picked model

#### Scenario: No saved choice
- **GIVEN** no saved choice for the workflow `ship`
- **WHEN** the user picks `ship`
- **THEN** each agent row has the skills of its step and no model

### Requirement: Setting after a saved choice that does not count
Where a saved choice does not count, the setting SHALL be empty or on its
default.

#### Scenario: Deleted repository
- **GIVEN** a saved repository that the host no longer has
- **WHEN** the dialog opens
- **THEN** the repository is empty, and the dialog asks for one

#### Scenario: Skill that is gone
- **GIVEN** a saved agent row of the step Build with a skill that is gone
- **WHEN** the dialog opens
- **THEN** the row has the skills of the step

### Requirement: Required settings named under the form
A required setting of the New dialog with no value SHALL be named under the
form.

#### Scenario: Empty dialog
- **WHEN** the user opens the dialog with no value
- **THEN** the dialog says `Write a description. Pick a repository.`

#### Scenario: Agent rows with no model
- **GIVEN** a task with a workflow of the steps Build and Test
- **WHEN** no agent row has a model
- **THEN** the dialog says `Choose a model for Build and Test.`

### Requirement: Toast of a task created on a named host
The toast after a create on a named host SHALL name the host. A different
requirement says what opens after the create (see "Panel of a created task").

#### Scenario: A task on box in the toast
- **WHEN** the user creates the task "On box" on `box`
- **THEN** the toast says "Task created" and "On box on box"

### Requirement: Values of a new task from an issue
From an issue, the New dialog SHALL take the description, the repository and the
host of the issue.

#### Scenario: Task from an issue
- **GIVEN** a last create in the repository `site`, and an issue of `widgets`
- **WHEN** the user opens the dialog from the issue
- **THEN** the dialog has the description of the issue and the repository
  `widgets`, and not `site`

### Requirement: Issue in the create of the New dialog
The create of the New dialog from an issue SHALL send the title and the URL of
the issue.

#### Scenario: Create of the task of an issue
- **GIVEN** a New dialog from the issue `Fix the widget`
- **WHEN** the user creates the task
- **THEN** the request has the `title` `Fix the widget` and the URL as
  `issue_url`

### Requirement: No edit from a filled setting
A filled setting SHALL be no edit.

#### Scenario: A dialog with saved choices
- **GIVEN** a New dialog that saved choices filled
- **WHEN** the user presses Escape
- **THEN** the dialog closes with no question

### Requirement: Host of Create task
Create task of an issue SHALL open the New dialog on the picked host if that
host has the repository, else on `local`.

#### Scenario: The picked host has the repository
- **GIVEN** the pick `box`, and the repository on `local` and `box`
- **WHEN** the user picks Create task
- **THEN** the dialog opens on `box`

#### Scenario: All hosts, with the repository on local
- **GIVEN** the pick All hosts, and the repository on `local` and `box`
- **WHEN** the user picks Create task
- **THEN** the dialog opens on `local`

### Requirement: Create task without the repository on local
Create task of an issue SHALL be disabled where `local` does not have its
repository, because the settings daemon creates each task. The menu item says
so.

#### Scenario: An issue of box alone
- **GIVEN** the repository `acme/widgets` on `box` alone
- **WHEN** the user opens the menu of its issue
- **THEN** Create task is disabled, with `local has no checkout of acme/widgets`

### Requirement: Optional base field of the New dialog
The New dialog SHALL have an optional text field `Base branch`, on a line of its
own under the settings row.

#### Scenario: A task with a base
- **GIVEN** a New dialog with each setting
- **WHEN** the user types `release/2.1` in `Base branch` and creates
- **THEN** the body of `POST /v1/tasks` has the `base_branch` `release/2.1`

#### Scenario: A small window
- **GIVEN** a window of 900 by 600 pixels
- **WHEN** the user opens the dialog
- **THEN** the field is whole in the window

#### Scenario: A base that the daemon refuses
- **GIVEN** a daemon that refuses the base `main~1`
- **WHEN** the user creates the task
- **THEN** the dialog shows the reason, and the field still has `main~1` (see
  "Create that the daemon refuses")

### Requirement: Base through a change of repository or host
A change of repository or of host SHALL keep the text of `Base branch`.

#### Scenario: Another repository
- **GIVEN** a New dialog with the base `feature/search`
- **WHEN** the user picks another repository
- **THEN** the field has `feature/search`

#### Scenario: Another host
- **GIVEN** a New dialog with the base `feature/search`
- **WHEN** the user picks another host
- **THEN** the field has `feature/search`

### Requirement: No saved base of the New dialog
The base SHALL NOT be a last choice of the New dialog (see "Last choices of the
New dialog").

#### Scenario: The next task
- **GIVEN** a task that the user created with the base `feature/search`
- **WHEN** the user opens the dialog again
- **THEN** the repository is the last one, and the field `Base branch` is empty

### Requirement: Repository in the form of a new subtask
The form of a new subtask SHALL show the repository of its parent, and the
picker allows no change.

#### Scenario: The repository of the parent
- **GIVEN** a parent in the repository `/first`
- **WHEN** the user opens the form of a new subtask
- **THEN** the picker shows `/first` and the user cannot change it

### Requirement: Loading of the fields of the task form
The steps, the repository and the dependency options of a task form SHALL wait
for the detail of the task, or of the parent for a new subtask, and for their
own queries.

#### Scenario: An edit of a task before its detail
- **GIVEN** a task whose detail has not arrived
- **WHEN** the user opens the form that edits the task
- **THEN** the form has the Skeletons `Loading repository`, `Loading steps` and
  `Loading dependencies`

### Requirement: Parent column of a subtask
Under `State` and `None`, the Parent column SHALL show the title of the parent
of a subtask as a link to `?task=`. Where the parent is not loaded, the link
reads `Parent`.

#### Scenario: Subtask of the task Alpha
- **GIVEN** a subtask of the task `Alpha` with the id `t-alpha`
- **WHEN** the board shows the form `State` or `None`
- **THEN** the board has a Parent column directly after Task
- **AND** the row of the subtask has the link `Alpha` to `?task=t-alpha`,
  outside the link of the row

#### Scenario: Parent column under Parent
- **WHEN** the board shows the form `Parent`
- **THEN** the board has no Parent column

#### Scenario: Width of the board
- **GIVEN** a board 54rem wide with the form `None`
- **WHEN** the board gets narrower, to 33.9rem
- **THEN** the Parent column shows at 54rem, between the task and the workflow
- **AND** it does not show at 33.9rem

### Requirement: Parent column of a task with no parent
The Parent column SHALL be empty for a task with no parent.

#### Scenario: Task with no parent in the State form
- **GIVEN** a task with no parent
- **WHEN** the board shows the form `State`
- **THEN** the row of the task has no link in the Parent column

### Requirement: Names of the board columns
One line of the tasks board SHALL name its columns: Task, Workflow, Tokens,
Cost, Updated and PR.

#### Scenario: Two subtasks of one parent
- **WHEN** the board shows a parent with two subtasks, and no row names its host
- **THEN** one line over the rows has the names Task, Workflow, Tokens, Cost,
  Updated and PR

### Requirement: Tokens and cost of a parent
The row of a parent SHALL show the tokens and the cost of its tree, from the
total of the daemon (`tree_usage`), open and folded.

#### Scenario: A parent that spent more than its subtasks
- **GIVEN** a parent with the `tree_usage` of 8 million input tokens, none
  cached, 0.4 million output tokens and the cost 12.8, and two subtasks of 1000
  tokens
- **WHEN** the board shows its row
- **THEN** the row reads `↑8M 0.0% ↓400k` and `$12.80`

### Requirement: Tooltip of the tokens of a parent
The tooltip of the Tokens cell of a parent SHALL give its own usage and the
usage of its tree on two lines, above the lines of its steps.

#### Scenario: A parent with subtasks
- **WHEN** the pointer is on the token figure of a parent
- **THEN** the tooltip has `This task` and `With subtasks`, each with its tokens
  and its cost

### Requirement: Usage totals from the daemon alone
The app SHALL add up no usage of tasks or sessions, and so shows no total of the
whole board.

#### Scenario: Two parents
- **WHEN** the board shows two parents with their tokens
- **THEN** each row has the total that the daemon gives
- **AND** no total of the two shows

### Requirement: Mark of a parallel step
In the Workflow cell, a parallel step SHALL be one mark in the width of a usual
mark, which stacks one small mark for each member with its own state: later,
current, done or failed.

#### Scenario: Three members
- **GIVEN** a parallel step with one completed member, one that works and one
  that failed
- **WHEN** the board shows the row of the task
- **THEN** the mark of the step has three small marks, done, current and failed

#### Scenario: The tooltip
- **WHEN** the pointer is on that mark
- **THEN** the tooltip names each member with its state, its model and its
  session link

### Requirement: Mark of a fan-out step
In the Workflow cell, a fan-out step SHALL be its mark and `<done>/<all>` from
the `subtasks` of the row, where a subtask is done when it is `finished` or
`cancelled`. A step with no subtask has no count. The tooltip also gives the
number of the failed subtasks.

#### Scenario: Two of five
- **GIVEN** a task whose fan-out step has five subtasks, of which one is
  finished and one cancelled
- **WHEN** the board shows its row
- **THEN** the mark of that step has `2/5`

#### Scenario: No subtask yet
- **WHEN** the board shows a task before its fan-out step
- **THEN** the mark of that step has no count

#### Scenario: Subtasks that Active hides
- **GIVEN** a task in progress whose five subtasks are all finished
- **WHEN** the user picks Active
- **THEN** the mark has `5/5`

### Requirement: Mark of an approval
In the Workflow cell, a step with the `approved` gate SHALL have a gate sign on
its mark. While the task waits for its approval there, the mark has the
attention colour and the cell says `waits for you` in place of the name of the
step.

#### Scenario: A task that waits for its approval
- **GIVEN** a task that waits for its approval on `Review specification`
- **WHEN** the board shows its row
- **THEN** the mark has the attention colour, and the cell says `waits for you`

#### Scenario: An approved step
- **GIVEN** a task whose step with the `approved` gate is done
- **WHEN** the board shows its row
- **THEN** its mark is a check with the gate sign

### Requirement: Mark of an included step
A step that an include brought SHALL have the mark of its own form, with nothing
that names the include.

#### Scenario: An included workflow
- **GIVEN** a task whose workflow included `develop-review-land`
- **WHEN** the board shows its row
- **THEN** the cell has a usual mark for each of its three steps

### Requirement: One grid of the tasks board
The tasks board SHALL be one grid, and each line takes its columns, so the
columns align from line to line.

#### Scenario: The figures of a parent and a subtask
- **WHEN** the board shows the row of a parent and the row of a subtask
- **THEN** their tokens end at one place, and so do their costs, each below the
  end of its column name

### Requirement: Widths at which a board column hides
Each part of the tasks board SHALL hide below its width in this table, but the
operation name of a review or babysit row does not hide (see "Operation name in
the Workflow cell"):

```
name of the current step   below 60rem
Parent column              below 54rem
Host column                below 50rem
Updated column             below 46rem
PR column                  below 40rem
```

#### Scenario: Each width
- **WHEN** the board is 33.9rem, 40rem, 46rem and 50rem wide
- **THEN** it shows none of PR, Updated and Host, then PR, then PR and Updated,
  then all three

#### Scenario: The name of the current step
- **WHEN** the board is 59.9rem wide, and then 60rem
- **THEN** the name of the step does not show, and then it shows whole

#### Scenario: The Parent column
- **WHEN** a board with no group is 33.9rem wide, and then 54rem
- **THEN** the Parent column does not show, and then it shows

### Requirement: Form that the Group control starts on
The `Group` control SHALL start on `Parent`. A saved form of an earlier release
that no longer exists counts as `Parent`.

#### Scenario: First visit to the tasks screen
- **GIVEN** an app that has no saved form of the control
- **WHEN** the user opens the tasks screen
- **THEN** the control shows `Subtasks under their task`
- **AND** the board shows each subtask below its parent

### Requirement: One set of tasks in each form of Group
Each form of `Group` SHALL show the same tasks, but for the subtasks of a folded
parent: those that the status filter, the title search and the host selection
leave.

#### Scenario: Active filter
- **GIVEN** a board with tasks in each status, and each fold open
- **WHEN** the user picks each form of `Group` under the Active filter
- **THEN** each form shows the same tasks, with no finished, no cancelled and no
  failed one

#### Scenario: Title search
- **GIVEN** a board with a search for `later`
- **WHEN** the user picks each form of `Group`
- **THEN** each form shows the same tasks

#### Scenario: Picked host
- **GIVEN** the tasks `here` on `local`, and `there` and `alone there` on `box`
- **WHEN** the user picks each form of `Group` with `box` as the picked host
- **THEN** each form shows `there` and `alone there` alone

#### Scenario: Far task under a picked host
- **GIVEN** a task on `box`, and `box` as the picked host
- **WHEN** the user picks each form of `Group`
- **THEN** the row of the task names no host, and the board has no Host column

#### Scenario: Far task of local
- **GIVEN** a task that `local` holds and that runs on `box`
- **AND** a board that reads the two hosts
- **WHEN** the user picks each form of `Group`
- **THEN** each form shows the row of `local` one time, with the host `box`
- **AND** no form shows the copy of `box`

#### Scenario: More tasks to load
- **GIVEN** a host with 5 tasks that gives 3 in its first page
- **WHEN** the user presses `Load more tasks` in a form of `Group`
- **THEN** that form shows the 5 tasks

### Requirement: Parent form of the tasks board
The form `Parent` SHALL be the list with each subtask below its parent, the
folds of the parents and the order of the groups (see "Row of a parent", "Place
of a subtask row", "Bands of the groups").

#### Scenario: Subtasks of two parents
- **GIVEN** a board with two tasks that each have subtasks
- **WHEN** the user picks `Subtasks under their task`
- **THEN** the board shows two parents, each with its own subtasks below it

### Requirement: One flat list of the None form
The form `None` SHALL be one flat list, with no indentation and no chevron.

#### Scenario: Subtasks of two parents with no group
- **GIVEN** a board with two tasks that each have subtasks
- **WHEN** the user picks `No group`
- **THEN** the board shows each task in one list
- **AND** the board shows no section line, and the Parent column names each
  parent

### Requirement: Empty State and None forms of the board
With no task to show, `State` and `None` SHALL have one muted line that says so.

#### Scenario: Board with no task left
- **GIVEN** a board whose status filter leaves no task
- **WHEN** the board shows the form `State` or `None`
- **THEN** the board shows the line `No tasks`

#### Scenario: Active filter with more pages
- **GIVEN** a host with more pages, whose loaded tasks are finished
- **WHEN** the board shows the form `None` under the Active filter
- **THEN** the line says `No active tasks loaded`

#### Scenario: Host that did not answer
- **GIVEN** a host whose tasks did not load, and no other task to show
- **WHEN** the board shows the form `State` or `None`
- **THEN** the line says `Tasks are not loaded`, and not that there is no task

#### Scenario: First read of the tasks
- **GIVEN** a first read of the tasks that has no answer yet
- **WHEN** the board shows the form `State` or `None`
- **THEN** the line says `Tasks are not loaded`
- **AND** it says `No tasks` after an answer with no task

### Requirement: Saved folds of the tasks board
The app SHALL keep each fold of the tasks board in `localStorage`, across a
restart.

#### Scenario: Folds of two sections
- **GIVEN** a user who unfolded `Done` and folded `Waiting`
- **WHEN** the app starts again
- **THEN** `Done` shows its tasks, and `Waiting` shows its line alone

#### Scenario: Folds of two parents
- **GIVEN** a user who folded the parent `Alpha` in progress and unfolded the
  finished parent `Beta`
- **WHEN** the app starts again
- **THEN** `Alpha` is folded and `Beta` is unfolded

### Requirement: Pair rows under Parent and None
Under `Parent` and `None`, a review or babysit row SHALL show directly under its
original task, in the group of that task.

#### Scenario: Pair under a subtask
- **GIVEN** a subtask `Dense`, and a review of its request
- **WHEN** the board shows the form `Parent`
- **THEN** the review is in the group of the parent of `Dense`, directly under
  `Dense`

#### Scenario: Pair in the flat list
- **GIVEN** a review with newer activity than each other task
- **WHEN** the board shows the form `None`
- **THEN** the review stands directly under its original task, and not first

### Requirement: Fold of a pair row with its group
A review or babysit row under its original task SHALL fold with the group of
that task.

#### Scenario: Fold of the parent
- **GIVEN** a parent with a subtask, and a review and a babysit under that
  subtask
- **WHEN** the user folds the parent
- **THEN** the board shows none of the three rows

### Requirement: Group with a pair row that needs the user
A group SHALL sort as a group that needs the user when a review or babysit row
under one of its tasks needs the user (see "Group that needs the user").

#### Scenario: Failed review under a subtask
- **GIVEN** a parent with a failed review under one of its subtasks
- **AND** a newer task in progress with no subtask
- **WHEN** the board shows the form `Parent`
- **THEN** the parent stands above the newer task

### Requirement: Menu triggers in the panels
Each menu trigger of a panel, `More task actions`, `More session actions` and
`More pull request actions`, SHALL be an icon button. The actions of the panel
are in that menu (see "Actions of a panel in the pane").

#### Scenario: A task on its fan-out step
- **GIVEN** the panel of a task in progress on its fan-out step
- **WHEN** the user opens `More task actions`
- **THEN** the menu has `New subtask` and `Cancel task`
- **AND** neither of these actions shows as an icon button

#### Scenario: A form from the menu
- **GIVEN** the form that `New subtask` of the menu opened
- **WHEN** the user presses Escape
- **THEN** the focus is on `More task actions`

#### Scenario: A task with no subtask yet
- **WHEN** the empty list of the Subtasks tab shows
- **THEN** its `New subtask` action is an icon button

### Requirement: Cancel of a task with subtasks
The dialog of Cancel task SHALL say how many subtasks the cancel also ends,
where the task has subtasks that have not ended.

#### Scenario: A parent with two open subtasks
- **GIVEN** a task in progress with two subtasks that have not ended
- **WHEN** the user picks Cancel task
- **THEN** the dialog says that two subtasks are cancelled too

### Requirement: One icon of each tab concept
One tab concept SHALL have one icon in the whole app. Sessions has the same icon
in the task and pull request panes. These are the concepts:

```
Panes and pages     Description, History, Diff, Subtasks, Sessions, Console,
                    Agent activity, Pull requests, Issues, Learned, AI, Write,
                    Preview
Tasks board         Active, All, Finished
Settings dialog     Connection, Display, Updates, Terminal, Webhook tunnel,
                    Diagnostics
```

#### Scenario: Sessions in two panes
- **WHEN** the panes of a task and a pull request show
- **THEN** the tab `Sessions` has the same icon in each pane

#### Scenario: Two concepts
- **WHEN** the tabs of two different concepts show
- **THEN** their icons are different

### Requirement: Parent in the breadcrumb of a subtask
The breadcrumb of a subtask SHALL show a Skeleton while its parent loads.

#### Scenario: A subtask panel before its parent
- **GIVEN** a subtask whose parent has not loaded
- **WHEN** its panel shows
- **THEN** a Skeleton named `Loading parent` is in the breadcrumb
- **AND** no button to the parent shows

### Requirement: Conditions of the actions in a session row
Switch, Resume and Kill in a session row menu SHALL show under the conditions of
the session panel.

#### Scenario: A live session
- **WHEN** the user opens the menu of a live session
- **THEN** it has Kill and no Resume

#### Scenario: An ended session of a cancelled task
- **WHEN** the user opens the menu of an ended session of a cancelled task
- **THEN** it has Resume, no Kill and no Switch

### Requirement: Frame controls with no row of their own
A pane SHALL have no row for its frame controls.

#### Scenario: Top of a task panel
- **WHEN** a task panel with no breadcrumb shows
- **THEN** the first row of its header is the title row, with Pin, Expand and
  Close on it

### Requirement: Title row that ends with the controls
The title row of each panel and of each session drill-down SHALL end with the
menu, then Pin, Expand and Close, and SHALL have no other icon.

#### Scenario: Task panel
- **GIVEN** a task panel 384px wide in a window that can pin
- **WHEN** the user looks at its title row
- **THEN** the row has the title, then `More task actions`, `Pin inspector`,
  `Expand the panel` and `Close`, on one line

#### Scenario: Session of a pull request
- **WHEN** the user opens a session from a pull request panel
- **THEN** the title row ends with `More session actions`, `Pin inspector`,
  `Expand the panel` and `Close`

### Requirement: One size for the icon buttons of a header
The icon buttons of one header SHALL have one size, also the clear button of a
scope chip: 2rem in the screen header, 1.75rem in the other headers.

#### Scenario: Clear button of the task chip
- **WHEN** the Sessions screen shows the sessions of one task
- **THEN** the button `Show sessions for every task` is 32px wide and 32px high,
  as each other icon button of that header

#### Scenario: Buttons of a panel header
- **WHEN** a task panel shows
- **THEN** its menu, Pin, Expand and Close are each 28px wide and 28px high

### Requirement: No fact without a value
A fact with no value SHALL NOT show. No block shows a dash or placeholder words.

#### Scenario: Task with no worktree, commit and request
- **WHEN** a task panel shows a task with no worktree, no merge commit, no
  request, no parent and no issue
- **THEN** the block has `Branch`, `Base`, `Landing` and `Tokens` alone

#### Scenario: Model with few fields
- **GIVEN** a gateway that gives no type, context window, owner and date of a
  model
- **WHEN** the user opens the sheet of the model from any cell of its row
- **THEN** the sheet has none of these facts

#### Scenario: AI output with no probability
- **WHEN** the learned permission sheet shows an output with a danger alone
- **THEN** it shows `AI label` and `Danger`, and no probability, threshold, cap
  or risk tags

### Requirement: Facts of a session in its panel
The session panel SHALL show these facts, in this order: `Task`, `Pull request`,
`Step`, `Model`, `Continues`, `Directory`, `Agent session id`, `Tokens`, `Needs
attention since`.

#### Scenario: Session with each fact
- **GIVEN** a session with a value for each fact
- **WHEN** the user opens its own panel
- **THEN** the block has the nine facts in that order

#### Scenario: Session with no task
- **GIVEN** a session that has only a model
- **WHEN** the user opens its panel
- **THEN** the block has `Model` and `Tokens`

### Requirement: Repository and base in the task facts
`Repository` SHALL show the folder of the repository of the task. `Base` shows
its base in effect (see "Base fact of a task").

#### Scenario: Task with no named base
- **GIVEN** a task in the repository `/home/me/dev/ariadne` with the base branch
  `main`
- **WHEN** the user opens its panel
- **THEN** `Repository` shows `ariadne`, and `Base` shows `main`

#### Scenario: Task with a named base
- **GIVEN** a task with the named base `feature/search` in that repository
- **WHEN** the user opens its panel
- **THEN** `Repository` shows `ariadne`, and `Base` shows `feature/search`
- **AND** the Repositories screen shows `main` for the repository

### Requirement: Host of a session row outside the pick
Under a task chip, each row of a session that runs on a host outside the pick
SHALL name that host.

#### Scenario: A task with sessions on two hosts
- **GIVEN** the pick `box`, and the tree chip of a task with a session on
  `local` and a subtask session on `box`
- **WHEN** the screen shows the two rows
- **THEN** the row of the first session names `local`, and the other row names
  no host

### Requirement: Value that takes the full width of a facts block
One long value (a path, a branch, a key, a text over 40 characters) or a list
SHALL take the full width of a facts block. The limit holds for each free text,
such as a title, a model pin with its effort or an owner.

#### Scenario: Text at the limit
- **GIVEN** a facts block 544px wide
- **WHEN** it shows a text of 40 characters and a text of 41 characters
- **THEN** the first takes one column, and the second the full width

#### Scenario: Model with a long name
- **WHEN** a session panel shows the pin
  `claude-agent-acp:claude-sonnet-5-with-a-long-name`
- **THEN** `Model` takes the full width
- **AND** the short pin `stub:model` takes one column

#### Scenario: Worktree of a task
- **WHEN** a task panel shows the worktree of the task
- **THEN** `Worktree` takes the full width

### Requirement: Open console of a task on a named host
The entry "Open console" of the menu of the task panel SHALL pass the id of the
task and the name of its host to `open_console`, which attaches to the agent of
the current step (`command-line-interface`, "Attach during a wait").

#### Scenario: A task on box
- **GIVEN** the panel of a task on `box`
- **WHEN** the reader picks "Open console"
- **THEN** the app calls `open_console` with the id of the task and the host
  `box`

### Requirement: Workflow help after comments and blank lines
The help of the workflow editor SHALL work in a document that starts with blank
lines or comments.

#### Scenario: Two blank lines at the start
- **GIVEN** a document with two blank lines and a comment before `name: demo`
- **WHEN** the cursor is at the start of a line of its first step
- **THEN** the editor offers the keys of a step

### Requirement: Help at the top of a workflow document
At the top of the document, the workflow editor SHALL offer `name:`,
`description:` and `steps:`, except a key that the document already has. It
offers nothing in the value of `name` or of a `description`.

#### Scenario: An empty document
- **WHEN** the cursor is at the start of an empty document
- **THEN** the editor offers `name:`, `description:` and `steps:`

#### Scenario: The cursor in the name
- **WHEN** the cursor is after `name: ` on its line
- **THEN** the editor offers nothing

### Requirement: Completion of an include
At the start of an entry of a list of steps, the workflow editor SHALL offer
`id:` and `include:`. After `include:`, it offers each workflow of the catalog
but the one that the document names, with its description as the detail.

#### Scenario: An include of a shipped workflow
- **GIVEN** the document of the workflow `release`, and the catalog with
  `develop-review-land`
- **WHEN** the cursor is after `- include: `
- **THEN** the editor offers `develop-review-land` with its description, and not
  `release`

### Requirement: Fan-out step in the workflow preview
The preview SHALL draw the subflow of a fan-out step inside its card, as a rail
of its own with the heading `Each subtask runs`.

#### Scenario: The plan step of specification
- **WHEN** the preview shows `specification`
- **THEN** the card of `Plan` has a rail with Develop, Review and Land, numbered
  from `1`

### Requirement: Parallel step in the workflow preview
The preview SHALL draw the members of a parallel step side by side inside its
card, with no number on them. Where the preview is too narrow, they stand one
below the other.

#### Scenario: Two members
- **WHEN** the preview shows a parallel step with two members
- **THEN** its card has the card of each member, with its title, its skills and
  its ranks

### Requirement: Include in the workflow preview
The preview SHALL draw an include as one card with the name and the description
of its workflow, which opens to the steps of that workflow.

#### Scenario: An include of develop-review-land
- **WHEN** the preview shows a draft with that include, and the user opens its
  card
- **THEN** the card shows Develop, Review and Land

### Requirement: Description in the workflow preview
The preview SHALL show the `description` of the workflow above its first step,
where the document has one.

#### Scenario: A workflow with a description
- **WHEN** the preview shows `develop-review-land`
- **THEN** its description stands above the step Develop

### Requirement: Workflow with an invalid document
The Workflows screen SHALL show a workflow whose entry has `invalid` with its
text in the editor, the refusal on its line, and no preview. The row of the
picker has a mark that says that no new task can run on it.

#### Scenario: A document that the upgrade could not convert
- **GIVEN** a stored workflow with `invalid` on line 3
- **WHEN** the user opens it on the Workflows screen
- **THEN** the editor shows its text and marks line 3 with the refusal

#### Scenario: A save of a good document
- **GIVEN** the same workflow
- **WHEN** the user writes a YAML document over it and saves
- **THEN** the mark goes away, and the preview shows its steps

### Requirement: Specification scope on the Skills screen
The Skills screen SHALL show the scope of a skill as a word, with
`Specification` for the scope `specification`, and SHALL offer it among the
scopes of a new skill.

#### Scenario: The openspec skill
- **WHEN** the user opens the skill `openspec` on the Skills screen
- **THEN** it has the scope `Specification` and the mark `shipped`
- **AND** the user can edit and reset it

### Requirement: Use of the openspec skill on the Skills screen
The Skills screen SHALL say on a skill of the scope `specification` that Ariadne
adds it to the agents of a specification (`specification-tools`, "Skill of a
specification tool").

#### Scenario: The note
- **WHEN** the user opens the skill `openspec`
- **THEN** a note says which agents get it

### Requirement: Landing and Specification of the repository dialog
The repository dialog SHALL have the select `Landing`, with `Merge` and
`Request`, and the select `Specification`, with each specification tool that
Ariadne knows. A new repository starts on `Merge` and `OpenSpec`. An edit shows
the stored values.

#### Scenario: A new repository
- **WHEN** the user opens the dialog of a new repository
- **THEN** `Landing` shows `Merge` and `Specification` shows `OpenSpec`

#### Scenario: An edit to Request
- **GIVEN** a repository on `Merge`
- **WHEN** the user picks `Request` and saves
- **THEN** the app sends `"landing": "pr"`, and no other option of the
  repository changes

#### Scenario: One tool
- **GIVEN** an Ariadne that knows OpenSpec alone
- **WHEN** the user opens the select `Specification`
- **THEN** it offers `OpenSpec` alone

### Requirement: Landing and specification of a repository row
The Setup cell of a repository row SHALL have one pill for the landing and one
for the specification tool, beside the pill of the default workflow.

#### Scenario: A repository on a request
- **GIVEN** a repository with the landing `pr` and the specification tool
  `openspec`
- **WHEN** the table shows its row
- **THEN** the cell has the pills `Request` and `OpenSpec`

### Requirement: Node warning in the Review step
The Review step of Add machine SHALL show the Node warning of the inspection as
a warning with its text, and the user can still add the machine.

#### Scenario: A machine with no Node
- **GIVEN** an inspection whose answer warns that `npx` is not on the machine
- **WHEN** the dialog shows the Review step
- **THEN** the warning shows, and the button that adds the machine is enabled

### Requirement: Problem of a host of the release before in the app
The Hosts screen SHALL show a host of the release before with its one sync
problem, which says to update the host (`hosts`, "Problem of a host of the
release before"). The screen adds no second message for it.

#### Scenario: A host that is not updated
- **GIVEN** a ready host of the release before
- **WHEN** the user opens the Hosts screen
- **THEN** its row has one problem, with the text of the daemon

### Requirement: One height of the screen header
The shell SHALL have one screen header, 3rem high.

#### Scenario: The header of the Tasks screen
- **WHEN** the Tasks screen is open in a window 1400 CSS pixels wide
- **THEN** its screen header is 48 CSS pixels high

### Requirement: One level-one heading with the screen name
The screen header SHALL have the name of the screen as its only `h1`.

#### Scenario: The name of the Tasks screen
- **WHEN** the Tasks screen is open
- **THEN** the page has one `h1`, with the text `Tasks`

#### Scenario: The description of a screen
- **GIVEN** a screen with a description
- **WHEN** the pointer is over the name of the screen in the header
- **THEN** a tooltip shows the description

### Requirement: Controls inline in the screen header
The screen header SHALL show all controls inline if they fit.

#### Scenario: A wide Tasks screen
- **WHEN** the Tasks screen is open in a window 1400 CSS pixels wide
- **THEN** the header shows `Group` and `Tree` inline
- **AND** it has no **Filters** button

### Requirement: Filters button for the controls that do not fit
If the controls do not all fit, the screen header SHALL reserve room for one
**Filters** button and put the controls that do not fit, in order, in the
popover of that button.

#### Scenario: A narrow Tasks screen
- **GIVEN** the Tasks screen in a window 900 CSS pixels wide
- **WHEN** the user clicks **Filters**
- **THEN** the popover shows `Tree`

#### Scenario: A folded filter of the Sessions screen
- **GIVEN** the route `#/sessions?q=build` in a window 900 CSS pixels wide
- **WHEN** the user picks **Last 7 days** in the activity filter of the popover
- **THEN** the URL has `?since=`
- **AND** the URL keeps `?q=build`

### Requirement: Fixed header controls as icons
Below 72rem, the fixed controls of the screen header, which are the status tabs
of the tasks and the attention control, SHALL show icons without labels.

#### Scenario: A Tasks header of 60rem
- **WHEN** the header of the Tasks screen is 60rem wide
- **THEN** the status tabs show their icons without labels
- **AND** the attention control shows its icon without a label

#### Scenario: Fixed controls that fit
- **WHEN** the window of the Tasks screen has a width from 920 to 1280 CSS
  pixels
- **THEN** the title and the fixed controls fit in the header

### Requirement: One row of the screen header
The screen header SHALL stay one row high at every window width, also with a
pinned inspector.

#### Scenario: A pinned inspector beside the Tasks screen
- **GIVEN** a window 1152 CSS pixels wide with a pinned inspector
- **WHEN** the header of the Tasks screen is 576 CSS pixels wide
- **THEN** the header is 48 CSS pixels high

#### Scenario: A narrow window
- **WHEN** the window becomes 900 CSS pixels wide
- **THEN** the height of the header does not change

### Requirement: One detail pane over the screen
The details of a task, a session and a pull request (`pull-requests`) SHALL
occupy one pane that floats over the screen at its right edge.

#### Scenario: An open task
- **WHEN** the user opens `#/tasks?task=t1`
- **THEN** a pane with the task floats over the board
- **AND** the pane is not a modal dialog

### Requirement: Pane contents that the URL selects
The URL SHALL select the contents of the pane.

#### Scenario: Another task in the URL
- **GIVEN** a pane that shows the task of `?task=t1`
- **WHEN** the URL changes to `?task=t2`
- **THEN** the same one pane shows the task `t2`

### Requirement: Full screen behind the pane
The screen SHALL keep its full width and its layout behind the pane.

#### Scenario: The board behind an open task
- **WHEN** a task is open over the board
- **THEN** the board is alone in its row of the shell, at its full width

### Requirement: Close by a click on the scrim
A click on the scrim SHALL close the pane, the same as the close button.

#### Scenario: A click beside an open task
- **GIVEN** the URL `#/tasks?task=t1`
- **WHEN** the user clicks the scrim
- **THEN** the pane closes and the URL is `#/tasks`

#### Scenario: The scrim of an expanded pane
- **GIVEN** a pane that is expanded
- **WHEN** the user clicks the scrim
- **THEN** the pane closes

### Requirement: Session drill-downs in the same pane
A session drill-down SHALL use the same pane.

#### Scenario: A session of a task
- **WHEN** the user opens `#/tasks?task=t1&tab=sessions&session=s1`
- **THEN** the one pane shows the session `s1`

### Requirement: Focus on the opener after a close
A close of the pane SHALL return the focus to the control that opened it, where
that control is still on the screen.

#### Scenario: A task opened from the board
- **GIVEN** a task that the user opened by its link on the board
- **WHEN** the pane closes
- **THEN** that link has the focus

#### Scenario: An expanded pane
- **GIVEN** a task that the user opened by its link on the board and expanded
- **WHEN** the pane closes
- **THEN** that link has the focus

### Requirement: Scroll of the pane body
The body of the pane SHALL scroll within the height that remains, with one
full-height child for the session view.

#### Scenario: A long task
- **WHEN** the contents of a task are higher than the space below the header
- **THEN** the body of the pane scrolls

#### Scenario: A session in the pane
- **WHEN** the pane shows a session
- **THEN** the session view fills the height of the body

### Requirement: Nonmodal region of the pinned inspector
The pinned inspector SHALL remain a named nonmodal region.

#### Scenario: A pinned task
- **WHEN** the user pins the pane of the task `Ship the widget`
- **THEN** the pane is a region with the name `Ship the widget`, and no modal
  dialog

### Requirement: Overlay after an unpin
After **Unpin inspector**, the next pane SHALL open as an overlay.

#### Scenario: A task after an unpin
- **GIVEN** a pane that the user unpinned and closed
- **WHEN** the user opens a task
- **THEN** its pane is not pinned
- **AND** its header has **Pin inspector** with `aria-pressed` at `false`

### Requirement: Filters that a carried panel leaves behind
The link of a sidebar entry SHALL take no filter of the screen that it leaves.

#### Scenario: A search on the Tasks screen
- **GIVEN** a pinned task panel at `#/tasks?task=t1&q=x&status=all`
- **WHEN** the user clicks **Hosts**
- **THEN** the URL has `?task=t1`, and no `?q=` and no `?status=`

### Requirement: Pinned task panel on every screen
A pinned task panel SHALL stay open on every screen.

#### Scenario: A pinned task on the Skills screen
- **GIVEN** a pinned task panel on the board
- **WHEN** the user clicks **Skills**
- **THEN** the URL is `#/skills?task=t1` and the task panel is open

### Requirement: Session picked beside a carried task panel
A session that the user picks from the list SHALL replace the carried panel.

#### Scenario: A session row beside a carried task
- **GIVEN** a pinned pane at `#/sessions?panel_task=t1`
- **WHEN** the user picks the row of the session `s1`
- **THEN** the URL is `#/sessions?session=s1` and the pane is pinned

### Requirement: Breadcrumb in the place of a Back button
A session drill-down SHALL have its breadcrumb in the place of a "Back to …"
button.

#### Scenario: A session of a task
- **WHEN** the user opens a session in the panel of its task
- **THEN** the header has the breadcrumb of the task, and no `Back to …` button

### Requirement: Failed refetch of a panel with cached data
A failed refetch of a task that is already cached SHALL show that task, under
its one title, with one inline notice above it. It does not show a second title,
and the panel is not lost.

#### Scenario: A task panel whose daemon is busy
- **GIVEN** an open panel of a cached task
- **WHEN** a refetch of the task fails
- **THEN** the panel shows the task with one title
- **AND** one notice is above its content

### Requirement: Load error of a first read
A read that never succeeded SHALL show the load error, and not the refresh
warning.

#### Scenario: A first read of the tasks that fails
- **GIVEN** no cached tasks
- **WHEN** the read of the tasks fails
- **THEN** the board shows the error `Could not load tasks` with its reason
- **AND** it does not say that the content may be outdated

#### Scenario: A table with no cached rows
- **WHEN** the first read of a table of profiles fails
- **THEN** it shows `Could not load profiles`, and not `Could not refresh
  profiles`

### Requirement: Switch entry of the plus menu
The plus menu SHALL have Switch agent/model where the task of the session is not
cancelled.

#### Scenario: A session of a cancelled task
- **GIVEN** a session whose task is cancelled
- **WHEN** the user opens the plus menu
- **THEN** the menu has no `Switch agent/model`

### Requirement: URL of the event stream of a host
The app SHALL build the URL of the event stream of a host from the address of
the host and the filters of the stream.

#### Scenario: A stream of one task on box
- **GIVEN** the host `box` at `http://box.test:7676`
- **WHEN** the app opens a stream of `box` for the task `t1`
- **THEN** the URL is `http://box.test:7676/v1/events/stream?task=t1`

#### Scenario: A host that the app cannot reach
- **WHEN** the app asks for the stream URL of a host that is down
- **THEN** there is no URL

### Requirement: Keys of the host of an event
Each event SHALL patch and invalidate the keys of the host that it came from.

#### Scenario: A new task on box
- **WHEN** the stream of `box` sends a `task_created`
- **THEN** the app has the task under the keys of `box`
- **AND** the app does not have it under the keys of `local`

### Requirement: Host at the start of each query key
Every query key of the app SHALL start with its host: `[host, entity, "list" |
"detail", ...]`.

#### Scenario: One task id on two hosts
- **GIVEN** a task with the id `t1` on `local` and one with the id `t1` on `box`
- **WHEN** the app reads the two tasks
- **THEN** the app keeps the two answers apart

### Requirement: Lists of an entity on one host
The app SHALL be able to invalidate the lists of an entity on one host alone.

#### Scenario: The tasks of box
- **GIVEN** cached task lists of `local` and `box`
- **WHEN** a `task_created` arrives from `box`
- **THEN** the app reads the task lists of `box` again
- **AND** the app does not read those of `local` again

### Requirement: Link without a host param
A link without `?host=` SHALL resolve to `local`.

#### Scenario: A link to a task
- **WHEN** the user opens `/tasks?task=t1`
- **THEN** the app reads the task `t1` from `local`

### Requirement: One list query for each selected host
For a list over many hosts, the app SHALL run one list query for each selected
host.

#### Scenario: The tasks of two hosts
- **GIVEN** the selected hosts `local` and `box`
- **WHEN** a screen lists the tasks
- **THEN** the app sends one `GET /v1/tasks` to `local` and one to `box`

### Requirement: Host of each row of a list over many hosts
Each row of a list over many hosts SHALL carry the host that the app read it
from.

#### Scenario: One task of each host
- **GIVEN** a task on `local` and a task on `box`
- **WHEN** a screen lists the tasks of the two hosts
- **THEN** the first row has the host `local`, and the second one `box`

### Requirement: Sessions tab of a task on a named host
The Sessions tab of a task panel SHALL open the sessions of a named host on that
host, as the session panel does (see "Streams of a session on its host").

#### Scenario: A session of a task on box
- **GIVEN** the panel of a task on `box`
- **WHEN** the reader opens a session from its Sessions tab
- **THEN** the app opens the stream of that session on `box`

### Requirement: Host on a row under a pick that is gone
A saved pick that `GET /v1/hosts` no longer lists SHALL count as All hosts for
the host on a row.

#### Scenario: The saved pick gone on the tasks board
- **GIVEN** the saved pick `gone`, the listed hosts `local` and `box`, and a
  task on each
- **WHEN** the tasks board shows the tasks
- **THEN** each row has the icon of its host

#### Scenario: The saved pick gone on the sessions screen
- **GIVEN** the saved pick `gone`, and a session on `box`
- **WHEN** the sessions screen shows the session
- **THEN** its row has the icon of `box`

### Requirement: Host in the heading of a panel
The task and session panels SHALL name their host when a named host is listed,
under any pick. Each one names it by its icon in its heading.

#### Scenario: The panel of a local task
- **GIVEN** the hosts `local` and `box`
- **WHEN** the reader opens the panel of a task on `local`
- **THEN** the heading has the icon of `local`

#### Scenario: The panel of a task on box
- **GIVEN** the pick `box`
- **WHEN** the reader opens the panel of a task on `box`
- **THEN** the heading has the icon of `box`

#### Scenario: The panel of a session on box
- **WHEN** the reader opens the panel of a session on `box`
- **THEN** the heading has the icon of `box`

### Requirement: Host and reason in an error
An error of a named host SHALL name the host and give its reason.

#### Scenario: The tasks of box fail
- **GIVEN** the pick `box`
- **WHEN** `box` fails to list its tasks with "box is broken"
- **THEN** the board shows an error state with "Could not load tasks on box" and
  "box is broken"

### Requirement: Line for the hosts that a screen does not show
With more than one listed host in the selection, the tasks board and the
sessions screen SHALL each show one line, "Not shown". It names each listed host
that the screen does not read, with its host icon and the reason that the
settings daemon gives.

#### Scenario: A host that is down on the tasks board
- **GIVEN** the listed hosts `local` and `box`, where `box` is down with
  "connection refused"
- **WHEN** the tasks board shows its rows under All hosts
- **THEN** the line reads "Not shown:" with the icon of `box`, `box` and
  "(connection refused)"

#### Scenario: A host that is down on the sessions screen
- **GIVEN** the same hosts, and a session on `local`
- **WHEN** the sessions screen shows its rows under All hosts
- **THEN** the screen has the same line, and the row has the icon of `local`

### Requirement: Line for a host that still loads
While one host has not answered and a different host has, the tasks board and
the sessions screen SHALL show a line "Still loading", which names the host that
loads with its host icon.

#### Scenario: Box loads on the tasks board
- **GIVEN** `local`, which answered with one task
- **WHEN** `box` has not answered
- **THEN** the board has the task and the line "Still loading:" with the icon of
  `box`

#### Scenario: Box loads on the sessions screen
- **GIVEN** `local`, which answered with one session
- **WHEN** `box` has not answered
- **THEN** the screen has the session and the line "Still loading:" with the
  icon of `box`

### Requirement: Skeleton rows of a multi-host list
A multi-host list SHALL retain the rows that arrived and append skeleton rows
while other hosts load.

#### Scenario: Tasks of one of two hosts
- **GIVEN** the tasks of `local` and no answer of `box`
- **WHEN** the tasks board shows
- **THEN** the tasks of `local` show, with skeleton rows below them

### Requirement: Create task in the Issues menu
The Issues menu SHALL offer **Create task**, which opens the New dialog on the
issue (see "Values of a new task from an issue").

#### Scenario: Pick Create task
- **WHEN** the user picks **Create task** in the menu of the issue #12
- **THEN** the New dialog opens on the facts of the issue #12

### Requirement: Task status before Switch
Switch in a session row menu SHALL wait for the task status, which the first
opening of the menu loads.

#### Scenario: A slow task
- **GIVEN** a session of a task whose status is not read
- **WHEN** the user opens its row menu for the first time
- **THEN** the app reads the task, and Switch is not enabled before the answer

#### Scenario: Switch to a successor
- **GIVEN** the task status is loaded
- **WHEN** the user picks Switch, a model and an effort, and the daemon answers
  with a successor
- **THEN** the app opens the successor

### Requirement: Group control in the header
The `Group` control SHALL stand in the header of the tasks screen.

#### Scenario: Header of the tasks screen
- **WHEN** the user opens the tasks screen
- **THEN** its header has a select with the accessible name `Group`

### Requirement: One style of the header titles
The titles of a screen, a pane, a sheet and a dialog SHALL have one style.

#### Scenario: Titles of the Tasks screen
- **WHEN** the user opens a task panel, the settings and the daemon logs over
  the Tasks screen
- **THEN** each title has the font, the size, the weight and the line height of
  the title of the screen

### Requirement: Name of each header icon button
Each icon button of a header SHALL have an accessible name, also the clear
button of a scope chip.

#### Scenario: Narrowest Tasks header
- **GIVEN** a header 36rem wide on the Tasks screen
- **WHEN** a screen reader reads its icon buttons
- **THEN** each one has a name

### Requirement: Text size of the small copy control
The small copy control beside an id or a path SHALL keep the size of its text,
because it is a part of that value.

#### Scenario: Copy control beside the id of a task
- **WHEN** the header of a task panel shows the id of the task
- **THEN** its copy control has the size of the text of the id, and not 1.75rem

### Requirement: Tabs as high as the buttons of a screen header
The tabs of a screen header SHALL be as high as its buttons at each width.

#### Scenario: Tasks header at two widths
- **WHEN** the header of the Tasks screen is 576px wide, and then 1152px wide
- **THEN** its tabs are 32px high at each width

### Requirement: Style of a link in a facts block
A link in a facts block SHALL have one style: an underline on hover.

#### Scenario: Issue of a task
- **WHEN** the user points at the issue link of a task
- **THEN** the link gets an underline

## MODIFIED Requirements

### Requirement: Opener of a replacement panel
An old panel SHALL give the first opener to the panel that replaces it. The
close of the final pane returns the focus to that opener if it remains mounted.

#### Scenario: A close of the replacement task
- **GIVEN** a task that the user opened by its link on the board, and a subtask
  that replaced it
- **WHEN** the user closes the subtask
- **THEN** the link of the task on the board has the focus

#### Scenario: A close after the breadcrumb
- **GIVEN** a task opened from the board, a subtask that replaced it, and the
  breadcrumb back to the task
- **WHEN** the user closes the task
- **THEN** the link of the task on the board has the focus

### Requirement: Params of a carried panel
The link of a sidebar entry SHALL take the params of the pinned panel itself:
`?pr=`, `?task=` or `?session=`, with `?tab=`, `?session=` and `?host=`.

#### Scenario: A task on its History tab
- **GIVEN** a pinned pane at `#/tasks?task=t1&tab=history&host=local`
- **WHEN** the user clicks **Skills**
- **THEN** the URL is `#/skills?task=t1&tab=history&host=local`

#### Scenario: A pull request with a session
- **GIVEN** a pinned pane with `?pr=p1&tab=sessions&session=s1`
- **WHEN** the user clicks **Skills**
- **THEN** the URL is `#/skills?pr=p1&tab=sessions&session=s1`

#### Scenario: A panel tab and the tab of the Permissions screen
- **GIVEN** a pinned task panel with `?tab=description` on the Permissions
  screen
- **WHEN** the user picks the AI tab of the screen
- **THEN** the URL is `#/permissions?task=t1&tab=description&section=ai`
- **AND** the panel stays on its Description tab

### Requirement: Close of an entry over a pinned pane
A sidebar link or a row beside the pinned pane can push a history entry over it.
Close SHALL rewrite such an entry and not step back to the earlier panel.

#### Scenario: A row beside a pinned pane
- **GIVEN** the pinned task `t1`, and the task `t2` that the user opened from
  its row on the board
- **WHEN** the user clicks **Close**
- **THEN** no pane is open, `t1` does not come back, and the URL is `#/tasks`

#### Scenario: A panel on the Sessions screen
- **GIVEN** the URL `#/sessions?panel_task=t1&task=t2&tab=sessions`
- **WHEN** the user clicks **Close**
- **THEN** the URL is `#/sessions?task=t2`

### Requirement: Screens of the app
The app SHALL have these screens and views:

- the tasks board, one list of task rows with each subtask under its parent
- the task panel, with facts, subtasks, diff and history
- Sessions, with the sessions of Ariadne itself, each shown in its console
- Skills
- Repositories
- Agents
- Workflows, with a document editor and a parsed preview
- Permissions
- Dashboards (see "Route of the Dashboards screen")
- a drawer with the daemon logs

#### Scenario: The order of the sidebar
- **WHEN** the user looks at the sidebar
- **THEN** it lists these screens in this order: Tasks, Sessions, Forge,
  Repositories, Workflows, Agents, Skills, Permissions, Dashboards

#### Scenario: The repositories screen
- **WHEN** the user opens `#/repositories`
- **THEN** the app shows the Repositories screen

#### Scenario: A repository in the command palette
- **WHEN** the user picks a repository in the command palette
- **THEN** the app opens `#/repositories`

#### Scenario: A screen that the app does not have
- **WHEN** the user opens `#/graphs`
- **THEN** the app shows `Nothing here`

### Requirement: Status tabs of the tasks board
The tasks board SHALL have the status tabs Active, All and Finished (see "Status
filter of the tasks board as tabs"). Finished holds the statuses `finished`,
`cancelled` and `failed`.

#### Scenario: A pick of a status tab
- **WHEN** the user picks **Finished** on the tasks board
- **THEN** the URL is `#/tasks?status=finished%2Ccancelled%2Cfailed`

### Requirement: Status filter of the tasks board as tabs
The status filter of the tasks board SHALL be the same shared tabs component as
the tabs of the panes.

#### Scenario: A custom selection
- **GIVEN** the route `/tasks?status=failed,pending`
- **WHEN** the board shows
- **THEN** none of the tabs `Active`, `All` and `Finished` is selected

### Requirement: Model of each agent row before the submit
In the New dialog and in the task form, the row of each step or member that
takes an agent SHALL name a concrete `<agent>:<model>` before the form can
submit, where `<agent>` is a registry agent id (`models-effort-and-pins`).

#### Scenario: One row with no model
- **GIVEN** a task form with a row for `Build` that has a model, and a row for
  `Test` that has none
- **WHEN** the user tries to submit it
- **THEN** the form does not submit

### Requirement: Work column of the Sessions screen
The work of a session SHALL be one column with the seat that the session holds
as a badge, and the task that it is under.

#### Scenario: The work of a task session
- **GIVEN** a session of the task `Ship the widget`
- **WHEN** the user opens the Sessions screen
- **THEN** its work shows the badge of the seat and the task in one cell

### Requirement: Clear filters on the Sessions screen
**Clear filters** SHALL drop all the list filters and the task chip in one step.

#### Scenario: A filter and a chip
- **GIVEN** the URL `/sessions?agent=codex-acp&tree=<id>`
- **WHEN** the user selects **Clear filters**
- **THEN** the URL has no filter and no scope
- **AND** the table shows all the sessions

### Requirement: Sessions filters of the daemon
Each filter of the Sessions screen SHALL reach `GET /v1/sessions`: the status,
the seat, the task, the tree, the agent, the directory, the since day, the until
day and the search.

#### Scenario: A seat filter
- **WHEN** the user picks a seat
- **THEN** the app reads `GET /v1/sessions` with that seat

#### Scenario: A search
- **WHEN** the user searches for `PARSER`
- **THEN** the app reads `GET /v1/sessions` with `q=PARSER`

#### Scenario: The live sessions
- **WHEN** the user picks the status **Live**
- **THEN** the app reads `GET /v1/sessions` without `all`, and with a `since`
  that every session is after
- **AND** the table has each live session, also one with no activity for a week

### Requirement: Filters of the attention drawer
Task and reason filters SHALL narrow the one list of the attention drawer.

#### Scenario: A filter by reason
- **GIVEN** a drawer with two items of different reasons
- **WHEN** the user picks one of the reasons
- **THEN** the drawer shows one item and `Showing 1 of 2`

### Requirement: Chord of the New dialog
`n` SHALL open the New dialog.

#### Scenario: The key n on the board
- **GIVEN** the tasks board, with no text control that has the keyboard
- **WHEN** the user presses `n`
- **THEN** the New dialog opens

### Requirement: Start values of the test dialog
The test dialog SHALL be prefilled with the example Run the tests:

```
Title      npm test
Kind       execute
Input      a `command` with a `description`
Options    Yes
           Yes, and don't ask again for npm test * commands
           No
Workspace  /Users/user/.ariadne/worktrees/tree/task
```

#### Scenario: A first open
- **WHEN** the user opens the test dialog
- **THEN** the fields have the values of Run the tests
- **AND** Locations is empty

### Requirement: Content of an example of the test dialog
Each example SHALL have the shape of a real request of `claude-acp`: the three
real option names, the input path in Locations where a real request has one, and
the generic workspace.

#### Scenario: An edit in the worktree
- **WHEN** the user picks Edit a file in the worktree
- **THEN** Options has "Yes", "Yes, allow all edits during this session" and
  "No"
- **AND** Locations has the path of the input
- **AND** Workspace is `/Users/user/.ariadne/worktrees/tree/task`

### Requirement: Host of a task row
Each task row SHALL name its host by the rule of the host labels (see "Host on a
row of a list over all hosts"), with a parent or not.

#### Scenario: Two hosts
- **GIVEN** a named host in the list and the pick All
- **WHEN** the board shows a subtask and a task with no parent
- **THEN** each of the two rows names its host

### Requirement: Saved fold of a parent
The fold that the user picks for a parent SHALL be kept in `localStorage`.

#### Scenario: A restart of the app
- **GIVEN** a parent in progress that the user folded
- **WHEN** the app starts again
- **THEN** the parent is folded

### Requirement: Attention blocks of a task row
Below each task row, the tasks board SHALL show one block for each attention
item that names the task, or that names one of its sessions through the shared
sessions list.

#### Scenario: An item that names a task
- **GIVEN** a board with two tasks and an attention item that names the first
- **WHEN** the board shows the tasks
- **THEN** a block stands below the first row and none below the second

#### Scenario: An item that names a task and its session
- **GIVEN** an attention item that names a task and a session of that task
- **WHEN** the board shows the tasks
- **THEN** one block for the item stands below the row

### Requirement: Attention item that names many tasks
An attention item that names many tasks SHALL show one block below each.

#### Scenario: Two tasks
- **GIVEN** an attention item that names two tasks
- **WHEN** the board shows the tasks
- **THEN** one block for the item stands below each of the two rows

### Requirement: State badge of a task card
The state badge of a task card SHALL be one of these:

- "Waits for N tasks" for a pending or ready task with dependencies
- "Waits" for a pending or ready task without dependencies
- "Waits for you" for a task that waits for its approval
- "Waits for N subtasks" for a task that waits for the subtasks of its fan-out
  step, of which N have not ended
- "Failed", with the `reason` of the task in its tooltip
- "Stalled"
- "Cancelled"

Each other task that is under way and not stalled shows none.

#### Scenario: A pending task with two dependencies
- **WHEN** the task panel shows the card of a pending task with two dependencies
- **THEN** the badge is "Waits for 2 tasks"

#### Scenario: A failed task with a reason
- **GIVEN** a failed task with the `reason` "the build broke"
- **WHEN** the user hovers the badge "Failed"
- **THEN** the tooltip is "the build broke"

#### Scenario: A subtask that waits for its approval
- **WHEN** the panel of a parent shows the card of a subtask that waits for its
  approval
- **THEN** the badge is "Waits for you"

#### Scenario: A task in progress
- **WHEN** the task panel shows the card of a task in progress with no stall
- **THEN** the card has no state badge

### Requirement: Workflow row of a task card
Row 2 of a task card SHALL be on one line for every status, finished and
cancelled included: one circle for each step of the task, joined by arrows, with
the name of the step beside it.

#### Scenario: A cancelled task
- **WHEN** the panel of a parent shows the card of a cancelled subtask with
  three steps
- **THEN** row 2 has three circles with arrows between them on one line

### Requirement: Token figure of a task card
The token figure of a task card SHALL be `↑input share ↓output`, including zero,
drawn by the same token figure component as on a task row, at every width.

#### Scenario: A task with no spend
- **GIVEN** a task with zero input tokens and zero output tokens
- **WHEN** the task panel shows its card
- **THEN** the figure shows 0 for the input and 0 for the output

### Requirement: Request of a review or babysit card
A review or babysit task SHALL show its request through its `pr_url`
(`http-api-event-stream-and-usage`, "Request URL of a task").

#### Scenario: A review that opened no request
- **GIVEN** a review task of the request 7
- **WHEN** the app shows its card
- **THEN** the link of the card is `#7`

### Requirement: Workflow section of the task panel
The panel of a stepped task SHALL draw one workflow section under its facts, in
the place of a separate Agents fact and step strip. The section is a track of
nodes, one for each column in order.

#### Scenario: A task with two columns
- **GIVEN** a task with the columns "Build" and "Test"
- **WHEN** the user opens its panel
- **THEN** one workflow section with the nodes "Build" and "Test" stands under
  the facts
- **AND** the panel has no Agents fact

### Requirement: Workflow of a worker draft
A worker draft SHALL use its saved workflow, and the app does not read the
parent for it.

#### Scenario: An edit of a draft
- **GIVEN** a pending far task on the host `box` with the saved column "Saved
  build"
- **WHEN** the user picks Edit task on the worker
- **THEN** the form has the column "Saved build"
- **AND** the app does not read the parent from `box`

### Requirement: Repository of an edited task
An edited task SHALL show its assigned repository, and the picker allows no
change.

#### Scenario: An edit of a task
- **GIVEN** a task in the repository `/first`
- **WHEN** the user opens its edit form
- **THEN** the picker shows `/first` and the user cannot change it

#### Scenario: A task from before the upgrade
- **GIVEN** a parent in the repository `/first`, and a subtask of it in
  `/second` from before a tree had one repository
- **WHEN** the user opens its edit form
- **THEN** the picker shows `/second`

### Requirement: Name of the agent that needs a model
Each required model picker SHALL name the agent that needs a model.

#### Scenario: A column with no model
- **GIVEN** a fan-out step whose subflow has the step "Build"
- **WHEN** the user opens the form of a new subtask
- **THEN** the form says "Choose a model for Build."

### Requirement: Submission with no model
The required model pickers SHALL prevent the submission of the form until all
the models are selected.

#### Scenario: A column with no model
- **GIVEN** a fan-out step whose subflow has the step "Build"
- **WHEN** the user opens the form of a new subtask and picks no model
- **THEN** Create subtask is disabled

### Requirement: Step title in the sessions table of a task
The sessions table of the task panel SHALL name each row by the title of the
workflow step of its agent. The app finds it in the `agents` of the task and its
`steps`, not by a daemon call: the staffed agent of `task_agent_id`, its `step`,
and the `title` of that step.

#### Scenario: A session of a staffed agent
- **GIVEN** a task with the step `build`, whose title is `Build`
- **AND** a session whose `task_agent_id` is the agent of the step `build`
- **WHEN** the task panel shows its sessions table
- **THEN** the row of the session says `Build`

### Requirement: Step that the workflow no longer names
A row of the sessions table of a task SHALL show the id of the step where the
workflow no longer names that step.

#### Scenario: A step with no title
- **GIVEN** a session whose agent has the step `build`
- **AND** a task whose `steps` do not have `build`
- **WHEN** the task panel shows its sessions table
- **THEN** the row of the session says `build`

### Requirement: Step title in the Task workflow table
The **Task workflow** table of the pull request panel SHALL name its rows as the
sessions table of a task does (see "Step title in the sessions table of a
task"), from the task on the host of the row.

#### Scenario: Two sessions of a task that keeps a request
- **GIVEN** a request whose task has a session on the step `Write the code` and
  one on the step `Check the code`
- **WHEN** the user opens the panel of the request
- **THEN** the rows say `Write the code` and `Check the code`

### Requirement: Session event in the cached sessions lists
`session_created` and `session_updated` SHALL patch the row into every cached
sessions list that it belongs in, newest activity first, and refetch none of
them. A paged list takes the row on its loaded pages, by every filter that the
daemon applies.

#### Scenario: A session that moves
- **GIVEN** two cached lists with the sessions `a` and `b`, in that order
- **WHEN** a `session_updated` gives `b` the newest activity
- **THEN** each list has `b` and then `a`
- **AND** the app reads no sessions list

#### Scenario: A session that ends
- **GIVEN** a cached list of the `running` sessions with `a`, a cached list of
  the `exited` sessions, and a cached list of another task
- **WHEN** a `session_updated` gives `a` the status `exited`
- **THEN** `a` moves from the first list to the second one
- **AND** the list of the other task does not change

#### Scenario: A new session
- **GIVEN** a cached list of all sessions
- **WHEN** a `session_created` arrives with the newest activity
- **THEN** the new session is the first row of the list

#### Scenario: A session of a searched list
- **GIVEN** a cached paged list of the search `parser`, and the cached task
  `Build the Parser`
- **WHEN** a `session_created` of that task arrives
- **THEN** the session is in the list

#### Scenario: A far session
- **GIVEN** a cached paged list of all sessions and one of the task `t`
- **WHEN** an event of a far session of `t` arrives
- **THEN** the session is in the list of `t`alone, as the daemon lists it

### Requirement: Task event in the cached task lists
`task_updated` SHALL write the short row of the task into each cached task list
whose `parent`, `tree`, `top`, `status` and `live` filters hold it, newest
first, on the loaded page that its id belongs to, except a list that is in a
read or marked stale (see "Task list in a read or marked stale").

#### Scenario: A task between two loaded pages
- **GIVEN** a cached list with the pages `05`, `04` and `03`, `02`
- **WHEN** a `task_updated` arrives for the task `035`
- **THEN** the second page has `035`, `03` and `02`

#### Scenario: The oldest task with no page left
- **GIVEN** a cached list with the task `02` and no more pages
- **WHEN** a `task_updated` arrives for the task `01`
- **THEN** the list has `02` and then `01`

#### Scenario: The fields of the row
- **WHEN** a `task_updated` arrives with a whole task
- **THEN** the row has no `description` and no `agents`

### Requirement: Hosts that the board and the sessions screen read
The tasks board SHALL read every reachable host, each task from its own daemon.
The sessions screen SHALL read the sessions of the picked hosts alone, since a
daemon lists what it runs itself, and under a task chip those of the host of the
chip.

#### Scenario: The pick box
- **GIVEN** the host pick `box`, a task on `local` and a task on `box`
- **WHEN** the user opens the tasks board
- **THEN** the app reads `GET /v1/tasks` from `local` and from `box`

#### Scenario: The sessions screen under the pick box
- **GIVEN** the host pick `box`, and a session on each of `local` and `box`
- **WHEN** the user opens the sessions screen with no chip
- **THEN** the app reads `GET /v1/sessions` from `box` alone

### Requirement: Run host in a row of a daemon
A daemon SHALL name the run host of a task or session that it lists by
`host_daemon_id`: its own id for work that it runs, and the id of the worker for
a far task or session.

#### Scenario: A far task in the list of local
- **GIVEN** a task of `local` that runs on the worker `box`
- **WHEN** `local` lists the task
- **THEN** its `host_daemon_id` is the daemon id of `box`

### Requirement: One row for a far task
The board SHALL show a far task once, as its source daemon lists it, with no
worker copy beside it, under every pick.

#### Scenario: A task that two daemons list
- **GIVEN** a far task of `local` that runs on `box`, which `box` also lists
- **WHEN** the pick is All hosts or `box`
- **THEN** the board has one row for the task
- **AND** the row opens its panel on `local`

### Requirement: Id of a far session
A session of a far task SHALL have the id `far~TASK~SESSION` on the source
daemon of that task.

#### Scenario: A session of a far task on local
- **GIVEN** a far task `t1` of `local`, with the session `s1` on its worker
- **WHEN** `local` lists the session
- **THEN** its id is `far~t1~s1`

### Requirement: Far sessions in the task panel
The Sessions tab of the task panel SHALL list the sessions of a far task, ended
ones too, and each opens.

#### Scenario: A live and an ended session
- **GIVEN** a far task of `local`, with a live session and an ended one
- **WHEN** the user opens the Sessions tab of its panel
- **THEN** the tab lists the two sessions
- **AND** a click on each one opens it from `local`

### Requirement: Order of the pages of a task list
The pages of a task list SHALL give the newest task first.

#### Scenario: The oldest task of a long list
- **GIVEN** a task with 201 subtasks
- **WHEN** the app reads the first page
- **THEN** the page does not have the oldest subtask of the task

### Requirement: Tasks of the other views of the board
The views other than Active SHALL read every task.

#### Scenario: The Finished view
- **GIVEN** a finished task with 650 subtasks
- **WHEN** the reader opens the Finished view
- **THEN** the button "Load more tasks" is there

### Requirement: Tasks board of the selected hosts
The tasks board SHALL merge the tasks of the selected hosts (see "Host filter by
the host that runs the work").

#### Scenario: Two hosts under All
- **GIVEN** a task on `local` and a task on `box`
- **WHEN** the board opens under All hosts
- **THEN** the board shows both tasks
- **AND** the link of the task of `box` has `host=box`

#### Scenario: One picked host
- **GIVEN** the same two tasks
- **WHEN** the board opens under the pick `box`
- **THEN** the board shows only the task of `box`, with no host name on it

### Requirement: Source of the attention items
The attention items, their loading state and their errors SHALL come from the
`GET /v1/attention` of each host alone. They read no task or session list, so a
screen that shows no task list reads none.

#### Scenario: A screen with no task list
- **GIVEN** a daemon that answers `GET /v1/attention`, and no task or session
  list
- **WHEN** the reader opens a screen that shows none of these lists
- **THEN** the loading state of the attention strip ends
- **AND** the app sends no read of a task or session list

### Requirement: Models of the task dialog
The model pin pickers of the task dialog SHALL read the host that the dialog
writes to (see "Host that the task dialog writes to").

#### Scenario: Models of box
- **GIVEN** the task dialog of a task on `box`
- **WHEN** the user opens a model pin picker
- **THEN** the picker offers the models of `box`

### Requirement: Sessions of other daemons under a chip
Under a task chip, the sessions screen SHALL show no session that a daemon other
than that of the chip lists.

#### Scenario: A worker with sessions of its own
- **GIVEN** a task chip of `local` under the pick `box`, and a session that
  `box` lists
- **WHEN** the screen shows its rows
- **THEN** the session that `box` lists is not there

### Requirement: Chip whose host is not read
While the host of a task chip is not read, the sessions screen SHALL show no
chip.

#### Scenario: The host of the chip is down
- **GIVEN** a task chip of `box`
- **WHEN** the app cannot reach `box`
- **THEN** the screen shows no task chip

### Requirement: Session list with a chip that does not apply
While the host of a task chip is not read, the sessions screen SHALL NOT narrow
the list by that chip.

#### Scenario: Sessions of local while box is down
- **GIVEN** a task chip of `box`, and sessions on `local`
- **WHEN** the app cannot reach `box`
- **THEN** the screen shows the sessions of `local`

### Requirement: Pick of a chip whose host returns
The pick of a task chip SHALL stay for when its host is read again.

#### Scenario: The host of the chip comes back
- **GIVEN** a task chip of `box`, which the app could not reach
- **WHEN** the app reads `box` again
- **THEN** the task chip shows and applies again

### Requirement: Clear filters on the sessions screen
Clear filters SHALL remove the task chip too.

#### Scenario: Both chips
- **GIVEN** a tree chip of `box`
- **WHEN** the reader presses "Clear filters"
- **THEN** the chip is gone

### Requirement: Host on a task card
Each task card SHALL show its host in the colour of that host when `host` is not
`local`.

#### Scenario: A task on a remote host
- **GIVEN** the host `box` with the colour blue
- **WHEN** a parent shows the card of a subtask with the `host` `box`
- **THEN** the card shows `box` in blue

#### Scenario: A task on the local host
- **WHEN** a parent shows the card of a subtask with the `host` `local`
- **THEN** the card shows no host label

### Requirement: Unreachable host in the label of a task card
If `host_unreachable` is true, the host label of a task card SHALL say that the
host cannot be reached.

#### Scenario: The label of an unreachable host
- **GIVEN** a task with the `host` `box` and `host_unreachable` true
- **WHEN** its card shows
- **THEN** the label says `Host box cannot be reached; progress may be stale`

### Requirement: Unreachable host in the description of a task card
If `host_unreachable` is true, the accessible description of a task card SHALL
say that the host cannot be reached.

#### Scenario: The description of an unreachable host
- **GIVEN** a task with the `host` `box` and `host_unreachable` true
- **WHEN** assistive technology reads the description of its card
- **THEN** the description says `Host box cannot be reached`

### Requirement: Long host name on a task card
The label of a task card SHALL truncate a long host name, so that the task title
keeps its room.

#### Scenario: A host name with no room
- **WHEN** a task runs on a host whose name is longer than the label
- **THEN** the label shows the truncated name
- **AND** the task title keeps its room

### Requirement: Full host name in the description of a task card
The accessible description of a task card SHALL hold the full name of its host.

#### Scenario: The description of a truncated name
- **GIVEN** a task card whose label truncates the host name
- **WHEN** assistive technology reads the description of the card
- **THEN** the description has the full name

### Requirement: Live host label of a task card
The host label of a task card SHALL follow `task_updated` through the subtask
list of its parent without a reload.

#### Scenario: A changed host
- **GIVEN** a subtask list with a task on the host `box`
- **WHEN** a `task_updated` event gives the task the `host` `elsewhere` and
  `host_unreachable` true
- **THEN** the card shows `elsewhere` in place of `box`, with no reload
- **AND** its label says that `elsewhere` cannot be reached

### Requirement: Tasks board with no task
A tasks board with no task SHALL show the empty state alone, with its "New"
action.

#### Scenario: An empty board
- **GIVEN** no task
- **WHEN** the user opens the tasks board
- **THEN** the screen shows `No tasks yet` with the button `New`
- **AND** it shows no Tasks heading and no list

### Requirement: Steps of the task panel
The panel of a task SHALL show the own `steps` of the task, or no step for a
task that an earlier release made with no workflow.

#### Scenario: A task with saved steps
- **GIVEN** a task with the step `Saved build` in its `steps`
- **WHEN** the user opens its panel
- **THEN** the panel shows the step `Saved build`

#### Scenario: A task with no workflow
- **GIVEN** a task with no workflow
- **WHEN** the user opens its panel
- **THEN** the panel shows no step

### Requirement: One repository of a new task
The repository field of the New dialog SHALL take one repository.

#### Scenario: The repository of a new task
- **GIVEN** a New dialog with the repository `/work/ariadne`
- **WHEN** the user picks `/work/website` in the repository field
- **THEN** the repository of the task is `/work/website` alone

### Requirement: New task with no repository
The New dialog SHALL refuse to create a task without a repository.

#### Scenario: A create with no repository
- **GIVEN** a New dialog with a description and no repository
- **WHEN** the user creates the task
- **THEN** the dialog creates no task

### Requirement: Search in the repository field of a new task
The repository field of a new task SHALL search the repositories.

#### Scenario: A search for one repository
- **GIVEN** the repositories `/work/ariadne` and `/work/website`
- **WHEN** the user types `website` in the search of the repository field
- **THEN** the field offers `/work/website`
- **AND** the field does not offer `/work/ariadne`

### Requirement: Pick in the repository field of a new task
A pick in the repository field of a new task SHALL close the search.

#### Scenario: One pick
- **GIVEN** an open search in the repository field
- **WHEN** the user picks `/work/website`
- **THEN** the search closes
- **AND** the field shows `website`

### Requirement: No dependencies in the New dialog
The New dialog SHALL have no `depends_on` field , because a task with no parent
has no dependencies.

#### Scenario: The settings of a new task
- **WHEN** the user opens the New dialog
- **THEN** no field of the dialog sets `depends_on`

### Requirement: New task on a host with no checkout of its repository
The daemon SHALL refuse a host with no checkout of the repository before it
creates the task (`hosts`, "Far task on a host with no checkout").

#### Scenario: A repository that the host lacks
- **GIVEN** a repository `acme/gadgets` that the host `far` has no checkout of
- **WHEN** a client posts a task with no parent, that repository and the `host`
  `far`
- **THEN** the daemon answers 409 with the text `host far lacks repository
  acme/gadgets`
- **AND** the daemon has no new task

### Requirement: Settings row of the New dialog
One compact row under the description SHALL hold the repository, the workflow
and the host. The field `Base branch` is under the row (see "Optional base field
of the New dialog"), and the agent rows are under that field (see "Agent rows of
the New dialog").

#### Scenario: Row of each kind
- **WHEN** the user opens the dialog
- **THEN** it shows Repository, Workflow and Host in one row, then `Base
  branch`, then the agent rows

#### Scenario: List that did not load
- **GIVEN** a daemon that answers the read of the models with an error
- **WHEN** the user opens the dialog
- **THEN** the dialog shows the reason with a Retry
- **AND** a press on Retry reads the models again

### Requirement: Create that the daemon refuses
A create that the daemon refuses SHALL keep the New dialog open with all its
values and the reason.

#### Scenario: Host with no such repository
- **GIVEN** a daemon that refuses the create of a task with 409 and the reason
  `host lacks repository acme/ariadne`
- **WHEN** the user creates the task
- **THEN** the dialog stays open and shows that reason
- **AND** the description, the repository, the workflow and the agent rows are
  the same

### Requirement: Picked host in the New dialog
The New dialog SHALL open on the picked host.

#### Scenario: Picked host and a different saved host
- **GIVEN** a last create on `box`, and `local` as the picked host
- **WHEN** the user opens the dialog
- **THEN** the host is `local`, with the saved repository

### Requirement: Host of the New dialog under All
Under All, the New dialog SHALL open on the saved host, else on `local`.

#### Scenario: Saved host under All
- **GIVEN** a last create on `box`, and the host pick All
- **WHEN** the user opens the dialog
- **THEN** the host is `box`, with the saved repository, models and efforts

#### Scenario: No saved host under All
- **GIVEN** no saved choice, and the host pick All
- **WHEN** the user opens the dialog
- **THEN** the host is `local`

### Requirement: Saved model of another host
The New dialog SHALL NOT use a saved model of another host.

#### Scenario: Saved model of box on local
- **GIVEN** a last create on `box` with a model in an agent row, and `local` as
  the picked host
- **WHEN** the user opens the dialog
- **THEN** the row says `Choose a model`

### Requirement: Unreachable host in the New dialog
An unreachable host SHALL give way to `local` when the New dialog opens.

#### Scenario: Saved host that is down
- **GIVEN** a last create on `box`, which is down
- **WHEN** the user opens the dialog
- **THEN** the host is `local`, and no model is picked

### Requirement: Create with a required setting that has no value
A required setting with no value SHALL stop the create of the New dialog.

#### Scenario: Create chord with no repository
- **GIVEN** a New dialog with a description and no repository
- **WHEN** the user presses ⌘Enter
- **THEN** the app sends no create

### Requirement: Agent rows of each workflow
The New dialog SHALL keep its agent rows for each workflow.

#### Scenario: Return to an earlier workflow
- **GIVEN** a task that the user created with the workflow `ship`, and a later
  one with the workflow `fast` and a different model
- **WHEN** the user opens the dialog and picks `ship`
- **THEN** the agent rows have the model, the effort and the skills of the first
  task

### Requirement: Host list of a new task
The host list of the New dialog SHALL hold the `ready` hosts.

#### Scenario: A host that is not ready
- **GIVEN** the `ready` hosts `local` and `box`, and the host `cold` that is not
  `ready`
- **WHEN** the user opens the host list of the New dialog
- **THEN** the list has `local` and `box` alone

### Requirement: Models of a new task
The model picker of each agent row of the New dialog SHALL offer the models of
the picked host, from the `GET /v1/models` of that host.

#### Scenario: The models of a picked host
- **GIVEN** the host `box` with a model that `local` does not have
- **WHEN** the user picks `box` and opens the model picker of an agent row
- **THEN** the picker offers the model of `box`

### Requirement: Model and effort at a host change of a new task
A host change in the New dialog SHALL clear the picked model and effort of every
agent row.

#### Scenario: A picked model before the host change
- **GIVEN** a New dialog with a model and the effort `high` in an agent row
- **WHEN** the user picks the host `box`
- **THEN** the agent row says `Choose a model`

### Requirement: Source of the repositories and workflows of a new task
The repositories and the workflows of the New dialog SHALL stay those of
`local`.

#### Scenario: The lists on a different host
- **GIVEN** a New dialog with the picked host `box`
- **WHEN** the user opens the repository field and the workflow picker
- **THEN** they offer the repositories and the workflows of `local`

### Requirement: Repository and workflow at a host change of a new task
A host change in the New dialog SHALL keep the picked repository and workflow,
because these stay those of `local`.

#### Scenario: A picked repository before the host change
- **GIVEN** a New dialog with the repository `/src/widgets` of `local`
- **WHEN** the user picks the host `box`
- **THEN** the repository field still has `/src/widgets`
- **AND** the create sends that repository and the `host` `box`

#### Scenario: A picked workflow before the host change
- **GIVEN** a New dialog with a picked workflow
- **WHEN** the user picks the host `box`
- **THEN** the workflow picker still has that workflow

### Requirement: Daemon of a new task
The New dialog SHALL post to `POST /v1/tasks` of the settings daemon, for each
host.

#### Scenario: A create on a different host
- **GIVEN** a New dialog with the picked host `box`
- **WHEN** the user creates the task
- **THEN** the dialog posts to `POST /v1/tasks` of the settings daemon, and not
  of `box`

### Requirement: Host in the request of a new task
The New dialog SHALL send `host` only for a host other than `local`.

#### Scenario: A create on box
- **WHEN** the user creates a task on the host `box`
- **THEN** the request has the `host` `box`

#### Scenario: A create on local
- **WHEN** the user creates a task on the host `local`
- **THEN** the request has no `host`

### Requirement: Reason of a refused host in the New dialog
Where the daemon refuses the host of a new task, the New dialog SHALL show the
reason of the daemon.

#### Scenario: A host that lacks the repository
- **GIVEN** a daemon that refuses the host `box` with the text `host box lacks
  repository acme/widgets`
- **WHEN** the user creates a task on `box`
- **THEN** the dialog stays open and shows that text

### Requirement: Chosen host that goes down
The New dialog SHALL keep a chosen host that goes down and send nothing to it or
to another host in its place.

#### Scenario: The chosen host goes down
- **GIVEN** a dialog with the host `box`, a repository, a model in each row and
  a description
- **WHEN** `box` goes down with "ssh: connection refused", or leaves the list
- **THEN** the dialog keeps `box` and says "box cannot be reached:" with the
  reason
- **AND** a create sends nothing

#### Scenario: The hosts load
- **WHEN** the user opens the New dialog and `GET /v1/hosts` has not answered
- **THEN** a skeleton stands for the host, and the create is disabled

### Requirement: Sync state of the chosen host
The New dialog SHALL show no sync warning for the chosen host, whatever its sync
state, and the user can create the task.

#### Scenario: A host whose sync failed in the dialog
- **GIVEN** the pick `box`, whose sync failed with "disk full"
- **WHEN** the user fills the dialog and creates the task
- **THEN** the dialog has no warning, and the app creates the task on `box`

### Requirement: Show all hosts after a create
When the pick leaves the host of the new task out, the toast SHALL have a "Show
all hosts" action that sets the pick to All hosts.

#### Scenario: The pick local after a create on box
- **GIVEN** the pick `local`, and a task that the user created on `box`
- **WHEN** the user presses "Show all hosts" in the toast
- **THEN** the pick is All hosts

### Requirement: Saved choices for an issue
From an issue, the New dialog SHALL take only the models and their efforts from
the saved choices, where the host has them.

#### Scenario: Saved workflow and saved model
- **GIVEN** a last create with the workflow `fast`, and a last create with
  `ship` that has a model and the effort `high` in each row
- **AND** an issue of a repository with the default workflow `ship`
- **WHEN** the user opens the dialog from the issue
- **THEN** the dialog has the workflow `ship`, and its rows have the saved model
  with `high`

#### Scenario: Host with no such model
- **GIVEN** an issue on `box`, which does not have the saved model
- **WHEN** the user opens the dialog from the issue
- **THEN** each row says `Choose a model`

### Requirement: Repository of Create task
The New dialog of Create task SHALL have the repository of `local` selected that
matches the repository of the issue (see "Values of a new task from an issue").

#### Scenario: The checkout of box
- **GIVEN** the pick `box`, and the repository at `/local/widgets` on `local`
  and at `/box/widgets` on `box`
- **WHEN** the user picks Create task
- **THEN** the dialog has the repository `/local/widgets` and the host `box`

### Requirement: Placeholder of the base field
The placeholder of `Base branch` SHALL be the base branch of the picked
repository.

#### Scenario: A change of repository
- **GIVEN** a New dialog with a repository on `main`, and an empty field
- **WHEN** the user picks a repository on `trunk`
- **THEN** the placeholder is `trunk`

#### Scenario: No repository
- **WHEN** no repository is picked
- **THEN** the placeholder names no branch

### Requirement: Loading of a form
A form SHALL show Skeletons for its remote values until they resolve (see
"Skeleton until remote data resolves").

#### Scenario: The New dialog
- **GIVEN** a daemon that has not answered
- **WHEN** the user opens the New dialog
- **THEN** the repositories, the workflows, the models and the hosts are each a
  Skeleton

### Requirement: Inputs of a shared column
The task form and the New dialog SHALL show no model, effort or skills input for
a workflow column with `session:`.

#### Scenario: The column Fix that shares Build
- **GIVEN** a task whose workflow has the columns Build and Fix, and Fix has
  `session: build`
- **WHEN** the user opens the task form
- **THEN** Build has a model input, and Fix has no model input and no skills
  input

### Requirement: Whole lines of a host in a list
No line of a host in a list SHALL be cut.

#### Scenario: The narrowest window
- **GIVEN** a held host with a long name, in the narrowest window of the app, in
  Chromium or WebKit
- **WHEN** the user opens the host list of the New dialog, or the host column of
  the model picker
- **THEN** its name, its marks, its summary line and its note show whole

#### Scenario: The host picker at the narrowest board
- **GIVEN** a held host with a name of 78 characters
- **WHEN** the user opens the host picker at the narrowest board
- **THEN** the name, the `Held` badge and the reason show whole

### Requirement: Parent column of the board
A Parent column SHALL stand directly after Task where the grouping of the board
has one (see "Parent column of a subtask").

#### Scenario: No group
- **WHEN** the user picks `No group`
- **THEN** the Parent column is directly after Task

### Requirement: Tokens cell of the board
The Tokens cell of the board SHALL be the `↑input share ↓output` figure of the
`usage` of the task, or of its tree for a parent (see "Tokens and cost of a
parent"), as on each other screen, without its cost.

#### Scenario: Input, cached share and output
- **GIVEN** a task with 3 million input tokens, of which 2 million cached, and
  0.1 million output tokens
- **WHEN** the board shows its row
- **THEN** its Tokens cell reads `↑3M 66.7% ↓100k`

### Requirement: Pipeline of the Workflow cell
The Workflow cell of the board SHALL show a mini pipeline, with one mark for
each step that the task saved, in order, and a line between each two marks, then
the name of the current step. An agent step has the mark of "Form of a pipeline
mark". Each other form has a mark of its own (see "Mark of a parallel step",
"Mark of a fan-out step", "Mark of an approval").

#### Scenario: Three steps, on the second one
- **GIVEN** a task on the step Review of the workflow Develop, Review and Land
- **WHEN** the board shows its row
- **THEN** the cell has three marks and two lines, and then `Review`

#### Scenario: A finished task
- **WHEN** the board shows the row of a finished task
- **THEN** no name of a step follows the marks

### Requirement: Controls outside the link of a task row
The link to the parent, the PR link, the menu button (see "Button for the task
actions") and the mark of an original task (see "Original task mark") SHALL be
outside the link of the row and take no tab stop.

#### Scenario: A row with a request
- **WHEN** the board shows a row with a PR link and a menu button
- **THEN** both are outside the link of the row, and have `tabindex="-1"`

### Requirement: Choices of the Group control
The `Group` control SHALL have no label beside it, because its choices say
`Subtasks under their task`, `Group by status` and `No group`. This spec calls
these forms `Parent`, `State` and `None`.

#### Scenario: Open Group control
- **WHEN** the user opens the `Group` control
- **THEN** it offers `Subtasks under their task`, `Group by status` and `No
  group`, in this order
- **AND** the header has no text `Group` beside the control

### Requirement: Task count of each form of Group
The task count of each form of `Group` SHALL include the tasks of folded parents
and sections.

#### Scenario: Count with a folded section
- **GIVEN** a board of nine tasks, two of them in the folded section `Done`
- **WHEN** the board shows the form `State`
- **THEN** the heading of the board is `Tasks (9)`

#### Scenario: Count with more pages
- **GIVEN** a host with more pages of tasks, of which 3 tasks are loaded
- **WHEN** the board shows a form of `Group`
- **THEN** the heading of the board is `Tasks (3 loaded)`

### Requirement: Order in a band of the None form
In a band of the form `None`, the task with the newest activity (see "Updated
cell of the board") SHALL be first, but for a review or babysit row below its
original task (see "Pair rows under Parent and None").

#### Scenario: Three tasks that need the user
- **GIVEN** a failed task with activity at 05:00, a stalled one at 04:00 and one
  with an attention flag at 03:00
- **WHEN** the board shows the form `None`
- **THEN** the order is the failed task, the stalled task, the flagged task

#### Scenario: Newer activity of a session
- **GIVEN** a task in progress that changed at 02:00, with a session that was
  active at 11:00
- **AND** a task in progress that changed at 09:00
- **WHEN** the board shows the form `None`
- **THEN** the task with the active session is above the other one

### Requirement: Sections of the State form
The form `State` SHALL have four sections, in this order: `Needs you`,
`Working`, `Waiting` and `Done`.

#### Scenario: Tasks of each kind
- **GIVEN** a board with tasks that need the user, and with working, waiting and
  ended tasks
- **WHEN** the user picks `Group by status`
- **THEN** the board shows `Needs you`, `Working`, `Waiting` and `Done`, in this
  order
- **AND** no subtask row is indented

### Requirement: Needs you section
`Needs you` SHALL hold each task with a session attention flag, each task that
waits for its approval, each failed task and each stalled task. These are the
tasks that need the user under `None` too.

#### Scenario: Flagged, failed and stalled tasks
- **GIVEN** a task whose session waits for a permission, a failed task and a
  stalled task in progress
- **WHEN** the board shows the form `State`
- **THEN** the three tasks are in `Needs you`

### Requirement: Attention blocks in each form of Group
The attention blocks of a task SHALL show below its row in each form of `Group`,
but not for a subtask of a folded parent or a task of a folded section.

#### Scenario: Permission request of one task
- **GIVEN** a task whose session waits for a permission
- **WHEN** the user picks each form of `Group`
- **THEN** each form shows one block, directly below the row of that task

#### Scenario: Task in a folded section
- **GIVEN** a task with an attention block in the section `Needs you`
- **WHEN** the user folds `Needs you`
- **THEN** the board does not show the block

### Requirement: Task under its dependency
With `Tree` on, a task SHALL stand under a task that it depends on, where the
two are in the same group of `Group`: the subtasks of one parent, one section,
or the whole flat list.

#### Scenario: Task with one dependency
- **GIVEN** the tasks `Paint` and `Design` of one parent, where `Paint` depends
  on `Design`
- **WHEN** the user turns `Tree` on
- **THEN** `Paint` stands under `Design`

#### Scenario: Dependency in a different section
- **GIVEN** a pending task that depends on a finished task
- **WHEN** the board shows the form `State` with `Tree` on
- **THEN** the pending task stands in `Waiting`, under no task

#### Scenario: Cycle of dependencies
- **GIVEN** the tasks A and B, where each one depends on the other
- **WHEN** the board shows them with `Tree` on
- **THEN** each task shows one time

### Requirement: Row with no shown original task
A review or babysit row with no shown original task SHALL keep the place that
the form of `Group` gives it (see "Parent form of the tasks board", see "Order
in a band of the None form", see "Order in a section of the State form"). A row
whose original task the status filter hides is one of these.

#### Scenario: Request that no shown task opened
- **GIVEN** a review whose `pr_url` no other task has
- **WHEN** the board shows the form `Parent`
- **THEN** the review is a row with no parent, with no original task mark and no
  tree line

#### Scenario: Finished original task under the Active filter
- **GIVEN** a babysit in progress whose original task is finished
- **WHEN** the board shows the Active filter
- **THEN** the babysit stands at the place of its own activity, with no mark

### Requirement: Confirmation of a menu action
Cancel task and Kill session SHALL keep their confirmation.

#### Scenario: Kill session
- **GIVEN** the open menu of a session that runs
- **WHEN** the user picks `Kill session`
- **THEN** the dialog `Kill this session?` opens
- **AND** Escape closes it and gives the focus back to `More session actions`

#### Scenario: Pick Cancel task
- **WHEN** the user picks Cancel task in the menu
- **THEN** the dialog "Cancel this task?" opens
- **AND** the task is not cancelled before the user confirms

#### Scenario: Pick Kill
- **WHEN** the user picks Kill
- **THEN** the dialog "Kill this session?" opens, and the app posts nothing yet

### Requirement: Escape with an open tooltip
A tooltip that the focus opened SHALL never keep the pane open: Escape on an
icon button of the pane still closes the pane.

#### Scenario: Escape after a breadcrumb
- **GIVEN** the pane of a parent that replaced the pane of its subtask by the
  breadcrumb, with the tooltip of an icon button open
- **WHEN** the user presses Escape
- **THEN** the pane closes
- **AND** the focus is on the link of the board that opened the first pane

### Requirement: Session title before its task
The title of a session SHALL be a Skeleton while the tasks load.

#### Scenario: A session row
- **GIVEN** a session whose task has not loaded
- **WHEN** its row shows on the sessions screen
- **THEN** a Skeleton named `Loading title` is in the place of the title

### Requirement: Cancelled row on the Active board
On the Active board, cancellation SHALL wait for the daemon response before the
row can leave the list.

#### Scenario: A row while the request is under way
- **GIVEN** the Active board with a pending task, with a parent or with none
- **WHEN** the user confirms Cancel task and the daemon did not answer yet
- **THEN** the row stays in the list

#### Scenario: A row after the response
- **GIVEN** a cancellation under way on the Active board
- **WHEN** the daemon answers that the task is cancelled
- **THEN** the row leaves the list

### Requirement: Open task dialog during an attention update
Updates of the attention blocks SHALL keep an open task dialog on a standalone
row.

#### Scenario: A new attention block
- **GIVEN** the row of a task with no parent, with its dialog "Cancel this
  task?" open
- **WHEN** an attention block for that task appears
- **THEN** the same dialog is still open

### Requirement: Routes of the slow reads
A slow read SHALL be one that reaches `git` or the forge, or reads a full list.
One list in the app alone names them, by route:

```
lists: each page of /v1/sessions and /v1/tasks
git:   diff, files and tree of a task and of a pull request
       /v1/sessions/{id}/console/files
forge: /v1/pull-requests/{id}/comments
       /v1/repositories/{id}/issues
       /v1/repositories/{id}/pull-requests/{number}
```

#### Scenario: A list and a diff
- **GIVEN** the diff of a task and the session list of one host are in flight
- **WHEN** the app asks that host for `/v1/tasks`
- **THEN** that read waits

### Requirement: One layout and action model for each header
Each header SHALL have one layout and one action model. One shared component
draws the actions of:

- the task, session and pull request panels
- a gateway section
- the AI card
- the flags row of an agent

#### Scenario: Header of an agent and of a gateway
- **WHEN** the user compares the flags row of an agent with a gateway section
- **THEN** each one has its icon buttons first and its overflow menu last

### Requirement: One design of the facts blocks
Each facts block SHALL have one design. The blocks are in:

- the task, session and pull request panels
- the learned permission sheet
- the AI gateway model sheet
- the AI card of a named host

#### Scenario: Facts of a task and of a model
- **WHEN** the user compares the facts of a task panel with those of an AI
  gateway model sheet
- **THEN** the labels, the values and the gaps have the same look

### Requirement: No local look of a facts block
No place that shows a facts block SHALL select a size, a gap, a frame or a
column count.

#### Scenario: Two places of one width
- **GIVEN** a session panel and a task panel of one width
- **WHEN** each one shows its facts
- **THEN** the two blocks have the same text size, gap and column count

### Requirement: Facts of the task panel
The task panel SHALL show these facts, in this order: `Branch`, `Base`,
`Landing`, `Worktree`, `Repository`, `Tokens`, `Issue`, `Merge commit`, `Pull
request`. For a parent, `Tokens` also gives the usage with its subtasks.

#### Scenario: Task with each fact
- **GIVEN** a task with a worktree, an issue, a merge commit and a pull request
- **WHEN** the user opens its panel
- **THEN** the block has the nine facts in that order

#### Scenario: Tokens of a parent
- **GIVEN** a task with two subtasks
- **WHEN** the user opens its panel
- **THEN** `Tokens` has the own figure of the task and the figure `with
  subtasks`

### Requirement: Issue link in the task facts
The `Issue` link SHALL show `#<number>`, or `Issue` where the URL has no number.

#### Scenario: Issue with a number
- **GIVEN** a task with the issue `https://github.com/acme/widgets/issues/12`
- **WHEN** the user opens its panel
- **THEN** the link shows `#12`

#### Scenario: Issue with no number
- **GIVEN** a task with an issue URL that has no number
- **WHEN** the user opens its panel
- **THEN** the link shows `Issue`

### Requirement: Session facts inside a task
A session inside the panel of a task SHALL leave out the facts that point back
at it.

#### Scenario: Session of a task panel
- **GIVEN** a session that the user opened inside the panel of its task
- **WHEN** the panel shows its facts
- **THEN** the block has no fact `Task`

### Requirement: Form of the Model fact
`Model` SHALL be one fact in the form `<agent>:<model> @ <effort>`, with no `@`
where no effort is set.

#### Scenario: A model with an effort
- **GIVEN** a session with the agent `codex-acp`, the model `opus` and the
  effort `high`
- **WHEN** the session panel shows its facts
- **THEN** `Model` is `codex-acp:opus @ high`
- **AND** the panel has no fact `Agent` and no fact `Effort`

#### Scenario: A model with no effort
- **GIVEN** a session with the agent `claude-agent-acp`, the model
  `claude-sonnet-5` and no effort
- **WHEN** the session panel shows its facts
- **THEN** `Model` is `claude-agent-acp:claude-sonnet-5`

### Requirement: Reads of a session row menu
The menu of a session row SHALL read the task of the session only once it opens.

#### Scenario: A table with closed menus
- **WHEN** the table shows a session of a task, and its menu is closed
- **THEN** the menu has read no task

### Requirement: Session reads for board attention
The tasks board and the task cards of the task panel SHALL request session pages
with `attention=true` to draw attention. They SHALL apply session events to the
filtered result and leave `waiting_user` out of the badges.

#### Scenario: A new permission wait
- **GIVEN** the board has loaded all of its attention pages
- **WHEN** a task's session gains `waiting_permission` and the attention list
  names it
- **THEN** the task shows the badge and its attention block
- **AND** when the reason and the item clear, both go away

#### Scenario: A question from a session without a flag
- **GIVEN** an attention item names a session and identifies the task it works
  on
- **WHEN** the session has no attention reason
- **THEN** the board still draws the item below that task

### Requirement: Deleted task in the cached lists
A `task_deleted` event SHALL take the task out of the app with no reload: the
app drops what it holds of the task, and reads the lists of tasks, sessions and
attention items again.

#### Scenario: A task that the CLI deletes
- **GIVEN** a board that shows a failed task
- **WHEN** a `task_deleted` event names the task
- **THEN** the board shows no row of the task

### Requirement: Base fact of a task
`Base` SHALL show the base in effect of the task. A review or a babysit task
shows no `Base`, because its request has its own base.

#### Scenario: A named base
- **GIVEN** a task with the named base `release/2.1`
- **WHEN** the user opens its panel
- **THEN** `Base` shows `release/2.1`

#### Scenario: A review task
- **WHEN** the user opens the panel of a review task
- **THEN** the block has no `Base`

### Requirement: Base after an edit of the repository
When the base branch of a repository changes, the app SHALL read again the open
tasks that show a base.

#### Scenario: A task with no named base
- **GIVEN** an open panel of a task with no named base, in a repository on
  `main`
- **WHEN** the base branch of the repository changes to `trunk`
- **THEN** `Base` shows `trunk`, with no action of the user

### Requirement: Syntax of the workflow editor
The workflow editor SHALL show the document as YAML, and classify the workflow
name, the ids of the steps, the keys, the values of a list and the descriptions
as different kinds of text.

#### Scenario: A column with a description and keys
- **GIVEN** the lines `- id: develop`, `description: Build the task.` and
  `ranks: [balanced]`
- **WHEN** the editor shows the document
- **THEN** `develop` is a step id, `Build the task.` is a description, and
  `ranks:` is a key

#### Scenario: A comment
- **WHEN** the document has a line `# For the release`
- **THEN** the editor shows it as a comment

### Requirement: Scope of the workflow help
The help of the workflow editor SHALL read the whole document, and take each
list of steps as a scope of its own, as the parser does: the top `steps`, each
`subflow` and each `parallel`.

#### Scenario: Keys in other columns
- **GIVEN** a first step with `ranks: [fast]`, and a second step with no key but
  its `id`
- **WHEN** the cursor is at the start of a line of the second step
- **THEN** the editor offers `ranks:`, because only the keys of the current step
  count

#### Scenario: A step of a subflow
- **GIVEN** a fan-out step with the top step `specify` above it, and the step
  `develop` in its subflow
- **WHEN** the cursor is after `session: ` in a later step of the subflow
- **THEN** the editor offers `develop`, and not `specify`

### Requirement: Case of the workflow keys
The help of the workflow editor SHALL match keys with case.

#### Scenario: A key with an uppercase letter
- **WHEN** the user types `Ra` at the start of a line of a step, or a value
  after `Skills: [`
- **THEN** the editor offers nothing

### Requirement: Help while a workflow is typed
The workflow editor SHALL also complete and explain the document as the user
types it.

#### Scenario: A part of a key
- **WHEN** the user types `ra` at the start of a line of a step
- **THEN** the editor offers `ranks:`

#### Scenario: The pointer on a key
- **WHEN** the pointer is over `ranks` in the line `ranks: [balanced]`
- **THEN** the editor shows what the key means

### Requirement: Completion of a workflow key
At the start of a line of a step, the workflow editor SHALL offer `title:`,
`description:`, `skills:`, `ranks:`, `session:`, `gate:`, `subflow:` and
`parallel:`, except:

- a key that the step already has
- `ranks:` in a step with `session:`, and `session:` in a step with `ranks:`
- `session:` where no earlier step of the same list can be named
- each key that the form of the step does not take (`workflows`, "Keys of a
  parallel step", "Keys of a member")

#### Scenario: A second column with no keys
- **GIVEN** a document with the steps `develop` and `review`, where `review` has
  its `id` alone
- **WHEN** the cursor is at the start of a line of `review`
- **THEN** the editor offers each of these keys

#### Scenario: Keys that the column has
- **GIVEN** a second step with `skills:` above the cursor and `gate:` below it
- **WHEN** the cursor is at the start of a line of that step
- **THEN** the editor offers neither `skills:` nor `gate:`

#### Scenario: A column with a session or with ranks
- **GIVEN** a second step with `session:`, or one with `ranks:`
- **WHEN** the cursor is at the start of a line of that step
- **THEN** the editor offers neither `ranks:` nor `session:`

#### Scenario: The first column
- **WHEN** the cursor is at the start of a line of the first step
- **THEN** the editor offers no `session:`

#### Scenario: A parallel step and a member
- **GIVEN** a step with `parallel:`, and a member of it
- **WHEN** the cursor is at the start of a line of each one
- **THEN** the step gets `title:` and `description:` alone
- **AND** the member gets `title:`, `description:`, `skills:` and `ranks:`

### Requirement: Completion of a rank
In the list of `ranks:`, the workflow editor SHALL offer each rank of `fast`,
`balanced`, `frontier`, `flagship` and `local` that the list does not already
name. A capability band has no preference order.

#### Scenario: An empty band
- **WHEN** the cursor is in `ranks: []`
- **THEN** the editor offers `fast`, `balanced`, `frontier`, `flagship` and
  `local`

#### Scenario: A rank before the cursor
- **WHEN** the cursor is after `ranks: [balanced, `
- **THEN** the editor offers `frontier`, and not `balanced`

#### Scenario: A rank after the cursor
- **WHEN** the cursor is between `ranks: [` and `, balanced]`
- **THEN** the editor offers `frontier`, and not `balanced`

#### Scenario: A cursor inside a rank
- **GIVEN** the line `ranks: [balanced, frontier, local]`
- **WHEN** the cursor is after `fr` in `frontier`, and the user takes the offer
  `frontier`
- **THEN** the offer replaces the whole word, and the line does not change

#### Scenario: A list with one line for each rank
- **GIVEN** `ranks:` with the line `- balanced` below it
- **WHEN** the cursor is after `- ` on the next line
- **THEN** the editor offers `frontier`, and not `balanced`

### Requirement: Completion of a gate
After `gate:`, the workflow editor SHALL offer `committed`, `pushed`, `merged`,
`request-merged`, `landed` and `approved`. In a list, it offers only what can
stand beside the other gate (`workflows`, "Gate list"). A fan-out step gets
`committed`, `pushed` and `approved` alone.

#### Scenario: An empty gate
- **WHEN** the cursor is after `gate: ` in an agent step with no `subflow`
- **THEN** the editor offers those six values

#### Scenario: A second gate
- **WHEN** the cursor is in `gate: [committed, ]` after the comma
- **THEN** the editor offers `approved` alone

### Requirement: Completion of a session
After `session:`, the workflow editor SHALL offer the id of each earlier agent
step of the same list that has a kebab-case id and no `session:` of its own, one
time, with its title as the detail. It never offers the id of the step itself,
of a later step, of a step with `session:`, of a parallel step or of a member.

#### Scenario: Earlier and later columns
- **GIVEN** the steps `a` (Alpha), `b` (Beta) with `session: a`, `c` (Gamma),
  `d` (Delta) and `e` (Echo)
- **WHEN** the cursor is after `session: ` in the step `d`
- **THEN** the editor offers `a` with the detail `Alpha`, and `c` with the
  detail `Gamma`
- **AND** it does not offer `b`, `d` or `e`

#### Scenario: An id in another form and a repeated id
- **GIVEN** the steps `Develop`, `a`, `a` and `b` before the step `c`
- **WHEN** the cursor is after `session: ` in the step `c`
- **THEN** the editor offers `a` one time, and `b`

#### Scenario: The first column
- **WHEN** the cursor is after `session: ` in the first step
- **THEN** the editor offers nothing

### Requirement: Completion of a skill
In the list of `skills:`, the workflow editor SHALL offer the names of the skill
catalog, each with its summary as the detail. It leaves out `pr-reviewer`,
`explainer`, a skill that the list already names, and `orchestration` where the
step has no `subflow`.

#### Scenario: An empty list
- **GIVEN** a catalog with `coding`, `merge`, `orchestration`, `pr-reviewer` and
  `explainer`
- **WHEN** the cursor is in `skills: []` of a step with no `subflow`
- **THEN** the editor offers `coding` and `merge` alone, each with its summary

#### Scenario: Skills on both sides of the cursor
- **GIVEN** a catalog with `coding`, `code-review` and `merge`
- **WHEN** the cursor is between `skills: [coding, ` and `, merge]`
- **THEN** the editor offers `code-review` alone

#### Scenario: A fan-out step
- **GIVEN** the same catalog as in the first case
- **WHEN** the cursor is in `skills: []` of a step with a `subflow`
- **THEN** the editor also offers `orchestration`

### Requirement: Explanation of a workflow key or value
A pointer over a key, or over a rank or a gate value, SHALL show one sentence on
what it means. It answers for each key and value that the editor offers.

#### Scenario: Each key
- **WHEN** the pointer is over `skills`, `ranks`, `gate`, `subflow`, `parallel`
  or `include`
- **THEN** the editor shows the sentence of that key

#### Scenario: A rank value
- **WHEN** the pointer is over `frontier` in `ranks: [balanced, frontier]`
- **THEN** the editor shows `Frontier means a highly capable model, for hard
  work.`

#### Scenario: A gate value
- **WHEN** the pointer is over `pushed` in `gate: pushed`
- **THEN** the editor shows `Pushed means the remote holds the branch tip.`

#### Scenario: The approved gate
- **WHEN** the pointer is over `approved`
- **THEN** the sentence says that the task waits until the user approves the
  step

#### Scenario: A value with no space before it
- **WHEN** the pointer is over `fast` in `ranks: [balanced,fast]`
- **THEN** the editor shows `Fast means the cheapest model that still earns a
  task.`

### Requirement: Explanation of the session key
The sentence of `session:` SHALL say that the step runs in the session of the
named step.

#### Scenario: The pointer on session
- **WHEN** the pointer is over `session` in `session: develop`
- **THEN** the sentence says that the step runs in the session of that step

### Requirement: Steps of the workflow preview
The preview SHALL draw each step of the parsed workflow as a numbered step on a
vertical rail.

#### Scenario: A workflow with two columns
- **WHEN** the preview shows a workflow with the steps Develop and Review
- **THEN** Develop is the step `1` and Review is the step `2` below it

#### Scenario: A refused draft
- **GIVEN** a preview of a draft that the parser accepted
- **WHEN** the parser refuses the next draft with `Unknown rank` on line 4
- **THEN** the preview says `Line 4: Unknown rank`
- **AND** the last good preview stays, dimmed

### Requirement: Card of a workflow step
Each step of the preview SHALL be a card with its title, id, description, skills
and every eligible rank in its capability band, in that order.

#### Scenario: The card of a develop step
- **GIVEN** the step Develop with the id `develop`, the skill `coding` and the
  rank `balanced`
- **WHEN** the preview shows the step
- **THEN** its card shows the title, `develop`, the description, `coding` and
  `balanced`, in that order

#### Scenario: A band with two ranks
- **WHEN** the preview shows a step with `ranks: [balanced, frontier]`
- **THEN** its card has a badge for `balanced` and a badge for `frontier`
- **AND** each badge says that the step may be staffed on that model capability

### Requirement: Gate in the workflow preview
Each gate of a step SHALL show as a labeled chip on the connector below the
step, in the order of the document.

#### Scenario: A step with a gate
- **WHEN** the preview shows a step with `gate: committed`
- **THEN** the connector below its card has the chip `Gate: committed`
- **AND** the card has no such chip

#### Scenario: A step with two gates
- **WHEN** the preview shows a step with `gate: [committed, approved]`
- **THEN** the connector has the chips `Gate: committed` and `Gate: approved`

### Requirement: Skill help in a new workflow
The editor of the New workflow dialog SHALL offer the same skill autocomplete
and hover help.

#### Scenario: A skill after the colon
- **GIVEN** a catalog with the skill `my-skill`
- **WHEN** the user types `skills: [` in the dialog
- **THEN** the editor offers `my-skill` with its summary

#### Scenario: The pointer on a skill
- **WHEN** the pointer is over `my-skill` in a `skills:` list in the dialog
- **THEN** the editor shows the summary of `my-skill`

### Requirement: Template of a new workflow
The document of the New workflow dialog SHALL open on a YAML template with the
name of the name field, a `description` and two steps, and SHALL follow that
field until the user edits the document. After such an edit, the name no longer
rewrites the document.

#### Scenario: An empty name field
- **WHEN** the dialog opens with the placeholder `my-workflow` in its name field
- **THEN** the document has the line `name: my-workflow`

#### Scenario: A name before an edit
- **WHEN** the user types the name `release-flow`
- **THEN** the document has the line `name: release-flow`

#### Scenario: A name after an edit
- **GIVEN** a document that the user edited
- **WHEN** the user types the name `release-flow`
- **THEN** the document still has the line `name: my-workflow`

#### Scenario: The template is a good document
- **WHEN** the dialog sends the template to the parser
- **THEN** the parser accepts it

### Requirement: Row of the document picker
A row of the combobox SHALL show its name, and under it the description of a
workflow, or its step titles joined by ` · ` where it has none, or the summary
line of a skill.

#### Scenario: A workflow with two steps
- **GIVEN** the workflow `release` with no description and the steps `Ship it`
  and `Notify team`
- **WHEN** the user opens the combobox of the Workflows screen
- **THEN** its row shows `release` with `Ship it · Notify team` under it

#### Scenario: A workflow with a description
- **WHEN** the user opens the combobox of the Workflows screen
- **THEN** the row of `specification` shows its description under the name

#### Scenario: A skill
- **WHEN** the user opens the combobox of the Skills screen
- **THEN** the row of each skill shows its summary under its name

### Requirement: Marks of the skills that staff no task
The skill editor SHALL mark each skill that not every step can name, beside the
mark of a shipped skill: `orchestration`, which only a fan-out step can name,
and `explainer`, which staffs no task.

#### Scenario: The playbook of the orchestrator
- **WHEN** the user opens the skill `orchestration`
- **THEN** the editor shows the mark `fan-out step only`

#### Scenario: The skill of the explanations
- **WHEN** the user opens the skill `explainer`
- **THEN** the editor shows the mark `explanations only`

### Requirement: Mark of the orchestrator playbook
The Skills screen SHALL mark the playbook of the orchestrator beside its
built-in mark.

#### Scenario: The document of the playbook
- **WHEN** the user opens the playbook of the orchestrator on the Skills screen
- **THEN** the mark `fan-out step only` is beside the mark `shipped`

#### Scenario: A skill that staffs a task agent
- **WHEN** the user opens the skill `coding` on the Skills screen
- **THEN** it has no mark `fan-out step only`

### Requirement: Skill suggestions of the task form
The skill boxes of the New dialog and of the task form SHALL suggest only skills
that can staff the agent of their step. They suggest the playbook of the
orchestrator for a fan-out step alone.

#### Scenario: The playbook of the orchestrator
- **GIVEN** the skills `coding` and `orchestration`, where `orchestration` is
  the playbook of the orchestrator
- **WHEN** the user opens the skill box of a step with no subflow
- **THEN** it suggests `coding` and not `orchestration`

#### Scenario: A fan-out step
- **WHEN** the user opens the skill box of a step with a subflow
- **THEN** it suggests `orchestration` too

### Requirement: Required default workflow of the repository dialog
The repository dialog SHALL require a default workflow. A new repository starts
on `specification`, and the dialog refuses to register or save a repository
without a workflow.

#### Scenario: A registration with no workflow
- **GIVEN** the dialog of a new repository with a path and no workflow
- **WHEN** the user clicks the register button
- **THEN** the dialog says `Pick a workflow.`
- **AND** the app sends no `POST /v1/repositories`

#### Scenario: A new repository
- **WHEN** the user opens the dialog of a new repository
- **THEN** its default workflow is `specification`

### Requirement: Create chord of the New dialog
⌘Enter SHALL create from the New dialog.

#### Scenario: Create from the description
- **GIVEN** a New dialog with each required setting
- **WHEN** the user presses ⌘Enter in the description
- **THEN** the app creates the session, and the dialog closes

### Requirement: Controls that a screen gives to the header
The current screen SHALL supply its filters, view controls, pickers and actions
to the screen header. Another requirement states the tabs, the count and the
actions that a screen adds (see "One layout and action model for each header").

#### Scenario: An action of a screen
- **GIVEN** a screen with the action **New**
- **WHEN** the screen is open in the shell
- **THEN** **New** shows at the end of the screen header, before **Settings**

### Requirement: Measure of the header space
The screen header SHALL measure the widths of the controls and the space that is
available after the fixed actions.

#### Scenario: A window that becomes wider
- **GIVEN** a Tasks screen 900 CSS pixels wide with folded controls
- **WHEN** the window becomes 1400 CSS pixels wide
- **THEN** the header measures again and has no **Filters** button

### Requirement: Whole title in the screen header
The title SHALL never be cut in a screen header from 36rem wide up. 36rem is the
narrowest header.

#### Scenario: The narrowest header with a two-digit count
- **GIVEN** 12 items that need attention
- **WHEN** the header of the Tasks screen or of the Agents screen is 36rem wide
- **THEN** the header shows the whole title

### Requirement: Primary buttons in the screen header
Primary buttons, such as **New** and **Add machine**, SHALL stay inline in the
screen header.

#### Scenario: New beside the Filters button
- **WHEN** the Tasks screen is 900 CSS pixels wide and shows **Filters**
- **THEN** **New** shows inline in the header

### Requirement: Screen controls without the shell
Without the shell, a screen SHALL show its controls in place.

#### Scenario: A screen with an action and no shell
- **WHEN** a screen with the action **New** shows without the shell
- **THEN** the screen shows **New** in place, and no heading

#### Scenario: A screen with a filter and no shell
- **WHEN** a screen with the filter `Tree` shows without the shell
- **THEN** the screen shows `Tree` in place, and no **Filters** button

### Requirement: Form of a toggle in the screen header
A toggle in the screen header SHALL be one button with its text inside.

#### Scenario: The Tree toggle
- **WHEN** the Tasks screen shows its header
- **THEN** `Tree` is one button with the text `Tree` inside it

### Requirement: Controls of the Tasks header
The Tasks screen SHALL show `Group`, `Tree` and the task count in the screen
header.

#### Scenario: A board without view controls
- **WHEN** the Tasks screen is open in a window 1400 CSS pixels wide
- **THEN** the header has `Group`, `Tree` and the count of the tasks
- **AND** the board has no `Group` and no `Tree`

### Requirement: History after a close of the pane
A close of the pane SHALL preserve the existing history.

#### Scenario: Back after a close
- **GIVEN** a task that the user opened from the board and then closed
- **WHEN** the user goes back
- **THEN** the task does not open again

### Requirement: Focus of an open dialog over the pane
An open dialog SHALL retain its own focus.

#### Scenario: A confirmation over a pane
- **WHEN** the user picks **Cancel task** and its confirmation opens
- **THEN** the focus is in the confirmation, and not in the pane

### Requirement: Mode changes and the URL
A mode change of the pane SHALL write no URL and no history entry.

#### Scenario: An unpin on the Skills screen
- **GIVEN** a pinned pane at `#/skills?task=t1`
- **WHEN** the user unpins it
- **THEN** the URL is still `#/skills?task=t1`

### Requirement: Pin after a close
A close of the pane SHALL keep the pin.

#### Scenario: A close and a new open
- **GIVEN** a pinned pane that the user closed
- **WHEN** the user opens a task from the board
- **THEN** the pane is pinned

### Requirement: Pin after a restart
An app restart SHALL keep the pin, which the app holds in `localStorage`.

#### Scenario: A pin across a restart
- **GIVEN** a pinned pane
- **WHEN** the app restarts and the user opens a task
- **THEN** the pane is pinned

#### Scenario: An unpin across a restart
- **GIVEN** a pane that the user unpinned
- **WHEN** the app restarts and the user opens a task
- **THEN** the pane is an overlay

### Requirement: Opener of a narrow pane with the pin on
A pane that opens in a window narrower than 72rem with the pin on SHALL keep its
opener as the focus-return target.

#### Scenario: A close in a narrow window
- **GIVEN** the pin on and a window 1000 CSS pixels wide
- **WHEN** the user opens a task from a control and closes its pane
- **THEN** that control has the focus

### Requirement: Pinned pane and the sidebar
A pinned pane SHALL follow the left sidebar: an entry of the sidebar opens its
screen with the same panel open and pinned.

#### Scenario: Each entry of the sidebar
- **GIVEN** a pinned task panel
- **WHEN** the user clicks each entry of the sidebar in turn
- **THEN** each screen opens with that panel open and pinned

### Requirement: Unpinned pane and the sidebar
An unpinned pane SHALL NOT follow the sidebar: the sidebar link opens the bare
screen.

#### Scenario: An unpinned task panel
- **GIVEN** an unpinned pane at `#/tasks?task=t1`
- **WHEN** the user clicks **Skills**
- **THEN** the URL is `#/skills` and no pane is open

### Requirement: Unpin of a task panel on another screen
An unpin of a task panel on another screen SHALL leave the panel on that screen
as an overlay.

#### Scenario: An unpin on the Skills screen
- **GIVEN** a pinned task panel at `#/skills?task=t1`
- **WHEN** the user clicks **Unpin inspector**
- **THEN** the panel is still open on the Skills screen, with its scrim

### Requirement: Close of a pinned pane
Close SHALL close a pinned pane outright.

#### Scenario: A carried panel on the Skills screen
- **GIVEN** a pinned task panel at `#/skills?task=t1`
- **WHEN** the user clicks **Close**
- **THEN** no pane is open and the URL is `#/skills`

### Requirement: Close of a carried entry after an unpin
An entry that a sidebar link or a row pushed over a pinned pane SHALL still
close in place after the pin is off.

#### Scenario: An unpin before the close
- **GIVEN** a task panel that the sidebar carried to `#/skills?task=t1` and that
  the user then unpinned
- **WHEN** the user clicks **Close**
- **THEN** no pane is open and the URL is `#/skills`

### Requirement: One event stream for the app
One SSE connection SHALL serve the whole app, with a dispatcher behind it.

#### Scenario: Two views that follow events
- **GIVEN** an app with only the `local` host
- **WHEN** the tasks board and a task panel are open
- **THEN** one connection gives the events to the two views

### Requirement: Diagnostics switch that is off
While **Send app diagnostics to the daemon** is off, the app SHALL NOT send app
diagnostics.

#### Scenario: An error and a navigation with the switch off
- **GIVEN** **Send app diagnostics to the daemon** is off
- **WHEN** the app logs an error and opens the `/tasks` route
- **THEN** the app sends no request to the OTLP routes

### Requirement: Count of the route navigations
The app diagnostics SHALL count the route navigations.

#### Scenario: The user opens a different screen
- **WHEN** the user goes from the tasks board to the Sessions screen
- **THEN** the count of the navigations increases by one

### Requirement: Empty effort in a form
An empty effort SHALL stay valid in the task form and in a staffing row.

#### Scenario: A model with no effort
- **GIVEN** a task form with a model and an empty effort
- **WHEN** the user submits it
- **THEN** the form submits

### Requirement: Remembered Sessions filters
The Sessions screen SHALL remember `status` and `seat` between visits.

#### Scenario: A visit to another screen
- **GIVEN** the Sessions screen with a status and a seat selected
- **WHEN** the user goes to the tasks board and then back by the sidebar
- **THEN** the screen has the same status and seat

### Requirement: Sessions filters that are not remembered
The Sessions screen SHALL NOT remember the filters other than `status` and
`seat` between visits, because they are for finding one session.

#### Scenario: A search before a visit to another screen
- **GIVEN** the Sessions screen with the search `parser`
- **WHEN** the user goes to the tasks board and then back by the sidebar
- **THEN** the search is empty

### Requirement: No new session on the Sessions screen
No control on the Sessions screen SHALL start a session without a task.

#### Scenario: The buttons of the screen
- **WHEN** the user opens the Sessions screen
- **THEN** it has no button for a new session

### Requirement: Header of a panel with no data
While a panel loads or shows an error, its header SHALL name the entity only
where the data of the entity already has the name.

#### Scenario: A first load
- **GIVEN** a task that is not in the cache
- **WHEN** its panel loads
- **THEN** the header shows no name of the task

### Requirement: Session actions of the plus menu
The session actions of the plus menu SHALL be Switch agent/model, Resume and
`Copy loaded transcript (main)`.

#### Scenario: The actions of a live session
- **GIVEN** a live session of a task that is not cancelled
- **WHEN** the user opens the plus menu
- **THEN** the menu has `Switch agent/model` and `Copy loaded transcript (main)`

### Requirement: Refused session switch
A refusal of a session switch SHALL show the message of the daemon.

#### Scenario: A refusal with 409
- **WHEN** the daemon refuses a switch with the message "cannot switch a session
  of a cancelled task"
- **THEN** the app shows that message

### Requirement: Menu of the session panel
The menu More session actions of the session panel SHALL hold these actions (see
"Actions of a panel in the pane"):

- Open console
- Switch
- Resume session, on an ended session
- Kill session, on a live session

#### Scenario: A live session
- **GIVEN** a running session outside a cancelled task
- **WHEN** the user opens More session actions
- **THEN** the menu has Open console, Switch and Kill session
- **AND** the menu has no Resume session

#### Scenario: An ended session
- **GIVEN** an ended session outside a cancelled task
- **WHEN** the user opens More session actions
- **THEN** the menu has Open console, Switch and Resume session
- **AND** the menu has no Kill session

### Requirement: Form of the Tasks heading
The number of the "Tasks" heading SHALL be a badge beside the word.

#### Scenario: A wide header
- **WHEN** the header of the tasks screen is wider than 72rem
- **THEN** it shows the word "Tasks" and the number in a badge beside it

### Requirement: Tasks heading in a narrow header
Below 72rem of header, the badge of the "Tasks" heading SHALL show without the
word.

#### Scenario: A header of 60rem
- **WHEN** the header of the tasks screen is 60rem wide
- **THEN** it shows the number and not the word "Tasks"

### Requirement: Tasks board without a frame
The tasks board SHALL draw no frame around the list.

#### Scenario: A board with tasks
- **WHEN** the user opens the tasks screen
- **THEN** no border stands around the list

### Requirement: State as an icon on the tasks board
The tasks board SHALL show a state as an icon, and not as a pill.

#### Scenario: A row in progress
- **WHEN** the board shows a task in progress
- **THEN** its row has a state icon and no pill with the word

### Requirement: Columns and widths of the board with attention blocks
The attention blocks SHALL keep the columns and the widths of the board (see
"Board list as a dense table", "One grid of the tasks board").

#### Scenario: A block between two rows
- **GIVEN** a board with two task rows
- **WHEN** an attention block comes between them
- **THEN** the columns of the two rows stay aligned

### Requirement: Border color of an ended task card
Finished cards SHALL have green borders, cancelled cards gray borders, and
failed cards red borders.

#### Scenario: A failed task
- **WHEN** the task panel shows the card of a failed task
- **THEN** the border of the card is red

#### Scenario: A finished task and a cancelled task
- **WHEN** the task panel shows the cards of a finished and a cancelled task
- **THEN** the first border is green and the second is gray

### Requirement: Task card as a CSS container
A task card SHALL be a CSS `@container`, so that its own width decides what it
draws, and no row overflows.

#### Scenario: A narrow card in a wide window
- **GIVEN** a wide window and a narrow task panel
- **WHEN** the panel shows a card
- **THEN** the card has its narrow form

### Requirement: First row of a task card
Row 1 of a task card SHALL have the title, the session attention badge and one
state badge.

#### Scenario: A failed task with a session that waits
- **GIVEN** a failed task with a session that has an attention flag
- **WHEN** the task panel shows its card
- **THEN** row 1 has the title, the attention badge and the badge "Failed"

### Requirement: Title of a task card
The title of a task card SHALL have two lines with an ellipsis, and long
unbroken text wraps.

#### Scenario: A title with no space
- **GIVEN** a task whose title is one word that is wider than the card
- **WHEN** the task panel shows its card
- **THEN** the word wraps onto the second line

### Requirement: Marks of the steps on a task card
A step before the current one SHALL be a check, the current one a filled circle
with `aria-current="step"`, and a step after it a ring. A finished task shows
every circle as a check, and a task with no step every circle as a ring.

#### Scenario: The second of three steps
- **GIVEN** a task in the second of three steps
- **WHEN** the task panel shows its card
- **THEN** the circles are a check, a filled circle and a ring

#### Scenario: A finished task
- **WHEN** the task panel shows the card of a finished task
- **THEN** every circle is a check

#### Scenario: A pending task
- **WHEN** the task panel shows the card of a task with no step
- **THEN** every circle is a ring

### Requirement: Last row of a task card
Row 3 of a task card SHALL be anchored at the bottom of the card, with these
parts from left to right:

- the token figure of the task with its cost (see "Places of the cost beside the
  tokens")
- a compact link to the pull request, when the task has a `pr_url`
- the last activity, at the right end

#### Scenario: A task with a pull request
- **GIVEN** a task with a `pr_url`
- **WHEN** the task panel shows its card
- **THEN** the link stands between the token figure and the time

#### Scenario: A task with no pull request
- **GIVEN** a task with no `pr_url`
- **WHEN** the task panel shows its card
- **THEN** row 3 has the token figure and the time, and no link

### Requirement: Pull request link of a task card
The compact link of a task card SHALL be an icon and `#number`. It is a real
anchor outside the link of the card, with no tab stop.

#### Scenario: A request with a number
- **GIVEN** a task with the `pr_url` `https://github.com/o/r/pull/7`
- **WHEN** the task panel shows its card
- **THEN** the link shows `#7` and opens that URL
- **AND** the focus does not come to the link

### Requirement: Last activity of a task
The last activity SHALL be the latest of the `updated_at` of the task and the
`last_activity_at` of every session of that task, previous ones included. It is
`updated_at` when no session has activity. The board and task panel SHALL use
the task row for both times (`http-api-event-stream-and-usage`, "Latest session
activity of a task row"). A session event, including one relayed from a worker,
SHALL advance the loaded task row's activity without another task or session
list read.

#### Scenario: A session with a later activity
- **GIVEN** a task with a change on 1 January and a session with an activity on
  1 February
- **WHEN** the task panel shows its card
- **THEN** the last activity is 1 February

#### Scenario: No session activity
- **GIVEN** a task with a change on 1 January and no session
- **WHEN** the task panel shows its card
- **THEN** the last activity is 1 January

#### Scenario: A worker session moves
- **GIVEN** a far task whose row shows activity at 10:02
- **WHEN** its session event reports activity at 10:04
- **THEN** the row shows 10:04 without reading another task or session list

### Requirement: Model names on a task card
Model names SHALL appear only in the tooltips and in the accessible description
of a task card.

#### Scenario: A task in progress
- **GIVEN** a task whose current agent runs on `codex-acp:o3`
- **WHEN** the task panel shows its card
- **THEN** the card shows no `codex-acp:o3`

### Requirement: Facts that a task card leaves out
A task card SHALL show no branch, no merge commit and no dependency icon.

#### Scenario: A finished task with a merge commit
- **GIVEN** a finished task with a branch and a merge commit
- **WHEN** the task panel shows its card
- **THEN** the card shows neither of the two

### Requirement: Order of the borders of a task card
The border of a task card SHALL follow this order: the status finished,
cancelled or failed, then attention, then stalled.

#### Scenario: A stalled task with an attention flag
- **GIVEN** a stalled task in progress with a session that has an attention flag
- **WHEN** the task panel shows its card
- **THEN** the border is the one of the attention

### Requirement: Address of a named host
The app SHALL reach a named host at its endpoint, and only when the endpoint is
`http://` or `https://` and its `status` is `ready`.

#### Scenario: A ready host at an HTTP endpoint
- **GIVEN** the host `box` with the endpoint `http://box.test:7676` and the
  status `ready`
- **WHEN** the app reads the tasks of `box`
- **THEN** the app calls `http://box.test:7676/v1/tasks`

### Requirement: Typed client of a host
The app SHALL call each host through the one typed client of that host.

#### Scenario: A read of a ready named host
- **GIVEN** the ready host `box` at `http://box.test:7676`, and `local`
- **WHEN** the app reads the tasks of `box`
- **THEN** the client of `box` sends `GET http://box.test:7676/v1/tasks`

#### Scenario: A call to a host that the app cannot reach
- **GIVEN** the host `box`, which is down with the error `ssh closed`
- **WHEN** the app calls `box`
- **THEN** the call fails as a network error with the reason `ssh closed`

### Requirement: Host that came up or moved
The app SHALL read a host again whole when it came up or moved since the last
hosts list. A `host_updated` that the app missed while the stream of `local` was
down thus leaves nothing stale.

#### Scenario: A move that the app missed
- **GIVEN** the host `box`, which got a new endpoint while the stream of `local`
  was down
- **WHEN** the stream of `local` comes back
- **THEN** the app reads the tasks of `box` at the new endpoint

### Requirement: Errors of a list over many hosts
A list over many hosts SHALL have one error for each host that failed.

#### Scenario: One host that answers with an error
- **GIVEN** the selected hosts `local` and `box`
- **WHEN** `box` answers `GET /v1/tasks` with 503
- **THEN** the list has one error, for `box`
- **AND** the list keeps the rows of `local`

### Requirement: Worker copy of an unconfigured source
A worker copy of a far task SHALL stay only where its source daemon is not a
configured host (see "Remote task panel on its worker").

#### Scenario: A source that the app does not know
- **GIVEN** a task that `box` lists as a worker, whose source daemon is no
  configured host
- **WHEN** the pick is All hosts
- **THEN** the board shows the task as `box` lists it

### Requirement: Pages of a task list
The app SHALL read each task list in pages of 200 short rows
(`http-api-event-stream-and-usage`).

#### Scenario: A list of 450 tasks
- **GIVEN** one host with 450 tasks
- **WHEN** the tasks board opens
- **THEN** the app sends `GET /v1/tasks` with `limit=200`
- **AND** the heading reads `Tasks (200 loaded)`

### Requirement: First page of each task list of a screen
A screen SHALL start with one page of each task list that it shows.

#### Scenario: Two hosts with 1,200 tasks each
- **GIVEN** the hosts `local` and `box`, each with 1,200 tasks
- **WHEN** the tasks board opens under All hosts
- **THEN** the app reads one page of tasks from each host
- **AND** the heading reads `Tasks (400 loaded)`

### Requirement: Next page of tasks on the tasks board
The tasks board SHALL load the next page of tasks when the reader scrolls to the
end or presses "Load more tasks" there.

#### Scenario: A scroll to the end of the board
- **GIVEN** a board with 200 of 450 tasks loaded
- **WHEN** the reader scrolls to the end
- **THEN** the heading reads `Tasks (400 loaded)`

#### Scenario: A press for the last page
- **GIVEN** a board with 400 of 450 tasks loaded
- **WHEN** the reader presses "Load more tasks"
- **THEN** the heading reads `Tasks (450)`
- **AND** the button "Load more tasks" is gone

### Requirement: Empty state of the tasks board with pages
The tasks board SHALL show its empty state only with no page left.

#### Scenario: No row and a page left
- **GIVEN** a board with no row to show, and a host with one more page
- **WHEN** the reader looks at the board
- **THEN** the board does not show its empty state

### Requirement: Hosts of a palette search
The command palette SHALL search the tasks and sessions of every reachable host
for each host pick. It reads the pages of the task lists and the sessions as
different requirements state (see "Every task page for a palette search" and
"Read of the sessions in the command palette").

#### Scenario: A task outside the pick
- **GIVEN** the pick `box`, and the tasks "Zebra on local" and "Zebra on box"
- **WHEN** the reader types `zebra`
- **THEN** the palette shows both tasks

### Requirement: Target of a palette row
Each palette row SHALL open on its host.

#### Scenario: A task of box
- **WHEN** the reader picks the row of a task on `box`
- **THEN** the route is `/tasks?host=box&task=<id>`

### Requirement: Console entries of the palette
The palette entries "Open console" and "Open web console" SHALL act on the open
task or session.

#### Scenario: The web console of an open session on box
- **GIVEN** the route `/sessions?session=<id>&host=box`
- **WHEN** the reader picks "Open web console"
- **THEN** the route has `session=<id>`, `host=box` and `tab=terminal`

### Requirement: Warning for each host that failed
A list over many hosts (the tasks board, the sessions screen and the agents
screen) SHALL show one warning for each host that failed while another host
answers.

#### Scenario: The sessions of box fail
- **GIVEN** `local`, which answers with one session
- **WHEN** `box` fails to list its sessions
- **THEN** the screen shows the warning "Could not load sessions on box" and no
  error state

#### Scenario: The agents of box fail beside agents
- **GIVEN** `local`, which answers with one agent
- **WHEN** `box` fails to list its agents
- **THEN** the agents screen shows "Could not load the agents on box" and the
  agent of `local`

#### Scenario: The agents of box fail beside no agents
- **GIVEN** `local`, which answers with no agent
- **WHEN** `box` fails to list its agents
- **THEN** the agents screen shows "Could not load the agents on box", "No
  agents" and Retry

### Requirement: Warning for failed tasks on the tasks board
The warning of the tasks board for a host whose tasks failed SHALL name the
host, `local` too.

#### Scenario: The tasks of local fail
- **WHEN** `local` fails to list its tasks with "tasks broke on local"
- **THEN** the board shows "Could not load tasks on local" with that reason

### Requirement: Outdated mark of the failed tasks warning
The warning of the tasks board for a host whose tasks failed SHALL say "may be
outdated" only while a last read is on screen.

#### Scenario: The first task read fails
- **WHEN** the first task read of `local` fails
- **THEN** the warning does not say "may be outdated"

#### Scenario: A later task read fails
- **GIVEN** a board with a task read of `local` on screen
- **WHEN** the next task read of `local` fails
- **THEN** the warning says "Could not refresh tasks on local" and "may be
  outdated"

### Requirement: Accessible name of a tab
The accessible name of a tab SHALL be the word alone. A count is not part of it.

#### Scenario: A tab with a count
- **GIVEN** a task with one session
- **WHEN** its pane shows
- **THEN** the name of the tab is `Sessions`
- **AND** the count beside the word has its own label, `1 session`

### Requirement: Task count of a board that loads
The board SHALL keep its task count unresolved until all hosts answer.

#### Scenario: Daemon identities on their way
- **GIVEN** the tasks of two hosts and no answer with the identities of their
  daemons
- **WHEN** the tasks board shows
- **THEN** a Skeleton named `Loading task count` shows in the place of the count

### Requirement: Host coverage line of a list that loads
The host coverage line (see "Line for the hosts that a screen does not show")
SHALL stay on a multi-host list that loads.

#### Scenario: One host still loads
- **GIVEN** the tasks board with the tasks of `local` and no answer of `box`
- **WHEN** skeleton rows show for the other host
- **THEN** the coverage line that names `box` shows too

### Requirement: Reason in the description of a board row
The description of a board row SHALL show the `reason` of the task while the
task has not ended.

#### Scenario: A ready task on the board
- **GIVEN** a `ready` task with the reason `Waiting: host box is over capacity
  (memory 92 %)`
- **WHEN** its row shows on the tasks board
- **THEN** the accessible description of the row has that reason

### Requirement: Board list as a dense table
The list of the tasks board SHALL be a dense table with no line of its own for
the "Tasks" heading, which is in the screen header.

#### Scenario: The top of the board
- **WHEN** the tasks board shows its tasks
- **THEN** the line of the column names is the first line of the board
- **AND** the "Tasks" heading is not in the board

### Requirement: Task cell of the board
In the Task cell, the state icon (see "State as an icon on the tasks board")
SHALL start the row. The title follows it, then the session attention badge,
which is its dot where the cell has little room, then the dependency mark (see
"Dependency mark").

#### Scenario: A session that waits for a permission
- **GIVEN** a task whose session waits for a permission
- **WHEN** the board is 75rem wide
- **THEN** its row has the state icon, the title and then the badge "Waiting for
  permission", from left to right

#### Scenario: A cell with little room
- **GIVEN** the same task
- **WHEN** the cell has little room
- **THEN** the badge is its dot

### Requirement: Board from 33.9rem wide up
From 33.9rem wide up, the tasks board SHALL never scroll sideways.

#### Scenario: The narrowest board
- **GIVEN** a row with every column at its widest
- **WHEN** the board is 33.9rem wide
- **THEN** it does not scroll sideways

#### Scenario: The longest cost
- **WHEN** the board is 33.9rem wide with the cost `~>$999T`
- **THEN** the cost is whole, and the board does not scroll sideways

### Requirement: Board below 33.9rem
Below 33.9rem the tasks board SHALL scroll sideways and cut no column more.

#### Scenario: A board of 28rem
- **WHEN** the board is 28rem wide
- **THEN** it scrolls sideways
- **AND** the columns that a board of 33.9rem shows are still there

### Requirement: Width that decides the columns
The tasks board SHALL be a CSS container, so its own width decides the columns,
and a pinned inspector narrows it like a narrow window.

#### Scenario: Pin the inspector
- **GIVEN** a board of 75rem that shows the Host column
- **WHEN** a pinned inspector narrows the board to 48rem
- **THEN** the board hides the Host column

### Requirement: Hidden column of the board
A hidden column of the tasks board SHALL hide whole, with its name, and take no
width.

#### Scenario: The PR column at 33.9rem
- **WHEN** the board is 33.9rem wide
- **THEN** neither the PR cells nor the name `PR` show, and they take no width

### Requirement: Parts that show at each board width
The title, the state icon, the pipeline marks, the tokens, the cost and the menu
button SHALL show at each width of the tasks board.

#### Scenario: From 28rem to 75rem
- **WHEN** the board has a width from 28rem to 75rem
- **THEN** each row has these six parts

### Requirement: Parts of the board that are never cut
The marks, the figures and the names of the shown columns SHALL never be cut on
the tasks board.

#### Scenario: Five steps at 33.9rem
- **WHEN** the board is 33.9rem wide and a task has five steps
- **THEN** the five marks, the tokens, the cost and each shown column name are
  whole

### Requirement: Token figure on a narrow board
Below 44rem the output of a token figure of the tasks board SHALL stand under
its input, in the same 28px line.

#### Scenario: 43.9rem and 44rem
- **WHEN** the board is 43.9rem wide, and then 44rem
- **THEN** the output of each token figure is under its input, and then beside
  it
- **AND** the line is 28px high at both widths

### Requirement: Narrowest board of the app
The narrowest tasks board that the app draws SHALL be 33.9rem: the window is at
least 900px wide, and a pinned inspector needs a 72rem window and leaves 48rem
beside it.

#### Scenario: The narrowest window
- **WHEN** the window is 900px wide
- **THEN** the board is 33.9rem wide or wider

#### Scenario: A pinned inspector
- **WHEN** the inspector is pinned in a window of 72rem
- **THEN** 48rem are left beside the inspector

### Requirement: Place of the Tree toggle
The `Tree` toggle SHALL stand after `Group` in the header of the tasks screen.

#### Scenario: Order of the two controls
- **WHEN** the user opens the tasks screen
- **THEN** the header shows `Group` and then `Tree`

### Requirement: First state of the Tree toggle
The `Tree` toggle SHALL be off at first.

#### Scenario: First view of the board
- **GIVEN** an app with no saved state of the toggle
- **WHEN** the user opens the tasks screen
- **THEN** the toggle has `aria-pressed` false
- **AND** the board draws no tree line between a task and its dependency

### Requirement: Tree lines of the tasks board
Lines SHALL join a task to the task that it stands under: from under the state
icon of the upper row to the state icon of the lower one, past the attention
blocks between them.

#### Scenario: Attention block between two rows
- **GIVEN** a task with an attention block below its row, and a task that stands
  under it
- **WHEN** the board draws the tree
- **THEN** one line with no gap goes from under the icon of the upper row, past
  the block, to the icon of the lower row

#### Scenario: Rows between two tasks of one level
- **GIVEN** two tasks under A, with one more task under the first of them
- **WHEN** the board draws the tree
- **THEN** the line from A to the second task goes past the row between them

### Requirement: Review or babysit row under its original task
A review or babysit row of the tasks board SHALL stand under its original task.
Such a row is a task with an `operation` (`http-api-event-stream-and-usage`).

#### Scenario: Review of a request that a task opened
- **GIVEN** the task `Dense`, which opened a pull request, and a review task of
  that request
- **WHEN** the board shows the two tasks
- **THEN** the review stands under `Dense`

#### Scenario: Review that a task event adds
- **GIVEN** a board that shows `Dense` and no review
- **WHEN** a `task_updated` event brings a review task of the request of `Dense`
- **THEN** the review shows under `Dense`, with no reload

### Requirement: One row for each task of the tasks board
Each row SHALL show one time in the list: under its original task, or at its own
place, and never at both.

#### Scenario: Two tasks and a pair of one request
- **GIVEN** two tasks with one `pr_url`, a pending review and a babysit in
  progress of that request
- **WHEN** the board shows each form of `Group`, with `Tree` on and off
- **THEN** each of the four tasks has one row

### Requirement: Open on an attention toast
**Open** on an attention toast SHALL open the blocked session.

#### Scenario: An agent that waits on another screen
- **GIVEN** a user on a screen other than the tasks board
- **WHEN** an agent starts to wait for a permission
- **THEN** one toast reads `Waiting for permission`

#### Scenario: The user selects Open
- **GIVEN** the toast of a session that waits for a permission
- **WHEN** the user selects **Open**
- **THEN** the URL has `?session=` with the id of that session

### Requirement: Empty base field
An empty `Base branch` field, or one with only spaces, SHALL send no
`base_branch`.

#### Scenario: No text
- **WHEN** the user creates a task and leaves the field empty
- **THEN** the body has no `base_branch`

#### Scenario: Spaces around a name
- **WHEN** the user types ` feature/search ` and creates
- **THEN** the `base_branch` is `feature/search`

### Requirement: Host of a discovery line
Each discovery line of an agent SHALL name its host with the host icon where
rows show their host (see "Host on a row of a list over all hosts"), and name
none under one selected host.

#### Scenario: Two hosts
- **GIVEN** the selected hosts `local` and `box`
- **WHEN** the tab shows the discovery lines
- **THEN** one line has the icon of `local`, and one line has the icon of `box`

#### Scenario: One selected host
- **GIVEN** the host pick `box`
- **WHEN** the tab shows the discovery line
- **THEN** the line has no host icon

### Requirement: Host on an attention row
Each attention row SHALL name its host whenever a named host is listed, under
any pick, unlike other rows (see "No host on a row under one picked host").

#### Scenario: A local item under All hosts
- **GIVEN** the hosts `local` and `box`, and an item on `local`
- **WHEN** the reader opens "Needs attention" under All hosts
- **THEN** the row names `local`

#### Scenario: A local item under the pick box
- **GIVEN** the same hosts and item
- **WHEN** the reader opens "Needs attention" under the pick `box`
- **THEN** the row names `local`

### Requirement: Attention error of one host
An attention error of one host SHALL name that host and have Retry, as each
error of a named host does (see "Host and reason in an error").

#### Scenario: The attention list of box fails
- **WHEN** `box` fails to answer `GET /v1/attention`
- **THEN** the popover says "Some items could not load on box" and has Retry

### Requirement: Host on a palette row
Each palette row SHALL name its host whenever a named host is listed, under any
pick, unlike other rows (see "No host on a row under one picked host").

#### Scenario: A local row under All hosts
- **GIVEN** the hosts `local` and `box`, and a task on `local`
- **WHEN** a search under All hosts finds the task
- **THEN** its row names `local`

#### Scenario: A row under the pick box
- **GIVEN** the pick `box`, and a task on `box`
- **WHEN** a search finds the task
- **THEN** its row names `box`

### Requirement: Host icon of a session link
Where a row shows its host (see "Host on a row of a list over all hosts"), each
session link of a pull request SHALL have the icon of its host. A request with
no session names no host.

#### Scenario: A review on local and a babysit on box
- **GIVEN** a request with a review session on `local` and a babysit session on
  `box`
- **WHEN** the tab shows both hosts
- **THEN** the two links have the icons of their hosts, and the names "Open the
  review session of #42 on local" and "Open the babysit session of #42 on box"
- **AND** the hint of each link is its name

#### Scenario: A request with no session
- **WHEN** no host works on the request
- **THEN** the row has no host icon

### Requirement: Host icons of an issue
Where a row shows its host (see "Host on a row of a list over all hosts"), an
issue SHALL have the icon of each host that lists it.

#### Scenario: An issue of box under All hosts
- **GIVEN** an issue that only `box` lists
- **WHEN** the tab shows it under All hosts
- **THEN** the row has the icon of `box` with the name and the tooltip "Host:
  box", and it does not have the visible name

#### Scenario: An issue of local while box is down
- **GIVEN** the listed host `box`, which is down
- **WHEN** the tab shows an issue of `local` under All hosts
- **THEN** the row has the icon with the name "Host: local"

#### Scenario: An issue under one picked host
- **GIVEN** the pick `box`
- **WHEN** the tab shows an issue of `box`
- **THEN** the row has no host icon

### Requirement: Host names in the pull request panel
The pull request panel SHALL draw each host name as a host icon, where a panel
names its host (see "Host in the heading of a panel").

#### Scenario: A panel on box
- **GIVEN** a named host in the list
- **WHEN** the reader opens the panel of a request on `box`
- **THEN** the panel has the icon of `box`

### Requirement: Host on a session row of the pull request panel
Each row of the Sessions tab of the pull request panel SHALL name its host as
the panel does (see "Host in the heading of a panel").

#### Scenario: Two rows of two hosts
- **GIVEN** a session on `local` and a session on `box` in the tab
- **WHEN** the reader looks at the rows
- **THEN** the first row has the icon of `local`, and the second row has the
  icon of `box`

### Requirement: Cost of the session in status row 2
The cost in row 2 SHALL be the `usage.cost_usd` of the session (see "Places of
the cost beside the tokens"), not the total that the agent reports.

#### Scenario: Two costs
- **GIVEN** a session whose agent reports a total of 7 USD, and whose
  `usage.cost_usd` is 0.42
- **WHEN** the console shows row 2
- **THEN** the cost is `$0.42`

#### Scenario: A session with no cost
- **GIVEN** a session whose agent reports a total of 7 USD, and whose
  `usage.cost_usd` is empty
- **WHEN** the console shows row 2
- **THEN** the row shows no cost

### Requirement: Dialog of Move to host
Move to host SHALL open a dialog with the host picker (see "Host list of a new
task"), with its pressure dots and load lines.

#### Scenario: A held host in the picker
- **GIVEN** a `ready` host `box` that is held for its memory
- **WHEN** the user opens the picker of the dialog
- **THEN** the option `box` has the dot "Load over limit", the mark "Held" and
  the line `CPU 40% · Mem 92% · Disk 120 GB free`

### Requirement: Failed later read of the hosts
When a later read of the hosts fails, the Hosts table SHALL show the refresh
warning (see "Cached content on a failed refresh").

#### Scenario: A failed refresh
- **GIVEN** the Hosts table shows `local` and `box`
- **WHEN** the next read of the hosts fails
- **THEN** the two rows stay under the refresh warning

### Requirement: Host column of the board
A Host column SHALL stand after Task while a row of the board names its host
(see "Host filter by the host that runs the work", "Host on a row of a list over
all hosts").

#### Scenario: Rows that name their host
- **WHEN** the rows of the board name their host
- **THEN** the names are Task, Host, Workflow, Tokens, Cost, Updated and PR

### Requirement: Cost cell of the board
The Cost cell of the board SHALL give the cost (see "Places of the cost beside
the tokens") at the right of its column.

#### Scenario: A known and an estimated cost
- **WHEN** the board shows a task with the cost 4.21, and one with the estimated
  cost 0.2
- **THEN** their cells read `$4.21` and `~$0.20`, at the right of the column

### Requirement: Operation name in the Workflow cell
The Workflow cell of a review or babysit row SHALL name the operation, `Review`
or `Babysit`, at each board width and in each task status. Other rows show a
step name instead, only for a current step (see "Pipeline of the Workflow cell")
on a wide board (see "Widths at which a board column hides").

#### Scenario: Finished review
- **WHEN** the board shows a finished review
- **THEN** its Workflow cell says `Review`

#### Scenario: Babysit on the narrowest board
- **WHEN** a board 33.9rem wide shows a babysit in progress
- **THEN** its Workflow cell says `Babysit`, and the name is not cut

### Requirement: Pill of an Ariadne work link
Each link of the Ariadne work cell SHALL be a pill in the colour of its host
(see "Colour of a host"), with its icon, its word and the icon of its host where
the row shows its host (see "Host on a row of a list over all hosts").

#### Scenario: Two hosts with colours
- **GIVEN** the host `local` in teal with a babysit of a request, and `box` in
  pink with a review of it
- **WHEN** the table shows the request under All
- **THEN** the Babysit pill is teal and the Review pill is pink
- **AND** the tooltip and the name of the Review link are `Open the review
  session of #42 on box`

#### Scenario: Values beside a link
- **WHEN** a row shows a CI pill and a Task link
- **THEN** the CI pill does not have the colour of the host

### Requirement: Host icon in the heading of the session panel
The heading of the session panel SHALL show the icon of the own host of the
panel (see "Host in the heading of a panel").

#### Scenario: A snapshot that names another host
- **GIVEN** a session panel of the host `box`, with a named host listed
- **WHEN** a snapshot comes whose session state names another host
- **THEN** the heading shows the icon of `box`, and the facts have no `Host`

#### Scenario: Only local listed
- **GIVEN** a daemon that lists only `local`
- **WHEN** the session panel opens
- **THEN** the heading shows no host icon

### Requirement: Refused line in the workflow editor
A refusal of the parser SHALL mark its source line in the editor.

#### Scenario: An unknown rank on line 2
- **GIVEN** a draft in YAML whose first step has `ranks: [quick]` on line 5
- **WHEN** the parser refuses it with `Unknown rank` on line 5
- **THEN** the editor marks line 5

### Requirement: Values of a workflow key that is not offered
The workflow editor SHALL offer no value on a line of a key that it would not
offer.

#### Scenario: A key that the column already has
- **GIVEN** a step with `gate: committed`
- **WHEN** the cursor is after a second `gate: ` in that step
- **THEN** the editor offers nothing

#### Scenario: Ranks beside a session
- **GIVEN** a step with `session: develop`
- **WHEN** the cursor is after `ranks: [` in that step
- **THEN** the editor offers nothing

#### Scenario: A session beside ranks
- **GIVEN** a step with `ranks: [fast]`
- **WHEN** the cursor is after `session: ` in that step
- **THEN** the editor offers nothing

#### Scenario: A gate of a member
- **GIVEN** a member of a parallel step
- **WHEN** the cursor is after `gate: ` in that member
- **THEN** the editor offers nothing

### Requirement: Refused line in a new workflow
A refusal of the parser SHALL mark its line in the editor of the New workflow
dialog in the same way.

#### Scenario: An unknown rank in the dialog
- **WHEN** the parser refuses the YAML document of the dialog with `Unknown rank`
  on line 5
- **THEN** the editor marks line 5
- **AND** the preview says `Line 5: Unknown rank`

### Requirement: Trigger of the document picker
The trigger of the combobox SHALL read as the selected row, or as a placeholder.

#### Scenario: A selected workflow
- **WHEN** the user picks the workflow `develop-review-land`
- **THEN** the trigger says `develop-review-land`

#### Scenario: No selected workflow
- **WHEN** the Workflows screen opens with no workflow in its URL
- **THEN** the trigger shows the placeholder

### Requirement: Filter of the document picker
Typing in the combobox SHALL narrow the rows by the name or by the line under
the name.

#### Scenario: A word of a step title
- **GIVEN** the workflow `release` with the step `Ship it`
- **WHEN** the user types `Ship`
- **THEN** the popup shows `release`, and not `develop-review-land`

#### Scenario: A word of a name
- **WHEN** the user types `develop-review-land`
- **THEN** the popup shows `develop-review-land`, and not `release`

### Requirement: Picked document in the URL
A pick of a row, with the keyboard or the pointer alike, SHALL put its name in
the URL.

#### Scenario: A pick with the pointer
- **WHEN** the user clicks the row `coding` on the Skills screen
- **THEN** the URL is `#/skills?skill=coding`

#### Scenario: A pick with the keyboard
- **WHEN** the user types a part of `api-design` in the combobox and presses
  Enter
- **THEN** the URL is `#/skills?skill=api-design`

#### Scenario: A picked workflow
- **WHEN** the user picks `develop-review-land` on the Workflows screen
- **THEN** the URL is `#/workflows?workflow=develop-review-land`

## REMOVED Requirements

### Requirement: First focus of the pane
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "First focus in a pane".

### Requirement: One panel in the pane
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "One panel at a time in the pane".

### Requirement: Breadcrumb from a task to its goal
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Breadcrumb from a subtask to its parent".

### Requirement: Close of the pane outright
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Outright close of the pane".

### Requirement: Focus in a replacement panel
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Focus inside a replacement panel".

### Requirement: Focused control that disappears
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Focus of a control that disappears".

### Requirement: Pin across panels
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Pin across the panels of the pane".

### Requirement: Unpinned goal link from another screen
**Reason**: No goal panel exists. A task panel opens over each screen, pinned or
not.

**Migration**: A link to a task opens its panel over the screen that holds the
link (see "One detail pane over the screen").

### Requirement: Goal link with the pin on
**Reason**: No goal panel exists. A task panel opens over each screen, pinned or
not.

**Migration**: A link to a task opens its panel over the screen that holds the
link, and the pin stays (see "Pin across the panels of the pane").

### Requirement: Params of a carried panel on the Sessions screen
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Param of a carried task panel on the Sessions screen".

### Requirement: Carried panel and the session list
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "No session filter from a carried panel".

### Requirement: Goal and task filters of the Sessions screen
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Task and tree filters of the Sessions screen".

### Requirement: Task picked in a carried goal panel
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Subtask picked in a carried task panel".

### Requirement: History entry of a task from a carried goal panel
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "History entry of a subtask from a carried task panel".

### Requirement: Command palette and a carried panel
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Command palette beside a carried panel".

### Requirement: Custom status selection of the goals board
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Custom status selection of the tasks board".

### Requirement: Model of a goal before the submit
**Reason**: No goal exists, so no form makes one.

**Migration**: See "Model of each agent row before the submit".

### Requirement: Pick in the work column
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Filter by a pick in the work column".

### Requirement: Scope chips of the Sessions header
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Scope chip of the Sessions header".

### Requirement: Shared header of the panels
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "One header component of the panels".

### Requirement: Breadcrumb of a panel header
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Target of the breadcrumb of a panel".

### Requirement: Panel with no breadcrumb
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Panels with no breadcrumb".

### Requirement: Cached content after a failed refresh
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Cached content on a failed refresh".

### Requirement: Refresh warning
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Warning over outdated content".

### Requirement: End of a refresh warning
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "End of the warning over outdated content".

### Requirement: Facts block of the panels
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Facts block above the tabs of a panel".

### Requirement: Places of the session console
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Panels that mount the session console".

### Requirement: Plan tab of an orchestrator session
**Reason**: The plan document goes: a specification on the branch of the task
takes its place.

**Migration**: No Plan tab exists. A session has the tabs `Console` and `Agent
activity`. The user reads the specification in the Diff tab of the task (see
"Changes beside the approval").

### Requirement: Height of the Plan tab
**Reason**: The plan document goes: a specification on the branch of the task
takes its place.

**Migration**: No Plan tab exists.

### Requirement: Attention items with no goal
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Attention items with no task".

### Requirement: Places of the cost figure
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Places of the cost beside the tokens".

### Requirement: Switch on a session
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Switch beside the session actions".

### Requirement: Tasks heading of the goals screen
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Tasks heading of the tasks screen".

### Requirement: One list of task rows
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "One list of full-width task rows".

### Requirement: Groups and goal lines under Goal
**Reason**: No goal exists, so the board has no goal line: a parent is a usual
task row.

**Migration**: See "Parent form of the tasks board" and "Row of a parent".

### Requirement: Tasks that the Active view hides
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Ended tasks in the Active view".

### Requirement: Tasks that the other views show
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Trees that the other views show".

### Requirement: Progress counts of a goal
**Reason**: No goal exists. The daemon counts the subtasks of each fan-out step.

**Migration**: The mark of the fan-out step shows the count (see "Mark of a
fan-out step").

### Requirement: Pair rows in the progress of a goal
**Reason**: No goal exists. The daemon counts the subtasks of each fan-out step.

**Migration**: A review or a babysit is no subtask, so the count of a fan-out
step has none (see "Mark of a fan-out step").

### Requirement: Goal with more pages on its host
**Reason**: No goal exists. The daemon counts the subtasks of each fan-out step.

**Migration**: The count of a fan-out step comes from the row of the parent, and
not from the loaded pages (see "Mark of a fan-out step").

### Requirement: Goal with no loaded task
**Reason**: No goal exists. The daemon counts the subtasks of each fan-out step.

**Migration**: See "Subtask with no loaded parent".

### Requirement: Goal whose loaded tasks Active hides
**Reason**: No goal exists. The daemon counts the subtasks of each fan-out step.

**Migration**: A parent has its own row, with the count of its fan-out step (see
"Row of a parent").

### Requirement: Goal whose tasks did not load
**Reason**: No goal exists. The daemon counts the subtasks of each fan-out step.

**Migration**: A parent and its subtasks come from one task list. For a list
that did not load, see "Empty State and None forms of the board" and "Warning
for failed tasks on the tasks board".

### Requirement: Finished count of a goal whose tasks did not load
**Reason**: No goal exists. The daemon counts the subtasks of each fan-out step.

**Migration**: The count of a fan-out step comes from the row of the parent (see
"Mark of a fan-out step").

### Requirement: Icon of each goal status
**Reason**: No goal exists, so no goal status does.

**Migration**: The row of a parent has the state icon of each task (see "Icon of
each task status").

### Requirement: State pill in the panes
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "State pill with its word in the panes".

### Requirement: Group of the rows of a goal
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Group of the rows of a parent".

### Requirement: Gap between the groups
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Gap between two groups".

### Requirement: Group of a task with no goal
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Group of a task with no parent and no subtask".

### Requirement: No host on a goal line
**Reason**: No goal exists, so the board has no goal line: a parent is a usual
task row.

**Migration**: The row of a parent names its host as each task row (see "Host of
a task row").

### Requirement: Goal line above the rows
**Reason**: No goal exists, so the board has no goal line: a parent is a usual
task row.

**Migration**: See "Row of a parent".

### Requirement: Plain style of a goal line
**Reason**: No goal exists, so the board has no goal line: a parent is a usual
task row.

**Migration**: See "Row of a parent" and "Tasks board without a frame".

### Requirement: Parts of a goal line
**Reason**: No goal exists, so the board has no goal line: a parent is a usual
task row.

**Migration**: See "Row of a parent" and "Task cell of the board".

### Requirement: Tooltip of a goal title
**Reason**: No goal exists, so the board has no goal line: a parent is a usual
task row.

**Migration**: The row of a parent has the title tooltip of each task row.

### Requirement: Goal with no shown task
**Reason**: No goal exists, so the board has no goal line: a parent is a usual
task row.

**Migration**: See "Parent with no shown subtask".

### Requirement: State text of a goal with no shown task
**Reason**: No goal exists, so the board has no goal line: a parent is a usual
task row.

**Migration**: See "Parent with no shown subtask".

### Requirement: Focus after an unfold to no shown task
**Reason**: No goal exists, so the board has no goal line: a parent is a usual
task row.

**Migration**: A parent with no shown subtask has no chevron (see "Parent with
no shown subtask").

### Requirement: Attention blocks of a goal line
**Reason**: No goal exists, so the board has no goal line: a parent is a usual
task row.

**Migration**: An item of a parent has its block below the row of the parent
(see "Attention blocks of a task row").

### Requirement: Attention blocks of a task with no goal
**Reason**: No goal exists, so the board has no goal line: a parent is a usual
task row.

**Migration**: See "Attention blocks of a task row".

### Requirement: Order of a task with no goal
**Reason**: No goal exists, so the board has no goal line: a parent is a usual
task row.

**Migration**: A task with no subtask is a group of one row, and each group
sorts by one rule (see "Bands of the groups" and "Order of the groups in a
band").

### Requirement: Order of the groups in bands
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Bands of the groups".

### Requirement: Goal that needs the user
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Group that needs the user".

### Requirement: Stalled task in the order of the groups
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "No lift for a stalled task".

### Requirement: Order in a band
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Order of the groups in a band".

### Requirement: Keyboard on a goal line
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Keyboard on the row of a parent".

### Requirement: Folded goal
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Folded parent".

### Requirement: Goals that start folded
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Parents that start folded".

### Requirement: Folded goal with attention items
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Folded parent with attention items".

### Requirement: Attention badge of a folded goal
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Attention badge of a folded parent".

### Requirement: Task card
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Three rows of a task card".

### Requirement: Remote task panel with no worker goal
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Remote task panel on its worker".

### Requirement: Match of a daemon identity to a host
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Hosts matched by their daemon identity".

### Requirement: Staffing rows of the task form
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Agent rows of the task form".

### Requirement: Task form of a goal with no steps
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Task form of an earlier task with no workflow".

### Requirement: Order of the task form
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Order of the fields of the task form".

### Requirement: Loading step of a session row
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Skeleton for the step of a session row".

### Requirement: Column title on the Sessions screen
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Step title on the Sessions screen".

### Requirement: Planning guide of a goal
**Reason**: No goal exists, so no planning conversation does. The specification
is a step of a task.

**Migration**: The workflow section shows the step that the task is on (see
"Workflow section of the task panel").

### Requirement: Words of the planning guide
**Reason**: No goal exists, so no planning conversation does. The specification
is a step of a task.

**Migration**: The state pill and the workflow section say what the task does
(see "Wait of a task in its panel").

### Requirement: Failed read in the planning guide
**Reason**: No goal exists, so no planning conversation does. The specification
is a step of a task.

**Migration**: See "Warning over outdated content".

### Requirement: Planning guide with no known session
**Reason**: No goal exists, so no planning conversation does. The specification
is a step of a task.

**Migration**: The Sessions tab of the task panel shows that the task has no
session.

### Requirement: Open orchestrator conversation button
**Reason**: No goal exists, so no planning conversation does. The specification
is a step of a task.

**Migration**: The workflow section links to the session of each step (see
"Column under a node of the workflow section").

### Requirement: Opened orchestrator conversation
**Reason**: No goal exists, so no planning conversation does. The specification
is a step of a task.

**Migration**: The workflow section links to the session of each step (see
"Column under a node of the workflow section").

### Requirement: Open plan button of the planning guide
**Reason**: No goal exists, so no planning conversation does. The specification
is a step of a task.

**Migration**: See "Changes beside the approval".

### Requirement: No task from the planning guide
**Reason**: No goal exists, so no planning conversation does. The specification
is a step of a task.

**Migration**: See "New subtask in the task panel".

### Requirement: New task only on an active goal
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "New subtask in the task panel".

### Requirement: Goal title search in the URL
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Title search in the URL".

### Requirement: Live task lists after the end of a goal
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Live task lists after the end of a tree".

### Requirement: Task event after the end of its goal
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Task event after the end of its tree".

### Requirement: Host param beside a panel param
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Host param of a panel link".

### Requirement: Host filter by the run host
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Host filter by the host that runs the work".

### Requirement: Configured host of a daemon id
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Host of a daemon id".

### Requirement: Goal under a host pick
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Parent under a host pick".

### Requirement: Next page of tasks in a goal panel
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Next page of subtasks in the task panel".

### Requirement: Tasks of the Active view
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Live tasks of the Active view".

### Requirement: Task count on the tab of a goal panel
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Subtask count on the Subtasks tab".

### Requirement: Every task page for the dependencies
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Every subtask page for the dependencies".

### Requirement: Goal panel on the host of the goal
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Task panel on the host of the task".

### Requirement: One host for each goal
**Reason**: No goal exists, and the New dialog has no kinds.

**Migration**: A subtask can run on another host than its parent
(`goal-and-task-lifecycle`). Its source daemon lists it (see "One row for a far
task").

### Requirement: Host of the task dialog
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Host that the task dialog writes to".

### Requirement: Sessions of the selected hosts
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Sessions screen over the selected hosts".

### Requirement: Host of the goal chip
**Reason**: The Sessions screen has one chip, for a task alone or with its
subtasks.

**Migration**: See "Host of the task chip", whose `?task_host=` holds for
`?task=` and for `?tree=`.

### Requirement: Chip under the pick of a different host
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Chip under a pick of another host".

### Requirement: Daemon that gets the id of a chip
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Daemon that reads the id of a chip".

### Requirement: Palette entry for a new task in the open goal
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Palette entry for a new subtask".

### Requirement: Host on a row under All hosts
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Host on a row of a list over all hosts".

### Requirement: Host on a row under one picked host
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "No host on a row under one picked host".

### Requirement: Rows and panels with only local listed
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "No host with only local listed".

### Requirement: Error titles of a named host
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Error titles with the name of the host".

### Requirement: Toast of a goal action on a named host
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Toast of a task action on a named host".

### Requirement: Tasks with no goal on the goals board
**Reason**: No goal exists, so no task list leaves its tasks out.

**Migration**: The board shows each task of each host that it reads (see "One
list of full-width task rows").

### Requirement: Active toggle and the tasks with no goal
**Reason**: No goal exists, so no task list leaves its tasks out.

**Migration**: See "Ended tasks in the Active view".

### Requirement: Title search and the tasks with no goal
**Reason**: No goal exists, so no task list leaves its tasks out.

**Migration**: See "Title search in the URL".

### Requirement: Goal tasks beside the tasks with no goal
**Reason**: No goal exists, so no task list leaves its tasks out.

**Migration**: No other kind of task exists on the board.

### Requirement: Far task with no goal on the goals board
**Reason**: No goal exists, so no task list leaves its tasks out.

**Migration**: See "One row for a far task".

### Requirement: Goal reads of a task with no goal
**Reason**: No goal exists, so no task list leaves its tasks out.

**Migration**: No goal route exists.

### Requirement: Row of a created task on the goals board
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Row of a created task on the tasks board".

### Requirement: Row of an updated task on the goals board
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Row of an updated task on the tasks board".

### Requirement: Breadcrumb of a task with no goal
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "No breadcrumb on a task with no parent".

### Requirement: New button of the goals board
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "New button of the tasks board".

### Requirement: Items of the New menu
**Reason**: The New dialog makes one thing, a task, so no menu and no kind
exists.

**Migration**: See "New button of the tasks board".

### Requirement: Shortcut hint in the New menu
**Reason**: The New dialog makes one thing, a task, so no menu and no kind
exists.

**Migration**: See "New button of the tasks board".

### Requirement: New entries of the command palette
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "New task in the command palette".

### Requirement: Start of the workflow picker of a new task
**Reason**: Each new task has a workflow, and the New dialog makes nothing but a
task.

**Migration**: See "Start of the workflow picker".

### Requirement: Agent row of a new task with no workflow
**Reason**: Each new task has a workflow, and the New dialog makes nothing but a
task.

**Migration**: See "Agent rows of the New dialog".

### Requirement: Request of a new task with no workflow
**Reason**: Each new task has a workflow, and the New dialog makes nothing but a
task.

**Migration**: See "Agents in the request of a new task".

### Requirement: Agent rows of a new task with a workflow
**Reason**: Each new task has a workflow, and the New dialog makes nothing but a
task.

**Migration**: See "Agent rows of the New dialog".

### Requirement: Request of a new session
**Reason**: Each new task has a workflow, and the New dialog makes nothing but a
task.

**Migration**: See "Agents in the request of a new task".

### Requirement: Skills in the New dialog
**Reason**: Each new task has a workflow, and the New dialog makes nothing but a
task.

**Migration**: See "Agent rows of the New dialog".

### Requirement: Kinds of the New dialog
**Reason**: Each new task has a workflow, and the New dialog makes nothing but a
task.

**Migration**: See "One form of the New dialog".

### Requirement: Kind switch of the New dialog
**Reason**: Each new task has a workflow, and the New dialog makes nothing but a
task.

**Migration**: See "One form of the New dialog".

### Requirement: Kind chords of the New dialog
**Reason**: Each new task has a workflow, and the New dialog makes nothing but a
task.

**Migration**: `n` opens the one form (see "Chord of the New dialog").

### Requirement: Kind that N opens
**Reason**: Each new task has a workflow, and the New dialog makes nothing but a
task.

**Migration**: See "Chord of the New dialog".

### Requirement: Entry that names a kind
**Reason**: Each new task has a workflow, and the New dialog makes nothing but a
task.

**Migration**: See "New button of the tasks board".

### Requirement: Choices of each kind
**Reason**: Each new task has a workflow, and the New dialog makes nothing but a
task.

**Migration**: See "Last choices of the New dialog".

### Requirement: Edits through a change of kind
**Reason**: Each new task has a workflow, and the New dialog makes nothing but a
task.

**Migration**: No change of kind exists.

### Requirement: Saved choices through a change of kind
**Reason**: Each new task has a workflow, and the New dialog makes nothing but a
task.

**Migration**: No change of kind exists.

### Requirement: Workflow picker of the New dialog on Goal
**Reason**: Each new task has a workflow, and the New dialog makes nothing but a
task.

**Migration**: See "Workflow picker of the New dialog".

### Requirement: Default of the workflow picker of a new goal
**Reason**: Each new task has a workflow, and the New dialog makes nothing but a
task.

**Migration**: See "Start of the workflow picker".

### Requirement: Workflow in the request of a new goal
**Reason**: Each new task has a workflow, and the New dialog makes nothing but a
task.

**Migration**: See "Agents in the request of a new task".

### Requirement: New goal with no workflow picked
**Reason**: Each new task has a workflow, and the New dialog makes nothing but a
task.

**Migration**: Each new task has a workflow (see "Workflow picker of the New
dialog").

### Requirement: One repository of a new goal
**Reason**: Each new task has a workflow, and the New dialog makes nothing but a
task.

**Migration**: See "One repository of a new task".

### Requirement: Console of a created session
**Reason**: The New dialog makes a task, which opens its panel at once. No
conversation starts first.

**Migration**: See "Panel of a created task". The Sessions tab of the panel
opens each console.

### Requirement: Console of a created goal
**Reason**: The New dialog makes a task, which opens its panel at once. No
conversation starts first.

**Migration**: See "Panel of a created task". The Sessions tab of the panel
opens each console.

### Requirement: Starting state after a create
**Reason**: The New dialog makes a task, which opens its panel at once. No
conversation starts first.

**Migration**: See "Panel of a created task".

### Requirement: Reason of a wait in the starting state
**Reason**: The New dialog makes a task, which opens its panel at once. No
conversation starts first.

**Migration**: The panel shows the `reason` of the task.

### Requirement: Leave the starting state
**Reason**: The New dialog makes a task, which opens its panel at once. No
conversation starts first.

**Migration**: No starting state exists.

### Requirement: Task or goal at once from the starting state
**Reason**: The New dialog makes a task, which opens its panel at once. No
conversation starts first.

**Migration**: See "Panel of a created task".

### Requirement: Start that fails
**Reason**: The New dialog makes a task, which opens its panel at once. No
conversation starts first.

**Migration**: The panel and the attention item of the task give the reason.

### Requirement: Orchestrator that the daemon starts again
**Reason**: The New dialog makes a task, which opens its panel at once. No
conversation starts first.

**Migration**: No starting state exists.

### Requirement: Limit of the starting state
**Reason**: The New dialog makes a task, which opens its panel at once. No
conversation starts first.

**Migration**: No starting state exists.

### Requirement: No session after one minute
**Reason**: The New dialog makes a task, which opens its panel at once. No
conversation starts first.

**Migration**: The panel shows the `reason` of the task.

### Requirement: Lists of the New dialog on Goal
**Reason**: The New dialog sends each task to the settings daemon, so it reads
the repositories and the workflows of `local` alone.

**Migration**: See "Source of the repositories and workflows of a new task" and
"Models of a new task".

### Requirement: Lists of the New dialog after a host change
**Reason**: The New dialog sends each task to the settings daemon, so it reads
the repositories and the workflows of `local` alone.

**Migration**: See "Model and effort at a host change of a new task".

### Requirement: Unreachable host in the host list of a goal
**Reason**: The New dialog sends each task to the settings daemon, so it reads
the repositories and the workflows of `local` alone.

**Migration**: See "Host list of a new task".

### Requirement: Settings that a host change clears
**Reason**: The New dialog sends each task to the settings daemon, so it reads
the repositories and the workflows of `local` alone.

**Migration**: See "Model and effort at a host change of a new task".

### Requirement: Repository after a host change
**Reason**: The New dialog sends each task to the settings daemon, so it reads
the repositories and the workflows of `local` alone.

**Migration**: See "Repository and workflow at a host change of a new task".

### Requirement: Workflow after a host change
**Reason**: The New dialog sends each task to the settings daemon, so it reads
the repositories and the workflows of `local` alone.

**Migration**: See "Repository and workflow at a host change of a new task".

### Requirement: Repository that the new host does not have
**Reason**: The New dialog sends each task to the settings daemon, so it reads
the repositories and the workflows of `local` alone.

**Migration**: The daemon refuses the host (see "New task on a host with no
checkout of its repository").

### Requirement: Name of the repository that the host does not have
**Reason**: The New dialog sends each task to the settings daemon, so it reads
the repositories and the workflows of `local` alone.

**Migration**: See "Reason of a refused host in the New dialog".

### Requirement: Create with a repository that the host does not have
**Reason**: The New dialog sends each task to the settings daemon, so it reads
the repositories and the workflows of `local` alone.

**Migration**: See "Reason of a refused host in the New dialog".

### Requirement: Saved repository after a change of host
**Reason**: The New dialog sends each task to the settings daemon, so it reads
the repositories and the workflows of `local` alone.

**Migration**: See "Repository and workflow at a host change of a new task".

### Requirement: Saved workflow after a change of host
**Reason**: The New dialog sends each task to the settings daemon, so it reads
the repositories and the workflows of `local` alone.

**Migration**: See "Repository and workflow at a host change of a new task".

### Requirement: Checkout of a repository that is not picked
**Reason**: The New dialog sends each task to the settings daemon, so it reads
the repositories and the workflows of `local` alone.

**Migration**: See "Repository and workflow at a host change of a new task".

### Requirement: No landing select in the New dialog on Goal
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "No landing select in the New dialog".

### Requirement: Settings at the narrowest window
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Whole settings at the narrowest window".

### Requirement: Last choices in the New dialog
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Last choices of the New dialog".

### Requirement: Storage of the last choices
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Last choices across a restart".

### Requirement: Save of the last choices
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Last choices after a create".

### Requirement: Value of each setting
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Value of a setting of the New dialog".

### Requirement: Setting with a saved choice that does not count
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Setting after a saved choice that does not count".

### Requirement: Required setting with no value
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Required settings named under the form".

### Requirement: Toast of a goal created on a named host
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Toast of a task created on a named host".

### Requirement: Values from an issue
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Values of a new task from an issue".

### Requirement: Title and URL of an issue in a create
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Issue in the create of the New dialog".

### Requirement: Filled setting of the New dialog
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "No edit from a filled setting".

### Requirement: Host of Create goal
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Host of Create task".

### Requirement: Base field of the New dialog
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Optional base field of the New dialog".

### Requirement: Base that the user typed
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Base through a change of repository or host".

### Requirement: No saved base
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "No saved base of the New dialog".

### Requirement: Repository in the form of a new task
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Repository in the form of a new subtask".

### Requirement: Loading of the task fields
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Loading of the fields of the task form".

### Requirement: Goal column of a task with a goal
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Parent column of a subtask".

### Requirement: Goal column of a task with no goal
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Parent column of a task with no parent".

### Requirement: Column names of the board
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Names of the board columns".

### Requirement: Tokens and cost of a goal line
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Tokens and cost of a parent".

### Requirement: No sum of usage in the app
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Usage totals from the daemon alone".

### Requirement: One grid of the goals board
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "One grid of the tasks board".

### Requirement: Columns that hide on a narrow board
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Widths at which a board column hides".

### Requirement: First form of the Group control
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Form that the Group control starts on".

### Requirement: Same tasks in each form of Group
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "One set of tasks in each form of Group".

### Requirement: Goal form of the goals board
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Parent form of the tasks board".

### Requirement: Flat list of the None form
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "One flat list of the None form".

### Requirement: Attention item of a goal alone under State and None
**Reason**: No goal exists, so no item is of a goal alone.

**Migration**: Each item names a task, a session, a repository or a request (see
"Attention blocks in each form of Group").

### Requirement: Empty State and None forms
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Empty State and None forms of the board".

### Requirement: Saved folds of the goals board
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Saved folds of the tasks board".

### Requirement: Pair rows under Goal and None
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Pair rows under Parent and None".

### Requirement: Fold of a pair row
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Fold of a pair row with its group".

### Requirement: Goal with a pair row that needs the user
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Group with a pair row that needs the user".

### Requirement: Goal-less group with a pair row that needs the user
**Reason**: A task with no subtask is a group as each other one.

**Migration**: See "Group with a pair row that needs the user".

### Requirement: Menu triggers of the panels
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Menu triggers in the panels".

### Requirement: One icon for each tab concept
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "One icon of each tab concept".

### Requirement: Goal in the breadcrumb of a task
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Parent in the breadcrumb of a subtask".

### Requirement: Conditions of Switch, Resume and Kill in a session row
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Conditions of the actions in a session row".

### Requirement: No row for the frame controls of a pane
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Frame controls with no row of their own".

### Requirement: Title row of a panel
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Title row that ends with the controls".

### Requirement: Size of the icon buttons of a header
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "One size for the icon buttons of a header".

### Requirement: Fact with no value
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "No fact without a value".

### Requirement: Facts of the goal panel
**Reason**: No goal exists, so no goal panel does.

**Migration**: See "Facts of the task panel".

### Requirement: Facts of the session panel
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Facts of a session in its panel".

### Requirement: Repository in the goal facts
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Repository and base in the task facts".

### Requirement: Host of a session outside the pick
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Host of a session row outside the pick".

### Requirement: Full width of a value in a facts block
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Value that takes the full width of a facts block".

### Requirement: Open console of a goal on a named host
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Open console of a task on a named host".

### Requirement: Workflow header after blank lines
**Reason**: A YAML document has no header line. The rule stays for the lines
before its first key.

**Migration**: See "Workflow help after comments and blank lines".

### Requirement: No workflow help up to the header
**Reason**: A YAML document has no `workflow` header. Its top keys take the
place of it.

**Migration**: See "Help at the top of a workflow document".

### Requirement: No default landing select in the repository dialog
**Reason**: A repository has two options now: how a task lands, and its
specification tool.

**Migration**: See "Landing and Specification of the repository dialog".

### Requirement: Height of the screen header
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "One height of the screen header".

### Requirement: Screen name as the only level-one heading
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "One level-one heading with the screen name".

### Requirement: Inline controls of the screen header
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Controls inline in the screen header".

### Requirement: Filters button of the screen header
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Filters button for the controls that do not fit".

### Requirement: Icons of the fixed header controls
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Fixed header controls as icons".

### Requirement: One row in the screen header
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "One row of the screen header".

### Requirement: Detail pane
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "One detail pane over the screen".

### Requirement: Contents of the pane from the URL
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Pane contents that the URL selects".

### Requirement: Screen behind the pane
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Full screen behind the pane".

### Requirement: Click on the scrim
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Close by a click on the scrim".

### Requirement: Session drill-downs in the pane
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Session drill-downs in the same pane".

### Requirement: Focus after a close of the pane
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Focus on the opener after a close".

### Requirement: Body of the pane
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Scroll of the pane body".

### Requirement: Region of the pinned inspector
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Nonmodal region of the pinned inspector".

### Requirement: Next pane after an unpin
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Overlay after an unpin".

### Requirement: Filters of the screen that a carried panel leaves
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Filters that a carried panel leaves behind".

### Requirement: Pinned goal panel on every screen
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Pinned task panel on every screen".

### Requirement: Session picked beside a carried panel
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Session picked beside a carried task panel".

### Requirement: No Back button in a session drill-down
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Breadcrumb in the place of a Back button".

### Requirement: Failed refetch of a cached panel
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Failed refetch of a panel with cached data".

### Requirement: Read that never succeeded
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Load error of a first read".

### Requirement: Switch in the plus menu
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Switch entry of the plus menu".

### Requirement: Event stream URL of a host
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "URL of the event stream of a host".

### Requirement: Event of one host
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Keys of the host of an event".

### Requirement: Host in every query key
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Host at the start of each query key".

### Requirement: Lists of one host
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Lists of an entity on one host".

### Requirement: Link with no host param
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Link without a host param".

### Requirement: List query of each selected host
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "One list query for each selected host".

### Requirement: Rows of a list over many hosts
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Host of each row of a list over many hosts".

### Requirement: Sessions tab of a goal on a named host
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Sessions tab of a task on a named host".

### Requirement: Host on a row under an unlisted pick
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Host on a row under a pick that is gone".

### Requirement: Host on a panel
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Host in the heading of a panel".

### Requirement: Error of a named host
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Host and reason in an error".

### Requirement: Hosts that a screen does not show
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Line for the hosts that a screen does not show".

### Requirement: Host that still loads
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Line for a host that still loads".

### Requirement: Rows of a multi-host list that loads
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Skeleton rows of a multi-host list".

### Requirement: Create goal in the Issues menu
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Create task in the Issues menu".

### Requirement: Goal status before Switch
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Task status before Switch".

### Requirement: Place of the Group control
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Group control in the header".

### Requirement: Style of the header titles
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "One style of the header titles".

### Requirement: Accessible name of a header icon button
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Name of each header icon button".

### Requirement: Size of the small copy control
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Text size of the small copy control".

### Requirement: Height of the tabs of a screen header
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Tabs as high as the buttons of a screen header".

### Requirement: Links in a facts block
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Style of a link in a facts block".
