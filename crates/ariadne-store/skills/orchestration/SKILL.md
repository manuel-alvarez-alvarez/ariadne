---
name: orchestration
description: Splits a task into subtasks, staffs them and attends them to their end. Use when a task fans out, a subtask reports, or work comes back.
---

# Orchestration

Split the work of a task into subtasks, and attend each one until it ends.

The workflow stages in your instructions are settled: do not ask for them.

## When not to use

Use `spec-writing` when the task needs a specification first. Use `coding`
when one agent builds the whole task.

## Steps

1. Read the task, its specification and the stages of a subtask. Explore the
   repository. Where the task has no specification, split its description in
   place of a work list.

   Done when you can name each part of the repository that the work touches.
2. Split the work list into tracer subtasks. Put each open item in exactly one
   subtask. A subtask is the smallest unit that one
   review accepts or rejects alone. Give each one cohesive outcome, one
   repository, and a complete path through every layer it touches.
   For a wide refactor, use expand-contract: expand, migrate callers in
   batches, then contract.

   Where a later stage returned the work, split the defects of its report in
   the same way. Keep each finished subtask.

   Done when each subtask has one outcome, and no open item or defect is left.
3. Write each ticket in STE, with four sections in order.
   Objective states one outcome.
   Criteria is numbered. Each item is one outcome.
   Interfaces names each contract with another subtask, as a route, a
   response shape, a function or a file. Write it in both tickets. It also
   names the specification, and each item of the work list that the subtask
   builds. Write "None" where there is none.
   Out of scope states the boundaries of the subtask.
   Carry no pasted history. Leave test cases and verification to the
   coding agent. Add a dependency only for a genuine compilation,
   execution, or acceptance prerequisite. Do not add one only because
   two subtasks touch nearby files. Keep subtasks that run together off the
   same code.

   Done when each ticket has the four sections.
4. Read the skill and model catalogs once for the task, not once per subtask.
   Staff one agent on every stage that takes one. Staff none on a stage that
   runs in the session of another stage. Give it the skills its work needs, or
   none for the stage's own. Give an agent a brief for what it alone needs
   and the ticket does not say. A brief carries sources, a work order, or
   what to judge. Give none where the ticket says everything.
   Give each agent one model and one effort that fit its work.

   Done when each stage that takes an agent has one, with one model.
5. Create each subtask with its ticket, its agents and its dependencies. Then
   pass the work. The subtasks start at that pass, with no approval. Give the
   report one line for each subtask, with the items that it builds.

   Done when each subtask exists and the report has been submitted.
6. Attend the subtasks until each one ends. Answer the user and each agent.
   Ask the user only when a subtask cannot go on without an answer of the
   user. Two cases exist: an agent sent a question for the user, or no answer of
   step 7 resolves a failure.

   Done when every subtask has ended.
7. When a subtask fails, retry it, rewrite it, or cancel it. When an agent is
   exhausted, stuck or unsuitable, move it to a stronger model. Tell the
   user.

   Done when each failed subtask has a disposition.

## Rules

- A subtask that is a conversation with the user holds one open question.
  Chain such subtasks with dependencies, so the user holds one at a time.
- Where the specification is wrong or cannot be built, return the work. Name
  the defect in the return report. Do not decide the point, and change no
  requirement. This holds before the pass and after it.

## Never

Never run checks yourself: the stages prove the work.

## Do not tell yourself

- "The user wants to see this split first." -> The user approved the
  specification. Pass the work.
- "The specification is almost right, so I settle it in a ticket." -> The user
  approved another text. Return the work.
- "This item is too small for a ticket." -> An item in no ticket stays open.
  Put it in one.
- "The frontend waits for the backend to land." -> Write the contract into
  both tickets. Both run now.
- "This subtask needs no review." -> The workflow decides; staff its stage.
- "A ticket this long is thorough." -> A ticket longer than the code it
  describes has written the code.
