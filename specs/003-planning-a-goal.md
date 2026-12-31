---
id: planning-a-goal
status: current
updated: 2026-12-11
areas: [prompts, daemon, mcp]
commits: [d421e30b, fdd0c5b6, 09955c22, 305ad2fb, 7bcb30a0, 31bb7611, 29e6d84e, 1b09ac10, a4d7da95]
tests:
  - crates/ariadne-daemon/tests/it/titles.rs
  - crates/ariadne-store/src/defaults.rs
  - crates/ariadne-store/src/skill_tests/operate.rs
  - crates/ariadne-daemon/src/agents/prompts.rs
  - crates/ariadne-daemon/tests/it/plan_finalize.rs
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
from a goal, writing and staffing the tasks, `finalize_plan`, what the
orchestrator is woken for afterwards, and `complete_goal`.

Out: the columns and their gates (030), the model catalog the sizing reads
(011), the skills the staffing names (017), and the MCP tools' shapes (013).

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
   text (`mcp.rs::only_the_orchestrator_is_told_to_ask`; the skill's steps 2
   and 7 say the same, in
   `skill_tests/operate.rs::each_orchestration_step_that_asks_names_the_question_tool_and_not_turn_text`,
   which checks each step alone).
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
   English (006), as four markdown sections, in this order.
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
   model only where the task demands justify it, and states why. Where a
   column names no ranks, it takes the lowest rank and effort that finish the
   work. `local` is staffed only where the user names it.
   A task's coding and review columns take models of different ACP agents
   (011 rule 12) where an eligible one stands at one of the review column's
   ranks. With none eligible, the review column takes its normal rank-based
   choice instead, even from the coding column's own agent, and the
   orchestrator tells the user independent review was unavailable. No other
   column's choice is narrowed by this rule. The skill says, in plain words,
   to read the catalogs once, to staff one agent per stage with a brief
   where one is needed, and to give each agent a model that fits its work.
   The calls, `list_hosts`, `list_skills`, `list_models` and `create_task`
   with its `brief`, and every model rule of this rule are the supplement's
   (rule 19).
7. Two things are settled with the user rather than decided alone, because
   each is a judgement about the work and not about the code:
   - what the goal actually asks for (3);
   - what each agent runs on. The orchestrator sizes every one of them from
     the catalog (011) and shows the user the tasks and the models. It asks
     about the plan the same way it asks about the goal (3), with the
     question tool and never in turn text
     (`skill_tests/operate.rs::each_orchestration_step_that_asks_names_the_question_tool_and_not_turn_text`):
     one question at
     a time, with its five parts, and it revises the plan until the user
     writes an explicit yes. It asks about tracer size once, then about
     every `depends_on` edge as one list with each edge's reason — a
     question per edge cost a turn per edge, and a plan of sixteen tasks
     skipped them all, where one list shows every edge and lets the user
     reject one in one answer.
   Nothing a column settles is asked about: whether a task is reviewed, and
   how it lands, follow from the goal's workflow, settled when the goal was
   created (030).
8. It writes the tasks into Ariadne before it asks for the yes, not after.
   So what the user is shown is the tasks themselves — to read, and to edit —
   and the yes is given to a plan that already exists. It revises them until
   that yes is explicit.
9. It writes no specification of its own. Where a goal wants one, that is a
   task like any other, staffed with `spec-writing` on its develop column.
10. `finalize_plan` ends planning: it moves the goal to `active` and starts
    every task at once. Only the goal's orchestrator may call it, only out of
    `planning`, and never on a plan with no tasks. It refuses a plan with a
    task that has no agent on a column, and the refusal names the task and
    the column. It also ends the plan mode the orchestrator planned in
    (021 rule 22). The skill starts the plan after the yes and no earlier;
    the supplement names `finalize_plan` and says to call it no earlier
    (rule 19). The user can start a goal with its plan document instead
    (046, rules 45 to 54).
11. Nothing runs while the goal is in `planning`. A task created there stays
    `pending` however often the scheduler is woken about it: the daemon
    reconciles the tasks of active goals alone. That is what makes 8 safe —
    the plan can be written in full, and read, before anybody agrees to it.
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
    The daemon schedules each new task immediately, as after `finalize_plan`.
18. The orchestrator plans in the plan mode of its agent, where the agent
    has one (021 rule 22).
    - Its briefing says that it plans in plan mode, that the Ariadne tools
      are permitted there, and that `finalize_plan` ends plan mode. It says
      not to call `ExitPlanMode`. An ACP permission answer carries no
      reason, so the briefing carries the instruction.
    - Claude Code's plan mode tells the model to change nothing, and the
      model then refuses a tool such as `create_task` by itself. The
      briefing names the Ariadne tools as permitted, and the model then
      calls them.
    - In plan mode, Claude Code asks permission for each MCP tool that is
      not read-only. An allow rule and a `PreToolUse` hook do not change
      that. While the goal is in planning, the daemon allows the request
      for a tool of Ariadne's server in every repository permission mode
      (021 rule 9), so `ask` asks the user nothing for it.
    - No Ariadne tool carries `readOnlyHint`, for any seat. The hint would
      have to mark tools that change Ariadne's state, such as `create_task`,
      to skip the request. Claude Code reads the tool list once and ignores
      `notifications/tools/list_changed`, so such a hint would stay after
      `finalize_plan`.
