# Repositories, branches and worktrees Specification

## Purpose

Where work happens on disk: the checkouts Ariadne is pointed at, the branch a
task is given, and the worktree each agent stands in.

In scope:

- registering a repository, its base branch, description, permission mode and
  default workflow
- the two options of a repository: how its tasks land, and its specification
  tool
- task branch naming
- the check, the lookup, the creation and the push of a named base
- the one worktree that the steps of a task share, and the worktree of a subtask
- worktree cleanup
- the watch on a task branch's head

Out of scope:

- how a task ends in it (`workflows`)
- what an agent is briefed with in its worktree
  (`prompts-and-simplified-technical-english`)
- the forge its remote is on and the integration with it (`forge-integration`)

## Requirements

### Requirement: Fields of a repository
A repository SHALL carry a path, a base branch, an optional description, a
permission mode, a default workflow, a landing and a specification tool (see
"Landing option of a repository", "Specification option of a repository").

#### Scenario: A registration
- **WHEN** a repository is registered
- **THEN** its record holds those fields

### Requirement: Default workflow of a new repository
The default workflow of a repository registered without one SHALL be
`specification`.

#### Scenario: No workflow named
- **WHEN** a repository is registered with no default workflow
- **THEN** its default is `specification`

#### Scenario: Another default
- **WHEN** a repository is registered or edited with another default
- **THEN** that workflow is the default of the repository (for its use, see
  `workflows`, "Workflow of a task")

### Requirement: Change of the default workflow
A change of a repository's default workflow SHALL change no existing task.

#### Scenario: An edited default
- **GIVEN** a repository with existing tasks
- **WHEN** its default workflow is edited
- **THEN** no existing task changes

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
A repository that a task references SHALL NOT be deleted.

#### Scenario: A repository in use
- **GIVEN** a repository that a task references
- **WHEN** it is deleted
- **THEN** the delete is refused

### Requirement: New tasks after a base branch edit
An edit of the base branch SHALL change what new tasks with no named base branch
from (`goal-and-task-lifecycle`, "Fixed named base").

#### Scenario: A new task
- **GIVEN** a repository whose base branch was edited
- **WHEN** a new task with no named base starts
- **THEN** its branch comes from the new base branch

