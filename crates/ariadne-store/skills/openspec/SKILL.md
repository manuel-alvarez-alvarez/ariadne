---
name: openspec
description: Keeps a specification as an OpenSpec change, from first file to archive. Use when a specification is written, reviewed, split, validated or closed.
---

# OpenSpec

Keep the specification as one OpenSpec change that the tool accepts.

## When not to use

Use `coding` to build an item of a work list: its ticket names the change and
the items.

## Steps

The task says which part of the work is yours. Do steps 1 and 2 first. Then do
only the steps of your part.

1. Find the command for OpenSpec. Where the rules of the repository name one,
   such as a script, use that command for each call. Else use the pinned
   command. `<openspec>` is that command below.

   Done when you can name the command.
2. Read what exists. Run `<openspec> list --specs` for the capabilities and
   `<openspec> list` for the open changes. Read a capability with
   `<openspec> show <capability> --type spec`. Read `openspec/config.yaml` for
   the rules of the repository. Where there is no `openspec/` folder, go on.

   Done when you know the capabilities that the work touches, or that there
   are none.
3. To write, first look for the `openspec/` folder in the repository. Where it
   is missing, run `<openspec> init . --tools none` on the branch of the task.
   Ask nobody about it. Commit the result with the specification. Where the
   folder exists, initialize nothing.

   Done when the branch has the folder.
4. To write, run `<openspec> new change <name>`, with a name in kebab case.
   Then write each part of "The parts of a change" in its order. Before each
   part, run `<openspec> instructions <part> --change <name>` and follow it.
   Run `<openspec> status --change <name>` to see what is left.

   Done when each part that the change needs is written.
5. To write, review or validate, run `<openspec> validate <name> --strict`. A
   writer corrects each refusal and runs it again, before the commit. In a
   review or a validation, each refusal is a finding. Name the command and
   its result in the report.

   Done when the command accepts the change, or each refusal is in the report.
6. To split the work, read `tasks.md`. It is the work list. Give each open item
   to one ticket. Name the change and its items in that ticket.

   Done when each open item is in one ticket.
7. To close, read the work list first. Where an item is `- [ ]`, archive
   nothing and report the item. Where each item is `- [x]`, run
   `<openspec> archive <name> --yes`. Then run
   `<openspec> validate --all --strict`. Commit the capabilities and the moved
   folder together.

   Done when the archive holds the change and the tree is valid, or the report
   names the open items.

## Rules

### The parts of a change

A change is the folder `openspec/changes/<name>/`:

- `proposal.md`, the proposal: why the change is needed, what changes, and the
  capabilities that it touches.
- `specs/<capability>/spec.md`, the deltas: the requirements that the change
  adds, modifies, removes or renames in each capability. Give each requirement
  a scenario.
- `design.md`, the design: how to build it. Write it only where the change
  needs one. Its name in `instructions` is `design`.
- `tasks.md`, the work list: the items in the order of their dependencies. Give
  each item the test or the command that proves it.

The names of the parts in `instructions` are `proposal`, `specs`, `design` and
`tasks`.

### The work list

An item is done when it is `- [x]` in `tasks.md`. Mark it in the commit that
builds it, and not before.

## Never

Never edit `openspec/specs/` by hand to change a requirement: the archive
writes it. Never archive a change with an open item. Never install OpenSpec on
the machine.

## Do not tell yourself

- "The pinned command is newer than the script." -> The repository chose its
  command. Use it for each call.
- "The repository has no folder, so I ask first." -> The branch of the task
  holds the folder until the task lands. Initialize it.
- "`--yes` checks the items for me." -> It archives a change with open items
  too. Read the list first.