19. The `orchestration` skill names no Ariadne word (017 rule 16). It keeps
    the planning craft in plain words: explore, ask one question at a time,
    split into tracer tasks, write the four sections of a ticket, get a
    written yes, and run the plan to its end. Each Ariadne rule it held has
    one owner:
    - the orchestrator seat text keeps its three rules (rule 2, 006 rule 5),
      asks the user before it agrees to a spec, and
      ties a stage to a column and your instructions to the briefing;
    - the orchestrator seat's `orchestration` supplement (006 rule 21)
      holds the call of each step, in the order of the steps: the hosts,
      the skills, the models, the staffing, `finalize_plan` and the end of
      the turn after it, `get_task` before a post, the posts, the relay of
      each question an agent asks of the user and of the answer, the failed tasks and `complete_goal`. It also holds the model rules of
      rule 6: the ranks, `local`, and different ACP agents for the coding
      and review columns.

## Acceptance criteria

- The first orchestrator is asked to name a provisionally titled goal
  (`titles.rs::only_the_owning_orchestrator_can_replace_a_provisional_goal_title_once`).

- Rule 19: the skill names no Ariadne word
  (`skill_tests/operate.rs::the_orchestration_skill_names_no_ariadne_word`),
  and the supplement holds the call of each step in order
  (`defaults.rs::the_orchestration_supplement_holds_each_steps_call_in_order`).
  The supplement ends the turn after `finalize_plan`, reads a task with
  `get_task` and relays an agent's question, and the seat text asks the
  user before it agrees to an agent's spec
  (`defaults.rs::the_orchestrator_relays_an_agents_question_and_asks_before_it_agrees_to_a_spec`).
- The playbook asks before it plans and plans before it starts
  (`skill_tests/operate.rs::the_orchestrator_playbook_asks_before_it_plans_and_plans_before_it_starts`),
  asks one question at a time and names the parts of a question
  (`::the_orchestration_skill_asks_one_question_at_a_time_with_its_parts`), staffs
  one agent on every column and asks no reviewer question
  (`::the_orchestration_skill_staffs_one_agent_per_column_and_asks_no_reviewer_question`).
- Each task has one cohesive outcome and complete affected path, and
  `depends_on` names only a real prerequisite
  (`skill_tests/operate.rs::the_orchestrator_playbook_asks_before_it_plans_and_plans_before_it_starts`,
  `::the_orchestration_skill_names_the_contract_rule_and_the_no_checks_rule`).
- The criteria state outcomes and leave the tests to the coding agent, and
  the plan review asks about tracer size once and about the `depends_on`
  edges as one list
  (`skill_tests/operate.rs::the_orchestration_skill_writes_outcomes_and_reviews_the_plan_one_question_at_a_time`).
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
  choice with none eligible, and tells the user independent review was
  unavailable
  (`skill_tests/operate.rs::the_orchestration_skill_requires_independent_providers_for_coding_and_review`).
- The supplement and the resume brief the orchestrator to end planning with
  `finalize_plan` and with no other plan call
  (`defaults.rs::the_orchestrator_is_briefed_with_finalize_plan_and_no_other_plan_call`).
- The playbook moves a struggling agent to a stronger model and tells the
  user, and the supplement names `switch_session` and one rank up
  (`skill_tests/operate.rs::the_orchestration_skill_switches_a_struggling_agents_session`).
- The nudge fits the conversation and the goal under way
  (`defaults.rs::the_orchestrator_nudge_fits_the_conversation_and_the_goal_under_way`),
  and the attention prompt names the three choices for each task and what
  ends the goal (`::the_goal_attention_names_the_three_choices_and_the_end`).
- The orchestrator's own texts name no forge
  (`defaults.rs::the_orchestrator_is_told_nothing_of_forges`), its briefing
  names the workflow and its columns
  (`::the_orchestrator_briefing_names_the_workflow_and_its_columns`,
  `prompts.rs::the_orchestrator_is_briefed_with_the_workflow_and_its_columns`),
  and it names every repository with its base branch
  (`prompts.rs::the_orchestrator_is_briefed_with_every_repository_and_its_base_branch`).
- The tasks are written before the yes and start only with it
  (`plan_finalize.rs::the_tasks_of_a_plan_wait_for_the_yes_that_finalizes_it`).
- `finalize_plan` starts every task
  (`plan_finalize.rs::the_orchestrator_finalizes_the_plan_and_its_tasks_start`),
  only the orchestrator may call it
  (`::only_the_orchestrator_may_finalize_the_plan`), never with no tasks
  (`::a_plan_with_no_tasks_cannot_be_finalized`), and only out of planning
  (`::a_plan_is_finalized_only_out_of_planning`).
- A goal created with no workflow runs on its repository's default, and a
  plan with an unstaffed column is refused by the column's name
  (`plan_finalize.rs::a_goal_created_without_a_workflow_runs_its_first_repositorys_default`,
  `::finalize_refuses_a_task_with_an_unstaffed_column_by_name_until_it_is_staffed`).
- Work waits on the orchestrator until the goal is over
  (`plan_finalize.rs::an_orchestrator_is_the_agent_work_waits_on_until_the_goal_is_over`),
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
  `finalize_plan` ends plan mode
  (`plan_mode.rs::finalizing_the_plan_puts_the_orchestrator_back_in_its_own_mode`).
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
