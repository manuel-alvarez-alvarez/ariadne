---
id: planning-a-goal
status: current
updated: 2026-12-31
areas: [prompts, daemon, mcp]
commits: [d421e30b, fdd0c5b6, 09955c22, 305ad2fb, 7bcb30a0, 31bb7611, 29e6d84e, 1b09ac10, a4d7da95]
tests:
  - crates/ariadne-daemon/tests/it/titles.rs
  - crates/ariadne-store/src/defaults.rs
  - crates/ariadne-store/src/skill_tests/operate.rs
  - crates/ariadne-daemon/src/agents/prompts.rs
  - crates/ariadne-daemon/tests/it/goal_planning.rs
  - crates/ariadne-daemon/tests/it/plan_documents.rs
  - crates/ariadne-daemon/tests/it/goal_completion.rs
  - crates/ariadne-daemon/tests/it/scheduler_attention.rs
  - crates/ariadne-daemon/tests/it/linked_goals.rs
  - crates/ariadne-daemon/tests/it/plan_mode.rs
  - crates/ariadne-cli/src/commands/mcp.rs
---

# Planning a goal

How a goal becomes a plan of tasks, and what the orchestrator does for the
rest of that goal. It is the one agent type Ariadne defines (017), the one
seat that talks to the user, and the one that outlives its own hand-off.

Every goal runs on a workflow (030). The orchestrator plans the tasks; the
workflow's columns say how each task is built, checked and landed.

## Scope

In: the orchestrator session, the conversation that removes the uncertainty
from a goal, the plan document as the way to plan it, what the
orchestrator is woken for afterwards, and `complete_goal`.

Out: the columns and their gates (030), the model catalog the sizing reads
(011), the skills the staffing names (017), the MCP tools' shapes (013), and
the format, the check and the approval of the plan document (046).

## Behavior

1. A goal with a local orchestrator opens with one session in its first
   repository's primary checkout. The briefing describes the goal, its
   workflow — the name, then one line per column with its id, title, skills,
   capability band, and description — and its repositories. The workflow is chosen when the
   goal is created, or taken from the default of its first repository (030);
   the orchestrator reads it off the briefing and does not ask for it. No
   numbers: how many tasks the goal takes is what the conversation settles.
   If the daemon named the goal, the first orchestrator turn includes the title
   instruction from 006.
2. The orchestrator never writes code. Its whole output is the plan.
3. It asks the user about every unclear point, until nothing about the goal is
   open, with the question tool of its own client (013): the title, the
   context and the direct question in the question text, each option with its
   consequence as its description, the recommended option first with
   "(Recommended)" ending its label, and the reason for the pick in its
   description. It asks every question with that tool and never in its turn
   text (`mcp.rs::only_the_orchestrator_is_told_to_ask`; the skill's step 2
   says the same, in
   `skill_tests/operate.rs::the_orchestration_skill_asks_about_the_goal_alone`).
   It asks one question
   in each call of the tool. The answer is the tool result: it reads the
   answer and asks the next question in the same turn, and no text tells it
   to end the turn after an answer. Each
   question names its position, such as "Question 2 of 3"; gives the context
   the user needs, with no earlier turn required; lists two or more labeled
   options and what each one causes; gives a recommendation with one reason;
   and ends with one direct question, worded so a "yes" accepts the
   recommendation. How to ask is the session rules' (013); asking one
   question at a time, with these parts, is the playbook's. So is what
   to do when a turn starts while the question has no answer — an agent's
   message or a late answer to an earlier question each start one: the
   orchestrator handles the turn's cause, then asks the same question
   again, since a turn that ends without the call ends the wait.
   The user answers in the session's terminal (`ariadne goal attach`). An
   orchestrator waiting on an answer is not nudged.
4. It writes one task per unit of work: one cohesive outcome, one repository,
   and a complete path through every layer the outcome touches. A task
   groups behaviors that share context and verification rather than
   splitting them apart. Each ticket is written in Simplified Technical
   English (006), as four markdown sections, in this order. The headings are
   `###` in the plan document and `##` in the task that comes from it.
   `## Objective` states one outcome. `## Criteria` is a numbered list.
   Each item is one outcome. `## Interfaces` names each contract with
   another task, as a route, a response shape, a function or a file.
   Write "None" where there is none. `## Out of scope` states the task's
   boundaries. The test cases and the verification are the coding agent's
   to choose. It carries no pasted history: a plan longer than the code it
   describes has written the code.
   The coding column reads the four sections by name. It ends its column
   report with one line per criterion number and the proof for that
   criterion. The review column gives one pass or fail line per criterion
   number in its verdict. It judges the diff against `## Out of scope`.
