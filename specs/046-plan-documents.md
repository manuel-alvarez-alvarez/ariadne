---
id: plan-documents
status: current
updated: 2026-12-31
areas: [core, store, api, daemon, ui]
commits: []
tests:
  - crates/ariadne-core/src/plan_document.rs
  - crates/ariadne-daemon/src/agents/prompts.rs
  - crates/ariadne-daemon/tests/it/plan_documents.rs
  - crates/ariadne-daemon/tests/it/plan_approval.rs
  - crates/ariadne-daemon/tests/it/plan_mode.rs
  - crates/ariadne-daemon/tests/it/plan_review.rs
  - ui/src/features/plan-document/plan-document-tab.test.tsx
  - ui/src/features/plan-document/drafts.test.ts
  - ui/src/features/plan-document/plan-document-tab.browser.test.tsx
  - ui/src/features/sessions/session-detail-view.test.tsx
  - ui/src/events/dispatch.test.ts
---

# Plan documents

A goal in planning holds one plan document. It is one Markdown text with the
decisions of the plan and one section for each task. The user and the
orchestrator edit the same document, and the daemon checks each save. The user
approves one revision, and the daemon creates its tasks and starts the goal.

The plan document is not the plan of an agent. That plan is the checklist that
an agent keeps for its own work (040).

## Scope

In: the format, the revisions, the check of a save, the approval, sending back
for review, the four routes, the event, and the Plan tab of the orchestrator's
session (including the Changes view).

Out: a change of the document after the approval. A note with a send back. A
review on each save. The prompts and the skill of the orchestrator (003), and
the shapes of its tools `read_plan` and `write_plan` (013).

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
    `author`, `text`, `problems`, each with `line` and `message`,
    `approved_revision` (rule 53), `other_author_revision` (the highest earlier
    revision saved by the other author, or null), and `review` (the live review
    state, rule 60, or null). `?revision=<n>` selects an older revision. A
    revision that does not exist is 404.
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

### The approval

45. `POST /v1/goals/{id}/plan/approve` takes `revision`. It gives the `status` of the
    goal and the `tasks` that it created, each with its `key` and its `id`, in the
    order of the document.
46. Only the user approves. The orchestrator and each other session get 403.
47. An approval gets 409 when the goal is not in planning, when it has no document,
    when the revision is not the last one, when the document has no task, and when
    the revision has problems. A refused approval changes nothing.
48. The daemon checks the document again at the approval, as the author of its save
    (rule 24). A problem that it finds now refuses the approval. The message gives each
    problem with its line. The problems of the revision stay as they are (rule 23).
49. One write creates every task, records the approval and makes the goal `active`.
    Where one part fails, none of it is made. An approval runs to its end also
    where its caller hangs up.
50. A task gets what a task creation of the author makes of the same values: the
    title, the agents, the dependencies, the repository and the host. A task that names
    no host gets one when it can start (037). The description is the four ticket
    sections, each one under a `##` heading. A section with no text says `None`.
51. A task that names a far host is a draft on its worker (037, rules 102 to 105).
    The daemon sends each draft before the write of rule 49, and records it before it
    sends it. A worker that refuses one refuses the approval. The daemon then revokes the
    drafts of the approval, also after a stop (037, rule 138). Where a worker answers that
    the draft does not name, the approval is refused, and that worker gets the revoke. A
    lost answer is no refusal: the plan starts, and the follower of the host sends the
    same draft again.
52. The approval is the only start of a plan (003, rule 10). The scheduler starts each
    task, and each live orchestrator session of the goal leaves plan mode (021, rule 22).
    A task that was in the goal before starts too. Where it has a column with no agent, the
    approval gets 409.
53. The daemon records the approved revision. Each read of the document gives it as
    `approved_revision`, null before the approval. The approval publishes one
    `plan_document_updated` event with it. No save comes after it (rule 20).
54. The daemon tells the orchestrator one time that the plan started, with the id of
    each task beside its key. With no live orchestrator, the news waits for the next one.
55. The Plan tab has an Approve button while the goal is in planning, also in edit mode.
    It approves the revision on screen. It is off while the tab holds an unsaved draft,
    and while the revision has problems. A refusal shows its reason. The tab of one goal
    shows nothing of the approval of another.
56. After the approval the tab shows the approved revision, marked Approved, with no
    Edit and no Approve. An open draft with no edit closes. One with edits stays
    readable until the user discards it (rule 43).

### Sending back for review and the Changes view

57. `POST /v1/goals/{id}/plan/review` takes `revision` and returns the live review
    state (`PlanReviewDto`: `revision` and `session_id`). Only the user sends a
    revision back; each other session gets 403.
58. A send back gets 409 when the goal is not in planning, when it has no live
    orchestrator session, when it has no document, when the revision is not the
    last one, or when a review already runs.
