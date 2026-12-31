---
id: plan-documents
status: current
updated: 2026-12-31
areas: [core, store, api, daemon, ui]
commits: []
tests:
  - crates/ariadne-core/src/plan_document.rs
  - crates/ariadne-daemon/tests/it/plan_documents.rs
  - ui/src/features/plan-document/plan-document-tab.test.tsx
  - ui/src/features/plan-document/drafts.test.ts
  - ui/src/features/plan-document/plan-document-tab.browser.test.tsx
  - ui/src/features/sessions/session-detail-view.test.tsx
  - ui/src/events/dispatch.test.ts
---

# Plan documents

A goal in planning holds one plan document. It is one Markdown text with the
decisions of the plan and one section for each task. The user and the
orchestrator edit the same document, and the daemon checks each save.

The plan document is not the plan of an agent. That plan is the checklist that
an agent keeps for its own work (040).

## Scope

In: the format, the revisions, the check of a save, the two routes, the event,
and the Plan tab of the orchestrator's session.

Out: the approval of a plan, and the task rows that come from it. The tools, the
prompts and the skill of the orchestrator. A difference view. `create_task`,
`finalize_plan` and the task form keep their own rules (003, 013).

## Behavior

### The format

```
# Plan: <goal title>

## Summary
## Decisions

## Task <key>: <title>
Repository: <name>
Host: <name>
Depends on: <key>, <key>

### Objective
### Criteria
### Interfaces
### Out of scope
### Agents
#### <column>
Model: <agent>:<model>
Effort: <effort>
Skills: <skill>, <skill>
Brief: <text>
```

1. The document has one title, `# Plan: <goal title>`. The title comes before each section.
2. The sections `## Summary` and `## Decisions` follow, in this order and each one
   time. Both headings are required. Their text can be empty.
3. Each task is one section, `## Task <key>: <title>`, after the two sections.
   The document has one task or more.
4. A task key is lowercase letters, digits and single hyphens, with 32 characters at
   most. Each key is unique in the document.
5. The fields of a task stand between its heading and its Objective section:
   `Repository:`, `Host:` and `Depends on:`. Each one is optional, and their order
   is free.
6. `Depends on:` is a list of the keys of other tasks. A task does not depend on
   itself, and the dependencies make no cycle.
7. A task has the sections Objective, Criteria, Interfaces, Out of scope and
   Agents, in this order and each one time. All five headings are required. Only
   Objective and Criteria must have text.
8. Each agent is one entry under Agents, `#### <column>`. The column is the id of a
   workflow column (030). A task names each column one time.
9. The fields of an agent are `Model:`, `Effort:`, `Skills:` and `Brief:`. Only
   `Model:` is required. An agent that names no skills takes those of its column.
10. `Brief:` is the last field. Its text is the rest of that line and each line up to
    the next heading, so a brief can have many lines.
11. A field stands on one line, except the brief. A field that is present has a
    value and is there one time. A list has commas between its names, and each
    name one time.
12. A heading starts with one to four `#` characters and a space, after three
    spaces at most. A line in a fenced code block is never a heading.
13. These headings are text, not structure: a `###` or a `####` in Summary and
    Decisions, a `####` in a task section other than Agents, and each heading of level
    five and six.
    Each other heading that this format does not name is a problem.
14. A code block has an end. Text that is in no section is a problem.
15. The document can express each field that `create_task` accepts. The ticket
    sections are the description of the task.

### The revisions

16. Each save is a revision. A goal counts its revisions from 1. A revision has its
    author, `user` or `orchestrator`, its text and its problems. No revision changes later.
17. Each revision stays readable, also after the goal leaves planning. It goes away
    with its goal.
18. A save names its base revision: the one that the edit started from, 0 for the
    first save. The daemon refuses a save whose base is not the last revision with
    409. Of two saves on one base, one is stored.
19. Only the user and the orchestrator of the goal can save. Each other session gets 403.
20. A save is refused with 409 when the goal is not in planning.
21. The daemon stores each line break of a text as one newline character.

### The check

22. The daemon checks each save and gives each problem its one-based line and a
    message, in the order of the lines. One problem does not hide the others,
    except where a later check needs the value that is wrong.
23. A document that has problems is stored. The problems stay with the revision:
    the daemon does not check an old revision again.
24. The check asks what a task creation asks (003, 011, 017, 030, 037), as the
    author of the save. What `POST /v1/goals/{goal_id}/tasks` refuses is a problem.
25. A problem stands on the line that causes it. A part that is missing stands on
    the heading of its task or agent, or on the title.
26. `Repository:` names a repository of the goal by its id, its path, the folder of
    its path, or its name on the forge, alone or as `owner/name`. A name that two
    of them have is a problem. A goal with one repository needs no name, and a goal
    with more does.
27. Each column that takes an agent has one. A column that runs in the session of
    another column takes none (030).
28. The skills of an agent are those that it would load: the named ones or those of
    its column, and those of each column that runs in its session. Each one is in the
    skill catalog, and a task agent can load it (017).