5. `depends_on` is for a genuine compilation, execution, or acceptance
   prerequisite only; tasks that merely touch nearby files run together.
   Tasks that run together stay off the same code.
   Where one task hands another a route, a response shape, a function or a
   file, it names that interface in both tickets instead of a `depends_on`
   edge. One more edge is for the user rather than the code: a task that is
   a conversation with the user holds one open question in the console, so
   such tasks are chained with `depends_on` and the user holds one at a
   time. The `orchestration` skill says "a dependency"; the orchestrator
   seat's `orchestration` supplement says it is `depends_on` (rule 19).
6. It reads the skill and model catalogs once for the whole plan, not once
   per task. It staffs one agent on every column of each task (030), but
   none on a column with `session:` (030 rule 15), and
   gives every agent one model from the catalog (011) — a model is
   required, so no agent is staffed without one. A column's agent runs on
   the column's skills unless the task names others. An agent gets a brief
   (017 rule 12) for what it alone needs and the ticket does not say —
   sources, a work order, or what to judge — and none where the ticket
   says everything: the ticket is read by every column, so a hint for one
   agent has nowhere else to go. For each column it
   takes a model at one of
   the ranks in the column's capability band (030) — a band naming more than
   one rank lets it pick any rank in it. It assesses each task's scope and
   complexity case by case: for routine or uncertain work it chooses the
   smallest capable model and effort; it chooses a more powerful eligible
   model only where the task demands justify it, and states why in the
   decisions of the document. Where a
   column names no ranks, it takes the lowest rank and effort that finish the
   work. `local` is staffed only where the user names it.
   A task's coding and review columns take models of different ACP agents
   (011 rule 12) where an eligible one stands at one of the review column's
   ranks. With none eligible, the review column takes its normal rank-based
   choice instead, even from the coding column's own agent, and the
   orchestrator writes in the decisions that independent review was unavailable. No other
   column's choice is narrowed by this rule. The skill says, in plain words,
   to read the catalogs once, to staff one agent per stage with a brief
   where one is needed, and to give each agent a model that fits its work.
   The calls, `list_hosts`, `list_skills`, `list_models`, `read_plan` and
   `write_plan`, the form of the document, and every model rule of this rule are the supplement's
   (rule 19).
7. The conversation settles what the goal asks for (3), and nothing else. The
   orchestrator decides the tasks, the tracer size, the dependencies, and
   what each agent runs on. It asks no question about them, and no approval
   question: the user reads each one in the plan document and changes it there
   (`skill_tests/operate.rs::the_orchestration_skill_asks_about_the_goal_alone`).
   Nothing a column settles is asked about either: whether a task is
   reviewed, and how it lands, follow from the goal's workflow (030).
8. After the last answer it writes the complete plan document (046): the
   summary, each decision with its reason, and each task with its ticket, its
   agents, its models and its dependencies. It corrects each problem that a
   write returns, and then ends the turn. The document is the only way to plan
   a goal. It reads the document again before it changes it, since the user
   edits the same text.
9. It writes no specification of its own. Where a goal wants one, that is a
   task like any other, staffed with `spec-writing` on its develop column.
10. The user's approval of one revision of the document is the only start of a
    plan (046, rules 45 to 54). It creates the tasks, moves the goal to `active`
    and starts every task. It also ends the plan mode the orchestrator planned
    in (021 rule 22). The orchestrator has no tool for it.
11. A goal in `planning` takes no task. `POST /v1/goals/{id}/tasks` answers 409
    to the orchestrator, the app and the CLI alike, and the refusal names the plan
    document. A task that a goal in planning holds from an earlier release
    stays `pending`: the daemon reconciles the tasks of active goals alone.
    It starts with the approval. On the active goal, `create_task`,
    `update_task` and `cancel_task` change the plan that runs.
