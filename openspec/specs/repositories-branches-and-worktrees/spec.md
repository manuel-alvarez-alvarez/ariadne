# Repositories, branches and worktrees Specification

## Purpose

Where work happens on disk: the checkouts Ariadne is pointed at, the branch a
task is given, and the worktree each agent stands in.

In scope:

- registering a repository, its base branch, description, permission mode and
  default workflow
- task branch naming
- the one worktree that a task's columns share
- worktree cleanup
- the watch on a task branch's head

Out of scope:

- how a task ends in it (`workflows`)
- what an agent is briefed with in its worktree
  (`prompts-and-simplified-technical-english`)
- the forge its remote is on and the integration with it (`forge-integration`)

## Requirements

### Requirement: Registration of a repository
A repository SHALL be registered once and referenced by every goal that works in
it.

#### Scenario: A repository round trip
- **WHEN** a repository is created, read, edited and deleted
- **THEN** each write emits one fat event

#### Scenario: Two goals
- **GIVEN** a registered repository
- **WHEN** two goals work in it
- **THEN** both reference that one repository

### Requirement: Fields of a repository
A repository SHALL carry a path, a base branch, an optional description, a
permission mode and a default workflow.

#### Scenario: A registration
- **WHEN** a repository is registered
- **THEN** its record holds those fields

### Requirement: Default workflow of a new repository
The default workflow of a repository registered without one SHALL be
`develop-review-merge`.

#### Scenario: No workflow named
- **WHEN** a repository is registered with no default workflow
- **THEN** its default is `develop-review-merge`

#### Scenario: Another default
- **WHEN** a repository is registered or edited with another default
- **THEN** new goals in this repository with no workflow take that default

### Requirement: Workflow of a goal with none named
A goal that leaves its workflow out SHALL take the default of its repository
(`workflows`).

#### Scenario: A goal with no workflow
- **WHEN** a goal is created with no workflow
- **THEN** it takes the default of its repository

### Requirement: Change of the default workflow
A change of a repository's default workflow SHALL change no existing goal.

#### Scenario: An edited default
- **GIVEN** a repository with existing goals
- **WHEN** its default workflow is edited
- **THEN** no existing goal changes

### Requirement: Default base branch
The base branch of a repository SHALL default to the branch that the checkout is
on at registration.

#### Scenario: No base branch named
- **WHEN** a repository is registered without a base branch
- **THEN** its base branch is the checked-out branch

### Requirement: Unique path and branch
A path and branch pair SHALL be unique: the same one cannot be registered twice.

#### Scenario: The same pair
- **GIVEN** a registered path and branch
- **WHEN** the same pair is registered again
- **THEN** it is refused

### Requirement: Unusable path or branch
A path or branch that the daemon cannot use SHALL be refused at creation.

#### Scenario: A bad path
- **WHEN** a repository is registered with a path or branch that the daemon
  cannot use
- **THEN** it is refused

### Requirement: Checkout with no commits
A checkout with no commits SHALL be usable: its base branch is the unborn one
that HEAD names.

#### Scenario: An empty checkout
- **WHEN** a checkout with no commits is registered
- **THEN** it registers on its unborn branch

### Requirement: Check of the base branch name
A base branch SHALL be checked against `git check-ref-format --branch` before it
is looked up: revision syntax such as `main~1` or `HEAD` is refused rather than
resolved as if it named a branch.

#### Scenario: Revision syntax
- **WHEN** a repository is registered with the base branch `main~1` or `HEAD`
- **THEN** it is refused

### Requirement: Deletion of a referenced repository
A repository that a goal references SHALL NOT be deleted.

#### Scenario: A repository in use
- **GIVEN** a repository that a goal references
- **WHEN** it is deleted
- **THEN** the delete is refused

### Requirement: New tasks after a base branch edit
An edit of the base branch SHALL change what new tasks branch from.

#### Scenario: A new task
- **GIVEN** a repository whose base branch was edited
- **WHEN** a new task starts
- **THEN** its branch comes from the new base branch

### Requirement: Tasks under way after a base branch edit
An edit of the base branch SHALL change nothing about tasks already under way.

#### Scenario: A task under way
- **GIVEN** a task under way
- **WHEN** the base branch of its repository is edited
- **THEN** the task keeps its base

### Requirement: Name of a task branch
A task branch SHALL be named after the task's title: its slug plus a short tail
of its id, as in `fix-the-merging-briefing-real-fetch-r9jr7c`.

#### Scenario: A branch name
- **WHEN** a task branch is cut
- **THEN** its name is the slug of the title plus a tail of the task id

### Requirement: No prefix on branch names
Branch names SHALL carry no `ariadne/` prefix.

