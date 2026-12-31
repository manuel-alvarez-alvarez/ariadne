# Rules of repositories-branches-and-worktrees

Each row maps a rule of `specs/002-repositories-branches-and-worktrees.md` to
the requirements of `openspec/specs/repositories-branches-and-worktrees/spec.md`
that hold it. The main requirement of the rule comes first.
A requirement that two rules state is in the row of each one.

| Old rule | Requirements |
| --- | --- |
| 1 | Registration of a repository<br>Fields of a repository<br>Default workflow of a new repository<br>Workflow of a goal with none named<br>Change of the default workflow |
| 2 | Default base branch |
| 3 | Unique path and branch<br>Unusable path or branch<br>Checkout with no commits<br>Check of the base branch name |
| 4 | Deletion of a referenced repository |
| 5 | New tasks after a base branch edit<br>Tasks under way after a base branch edit |
| 6 | Name of a task branch<br>No prefix on branch names<br>One branch for every column |
| 7 | One worktree for a task<br>Columns in the task worktree<br>Orphan branch on an unborn base<br>Diff of an orphan task<br>Diff of a landed orphan task<br>Git version for an orphan branch<br>Base of a linked goal branch<br>Worktree path as data<br>Serial worktree operations<br>Branch of a task on upstream branches<br>Base merge before the request<br>Joins by merge only<br>Abort of a conflicting merge<br>Branch of an aborted start |
| 8 | Worktree of a review session<br>Refresh on a push<br>Leftovers at a refresh<br>Visible start error<br>Retry of a failed git start |
| 9 | Place of an orchestrator |
| 10 | Removal of a landed task's worktree<br>Removal at the end of a goal<br>Worktree of a failed or cancelled task<br>No branch deleted at the end of a goal |
| 11 | Watch on a task branch head<br>Watch at startup<br>End of a watch<br>Watch of a failed task<br>One watch for a repository<br>Watch after a ref update<br>Resolution on a wake<br>Event only for a moved branch<br>No wake for a read<br>No wake for a close without a write |
| 12 | Permission mode of a repository<br>Default permission mode<br>Setting of the permission mode<br>Edit without a permission mode<br>Only place of the permission mode<br>AI mode with the model off |