12. The plan is a hand-off, not an ending. The orchestrator stays up for the
    rest of the goal: it is what the user talks to about work already running.
    Nothing is sent to it for the hand-off itself.
13. The daemon wakes it when its tasks need a decision no column's agent can
    make: a task that failed, a task that has gone quiet, or a goal with
    nothing left to do. Once per situation, as a prompt of its own. Work in
    progress is what the orchestrator delegated, and it is not woken for
    that.
14. It is also open to the agents themselves. Any of them can post to it
    about anything it needs to know, and the post arrives as a turn
    (039). It acts on what it is told or posts back.
15. It answers with `list_tasks`, and then with `retry_task`, `cancel_task`,
    `update_task`, `switch_session` (013) or nothing at all. For each failed
    task it retries, rewrites or cancels. A retry of a task with a column
    nobody staffs is refused by the column's name (001 rule 12), and
    `retry_task` says so. It switches a task's session where the agent is
    exhausted, stuck or unsuitable, to a model one rank up, and says so to
    the user. The skill says to answer each agent, to retry, rewrite or
    cancel a failed task, and to move a struggling agent to a stronger
    model. The supplement names `post_to_session`, `retry_task`,
    `update_task`, `cancel_task` and `switch_session`, and the rank (rule
    19).
16. `complete_goal` ends the goal. Whether the goal is *met* is a judgement
    about the work, so the daemon does not make it — but it refuses the call
    while any task is not terminal, which is the part it can see. The user may
    make the same call, so a goal whose orchestrator will not start is still
    one they can close. The skill closes the goal when every task is done;
    the supplement names `complete_goal` (rule 19).
17. A linked goal starts `active` without an orchestrator session.
    It accepts `POST /v1/goals/{id}/tasks` without a session header.
    The daemon schedules each new task immediately, as on a goal whose plan is approved.
18. The orchestrator plans in the plan mode of its agent, where the agent
    has one (021 rule 22).
    - Its briefing says that it plans in plan mode, that the Ariadne tools
      are permitted there, and that the user's approval ends plan mode. It says
      not to call `ExitPlanMode`. An ACP permission answer carries no
      reason, so the briefing carries the instruction.
    - Claude Code's plan mode tells the model to change nothing, and the
      model then refuses a tool such as `write_plan` by itself. The
      briefing names the Ariadne tools as permitted, and the model then
      calls them.
    - In plan mode, Claude Code asks permission for each MCP tool that is
      not read-only. An allow rule and a `PreToolUse` hook do not change
      that. While the goal is in planning, the daemon allows the request
      for a tool of Ariadne's server in every repository permission mode
      (021 rule 9), so `ask` asks the user nothing for it.
    - No Ariadne tool carries `readOnlyHint`, for any seat. The hint would
      have to mark tools that change Ariadne's state, such as `write_plan`,
      to skip the request. Claude Code reads the tool list once and ignores
      `notifications/tools/list_changed`, so such a hint would stay after
      the approval.
19. The `orchestration` skill names no Ariadne word (017 rule 16). It keeps
    the planning craft in plain words: explore, ask one question at a time,
    split into tracer tasks, write the four sections of a ticket, write the
    whole plan document, and run the plan to its end. Each Ariadne rule it held has
    one owner:
    - the orchestrator seat text keeps its three rules (rule 2, 006 rule 5),
      asks the user before it agrees to a spec, and
      ties a stage to a column and your instructions to the briefing;
    - the orchestrator seat's `orchestration` supplement (006 rule 21)
      holds the call of each step, in the order of the steps: the hosts,
      the skills, the models, `read_plan` and `write_plan`, the end of the turn
      after a write with no problems, the form of the document, `get_task` before a post, the posts, the relay of
      each question an agent asks of the user and of the answer, the failed tasks and `complete_goal`. It also holds the model rules of
      rule 6: the ranks, `local`, and different ACP agents for the coding
      and review columns.
20. When the user sends an edited plan document back for review (046, rules 57
    to 61), the `orchestration` skill keeps the user's edits and repairs only
    what those edits broke. Where an edit opens a point that the user must
    decide, it asks with the question tool using the parts of rule 3. Where it
    finds a problem, it writes a new revision that fixes it and lists each
    change with its reason in the conversation. Where it finds no problem, it
    writes no revision and tells the user that the document has no problem.