59. On a send back the daemon gives the live orchestrator the last revision, any
    problems on it, and its unified difference from the orchestrator's own last
    revision (or from an empty document where the orchestrator saved none).
60. Starting a review publishes one `plan_document_updated` event with the live
    review state. While the review turn runs — including after a daemon restart
    that reconnects to a relay running the turn — each read of the plan document
    and each `plan_document_updated` event carries the live review state, and
    the daemon refuses a save and an approval by the user with 409, including a
    save whose check started before the review began. The orchestrator still
    saves new revisions during its review turn.
61. The review state ends when the review turn ends, when the turn fails, or when
    the orchestrator session stops. The daemon publishes one
    `plan_document_updated` event with `review: null`, and user saves and
    approvals work again.
62. The Plan tab has a `Send back` button beside `Approve` while the goal is in
    planning, also in edit mode. It takes no note. It is off while the tab holds
    an unsaved draft, while a review runs, and after approval. A refusal shows
    its reason until a new revision comes.
63. While a review runs, the Plan tab shows that state and disables `Edit`,
    `Save`, `Send back`, and `Approve`.
64. A `Changes` toggle in the Plan tab shows the difference between the last
    revision and the last revision of the other author (`other_author_revision`),
    read through `?revision=<n>`, in a single-column wrapped merge view that fits
    a 34 rem panel. The toggle is off where the other author has saved no earlier
    revision.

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
- An approval creates each task with what the document says, in one step (rules 45, 49,
  50):
  `crates/ariadne-daemon/tests/it/plan_approval.rs::an_approval_creates_every_task_and_starts_the_goal`,
  `crates/ariadne-daemon/tests/it/plan_approval.rs::a_task_is_what_a_task_creation_makes_of_it`,
  `crates/ariadne-core/src/plan_document.rs::a_ticket_is_the_text_of_the_four_ticket_sections`.
- Only the user approves (rule 46):
  `crates/ariadne-daemon/tests/it/plan_approval.rs::only_the_user_approves`.
- A revision that cannot start the goal is refused (rule 47):
  `crates/ariadne-daemon/tests/it/plan_approval.rs::a_revision_that_cannot_start_the_goal_is_refused`,
  `crates/ariadne-daemon/tests/it/plan_approval.rs::a_goal_is_approved_once`.
- The check runs again (rule 48):
  `crates/ariadne-daemon/tests/it/plan_approval.rs::an_approval_checks_the_document_again`.
- A far task is a draft on its worker, and a refused one leaves nothing (rules 49, 51):
  `crates/ariadne-daemon/tests/it/plan_approval.rs::a_far_task_is_what_a_task_creation_makes_on_that_host`,
  `crates/ariadne-daemon/tests/it/plan_approval.rs::a_plan_that_a_worker_refuses_creates_nothing`,
  `crates/ariadne-daemon/tests/it/plan_approval.rs::a_save_during_an_approval_refuses_it`,
  `crates/ariadne-daemon/tests/it/plan_approval.rs::a_draft_that_another_worker_took_is_revoked_there`,
  `crates/ariadne-daemon/tests/it/plan_approval.rs::a_lost_answer_of_a_worker_starts_the_plan`.
- The approval starts the tasks and ends plan mode (rule 52):
  `crates/ariadne-daemon/tests/it/plan_approval.rs::an_approval_starts_the_tasks_and_tells_the_orchestrator`,
  `crates/ariadne-daemon/tests/it/plan_approval.rs::a_task_with_no_agent_on_a_column_refuses_the_approval`,
  `crates/ariadne-daemon/tests/it/plan_mode.rs::approving_the_plan_puts_the_orchestrator_back_in_its_own_mode`,
  `crates/ariadne-daemon/tests/it/plan_mode.rs::an_approval_during_a_launch_ends_plan_mode_too`.
- The approved revision is on record and takes no save (rules 20, 53):
  `crates/ariadne-daemon/tests/it/plan_approval.rs::the_approved_revision_is_recorded_and_takes_no_save`,
  `ui/src/events/dispatch.test.ts::keeps the approval of a revision when the event of its save comes late`.
- The orchestrator hears of the start once (rule 54):
  `crates/ariadne-daemon/tests/it/plan_approval.rs::an_approval_starts_the_tasks_and_tells_the_orchestrator`,
  `crates/ariadne-daemon/tests/it/plan_approval.rs::the_news_of_an_approval_waits_for_a_live_orchestrator`.
