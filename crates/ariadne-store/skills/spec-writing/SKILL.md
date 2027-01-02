---
name: spec-writing
description: Questions the user, then writes the spec that later tasks build against. Use when a task needs a spec before its code exists.
---

# Spec writing

Write what the system will do, so that a reader can test every claim.

The stages of the task are settled: do not ask for them.

## When not to use

Use `coding` when the code exists or lands in the same task: it changes the
spec in its commit. Use `documentation` when the page teaches a reader
software that exists. Use `research` when the task asks which option to pick.

## Steps

1. Read the task and the code it touches. List what you do not know.

   Done when each unknown is written as a question.
2. Read the repository's spec rules and the specs already there. Write with
   the specification tool of the repository. The skill of that tool gives the
   format and the commands. Where it differs from this skill, it wins.

   Done when you can name the format.
3. Ask the user every open point, one question at a time. Ask only where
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
   about the tasks, the models, the tracer size or the dependencies. A later
   stage decides them. Ask no approval question.

   An answer can open a new point. Ask that point too. Start step 4 only when
   no point is open.

   Done when no point is open.
4. Write the scope. Name what is in it. Name what is out of it, and say where
   that belongs instead.

   Done when the scope names its boundaries.
5. Write the behavior as requirements. State one claim per sentence. Give each
   requirement a case that a test can check.

   Done when every requirement has such a case.
6. Write the work list. Put its items in the order of their dependencies. Make
   each item small enough for one session. Name the test or the command that
   proves it. Leave each item open. The coding task writes its test.

   Done when each requirement is built by one item or more, and each item
   names its proof.
7. Validate the spec with its tool. Correct each refusal.

   Done when the tool accepts the spec.
8. Commit the spec once, under the repository's commit rules. Ask nobody to
   agree to it first.

   Done when the branch holds the spec in one commit.
9. Send the report.

   Done when the report has been submitted.

## Rules

- State each claim once. A claim in two places goes stale in one of them.
- Give every number a reason. An unexplained limit is one nobody can change
  safely.
- Cut a claim no test can check. It is an opinion.
- A turn can start while a question is open. Handle its cause. Then ask the
  same question again.

### A return

When the spec comes back to you:

- Keep the agreed text and each edit of the user.
- Repair only what the return names and what an edit broke.
- Where the return opens a point that the user must decide, follow step 3.
- Add one commit.
- List each change with its reason in the report.

### The last landing

You can also hold the stage that lands the whole task. Follow `merge` or
`pr-babysit` there, the one that you hold. Change no requirement at that stage.

## Never

Never write the code or the test an item names. Never write the spec while a
point is open.

## Do not tell yourself

- "The task is clear enough." -> Ask; a wrong spec costs every later task.
- "Two short questions fit in one call." -> Ask one; the user answers each
  one with its full context.
- "The user agrees with this spec." -> The user approves it after the review.
- "I must ask if the spec is good." -> Commit it and pass the work; the user
  answers after the review.
- "The code explains this part." -> The spec is the claim; the code is one
  answer to it. Write the claim.
- "Everyone knows what this means." -> A reader who has to guess will guess
  differently. Say it.
- "I will name the proof later." -> A claim without its proof is the one that
  ships untested.