29. A task with `Host: local` is checked against this daemon. A hand-typed model
    that the catalog does not list is accepted, as in a task creation. The
    orchestrator cannot name a model that is off. The user can.
30. A task that names a far host is checked against that host. The host is ready, it
    takes far tasks, and it holds the repository. Its own catalogs have the skills,
    the models, turned on, and the efforts.
31. A task that names no host needs one host that can run all its models, also a held
    one (037). Where none can, each model that no host runs is a problem. Where each
    model alone has a host, the task is the problem.
32. The efforts of a task that names no host are checked where this daemon can run
    its models. Where only a far host can, that host checks them when it gets the task.

### The routes and the event

33. `GET /v1/goals/{id}/plan` gives the `PlanDocumentDto`: `goal_id`, `revision`,
    `author`, `text` and `problems`, each with `line` and `message`. `?revision=<n>`
    selects an older revision. A revision that does not exist is 404.
34. Before the first save the route gives revision 0, an empty text, no author and no problems.
35. `PUT /v1/goals/{id}/plan` takes `text` and `base_revision` and gives the same shape.
36. Each save publishes one `plan_document_updated` event with the whole
    `PlanDocumentDto`. It has the scope of the goal. A refused save publishes none.

### The Plan tab

37. The session view of a goal's orchestrator has a Plan tab (015 rule 25). No other
    session has it.
38. The tab shows the rendered document, the revision number, the author and the
    number of problems. It lists each problem with its line.
39. The tab offers Edit while the goal is in planning. Edit mode shows the text and
    marks each problem at its line. The mark moves with its line while the text changes.
40. Save writes a new revision on the one that the edit started from. The editor
    stays open on the new revision. A refused save shows the reason and keeps the draft.
41. The tab shows a save by a different author without a reload. A draft with no edit follows it too.
42. A draft with edits stays when the document changes elsewhere. The tab then offers
    "Load new version" and "Keep my draft". The second one puts the draft on the new
    revision, and the next save replaces that revision's text. Save is off until the user chooses.
43. A draft stays while the user looks at another tab or screen. It is lost when the
    app closes. When the goal leaves planning, the draft stays readable and cannot be saved.
44. The document and the editor scroll inside the pane, and a long line wraps.

## Acceptance criteria

- A whole document gives its tasks, their tickets, agents and dependencies (rules 1
  to 3, 5, 7 to 10, 12, 13, 15):
  `crates/ariadne-core/src/plan_document.rs::a_whole_document_parses_into_its_tasks_and_agents`.
- Each part that is required and absent is a problem (rules 1 to 3):
  `crates/ariadne-core/src/plan_document.rs::an_empty_document_names_each_part_it_lacks`.
- The sections have one order and no other name (rules 2, 7, 13):
  `crates/ariadne-core/src/plan_document.rs::a_missing_a_repeated_and_a_misplaced_section_are_problems`.
- A heading below the ones of the format is text (rule 13):
  `crates/ariadne-core/src/plan_document.rs::a_heading_below_the_ones_of_the_format_is_text`.
- Text in no section is a problem (rules 5, 8, 14):
  `crates/ariadne-core/src/plan_document.rs::text_outside_a_section_is_a_problem`.
- The title and a task heading have one form (rules 1, 3):
  `crates/ariadne-core/src/plan_document.rs::a_title_and_a_task_heading_have_their_form`.
- A task key is short, kebab-case and unique (rule 4):
  `crates/ariadne-core/src/plan_document.rs::a_task_key_is_short_kebab_case_and_unique`.
- A field has one value, and a list has each name one time (rules 9, 10, 11):
  `crates/ariadne-core/src/plan_document.rs::a_field_has_one_value_and_a_list_has_each_name_once`.
- An agent has a model, and a column has one agent (rules 8, 9):
  `crates/ariadne-core/src/plan_document.rs::an_agent_needs_a_model_and_a_column_has_one_agent`.
- A dependency names another task and makes no cycle (rule 6):
  `crates/ariadne-core/src/plan_document.rs::a_dependency_names_another_task_and_makes_no_cycle`.
- A code block has an end (rule 14):
  `crates/ariadne-core/src/plan_document.rs::a_code_block_with_no_end_is_a_problem_on_its_first_line`.
- One check finds every problem, in the order of the lines (rule 22):
  `crates/ariadne-core/src/plan_document.rs::every_problem_is_reported_in_the_order_of_its_line`,
  `crates/ariadne-daemon/tests/it/plan_documents.rs::one_save_finds_every_problem`.
- Each save is a revision with its author, and each one stays readable (rules 16, 17,
  33, 34, 35):
  `crates/ariadne-daemon/tests/it/plan_documents.rs::each_save_is_a_numbered_revision_with_its_author`.
- A stale base is refused, and one of two saves is stored (rule 18):
  `crates/ariadne-daemon/tests/it/plan_documents.rs::a_save_whose_base_is_not_the_last_revision_is_refused`.
