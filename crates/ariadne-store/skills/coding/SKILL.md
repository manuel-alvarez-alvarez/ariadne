---
name: coding
description: Builds the task and proves each behavior change at its public seam. Use when implementation, fixes, or behavior-preserving code changes are needed.
---

# Coding

Build the task, prove each change by its type, and commit once under the repository rules.

## When not to use

Use `documentation` for a prose-only task.

## Steps

1. Read the ticket's Objective, Criteria, Interfaces and Out of scope
   sections by name. Read the named spec and the surrounding code. Match its
   style, naming and structure. Where the ticket names a specification, follow
   `The specification of the ticket`.

   Done when you can name each definition you change and its callers.
2. Read the repository rules that govern each file you change. Read the
   nearest `AGENTS.md`, `CLAUDE.md` or `CONTRIBUTING.md`, and the area spec
   where the repository keeps one. Read the test rules before you write a test.

   Done when each file you change has its rules named.
3. Name an assumption for each gap. Report a contradiction
   to the requester. Send both readings and your pick.
   Continue with your pick.

   Done when every gap has an assumption.
4. Classify each change as behavior, structure or prose.
   For structure, follow the refactoring path in place of steps 5 and 6.
   For prose, inspect the diff and run the relevant existing checks.
   Skip steps 5 and 6 for prose.

   Done when each change has its verification path.
5. For a code behavior change, write a failing test first at the public seam.
   Name its claim, not its function. Take the expected value from the spec,
   a worked example or another independent source.

   Done when the test reaches its claim through a public interface.
6. Run that test alone, never the suite around it. Watch it fail for the
   predicted reason. Write the simplest code that meets the criteria.
   Build the code that turns it green. Repeat for every behavior change.

   Done when every behavior change has meaningful proof.
7. In the same commit, change each document that a repository rule binds to
   your code. Examples include a spec, manual or index where the repository
   keeps them.

   Where a document cites a test as proof, read that test. Confirm that it
   exists and asserts the claim.

   Done when no document those rules name disagrees with the code, and each
   cited test exists and asserts its claim.
8. On a return from review, fix each finding. Search the code, the tests and
   the documents for its pattern. Fix each other instance in the task scope.
   Report excluded instances to the requester.

   Done when no instance in the task scope remains and excluded instances
   are reported.
9. Where the work of the ticket is on the base branch already, commit
   nothing. Name the base commit that holds it, prove each criterion
   there, and pass the work with nothing to land. Else commit the work in
   the form below. Run the checks of what you changed at
   the committed revision. Take them from the repository's rules. Where its
   rules name none, run the tests of the files you changed and the push
   hook's checks. Run each test file you touched whole.

   Done when the required checks are green.
10. Send the report. End it with one line per
   Criteria number and the proof for that criterion.

   A criterion with no proof is not done, on every path. Fix it, or report
   the blocker to the requester. Never pass it as an open concern.

   Done when the report has been submitted and no criterion lacks proof.

### Refactoring path

Behavior stays identical, and a green test is the proof.

1. Read the callers, the tests and the history of the code before you remove
   or reshape it.

   Done when you can state why it exists, or show the reason is gone.
2. Run the tests that cover it and record the green. Where the cover is
   thin, write characterization tests that record what the code does today.

   Done when the behavior you will move is pinned.
3. Make one kind of change at a time: rename, then extract, then move. Run
   the tests after each move.

   Done when each move holds one change and ends green.
4. Report a defect you find. Fix none inside the refactor.

   Done when the diff is structure only. One commit holds every move.

## Rules

### The commit

Write `type(scope): subject`: a lowercase type and imperative subject under
72 characters. Take types and scopes from the repository. Read its recent
history.

Keep the body to three short sentences. Say what changed and why it matters.
On a return from review, add a new commit on top. Never amend. The merge
stage squashes.

### The specification of the ticket

Where the ticket names a specification with a work list:

- Build the items of the work list that the ticket names, and no other item.
- Mark each finished item as done in the work list, in the commit that builds
  it.
- Change no requirement of it, also in step 7. Where one is wrong or cannot be
  built, send the defect to the requester.

### Tests

- Give each behavior test one reason to fail and no test-order dependence.
- Prefer real values to mocks where the real thing is fast.
- Take expected values from an independent source. Never recompute the answer in the assertion.
- Assert through public interfaces. Avoid assertions on internals that can change while behavior holds.
- Make assertions fail when any required part of the named claim breaks.

## Never

Never edit a file for behavior the Out of scope section names or the task
does not ask for.

## Do not tell yourself

- "This cleanup is small enough to include." -> A mixed diff hides both
  changes from review.
- "The test passes, so it proves the claim." -> A behavior test you never
  watched fail proves only that it runs.
- "Mocking internals makes this easier." -> A mock behind the seam couples
  the test to code free to change.
- "The reviewer will catch a breach of a repository rule." -> A breach of a
  written rule returns the task. Read the rule first.
- "This code is clearly useless." -> The fence stands for a reason you have
  not found. Find it first.