## Acceptance criteria

- The first orchestrator is asked to name a provisionally titled goal
  (`titles.rs::only_the_owning_orchestrator_can_replace_a_provisional_goal_title_once`).

- Rule 19: the skill names no Ariadne word
  (`skill_tests/operate.rs::the_orchestration_skill_names_no_ariadne_word`),
  and the supplement holds the call of each step in order
  (`defaults.rs::the_orchestration_supplement_holds_each_steps_call_in_order`).
  The supplement ends the turn after a write with no problems, reads a task with
  `get_task` and relays an agent's question, and the seat text asks the
  user before it agrees to an agent's spec
  (`defaults.rs::the_orchestrator_relays_an_agents_question_and_asks_before_it_agrees_to_a_spec`).
- The playbook asks before it plans, and only the approval starts the plan
  (`skill_tests/operate.rs::the_orchestrator_playbook_asks_before_it_plans_and_the_approval_starts_the_plan`),
  asks one question at a time and names the parts of a question
  (`::the_orchestration_skill_asks_one_question_at_a_time_with_its_parts`), staffs
  one agent on every column and asks no reviewer question
  (`::the_orchestration_skill_staffs_one_agent_per_column_and_asks_no_reviewer_question`).
- Each task has one cohesive outcome and complete affected path, and
  `depends_on` names only a real prerequisite
  (`skill_tests/operate.rs::the_orchestrator_playbook_asks_before_it_plans_and_the_approval_starts_the_plan`,
  `::the_orchestration_skill_names_the_contract_rule_and_the_no_checks_rule`).
- The criteria state outcomes and leave the tests to the coding agent
  (`skill_tests/operate.rs::the_orchestration_skill_writes_outcomes_and_leaves_the_tests`).
- The playbook asks about the goal alone: nothing about the tasks, the models,
  the tracer size or the dependencies, and no approval question
  (`skill_tests/operate.rs::the_orchestration_skill_asks_about_the_goal_alone`).
- The playbook writes the whole document after the last answer, corrects its
  problems and ends the turn
  (`skill_tests/operate.rs::the_orchestration_skill_writes_the_whole_plan_and_ends_the_turn`),
  reviews an edited plan document by keeping the user's edits, repairing only
  what they broke, asking a question card where an edit opens a user decision,
  listing each change with its reason on a fix, and writing no revision when
  there is no problem
  (`skill_tests/operate.rs::the_orchestration_skill_reviews_an_edited_plan`),
  and the form that the supplement shows is one that the daemon reads
  (`defaults.rs::the_form_of_the_plan_document_in_the_supplement_parses`).
- Each ticket is the four sections, in order, with the criteria numbered,
  and carries no pasted history
  (`skill_tests/operate.rs::the_orchestration_skill_names_what_a_ticket_carries`). The
  orchestration, coding and code-review skills all name the same format
  (`::the_three_skills_name_the_ticket_format`).
- The supplement keeps each choice within its column's ranks, assesses scope
  and complexity case by case, chooses the smallest capable model and effort
  for routine or uncertain work, and states why a more powerful eligible
  model is necessary
  (`skill_tests/operate.rs::the_orchestrator_staffs_each_column_on_its_rank`).
- The supplement gives a task's coding and review columns different ACP
  agents where one is eligible, falls back to the review column's normal
  choice with none eligible, and has the decisions say that independent review
  was unavailable
  (`skill_tests/operate.rs::the_orchestration_skill_requires_independent_providers_for_coding_and_review`).
- The orchestrator is briefed with the plan document and with no other plan
  call (`defaults.rs::the_orchestrator_is_briefed_with_the_plan_document_and_no_other_plan_call`),
  and its seat has no tool that starts a plan
  (`mcp.rs::every_seat_has_the_tools_its_playbook_names_and_no_others`).
- The playbook moves a struggling agent to a stronger model and tells the
  user, and the supplement names `switch_session` and one rank up
  (`skill_tests/operate.rs::the_orchestration_skill_switches_a_struggling_agents_session`).