#### Scenario: A branch name
- **WHEN** a task branch is cut
- **THEN** its name has no `ariadne/` prefix

### Requirement: One branch for every column
Every column of a task SHALL work on the task's one branch (`workflows`).

#### Scenario: Several columns
- **GIVEN** a task with several columns
- **WHEN** each column works
- **THEN** all of them work on the same branch

### Requirement: One worktree for a task
A task SHALL get one writable worktree, cut from the repository base on its own
task branch.

#### Scenario: A new task
- **GIVEN** a repository
- **WHEN** a task in that repository starts
- **THEN** its worktree is cut from that repository's base on its task branch

#### Scenario: The lifecycle of a worktree
- **WHEN** a worktree is created, verified and removed
- **THEN** each step succeeds

### Requirement: Columns in the task worktree
Every column's agent SHALL work in the task worktree in turn (`workflows`): the
develop column commits there, the review column reads and runs the suite there,
and the merge column lands from there.

#### Scenario: The turns of the columns
- **WHEN** a task walks its columns
- **THEN** each column's agent works in the one worktree

### Requirement: Orphan branch on an unborn base
When the repository base has no commits, the task branch SHALL be cut orphan,
and its first commit is the repository's first.

#### Scenario: An unborn base
- **GIVEN** a base branch with no commits
- **WHEN** a task starts
- **THEN** its worktree is orphan and has nothing to review until it commits

### Requirement: Diff of an orphan task
The diff of a task cut orphan SHALL be read against the empty tree, because
there is no merge base to read it against.

#### Scenario: A first commit
- **GIVEN** an orphan task branch with a commit
- **WHEN** its diff is read
- **THEN** it is read against the empty tree

### Requirement: Diff of a landed orphan task
The diff of an orphan task SHALL be read against the empty tree once it has
landed too: that commit is the one the repository starts from, so it has no
first parent either.

#### Scenario: A landed first commit
- **GIVEN** a landed orphan task
- **WHEN** its diff is read
- **THEN** it is read against the empty tree

### Requirement: Git version for an orphan branch
Cutting an orphan branch SHALL need git 2.42, which is the floor that `ariadne
doctor` warns below (`command-line-interface`, "Old git warning").

#### Scenario: An older git
- **GIVEN** git older than 2.42
- **WHEN** the user runs `ariadne doctor`
- **THEN** it warns

### Requirement: Base of a linked goal branch
A linked goal SHALL branch from the fetched remote base
(`goal-and-task-lifecycle`, "Base of a linked task branch").

#### Scenario: A linked task
- **WHEN** a task of a linked goal starts
- **THEN** its branch starts at the fetched remote base

### Requirement: Worktree path as data
A worktree's own path SHALL reach every `git worktree` call as data, whatever
shape it takes: a `worktree_root` that gives it a leading `-` is still created
and still removed, rather than read as an unrecognized option.

#### Scenario: A path shaped like a flag
- **GIVEN** a `worktree_root` that gives a worktree path a leading `-`
- **WHEN** the worktree is created, checked out detached and removed
- **THEN** each step succeeds

### Requirement: Serial worktree operations
Within a daemon, worktree metadata operations SHALL serialize on the
repository's canonical Git common directory. Concurrent registration cannot
expose a half-written `commondir` entry to another worktree operation.

#### Scenario: Concurrent creation and removal
- **GIVEN** separate managers of one repository
- **WHEN** they create and remove worktrees at the same time
- **THEN** no operation sees a half-written entry

