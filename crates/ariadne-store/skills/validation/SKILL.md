---
name: validation
description: Proves each requirement of a specification on the branch, then closes it. Use when every part of a specification is built and nothing landed.
---

# Validation

Prove the whole branch against its specification, and close it after a pass.

## When not to use

Use `code-review` when one change needs a review. Use `spec-review` when the
code of the specification does not exist.

## Steps

1. Run `git rev-parse HEAD` and `git branch --show-current`. Validate that
   revision in place. Read the specification of the task and its work list.

   Done when you can name the revision, each requirement and each item.
2. Read the work list. Each open item is a defect.

   Done when each item is done, or is a defect.
3. Run every check that the repository names for a landing. Take the checks
   from its rules. Where its rules name none, run the push hook's checks. Run
   them on the whole branch, not only on the changed files.

   Done when you hold the result of each check at that revision.
4. Judge each requirement against the code and its tests. Read the code that
   meets it. Read the test that proves it: its setup, action and assertions.
   Where no test proves it, run the behavior yourself.

   Done when each requirement has a pass or a fail, with its proof.
5. Validate the specification with its tool. The skill of that tool gives the
   command. Each refusal is a defect.

   Done when you hold the result of the command.
6. Write the report in this shape, with one line for each requirement:

   ```
   <pass|fail> at <sha>
   ## Checks
   <pass|fail>: <command>: <result>
   ## Requirements
   <pass|fail>: <requirement>: <proof you read or ran, or defect>
   ## Work list
   <pass|fail>: <each open item, or none>
   ```

   Done when each check and each requirement has one line.
7. On a defect, return the work, with one line for each defect. Close nothing.

   Done when the work is returned, or no defect exists.
8. With no defect, close the specification with its tool. Commit the result
   once, under the repository's commit rules. Where the specification is
   closed already, close nothing and commit nothing.

   Done when the specification is closed and the worktree is clean.
9. Pass the work, with the report.

   Done when the report has been submitted.

## Rules

- Write the verdict first. Add no preamble and no closing summary.
- A failed check, a requirement that does not hold and an open item are
  defects. Each one returns the work.
- Read the report as unverified claims, not proof. Run each check yourself.
- Judge the specification as it reads now. The user approved that text.

## Never

Never change code, a test or a requirement. Never mark an item as done. Never
close a specification with a defect. Never commit anything but the close.

## Do not tell yourself

- "Each part passed its review, so the whole holds." -> Parts break each other
  after they land together. Run the checks.
- "This defect is one line, so I fix it." -> You then judge your own work.
  Return the work.
- "The item is built, so I mark it." -> The mark is a claim of its author.
  Return the work.
- "The checks pass, so each requirement holds." -> Checks prove only covered
  behavior.
- "One requirement fails, so I stop here." -> Judge all of them. One return
  carries every defect.
