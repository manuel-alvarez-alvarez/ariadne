---
name: merge
description: Lands a reviewed task on its base branch as one squashed commit. Use when a reviewed task needs landing on its base branch.
---

# Merge

Land the reviewed task on its base branch as one squashed commit.

## When not to use

Use `pr-babysit` when the task lands through a request.

## Steps

The report can say that the work is on the base already. Where the branch
then holds no commit past `<upstream>`, skip steps 2 to 6. Pass the work with
nothing to land.

1. Where a remote exists, run
   `git ls-remote --exit-code --heads <remote> refs/heads/<base>`. Take the
   case of its exit code:
   - 0: run `git fetch <remote> <base>`.
   - 2: the remote lacks the base. Fetch nothing. The push of step 5 makes
     the branch.
   - Any other code is no proof that the remote lacks the base. Run it again.
     Where it fails again, send the error to the requester. Land nothing.

   Done when the upstream ref is current.
2. Read the repository's history rules first. Then run
   `git ls-remote --heads <remote> <branch>`. Where it names the branch, the
   branch is published: merge `<upstream>` into it. Else, or with no remote,
   rebase the task branch onto the current `<upstream>`. Where the rebase or
   the merge stops on a conflict, follow `conflict-resolution`. Its document
   is `../conflict-resolution/SKILL.md`, relative to the directory of this one.

   Done when the branch holds the current `<upstream>`.
3. Only after that rebase or merge, squash the branch into one commit.
   First note the head revision with `git rev-parse HEAD`. Then run
   `git reset --soft "$(git merge-base <upstream> HEAD)" && git commit`.
   Take the subject from the repository's commit convention. Write a body of
   up to three sentences on what changed and why. Write no other line.
   Where the squash commit fails, restore the noted revision with
   `git reset --soft <noted revision>`. For a hook failure, follow
   `Where a failure goes`. For any other commit failure, return the work
   with the cause as the return report.

   Done when one commit holds the task.
4. Run `git diff --stat <upstream> HEAD`. It names only files of the task.

   Done when the list holds no other file.
5. With a remote, run:

   ```sh
   git push <remote> HEAD:<base>
   ```

   The hooks run the checks. Start one push. Where the shell returns before
   the push ends, the hook still runs: wait for that process to end. Start no
   second push while one runs. Then fast-forward `<base>` in the primary
   checkout:
   - `git -C <repo> merge --ff-only <remote>/<base>` where `<base>` is checked out there
   - else `git -C <repo> fetch <remote> <base>:<base>`.

   Done when the primary checkout is current.
6. With no remote: run the checks the repository names for a landing. Then
   fast-forward `<base>` in the primary checkout to the task branch.

   Done when the base holds the task.
7. Read the full sha with `git -C <repo> rev-parse <base>`. Pass
   the work, with the report and that sha as the merge commit.

   Done when the report has been submitted.

## Rules

### Names

`<repo>` is the primary checkout of the repository. For a subtask, `<base>` is
the branch of its parent. `<repo>` is then the checkout that holds that branch.
`<upstream>` is `<remote>/<base>` where `git remote -v` names a remote that has
the base, else the local `<base>`.

### Where a failure goes

A hook that fails is a failed check, not a moved base. Take the first rule
that fits.

- A failed check that names a file of the task. Return the work, with the
  check's output as the return report.
- A failed check that names no file of the task. Send it to the
  requester. Land nothing.
- A fast-forward that an uncommitted or untracked file of `<repo>` blocks. The
  base did not move. Send the blocking paths to the requester once. Land
  nothing more, and change no file there. After an update says that the paths
  are clear, run the fast-forward again. Then go on with step 7.
- Else the base moved: a non-fast-forward rejection, an extra file in
  `git diff --stat`, or a failed fast-forward. Start again from step 1.

## Never

Never force-push any branch or remote, including with `--force-with-lease`.
Never push the task branch by its name. Never run `git reset --hard` in a
merge. Never change a file of the task,
except to resolve a conflict in step 2. Never commit anything but the merge
of step 2 and the squash. Never run a check that the push hook runs, except
the checks that `conflict-resolution` runs in step 2.

## Do not tell yourself

- "The push is enough." -> The base must hold the result.
- "The base name is a safe squash point." -> `<base>` and `<upstream>` move.
  Squash onto the merge base.
- "The shell returned, so the push failed." -> The hook still runs. Wait for
  it; a second push fights the first.
- "The check failed, so I fix it here." -> The previous stage owns the fix.
  Return the work.
- "The squash commit failed, so I clear the tree." -> The work sits in the
  index. Restore the noted revision. Never run `git reset --hard`.
- "I run the suite first, to be safe." -> The hook runs it once. A second run
  doubles the machine time.