### Requirement: Branch of a task on upstream branches
A task that starts on its upstream branches (`goal-and-task-lifecycle`, "Branch
of a stacked task") SHALL have its branch cut from the repository base, with
each unfinished upstream task branch then merged into it, in the task's
worktree.

#### Scenario: An upstream in review
- **GIVEN** a task that starts on the branch of an unfinished upstream that
  passed review
- **WHEN** it starts
- **THEN** its branch is the base with the upstream branch merged in

### Requirement: Base merge before the request
Before the request of a task on upstream branches opens, the base branch SHALL be
merged into it: by the daemon (`workflows`, "Base merge after the dependencies"),
or by the agent of the request column where that merge conflicts (`workflows`,
"Conflict of the base merge").

#### Scenario: The request column
- **GIVEN** a task on upstream branches whose upstreams finished
- **WHEN** its request column starts
- **THEN** the base is merged in before the request opens

### Requirement: Joins by merge only
The daemon SHALL join branches only with a merge, and never rebase a commit.

#### Scenario: Two branches
- **WHEN** the daemon joins two branches
- **THEN** it makes a merge and rebases nothing

### Requirement: Abort of a conflicting merge
A merge of the daemon that conflicts SHALL be aborted, and the branch in conflict
stays unmerged.

#### Scenario: A conflict
- **GIVEN** upstream branches that conflict
- **WHEN** the daemon merges them
- **THEN** the merge is aborted
- **AND** the worktree is clean

### Requirement: Branch of a start in conflict
The task branch and its worktree SHALL stay when a merge of the start conflicts,
for the agent that resolves the conflict (`goal-and-task-lifecycle`, "Conflict of
the upstream branches").

#### Scenario: A conflict at the start
- **GIVEN** upstream branches that conflict, and a start that cut the task
  branch
- **WHEN** the dependent starts
- **THEN** its agent works on that branch, in that worktree

### Requirement: Worktree of a review session
A review session on a pull request (`reviewing-a-request`) SHALL get a detached,
read-only worktree pinned at the request's head.

#### Scenario: A review session
- **WHEN** a review session starts on a pull request
- **THEN** its worktree is detached, read-only and at the request's head

### Requirement: Refresh on a push
The worktree of a review session SHALL be refreshed to the new tip on every
push.

#### Scenario: A push
- **WHEN** the request gets a push
- **THEN** the detached worktree is at the new tip

### Requirement: Leftovers at a refresh
The refresh SHALL discard whatever the session left in the tree, tracked edits
and untracked files alike, and keep ignored files; a leftover edit never stops
the tree from moving.

#### Scenario: A leftover edit
- **GIVEN** a review worktree with a tracked edit, an untracked file and an
  ignored file
- **WHEN** it is refreshed
- **THEN** the edit and the untracked file are gone and the ignored file is kept

### Requirement: Visible start error
A failed git start SHALL NOT count as an empty branch: the start error remains
visible.

#### Scenario: A failed git start
- **WHEN** a git start fails
- **THEN** its error stays visible

### Requirement: Retry of a failed git start
The scheduler SHALL retry a failed git start.

#### Scenario: A failed git start
- **WHEN** a git start fails
- **THEN** the scheduler starts it again later

### Requirement: Place of an orchestrator
An orchestrator SHALL work in the primary checkout of the repository of its goal,
not a worktree of its own.

#### Scenario: An orchestrator
- **GIVEN** a goal in a repository
- **WHEN** its orchestrator starts
- **THEN** it works in the primary checkout of that repository

### Requirement: Removal of a landed task's worktree
A task's worktree SHALL be removed when the task lands, when
`delete_merged_worktrees` is set.

#### Scenario: A landed task
- **GIVEN** `delete_merged_worktrees` set
- **WHEN** a task lands
- **THEN** its worktree is removed

### Requirement: Removal at the end of a goal
A task's worktree SHALL be removed when its goal is cancelled or completed,
whatever that task's own status is by then, when `delete_merged_worktrees` is
set.

#### Scenario: A cancelled goal
- **GIVEN** `delete_merged_worktrees` is set, and a goal with running, failed
  and cancelled tasks
- **WHEN** it is cancelled
- **THEN** every one of their worktrees is removed

#### Scenario: A completed goal
- **GIVEN** `delete_merged_worktrees` is set, and a goal with a cancelled task
- **WHEN** it completes
- **THEN** that task's worktree is removed

#### Scenario: The setting off
- **GIVEN** `delete_merged_worktrees = false`
- **WHEN** a goal is cancelled
- **THEN** every worktree is kept

### Requirement: Worktree of a failed or cancelled task
While its goal stays active, a task that fails or is cancelled on its own SHALL
keep its worktree, for a retry that may still come or for inspection.

#### Scenario: A failed task
- **GIVEN** an active goal
- **WHEN** one of its tasks fails
- **THEN** its worktree stays

### Requirement: No branch deleted at the end of a goal
Neither ending of a goal SHALL delete a branch: `delete_merged_branches` only
ever reaches one that landed.

#### Scenario: A cancelled goal
- **WHEN** a goal is cancelled
- **THEN** every branch of its tasks is kept

### Requirement: Watch on a task branch head
The daemon SHALL watch each task branch's head and announce a move on the event
stream, so clients see a commit without polling.

#### Scenario: A commit
- **GIVEN** a task that has not failed or ended
- **WHEN** a commit is made on its task branch
- **THEN** it reaches the event stream

### Requirement: Watch at startup
The watch SHALL be established for the worktrees found at startup.

#### Scenario: The startup sweep
- **GIVEN** worktrees on disk of tasks that have not failed or ended
- **WHEN** the daemon starts
- **THEN** it follows their branches

### Requirement: End of a watch
The watch SHALL go when the worktree does.

#### Scenario: A removed worktree
- **WHEN** a worktree is removed
- **THEN** its watch goes with it

### Requirement: Watch of a failed task
A failed task SHALL stop being followed.

#### Scenario: A failure
- **WHEN** a task fails
- **THEN** its branch is no longer followed

### Requirement: One watch for a repository
All followed branches in one repository SHALL share one filesystem watch.

#### Scenario: Many branches
- **GIVEN** twelve followed branches in a repository with 100 loose refs
- **WHEN** they are watched
- **THEN** they use a bounded number of descriptors

#### Scenario: A failed watch
- **GIVEN** a repository watch that failed to arm
- **WHEN** a branch is followed again
- **THEN** the watch can start

### Requirement: Watch after a ref update
After a ref update, the daemon SHALL recreate the repository watch, so refs that
git pack-refs deleted remain neither watched nor open.

#### Scenario: Packed refs
- **GIVEN** watched loose refs
- **WHEN** git pack-refs packs them
- **THEN** the descriptors of the deleted files are released

### Requirement: Resolution on a wake
A repository wake SHALL resolve each followed branch once.

#### Scenario: A wake
- **WHEN** the repository watch wakes
- **THEN** each followed branch is resolved once

### Requirement: Event only for a moved branch
Only a moved branch SHALL emit an event.

#### Scenario: One moved branch
- **GIVEN** two followed branches
- **WHEN** one of them moves
- **THEN** only that one emits an event

### Requirement: No wake for a read
Reading a ref, or changing only its metadata such as the access time that a read
can update, SHALL wake no one, so resolving a branch never wakes the watch
again.

#### Scenario: A read and a touch
- **WHEN** a ref is read, or its access time or mode is touched
- **THEN** the watch does not wake

### Requirement: No wake for a close without a write
Closing a writable ref without writing SHALL wake no one; content writes still
wake the watch.

#### Scenario: A close without a write
- **WHEN** a writable ref is closed without a write
- **THEN** the watch does not wake

#### Scenario: A commit
- **WHEN** a commit writes a ref
- **THEN** the watch wakes

### Requirement: Permission mode of a repository
The permission mode, `auto`, `ask`, `learn` or `ai`, SHALL say how every ACP
session that works in the repository answers its permission requests
(`acp-runtime`).

#### Scenario: An unknown mode
- **WHEN** a repository is given a mode that the daemon does not know
- **THEN** it is refused

### Requirement: Default permission mode
The permission mode of a repository SHALL default to `auto`.

#### Scenario: No mode named
- **WHEN** a repository is registered without a mode
- **THEN** its mode is `auto`

### Requirement: Setting of the permission mode
The permission mode SHALL be set when the repository is registered and changed
by editing it, from the CLI and the desktop app alike.

#### Scenario: A mode at registration
- **WHEN** a repository is registered with a mode other than `ai`
- **THEN** it takes that mode

#### Scenario: A mode edit
- **WHEN** an edit names only a mode other than `ai`
- **THEN** the mode changes

### Requirement: Edit without a permission mode
An edit that does not name the permission mode SHALL keep it.

#### Scenario: Another field
- **GIVEN** a repository in `ask` mode
- **WHEN** an edit changes only its description
- **THEN** it stays in `ask` mode

### Requirement: Only place of the permission mode
The permission mode SHALL be set nowhere else: not per task, not in the daemon's
configuration.

#### Scenario: A task and the configuration
- **WHEN** a task is created or the daemon's configuration is read
- **THEN** neither holds a permission mode

### Requirement: AI mode with the model off
`ai` SHALL be refused while the AI permission model is off, on registration and
on an edit alike, with 409 `ai_disabled` (`the-ai-permission-mode`): the mode
asks the model, and a model that is off answers nothing.

#### Scenario: The model off
- **WHEN** a repository is registered or edited to `ai` while the model is off
- **THEN** it answers 409 `ai_disabled`

#### Scenario: The model on
- **WHEN** the model is on and a repository takes `ai`
- **THEN** it is accepted

### Requirement: Work of an agent at a merge
A merge of the daemon SHALL keep what an agent left in the worktree: an open merge
stays open, and an uncommitted edit stays. A branch that conflicts there is a
conflict as in a clean worktree.

#### Scenario: An open merge
- **GIVEN** a failed task whose agent left a merge open, half resolved
- **WHEN** the task is retried and its upstream branch conflicts
- **THEN** the merge is still open with the same content
- **AND** the agent gets the conflict

#### Scenario: An uncommitted edit
- **GIVEN** a failed task with an uncommitted edit of a file in conflict
- **WHEN** the task is retried
- **THEN** the edit stays
- **AND** the agent gets the conflict