- Only the user and the goal's orchestrator save (rule 19):
  `crates/ariadne-daemon/tests/it/plan_documents.rs::only_the_user_and_the_orchestrator_of_the_goal_save`.
- A goal that is not in planning takes no save and stays readable (rules 17, 20):
  `crates/ariadne-daemon/tests/it/plan_documents.rs::a_goal_that_is_not_in_planning_takes_no_save`.
- A line break is one newline (rule 21):
  `crates/ariadne-daemon/tests/it/plan_documents.rs::each_line_break_is_stored_as_one_newline`.
- The problems stay with their revision (rules 23, 25):
  `crates/ariadne-daemon/tests/it/plan_documents.rs::a_document_with_problems_is_stored_with_them`.
- What a task creation refuses is a problem in the same words, at its line (rules 24,
  25, 27, 28, 29, 31, 32):
  `crates/ariadne-daemon/tests/it/plan_documents.rs::what_a_task_creation_refuses_is_a_problem_at_its_line`.
- Each column has its agent (rule 27):
  `crates/ariadne-daemon/tests/it/plan_documents.rs::a_column_with_no_agent_is_a_problem_of_the_task`.
- A task names a repository of its goal (rule 26):
  `crates/ariadne-daemon/tests/it/plan_documents.rs::a_task_names_a_repository_of_the_goal`.
- A far host is asked for its own catalogs (rule 30):
  `crates/ariadne-daemon/tests/it/plan_documents.rs::a_task_on_a_far_host_is_checked_against_that_host`.
- A task with no host needs one host for all its models (rules 31, 32):
  `crates/ariadne-daemon/tests/it/plan_documents.rs::a_task_with_no_host_needs_one_host_for_all_its_models`.
- A save is one event with the document (rule 36):
  `crates/ariadne-daemon/tests/it/plan_documents.rs::a_save_is_one_event_that_carries_the_document`.
- Only the orchestrator's session has the tab (rule 37):
  `ui/src/features/sessions/session-detail-view.test.tsx::has a Plan tab for the orchestrator of a goal alone`.
- The tab shows the document and its facts (rule 38):
  `ui/src/features/plan-document/plan-document-tab.test.tsx::shows the rendered document with its revision, its author and its problems`,
  `ui/src/features/plan-document/plan-document-tab.test.tsx::lists each of two problems that say the same of one line`.
- The user starts the first revision (rules 34, 40):
  `ui/src/features/plan-document/plan-document-tab.test.tsx::says that there is no document yet, and starts one`.
- Edit mode marks each problem (rule 39):
  `ui/src/features/plan-document/plan-document-tab.test.tsx::marks each problem at its line in the text`,
  `ui/src/features/plan-document/drafts.test.ts::moves each problem to the line that its own line became`.
- Save writes a revision on its base (rule 40):
  `ui/src/features/plan-document/plan-document-tab.test.tsx::saves the text as a new revision on the one it started from`,
  `ui/src/features/plan-document/plan-document-tab.test.tsx::says why the daemon refused a save, and keeps the draft`.
- A save elsewhere shows by itself (rules 36, 41):
  `ui/src/features/plan-document/plan-document-tab.test.tsx::shows a save of another author without a reload, also in a draft with no edit`,
  `ui/src/events/dispatch.test.ts::writes the new revision into the goal's plan document with no refetch`,
  `ui/src/events/dispatch.test.ts::keeps a newer revision that is there already`.
- The refusal of a save on an old revision goes away with the user's choice (rules 40, 42):
  `ui/src/features/plan-document/plan-document-tab.test.tsx::drops the refusal of a save on an old revision after %s`.
- A draft with edits stays (rule 42):
  `ui/src/features/plan-document/plan-document-tab.test.tsx::keeps an unsaved draft when the document changes elsewhere, and saves it on request`,
  `ui/src/features/plan-document/plan-document-tab.test.tsx::loads the new version over a draft on request`.
- A draft stays while another tab shows (rules 39, 43):
  `ui/src/features/plan-document/plan-document-tab.test.tsx::keeps an unsaved draft and its marks while another tab shows`.
- A goal that left planning takes no edit (rules 39, 43):
  `ui/src/features/plan-document/plan-document-tab.test.tsx::takes no edit once the goal has left planning, and keeps a draft readable`.
- The pane does not scroll, and a long line wraps (rule 44):
  `ui/src/features/plan-document/plan-document-tab.browser.test.tsx::scrolls the document and the editor inside the pane, with each long line wrapped`.

## Sources

- `crates/ariadne-core/src/plan_document.rs`
- `crates/ariadne-store/src/plan_documents.rs`
- `crates/ariadne-store/migrations/0069_plan_documents.sql`
- `crates/ariadne-api/src/plan_documents.rs`
- `crates/ariadne-daemon/src/http/plan_documents.rs`
- `ui/src/features/plan-document/`
- `ui/src/components/document-editor.tsx`