- The nudge fits the planning and the goal under way
  (`defaults.rs::the_orchestrator_nudge_fits_the_planning_and_the_goal_under_way`),
  and the attention prompt names the three choices for each task and what
  ends the goal (`::the_goal_attention_names_the_three_choices_and_the_end`).
- The orchestrator's own texts name no forge
  (`defaults.rs::the_orchestrator_is_told_nothing_of_forges`), its briefing
  names the workflow and its columns
  (`::the_orchestrator_briefing_names_the_workflow_and_its_columns`,
  `prompts.rs::the_orchestrator_is_briefed_with_the_workflow_and_its_columns`),
  and it names every repository with its base branch
  (`prompts.rs::the_orchestrator_is_briefed_with_every_repository_and_its_base_branch`).
- A goal in planning refuses a task from the orchestrator and from the user,
  names the plan document, and takes tasks after the approval
  (`goal_planning.rs::a_goal_takes_a_task_only_after_the_approval_of_its_plan`).
- A task that a goal in planning holds starts only with the approval
  (`goal_planning.rs::a_task_of_a_goal_in_planning_waits_for_the_approval`).
- A goal created with no workflow runs on its repository's default
  (`goal_planning.rs::a_goal_created_without_a_workflow_runs_its_first_repositorys_default`).
- Work waits on the orchestrator until the goal is over
  (`goal_planning.rs::an_orchestrator_is_the_agent_work_waits_on_until_the_goal_is_over`),
  and it is kept and left alone rather than let go
  (`::a_scheduler_pass_keeps_the_orchestrator_of_an_active_goal_and_types_nothing`,
  `scheduler_attention.rs::an_idle_orchestrator_stays_up_for_the_whole_goal`).
- A failed task wakes it once (`scheduler_attention.rs::a_failed_task_wakes_the_orchestrator_once`),
  a goal with nothing left to do wakes it too
  (`::a_goal_whose_tasks_all_landed_wakes_its_orchestrator`), and running work
  does not (`::a_goal_whose_tasks_are_running_leaves_its_orchestrator_alone`).
- The orchestrator completes the goal it planned
  (`goal_completion.rs::the_orchestrator_completes_the_goal_it_planned`), so
  does the user (`::the_user_completes_a_goal_of_their_own`), an agent below
  the orchestrator may not
  (`::an_agent_below_the_orchestrator_may_not_complete_the_goal`), a task
  still going refuses it by name
  (`::a_goal_with_a_task_still_going_is_refused_by_name`), a cancelled task is
  no bar (`::a_cancelled_task_is_no_bar_to_completing_the_goal`), and it
  happens once (`::a_goal_is_completed_only_out_of_active`).
- The briefing explains plan mode
  (`defaults.rs::the_orchestrator_briefing_explains_plan_mode`), and a
  planning orchestrator's Ariadne tool is allowed in every permission mode
  (`plan_mode.rs::a_planning_orchestrator_is_allowed_an_ariadne_tool_in_every_permission_mode`).
  No tool is listed read-only
  (`mcp.rs::no_tool_is_listed_read_only`).
  The approval ends plan mode
  (`plan_mode.rs::approving_the_plan_puts_the_orchestrator_back_in_its_own_mode`).
- A linked goal starts active without an orchestrator session
  (`linked_goals.rs::a_linked_goal_starts_active_without_an_orchestrator`).
- A task posted without a session header starts immediately on a linked goal
  (`linked_goals.rs::a_task_post_without_a_session_starts_on_a_linked_goal`).

## Sources

`crates/ariadne-store/src/defaults.rs` (`ORCHESTRATOR_SYSTEM_PROMPT`,
`ORCHESTRATOR_BRIEFING`, `ORCHESTRATOR_RESUME`, `GOAL_ATTENTION`),
`crates/ariadne-store/skills/orchestration/SKILL.md`,
`crates/ariadne-store/supplements/orchestration/orchestrator.md`,
`crates/ariadne-daemon/src/agents/prompts.rs`,
`crates/ariadne-daemon/src/scheduler/goals.rs`,
`crates/ariadne-daemon/src/scheduler/tasks.rs` (the guard behind 11),
`crates/ariadne-daemon/src/http/goals.rs`,
`crates/ariadne-cli/src/commands/mcp.rs`.
