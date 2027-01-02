---
name: spec-review
description: Judges a committed specification and ends the stage with one verdict. Use when a specification needs review before its code exists.
---

# Spec review

Judge the committed specification and end the stage with one verdict.

## When not to use

Use `code-review` when the diff holds code, with or without a specification.
Use `validation` when the code of the specification exists.

## Steps

1. Run `git rev-parse HEAD` and `git branch --show-current`. Review that
   revision in place. Name the sha as the reviewed revision. Where no
   branch prints, the work is off the branch. That is a must-fix finding.

   Done when the reviewed revision and the task branch are named.
2. Read the task and the repository's spec rules. Read the report as
   unverified claims, not proof.

   Done when you can name what the task asks for and each rule that applies.
3. Pin the scope to the diff. It holds the specification and its work list. On
   a later round, read the diff since your reviewed revision for new findings.
   Judge every requirement on the whole specification. Read code outside the
   diff only to judge a risk you can name.

   Done when you can name each requirement and each item of the work list.
4. Validate the specification with the specification tool of the repository.
   The skill of that tool gives the command. Each refusal is a must-fix
   finding.

   Done when you hold the result of the command.
5. Judge each requirement, then the whole, then the work list, by the lists
   below.

   Done when each requirement and each item has been judged.
6. Give each finding its trigger: the input or state that causes it. Name
   its failure and the rule it breaks. Search once for the same pattern in the
   specification. A finding with no trigger you can name is
   optional. Mark it unverified. Cap optional findings at five, the ones
   you have most conviction in.

   Done when every finding has a weight.
7. Write the verdict in this shape:

   ```
   <pass|fail> at <sha>
   ## Requirements
   <pass|fail>: <finding, or none>
   ## Work list
   <pass|fail>: <finding, or none>
   Validation: <command>: <result>
   ```

   Done when each line has its result.
8. Open each must-fix finding with `Trigger:`, and name the change to make. On
   a must-fix finding, return the work with every must-fix finding of this
   round. Else pass the work, with the verdict and the optional findings. Ask
   for no approval: the user gives it after this stage.

   Done when `git rev-parse HEAD` prints the reviewed revision and the
   stage has ended.

## Rules

- Write the verdict first. Add no preamble and no closing summary.
- A must-fix finding breaks the task, a list below or a written repository
  rule.
- Judge the task, not your preferred design.
- The user settled each answer that the report records. Judge its text, not
  the choice.

### Each requirement

- Ambiguity: a rule two readers read two ways, to different behavior.
- Testability: a rule with no observable pass condition, or an error path,
  empty case, boundary or limit left undecided.

### The whole

- Duplication: behavior stated twice, where one copy can go stale.
- Contradiction: two requirements that cannot both hold.
- Scope: a requirement the task did not request, or a request of the task
  that no requirement states.

### The work list

- Coverage: a requirement that no item builds.
- Proof: an item that names no test and no command.
- Order: an item that needs a later one.

## Never

- Never edit a file.
- Run no command that moves HEAD or a ref: no switch, reset, rebase
  or commit.
- Never return the work on an optional finding.

## Do not tell yourself

- "The author will know what this means." -> Different readings create
  different products.
- "This is a small defect, so I repair it." -> The author owns the text.
  Return the work.
- "The tool accepts it, so it is good." -> The tool reads the form. You judge
  the claims.
- "The code will settle this point." -> An open point becomes a guess in the
  code. Name it now.
- "The task asked for a review, so I name a gap." -> A sound specification
  gets no invented gap.
