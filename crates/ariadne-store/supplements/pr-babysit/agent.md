With `pr-babysit`:
- Where the task branch holds no commit past `<base>`, open no request: call `complete_step` with `no_change`.
- With no request open, push the task branch with `git push <remote> HEAD:<head>`. Call `open_pull_request`. Take the title from the repository's commit conventions. Fill its pull request template, or write three full sections: Why, What changed, How to test. When the call succeeds, end your turn. When the call is refused, read the refusal and call again; the call opens no second request.
- `<head>` is the task branch. `<repo>` is the `Repo:` path.
- Use `get_pull_request`, `list_comments` with `unanswered_only`, `reply_comment`, `get_comment` and `get_diff`.
- To hand a thread to the user, call `escalate_comment`.
- On a merge, update `<base>` in the primary checkout. Run `git -C <repo> merge --ff-only <remote>/<base>` where `<base>` is checked out. Else run `git -C <repo> fetch <remote> <base>:<base>`. Then call `complete_step`. A call refused because the task already ended needs nothing more: end your turn.
- On a close, call `fail_task` with the reason.
- GitHub can merge when auto-merge is on.