- The Approve button approves the revision on screen, and is off where it cannot (rule
  55):
  `ui/src/features/plan-document/plan-document-tab.test.tsx::approves the revision on screen, and then shows it as a record`,
  `ui/src/features/plan-document/plan-document-tab.test.tsx::takes no approval of a revision with problems`,
  `ui/src/features/plan-document/plan-document-tab.test.tsx::takes no approval while the tab holds an unsaved draft`,
  `ui/src/features/plan-document/plan-document-tab.test.tsx::says why the daemon refused an approval, until a new revision comes`,
  `ui/src/features/plan-document/plan-document-tab.test.tsx::keeps %s approval of one goal out of the tab of another`.
- The approved revision is a record, and a draft with edits stays readable (rule 56):
  `ui/src/features/plan-document/plan-document-tab.test.tsx::takes no edit once the goal has left planning, and keeps a draft readable`,
  `ui/src/features/plan-document/plan-document-tab.test.tsx::approves the revision on screen, and then shows it as a record`,
  `ui/src/features/plan-document/plan-document-tab.test.tsx::shows the approved record in place of an open draft with no edit`.
- A send back gives the orchestrator the last revision and its difference from the
  orchestrator's own last revision (rules 57, 59):
  `crates/ariadne-daemon/tests/it/plan_review.rs::a_send_back_gives_the_orchestrator_the_last_revision_and_its_diff`,
  `crates/ariadne-daemon/src/agents/prompts.rs::plan_review_request_carries_the_last_revision_and_the_diff_from_the_orchestrators_last`.
- Each revision names the last earlier revision of the other author (rule 33):
  `crates/ariadne-daemon/tests/it/plan_review.rs::each_revision_names_the_last_revision_of_the_other_author`.
- While a review runs, user saves and approvals are refused while orchestrator saves
  still land, the state survives a relay reconnect across a daemon restart, a save
  waiting in check is refused if a review starts meanwhile, and the review state
  ends when the turn ends, fails, or the session stops (rules 60, 61):
  `crates/ariadne-daemon/tests/it/plan_review.rs::while_a_review_runs_user_saves_and_approvals_are_refused_and_it_ends_with_the_turn`,
  `crates/ariadne-daemon/tests/it/plan_review.rs::a_review_survives_a_daemon_restart_on_a_relay`,
  `crates/ariadne-daemon/tests/it/plan_review.rs::a_save_waiting_in_check_is_refused_when_a_review_starts_meanwhile`,
  `crates/ariadne-daemon/tests/it/plan_review.rs::a_review_ends_when_its_turn_fails`,
  `crates/ariadne-daemon/tests/it/plan_review.rs::a_review_ends_when_the_orchestrator_session_stops`,
  `ui/src/events/dispatch.test.ts::updates the live review state on the same revision when a review starts or ends`.
- A send back is refused outside planning, without a live orchestrator, on a stale
  or empty document, or by an agent (rules 57, 58):
  `crates/ariadne-daemon/tests/it/plan_review.rs::a_send_back_is_refused_outside_planning_without_a_live_orchestrator_or_by_an_agent`.
- The Plan tab has `Send back` beside `Approve` with no note, turns it off on an
  unsaved draft, during a review, and after approval, shows the review state, and
  reports refusals (rules 62, 63):
  `ui/src/features/plan-document/plan-document-tab.test.tsx::sends the revision on screen back for review beside Approve with no note, also with problems`,
  `ui/src/features/plan-document/plan-document-tab.test.tsx::turns Send back off while the tab holds an unsaved draft, while a review runs, and after approval`,
  `ui/src/features/plan-document/plan-document-tab.test.tsx::shows when a review runs in edit mode too, and clears that state when the review ends`,
  `ui/src/features/plan-document/plan-document-tab.test.tsx::says why the daemon refused a send back, until a new revision comes`.
- The `Changes` toggle shows the difference between the last revision and the last
  revision of the other author, and fits a 34 rem panel with wrapped lines (rule 64):
  `ui/src/features/plan-document/plan-document-tab.test.tsx::shows the difference between the last revision and the last revision of the other author under Changes`,
  `ui/src/features/plan-document/plan-document-tab.browser.test.tsx::fits the Changes view in a 34 rem panel with long added and deleted lines wrapped`.

## Sources

- `crates/ariadne-core/src/plan_document.rs`
- `crates/ariadne-store/src/plan_documents.rs`
- `crates/ariadne-store/migrations/0069_plan_documents.sql`
- `crates/ariadne-store/migrations/0070_plan_approvals.sql`
- `crates/ariadne-api/src/plan_documents.rs`
- `crates/ariadne-daemon/src/http/plan_documents.rs`
- `crates/ariadne-daemon/src/acp.rs`
- `crates/ariadne-daemon/src/bus.rs`
- `crates/ariadne-daemon/src/agents/prompts.rs` (`plan_review_request`)
- `crates/ariadne-daemon/src/scheduler/goals.rs` (`tell_plan_started`)
- `ui/src/features/plan-document/`
- `ui/src/components/document-editor.tsx`
