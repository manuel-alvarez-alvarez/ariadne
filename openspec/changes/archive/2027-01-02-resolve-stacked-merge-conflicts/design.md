# Design

## Context

The daemon merges into the branch of a stacked task at two moments: each
unfinished upstream branch at a start, and the base branch before the request
column gets its briefing. Both merges go through one function of the launcher,
which stopped at the first conflict, and both callers failed the task.

The scheduler holds no state that a restart must keep: each pass reads the store
and starts what is missing. A column gets its briefing one time for each entry,
and a claim in the store says that it went out. After that, an agent that the
daemon starts again gets a short resume only.

## Goals / Non-Goals

**Goals:**

- The agent that can resolve the conflict gets it, with what it needs to do so.
- No stop of the daemon between the merge and the end of the work loses it.

**Non-Goals:**

- A gate that refuses `complete_step` on the first column while a conflict is
  open. The base merge at the request column meets the same lines again, and
  `open_pull_request` refuses until the base is on the branch.
- A new news item or a field of the API for the user.

## Decisions

### The daemon aborts the merge, and the agent makes it again

The worktree that the agent gets is clean, and the briefing says which branches
to merge. The alternative is to leave the merge open with its conflict markers.
Git holds one open merge in a worktree, so two branches in conflict do not fit,
and a cleanup or a switch of the agent could not tell the merge of the daemon
from the work of an agent.

The daemon tries every branch and does not stop at the first conflict, so one
briefing names them all.

### The store holds the conflict

A new table, `task_merge_conflicts`, holds for each branch in conflict the
column that resolves it, the name, the commit that the daemon tried and the
files. Each start of the task replaces its rows, and so does the base merge of
the request column.

- At a start, the rows and the move to `in_progress` are one transaction. A stop
  before it repeats the merges, and a stop after it finds the rows.
- At the request column, each pass before the briefing merges again and writes
  the rows again, so a base that moved meanwhile is read fresh.

The alternative is to compute the conflict again from git when it is needed. An
upstream can land between the start and the briefing, and its branch goes with
it. The daemon would then see no upstream to merge, and the agent would work
without that code and not know it. The commit in the row outlives the branch.

The other alternative is the reason of the transition into the column. The entry
into the request column has the report of the column before as its reason, so
there is no room for a second text.

### A conflict is open until its commit is on the branch

Nothing marks a row as resolved. A row is open while its commit is not an
ancestor of the task branch, which git answers at each read. So an agent needs
no call to say that it is done, and a merge of a later tip counts too.

### Where the agent reads it

- In the briefing of the column entry, for a first entry, a return and a retry,
  and for a seat that is switched to another agent. They share one builder.
- Before the resume, when the daemon starts the agent again. A turn that a stop
  cut short can have lost the briefing, and a fresh conversation never had it.

Only the column that the row names reads it. A reviewer does not merge.

The text says that the merge alone does not complete the column. The supplement
of `conflict-resolution` tells an agent to complete the step after it, which is
right only for a column that has no other work.

### Work that an agent left in the worktree

A failed task keeps its worktree, so a retry can find an open merge or
uncommitted edits. The daemon never ends an open merge. It asks
`git merge-tree` for the files, which changes nothing on disk. It asks the same
where git refuses a merge over uncommitted edits. Where that merge has no
conflict, the start fails with the error of git, as before.

`git merge-tree --write-tree` needs git 2.38. `ariadne doctor` already warns
below 2.42, and the usual start, with a clean worktree, does not use it.

## Risks / Trade-offs

- [An agent ignores the conflict on the first column] → The base merge at the
  request column conflicts on the same lines, and its agent gets them.
- [An upstream branch moves on after the start] → The briefing names the branch
  and the commit. The agent merges the branch, and the newer tip contains the
  commit.
- [A file name in a briefing holds an instruction] → The files are fenced as
  data.
- [An agent rebases in place of a merge] → The text says never to rebase, and
  the commit is then not on the branch, so the conflict stays open.