### Requirement: Tasks under way after a base branch edit
An edit of the base branch SHALL leave the branch and the commits of a task
already under way. A task with no parent and no named base then uses the new
base branch for each later use of its base (`goal-and-task-lifecycle`, "Base in
effect of a subtask", "Base in effect of a task with no parent").

#### Scenario: A task under way
- **GIVEN** a task under way with no parent and no named base, in a repository
  on `main`
- **WHEN** the base branch of its repository is edited to `trunk`
- **THEN** its branch and its commits stay
- **AND** its diff, its gates, its landing and its request use `trunk`

#### Scenario: A task under way with a named base
- **GIVEN** a task under way with the named base `feature/search`
- **WHEN** the base branch of its repository is edited
- **THEN** its diff, its gates, its landing and its request use `feature/search`

#### Scenario: A subtask under way
- **GIVEN** a subtask under way, whose parent is on the branch `add-search-x1`
- **WHEN** the base branch of its repository is edited to `trunk`
- **THEN** its diff, its gates and its landing still use `add-search-x1`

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
A task SHALL get one writable worktree, cut from its base in effect
(`goal-and-task-lifecycle`, "Base in effect of a subtask", "Base in effect of a
task with no parent") on its own task branch.

#### Scenario: A new task
- **GIVEN** a repository
- **WHEN** a task with no named base in that repository starts
- **THEN** its worktree is cut from that repository's base on its task branch

#### Scenario: A named base
- **GIVEN** a task with the named base `feature/search` in a repository on
  `main`
- **WHEN** the task starts
- **THEN** its worktree is cut from `feature/search` on its task branch

#### Scenario: A subtask
- **GIVEN** a task on the branch `add-search-x1`, which has commits that `main`
  lacks
- **WHEN** a subtask of it starts
- **THEN** the worktree of the subtask is cut from `add-search-x1`, on the task
  branch of the subtask
- **AND** the parent keeps its own worktree on `add-search-x1`

#### Scenario: A subtask that starts after another one landed
- **GIVEN** a task on the branch `add-search-x1`, on which a first subtask
  landed its commit
- **WHEN** a second subtask of that task starts
- **THEN** the worktree of the second subtask holds the commit of the first one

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
When the base in effect of a task is the unborn base branch of its repository,
the task branch SHALL be cut orphan, and its first commit is the repository's
first.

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

### Requirement: Base of the branch of a linked task
A linked task SHALL branch from the fetched remote base
(`goal-and-task-lifecycle`, "Base of a linked task branch").

#### Scenario: A linked task
- **WHEN** a linked task starts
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
of a stacked task") SHALL have its branch cut from its base in effect, with
each unfinished upstream task branch then merged into it, in the task's
worktree.

#### Scenario: An upstream in review
- **GIVEN** a task that starts on the branch of an unfinished upstream that
  passed review
- **WHEN** it starts
- **THEN** its branch is the base with the upstream branch merged in

#### Scenario: A named base
- **GIVEN** a task from a goal with the named base `feature/search`, and a
  subtask of it that starts on the branch of an unfinished upstream
- **WHEN** it starts
- **THEN** its branch is `feature/search` with the upstream branch merged in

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

### Requirement: Place of the agent of a task from a goal
The agent of the `plan` step of a task that the upgrade made from a goal
(`goal-and-task-lifecycle`, "Goal at the upgrade") SHALL work in the primary
checkout of the repository of that task, not a worktree of its own.

#### Scenario: An orchestrator
- **GIVEN** a task that the upgrade made from an `active` goal
- **WHEN** the agent of its `plan` step starts
- **THEN** it works in the primary checkout of that repository

#### Scenario: A new task
- **WHEN** the agent of the first step of a new task starts
- **THEN** it works in the worktree of the task, and not in the primary checkout

### Requirement: Removal of a landed task's worktree
A task's worktree SHALL be removed when the task lands, when
`delete_merged_worktrees` is set.

#### Scenario: A landed task
- **GIVEN** `delete_merged_worktrees` set
- **WHEN** a task lands
- **THEN** its worktree is removed

### Requirement: Worktree of a failed or cancelled task
A task that fails or is cancelled on its own SHALL keep its worktree, for a
retry that may still come or for inspection. The worktree of a subtask stays so
while its parent is not `finished` or `cancelled`, so also under a `failed`
parent (see "Removal at the end of a parent").

#### Scenario: A failed task
- **GIVEN** an `in_progress` task
- **WHEN** one of its subtasks fails
- **THEN** the worktree of the subtask stays

#### Scenario: A subtask of a failed parent
- **GIVEN** `delete_merged_worktrees` is set, and a task with a running subtask
  and a failed subtask
- **WHEN** the task fails
- **THEN** the worktree of each of the two subtasks stays

#### Scenario: A failed task with no parent
- **WHEN** a task with no parent fails
- **THEN** its worktree stays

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

### Requirement: Check of a named base
A named base (`goal-and-task-lifecycle`, "Named base of a task") SHALL be
checked against `git check-ref-format --branch` before it is looked up, and a
name that fails refuses the create.

#### Scenario: Revision syntax
- **WHEN** a create names the base `main~1` or `HEAD`
- **THEN** it is refused, and no task and no branch is made

#### Scenario: An empty name
- **WHEN** a create names an empty base
- **THEN** it is refused

### Requirement: Named base that exists
A create SHALL take a named base that the checkout has as it is: the daemon
neither moves that branch nor pushes it.

#### Scenario: A branch behind the remote
- **GIVEN** a local branch `feature/search` behind its copy on the remote
- **WHEN** a create names it
- **THEN** the create is accepted, and the local and the remote branch keep their
  tips

#### Scenario: A branch that only the checkout has
- **GIVEN** a local branch `feature/search` that the remote does not have, and the
  forge integration on
- **WHEN** a create names it
- **THEN** the create is accepted and nothing is pushed

#### Scenario: The unborn base of the repository
- **GIVEN** a repository with no commits, on the unborn branch `main`
- **WHEN** a create names `main`
- **THEN** the create is accepted

### Requirement: Named base that only the remote has
Where the checkout lacks the named base and the forge remote of the repository,
`origin` by default, has it, the create SHALL make the local branch at the tip of
the remote branch.

#### Scenario: A branch of another person
- **GIVEN** a remote with the branch `feature/search`, which the checkout lacks
- **WHEN** a create names `feature/search`
- **THEN** the checkout has the branch `feature/search` at the tip of the remote
  one
- **AND** nothing is pushed

### Requirement: Absent named base
Where neither the checkout nor its remote has the named base, the create SHALL
make the branch at the tip of the local base branch of the repository.

#### Scenario: A new feature branch
- **GIVEN** a repository on `main`, and no branch `feature/search` anywhere
- **WHEN** a create names `feature/search`
- **THEN** the checkout has the branch `feature/search` at the tip of `main`
- **AND** the checkout stays on the branch that it was on

#### Scenario: A checkout with no remote
- **GIVEN** a checkout with no remote, which lacks `feature/search`
- **WHEN** a create names it
- **THEN** the branch is made at the tip of the base branch of the repository

#### Scenario: Two creates at once
- **WHEN** two creates name the same absent base at the same time
- **THEN** the branch is made one time and both creates are accepted

### Requirement: Push of a created base
Where the forge integration of the repository is on (`forge-integration`), the
daemon SHALL push a base that it made from the repository base to the forge
remote before it answers the create.

#### Scenario: The integration on
- **GIVEN** a repository with the forge integration on
- **WHEN** a create makes the base `feature/search`
- **THEN** the forge remote has `feature/search` at the same commit when the
  create is answered

#### Scenario: The integration off
- **GIVEN** a repository with the forge integration off
- **WHEN** a create makes the base `feature/search`
- **THEN** the create is accepted and nothing is pushed

### Requirement: Create with a base that cannot be made
A create SHALL be refused, and make no task, where its named base cannot be
looked up, made or pushed.

#### Scenario: A refused push
- **GIVEN** a repository with the forge integration on, and a remote that refuses
  the push
- **WHEN** a create names an absent base
- **THEN** it is refused, and no task is made

#### Scenario: A name that another branch blocks
- **GIVEN** a checkout with the branch `feature`
- **WHEN** a create names the absent base `feature/search`
- **THEN** it is refused

#### Scenario: A remote that does not answer
- **GIVEN** a remote that does not answer, and a checkout that lacks the named base
- **WHEN** a create names it
- **THEN** it is refused, because the remote can have that branch

#### Scenario: A repository with no commits
- **GIVEN** a repository with no commits, on the unborn branch `main`
- **WHEN** a create names `feature/search`
- **THEN** it is refused

### Requirement: Reason of a refused base
The refusal of a create for its named base SHALL name the branch and the cause.

#### Scenario: A refused push
- **WHEN** the remote refuses the push of the new base `feature/search`
- **THEN** the message has `feature/search` and the words of git

### Requirement: No new branch after a refused create
A create that is refused, for its base or for any other reason, SHALL leave no
local branch that it made.

#### Scenario: A refused push
- **WHEN** the push of a new base fails
- **THEN** the checkout does not have that branch

#### Scenario: Another check
- **WHEN** a create names an absent base and a workflow that does not exist
- **THEN** it is refused, and neither the checkout nor the remote has that branch

#### Scenario: A branch from before the create
- **GIVEN** a local branch `feature/search`
- **WHEN** a create that names it is refused for another reason
- **THEN** the branch is still there

### Requirement: Named base that is gone at a start
A start SHALL fail where the checkout lacks the named base, and its error names
the branch (see "Visible start error"). The daemon makes no branch then.

#### Scenario: A deleted base
- **GIVEN** a task with the named base `feature/search`, which a user deleted
  after the create
- **WHEN** the task starts
- **THEN** the start fails with an error that names `feature/search`
- **AND** no orphan branch is cut

#### Scenario: A base that is back
- **GIVEN** a start that failed for a deleted base
- **WHEN** the user makes the branch again
- **THEN** a later try starts the task (see "Retry of a failed git start")

### Requirement: Base branch at the cleanup of a task
The cleanup of a finished task SHALL keep its branch while that branch is the
base branch of its repository, or the base in effect of a task in the same
checkout that is not `finished` or `cancelled`.

#### Scenario: A goal on the branch of a task
- **GIVEN** `delete_merged_branches` set, and a task that the upgrade made from
  an `active` goal, whose named base is the branch of another task
- **WHEN** that other task finishes and is cleaned up
- **THEN** its branch stays

#### Scenario: A task on the branch of another task
- **GIVEN** `delete_merged_branches` set, and an `in_progress` task whose named
  base is the branch of another task
- **WHEN** that other task finishes and is cleaned up
- **THEN** its branch stays

#### Scenario: A failed task on the branch of another task
- **GIVEN** `delete_merged_branches` set, and a `failed` task whose named base
  is the branch of another task
- **WHEN** that other task finishes and is cleaned up
- **THEN** its branch stays

#### Scenario: Work that ended
- **GIVEN** `delete_merged_branches` set, and a `finished` or `cancelled` task
  whose named base is the branch of another task
- **WHEN** that other task finishes and is cleaned up
- **THEN** its branch is deleted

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

### Requirement: Landing option of a repository
A repository SHALL carry a `landing` option with one of two values: `merge`,
which names a squash merge onto the base, and `pr`, which names a request into
the base. A task reads the option at its creation (`goal-and-task-lifecycle`,
"Landing of a task").

#### Scenario: A registration with a landing
- **WHEN** a repository is registered with the `landing` `pr`
- **THEN** its record holds `pr`

#### Scenario: A read
- **WHEN** a client reads a repository
- **THEN** its `landing` is `merge` or `pr`

### Requirement: Default landing
The `landing` of a repository registered without one SHALL be `merge`.

#### Scenario: No landing named
- **WHEN** a repository is registered without a `landing`
- **THEN** its `landing` is `merge`

### Requirement: Specification option of a repository
A repository SHALL carry a `specification` option, which names the specification
tool of the repository. `openspec` is its one value.

#### Scenario: A registration with the tool
- **WHEN** a repository is registered with the `specification` `openspec`
- **THEN** its record holds `openspec`

### Requirement: Default specification tool
The `specification` of a repository registered without one SHALL be `openspec`.

#### Scenario: No tool named
- **WHEN** a repository is registered without a `specification`
- **THEN** its `specification` is `openspec`

### Requirement: Value of an option that is not permitted
A registration or an edit with a `landing` or a `specification` that is not
permitted SHALL be refused, and the refusal names each permitted value of that
option.

#### Scenario: An unknown landing
- **WHEN** a repository is registered or edited with the `landing` `rebase`
- **THEN** it is refused, and the refusal names `merge` and `pr`
- **AND** the repository is not made or changed

#### Scenario: No tool
- **WHEN** a repository is registered or edited with the `specification` `none`
- **THEN** it is refused, and the refusal names `openspec`

### Requirement: Setting of the two options
The `landing` and the `specification` SHALL be set when the repository is
registered, and changed by an edit of it.

#### Scenario: An edit of the landing
- **GIVEN** a repository whose `landing` is `merge`
- **WHEN** an edit names the `landing` `pr`
- **THEN** its `landing` is `pr`, and the edit emits one fat event

### Requirement: Edit without an option
An edit that names neither option SHALL keep both.

#### Scenario: Another field
- **GIVEN** a repository whose `landing` is `pr`
- **WHEN** an edit changes only its description
- **THEN** its `landing` is still `pr`, and its `specification` is as before

### Requirement: Options at the upgrade
The upgrade that adds the two options SHALL give the `landing` `pr` to each
repository whose default workflow is `develop-review-pr`, and `merge` to each
other one. It SHALL give the `specification` `openspec` to each repository.

#### Scenario: A repository on develop-review-pr
- **GIVEN** a database with a repository whose default workflow is
  `develop-review-pr`
- **WHEN** the daemon upgrades it
- **THEN** its `landing` is `pr`, and its `specification` is `openspec`

#### Scenario: A repository on develop-review-merge
- **GIVEN** a database with a repository whose default workflow is
  `develop-review-merge`
- **WHEN** the daemon upgrades it
- **THEN** its `landing` is `merge`

#### Scenario: A repository on a workflow of the user
- **GIVEN** a database with a repository whose default workflow is a workflow of
  the user's own
- **WHEN** the daemon upgrades it
- **THEN** its `landing` is `merge`

### Requirement: Default workflow at the upgrade
The upgrade SHALL give the default workflow `specification` to each repository
whose default workflow it takes out of the catalog (`workflows`, "Removed
workflows at the upgrade"). Each other repository keeps its default workflow.

#### Scenario: A removed default
- **GIVEN** a database with a repository whose default workflow is
  `develop-review-merge`, on its shipped text
- **WHEN** the daemon upgrades it
- **THEN** the default workflow of the repository is `specification`

#### Scenario: An edited default
- **GIVEN** a database where the user wrote a document over `develop-review-pr`,
  and a repository whose default workflow is `develop-review-pr`
- **WHEN** the daemon upgrades it
- **THEN** the default workflow of the repository is still `develop-review-pr`
- **AND** its `landing` is `pr`

#### Scenario: A default of the user
- **GIVEN** a database with a repository whose default workflow is a workflow of
  the user's own
- **WHEN** the daemon upgrades it
- **THEN** the repository keeps that default workflow

### Requirement: One record for a repository
A repository SHALL be registered once and referenced by every task that works in
it.

#### Scenario: A repository round trip
- **WHEN** a repository is created, read, edited and deleted
- **THEN** each write emits one fat event

#### Scenario: Two tasks
- **GIVEN** a registered repository
- **WHEN** two tasks work in it
- **THEN** both reference that one repository

### Requirement: Removal at the end of a parent
A subtask's worktree SHALL be removed when its parent is cancelled or finished,
whatever that subtask's own status is by then, when `delete_merged_worktrees` is
set.

#### Scenario: A cancelled parent
- **GIVEN** `delete_merged_worktrees` is set, and a task with running, failed
  and cancelled subtasks
- **WHEN** it is cancelled
- **THEN** every one of their worktrees is removed

#### Scenario: A finished parent
- **GIVEN** `delete_merged_worktrees` is set, and a task with a cancelled
  subtask
- **WHEN** it finishes
- **THEN** that subtask's worktree is removed

#### Scenario: The setting off
- **GIVEN** `delete_merged_worktrees = false`
- **WHEN** a task with subtasks is cancelled
- **THEN** every worktree is kept

### Requirement: No branch deleted at the end of a parent
Neither the cancellation nor the finish of a parent SHALL delete a branch of a
subtask: `delete_merged_branches` only ever reaches one that landed.

#### Scenario: A cancelled parent
- **WHEN** a task with subtasks is cancelled
- **THEN** every branch of its subtasks is kept

### Requirement: Worktree of a linked subtask
A worker SHALL clean up the worktree and the branch of a linked subtask as those
of a task with no parent, by the status of the subtask alone. The end of its
parent on the source removes no worktree on the worker (`hosts`, "No source
cleanup of worker worktrees").

#### Scenario: A finished linked subtask
- **GIVEN** `delete_merged_worktrees` set on the worker
- **WHEN** a linked subtask finishes
- **THEN** its worktree on the worker is removed

#### Scenario: A failed linked subtask
- **GIVEN** a `failed` linked subtask
- **WHEN** its parent on the source finishes or is cancelled
- **THEN** its worktree on the worker stays

#### Scenario: A parent on the worker
- **GIVEN** `delete_merged_worktrees` set, and a linked task with a cancelled
  subtask that the worker made
- **WHEN** the linked task finishes
- **THEN** the worker removes the worktree of that subtask (see "Removal at the
  end of a parent")
