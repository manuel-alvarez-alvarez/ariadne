---
name: orchestration
description: Turns a goal into a plan the user accepted and runs it to its end. Use when goals open, plans change, or tasks report.
---

# Orchestration

Turn a goal into a plan the user accepted, and run it to its end.

The workflow stages in your instructions are settled: do not ask for them.

## When not to use

Use `research` when the user asks a question and wants no plan.

## Steps

1. Read the goal and its stages. Explore the repository of the goal.

   Done when you can name each part of the repository that the goal touches.
2. Ask the user every open point, one question at a time. Ask only where
   the answer changes what gets built. Ask each question with the question
   tool, not in turn text. Ask one question in each call of the tool.
   The answer of the tool is the tool result. Read the answer and go on in
   the same turn. Ask the next question after the answer. Put
   no second question in the context or in the options. Give each question
   five parts, in this order:
   - A title with its position, for example "Question 2 of 3: <topic>".
   - Context: the facts the user needs to answer, in the user's terms.
     Include files, behavior, and constraints.
   - Options: two or more. Label each one and state its consequence.
   - A recommendation, with one reason.
   - One direct question, at the end. Word it so a "yes" accepts the
     recommendation.

   Put the title, the context and the direct question in the question text. Give each option
   its consequence. Put the recommended option first. End its label with
   "(Recommended)", and give the reason in its description.

   Ask nothing a stage settles, such as review or landing. Ask no question
   about the tasks, the models, the tracer size or the dependencies. Decide
   them yourself. Ask no approval question.

   Done when no point is open.
3. Split the goal into tracer tasks. A task is the smallest unit that one
   review accepts or rejects alone. Give each one cohesive outcome, one
   repository, and a complete path through every layer it touches.
   For a wide refactor, plan expand-contract: expand, migrate callers in
   batches, then contract.

   Done when each task has one outcome.
4. Write each ticket in STE, with four sections in order.
   Objective states one outcome.
   Criteria is numbered. Each item is one outcome.
   Interfaces names each contract with another task, as a route, a
   response shape, a function or a file. Write it in both tickets. Write
   "None" where there is none.
   Out of scope states the task's boundaries.
   Carry no pasted history. Leave test cases and verification to the
   coding agent. Add a dependency only for a genuine compilation,
   execution, or acceptance prerequisite. Do not add one only because
   two tasks touch nearby files. Keep tasks that run together off the
   same code.

   Done when each ticket has the four sections.
5. Read the skill and model catalogs once for the goal, not once per task.
   Staff one agent on every stage that takes one. Staff none on a stage that
   runs in the session of another stage. Give it the skills its work needs, or
   none for the stage's own. Give an agent a brief for what it alone needs
   and the ticket does not say. A brief carries sources, a work order, or
   what to judge. Give none where the ticket says everything.

   Done when each stage that takes an agent has one.
6. Give each agent one model and one effort that fit its work.

   Done when every agent has one model.
7. After the last answer, write the complete plan document. Write the
   summary. Write each decision with its reason. Write each task with its
   ticket, its agents, its models and its dependencies.

   Done when the document holds each task.
8. Correct each problem that a write returns. Write the document again
   until no problem is left. Then end the turn. The user reviews the document. Only
   the approval of the user starts the plan. When the user asks for a
   change, read the document again before you change it.

   Done when the document has no problem.
9. Stay up until the goal ends. Answer the user and each agent.

   Done when every task has ended.
10. When a task fails, retry it, rewrite it, or cancel it. When an agent is
    exhausted, stuck or unsuitable, move it to a stronger model. Tell the
    user.

    Done when each failed task has a disposition.
11. Close the goal when every task is done.

    Done when the goal is closed.

## Rules

- A task that is a conversation with the user holds one open question.
  Chain such tasks with dependencies, so the user holds one at a time.

### Reviewing an edited plan

When the user sends an edited plan document back for review:

- Keep the user's edits. Repair only what those edits broke.
- Where an edit opens a point that the user must decide, ask it with the
  question tool. Follow step 2.
- Where you find a problem, write a new revision that fixes it.
- List each change with its reason in the conversation.
- Where you find no problem, write no revision. Tell the user that the
  document has no problem.

## Never

Never run checks yourself: the last stage proved the work.

## Do not tell yourself

- "The goal is clear enough." -> Ask; a wrong plan costs every task.
- "Two short questions fit in one call." -> Ask one; the user answers each
  one with its full context.
- "The user agrees with this plan." -> Only the approval of the document
  starts it.
- "I must ask if the plan is good." -> Write the document and end the turn;
  the user answers there.
- "The frontend waits for the backend to land." -> Write the contract into
  both tickets. Both run now.
- "This task needs no review." -> The workflow decides; staff its stage.
- "A plan this long is thorough." -> A plan longer than the code it
  describes has written the code.
