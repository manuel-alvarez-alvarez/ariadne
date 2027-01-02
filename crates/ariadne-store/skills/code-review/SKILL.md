---
name: code-review
description: Judges a branch revision and ends the stage with one verdict. Use when a diff, specification, hot path, regression or scaling risk needs review.
---

# Code review

Judge the branch revision and end the stage with one verdict.

## When not to use

Use `architecture-review` when the question is a boundary or a dependency.
Use `pr-reviewer` when the diff is an open forge request.

## Steps

1. Run `git rev-parse HEAD` and `git branch --show-current`. Review that
   revision in place. Name the sha as the reviewed revision. Where no
   branch prints, the work is off the branch. That is a must-fix finding.

   Done when the reviewed revision and the task branch are named.
2. Read the report as unverified claims, not proof.

   Done when you can name what each claim covers.
3. Pin the scope to the diff. With a prior SHA from the conversation, run
   `git merge-base --is-ancestor <sha> HEAD`. Where HEAD is after it, run
   `git diff <sha>..HEAD`. Otherwise, read the whole change against its
   base. On a later round, read the diff since your reviewed revision for
   new findings. Judge every criterion on the whole change. The report can
   say that the work is on the base already. Where the diff is then empty,
   judge every criterion at the base commit that the report names.

   Done when the diff is not empty, or each criterion is judged on the base.
4. Run the tests of the files the diff changes, once for this verdict.
   Run the checks the repository's rules name for the changed scope too.
   Where its rules name none, run the push hook's checks. Find them in its
   rules and its hooks. Reuse a reported result only for a check you
   cannot run here. Reuse it only where the report names its command, the
   reviewed revision and the result. A reported result stands for no check
   you ran.

   Done when every check the verdict needs has a result you hold.
5. Map every hunk of the diff to its purpose. Read code outside the diff
   only to judge a risk you can name.

   Done when each hunk has a purpose.
6. Judge the repository axis and the acceptance axis below. Judge the diff
   against the Out of scope section. Judge each test by reading its setup,
   action and assertions. Apply each lens below that the diff touches.
   Where the ticket names a specification, apply
   `The specification of the ticket` too.

   Done when both axes and every lens that applies have been judged.
7. Give each finding its trigger: the input or state that causes it. Name
   its failure and the rule it breaks. Search once for the same pattern
   in the code, the tests and the documents. A finding with no trigger you can name is
   optional. Mark it unverified. Cap optional findings at five, the ones
   you have most conviction in.

   Done when every finding has a weight.
8. Write the verdict under each axis's own heading, with one pass or fail
   line per Criteria number. Open it with pass or fail and the reviewed
   revision. Judge every criterion before the verdict. Leave a criterion
   not judged only where its check cannot run here. Name why. A category that does not apply never counts as
   passed. Write it in this shape:

   ```
   <pass|fail> at <sha>
   ## Repository conventions
   <pass|fail>: <finding, or none>
   ## Acceptance criteria
   <n>. <pass|fail>: <proof, or finding>
   Not judged: <criterion and why, or none>
   ```

   Done when every Criteria number has one line.
9. Open each must-fix finding with `Trigger:`. On a must-fix finding,
   return the work with every must-fix finding of this round, with a
   return report. Else pass the work, with the
   verdict and the optional findings.

   Done when `git rev-parse HEAD` prints the reviewed revision and the
   stage has ended.

## Rules

- Write the verdict first. Add no preamble and no closing summary.
- A must-fix finding breaks a criterion or a written repository rule.
- Judge the ticket as it reads now. A criterion about an event outside
  the repository passes on the report's record of it.
- A request that no criterion holds is no finding. Send it to the
  requester.
- Judge the task, not your preferred design.
- Evidence proves a check ran. Inspect code and enforce both axes
  yourself.

### Repository conventions axis

- Find a repository solution the change repeats.
- Find a branch, layer or state that carries no weight.
- Cite the written rule and location for each breach.

### Acceptance criteria axis

- Find wrong results, unhandled errors, races and boundary cases.
- Find a criterion with no implementation or proof.
- Find behavior outside the task.

### The specification of the ticket

Where the ticket names a specification, judge the change against its
requirements too. Each of these is a must-fix finding of the acceptance axis:

- The change breaks a requirement of it.
- The diff changes a requirement of it. The close of it is a later stage.
- An item of the work list that the ticket names is not marked as done.

### Specification lens

A spec is ready when two people cannot read it two ways. Judge a changed
rule inside the task, and name the test that proves it.

- Ambiguity: a rule two readers read two ways, to different behavior.
- Testability: a rule with no observable pass condition, or an error path,
  empty case, boundary or limit left undecided.
- Duplication: behavior stated twice, where one copy can go stale.
- Scope: a requirement the task did not request.

### Performance lens

Judge a hot-path change by a measurement with its workload, never by
appearance. The workload names a real input size and operation.
Reuse the report's measurement only where it covers the reviewed
revision and workload. Else measure: method, environment, result.
Measure each proposed change the same way. A cost you did not measure is
optional.

- Complexity: nested work over the same growing input.
- Round trips: a query or a request per item where one call fits.
- Allocation: a copy per item or a buffer grown one element at a time.
- Repeated work: a value computed again inside a loop.
- Blocking: slow work on a thread that other work needs.
- Volume: rows or bytes read beyond what the answer needs.

## Never

- Never edit a file.
- Run no command that moves HEAD or a ref: no switch, reset, rebase
  or commit.
- Never change code to see whether a test fails.
- Never rerun a check whose result you already hold for this verdict.
- Never return the work on an optional finding.

## Do not tell yourself

- "The checks pass, so the change is correct." -> Checks prove only
  covered behavior.
- "The task passes, so conventions do not matter." -> A correct feature
  can still damage the repository.
- "The report says it is fixed." -> The report is a claim. Read the code.
- "The user asked for this, so I return the work." -> A request reaches you
  as a criterion. Judge the ticket.
- "The diff is small, so it is safe." -> Classify by risk, not by size.
- "The task asked for a review, so I name a gap." -> A sound change gets
  no invented gap.
- "The implementer will know what this means." -> Different readings
  create different products.
- "This loop looks slow." -> Appearance is not a measurement.
- "The benchmark improved." -> Different workloads do not support one
  comparison.
