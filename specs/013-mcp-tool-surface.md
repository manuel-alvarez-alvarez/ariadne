---
id: mcp-tool-surface
status: current
updated: 2026-12-31
areas: [mcp, cli]
commits: [b21bd69e, 20d998bc, 09955c22, 305ad2fb, a69b953f, 03f9c8b7, 29e6d84e, 1b09ac10]
tests:
  - crates/ariadne-daemon/tests/it/standalone_tasks.rs
  - crates/ariadne-daemon/tests/it/far_tasks.rs
  - crates/ariadne-cli/src/commands/mcp.rs
  - crates/ariadne-cli/src/commands/mcp/tools.rs
  - crates/ariadne-daemon/tests/it/adapters.rs
  - crates/ariadne-daemon/tests/it/prompts.rs
---

# MCP tool surface

The only way an agent reaches Ariadne: a stdio MCP server, started per
session, that serves the tools of that session's seat and nothing else.

## Scope

In: the server's identity and instructions, the tools of each seat, seat
filtering, session scoping, and how a refusal reads.

Out: what an agent is told to do with each tool — that is the seat's playbook
(003, 030) or the column's skill (017).

## Behavior

1. `ariadne mcp serve` is spawned by the agent, which the daemon's ACP
   runtime hands it as an MCP server on `session/new`, `session/load` and
   `session/resume` (021). It reads its identity from the environment —
   session, seat, goal and, for a task session, the task and its column — and
   proxies to the daemon's REST API with a session header, so the daemon
   enforces the scoping itself. A review session (029) or a keeper session
   (032) carries `ARIADNE_PULL_REQUEST_ID` in place of a goal and a task,
   and tools act on that request. An explainer session (044) carries
   `ARIADNE_EXPLANATION_ID` beside the id of its task or its request.
2. The server's instructions, which every session receives before its first
   prompt, open with "Ariadne tools for this {seat} session." and name no
   session, goal, task, column or pull request id. They carry the session rules
   that hold for every seat alike (006). The reviewer and keeper seats
   also get one block that ties the plain words of a skill (006 rule 21).
   After the rules come the seat's own text, picked
   by the seat, then the supplement of each skill the session loads, which
   the launcher hands the server as `ARIADNE_SKILL_SUPPLEMENTS` (006 rule
   21), then the index of those skills, which the launcher hands the server
   as `ARIADNE_SKILL_INDEX` (006). A session whose skills have no
   supplement is told none. A client can
   defer the tools of a server: Claude Code lists only their names until the
   agent loads one with its tool search. So the rules tell every seat, in
   words that name no client, to load the tools it needs in one tool search
   first. The rules of the agent, reviewer and keeper seats say how every check
   runs; the orchestrator's and the explainer's carry no such block. The rules say in one line
   that STE holds for every text, and that no text carries a trailer; no
   skill and no tool description repeats any of them.
3. Whether anyone answers a question is the one rule picked by seat: the
   orchestrator's user answers in the console; a column's agent works alone, and asks only where
   the task cannot go on without the answer, and a keeper where the request cannot. The explainer asks nothing: its rule is that one
   sentence, and the rest of this rule is not for it. The rule names no channel — the seat's own
   playbook already says how to ask. Every seat is told to ask the user
   with the question tool of its own client. The orchestrator is told to ask
   every question with it and never to ask a question in its turn text, and
   its rule has no turn-text fallback. Every other seat, where it has no such
   tool, asks in its turn text and ends the turn after the question. A seat
   with the tool gets its answer as the tool result and is never told to end
   the turn after it. The rules name no client and no Ariadne tool. They tell the
   seat to put the recommended option first, to end its label with
   "(Recommended)" and to give the reason in its description. They say
   nothing of a hint, a withdrawal or a call that keeps a question open.
   `wait_for_user`, `withdraw_wait_for_user`, `send_message` and
   `read_messages` are no MCP tools: no seat lists one, and no shipped
   rule, prompt, skill or tool description names one. The routes, tables
   and views behind them stay (018, 031).
4. Tools are filtered by seat both in the listing and on the call, so a tool a
   seat may not use is one it never sees. There are five seats
   (`McpSeat`): `Orchestrator`, `Agent`, `PullRequestReviewer`,
   `PullRequestKeeper` and `Explainer`.
   - **orchestrator**: `get_task`, `create_task` (staffing the task with
     `agents`, one per column of the goal's workflow and none for a column
     with `session:` (030 rule 15), each naming its
     `step`, its `skills` — the column's own where empty — its `model`, and
     an `effort` and a `brief` where it wants them; every agent names its
     model: 011), `update_task` (which replaces the staffing whole through
     `agents`, and refuses `default` as a model — a model is required, and
     `default` stays legal for the effort alone), `list_models` (which holds
     only the models it can staff an agent on, each with its `agent_id`, its
     efforts and the user-set `rank` the staffing ladder reads, with
     `rank_meaning` beside it, the sentence of that rank (011 rule 17) — neither
     field where the user set no rank — and narrows to one `agent_id` on request:
     011; with a `host`, the models of that host, 037 rule 91), `list_hosts`
     (the orchestrator's alone: each host's `name`, `status`, `sync.state`,
     `sync.missing_repositories`, `stats`, `pressure` (its worst level),
     `held` and `held_reason`, in the order of `GET /v1/hosts`, and no
     other field; a `null` and an empty `missing_repositories` stay, an
     exception to rule 14), `list_skills`, `read_plan` and
     `write_plan` (the plan document of the goal, 046: `write_plan` takes the whole
     `text` and its `base_revision`), `list_tasks`, `retry_task`,
     `cancel_task`, `move_task` (a `task_id` and an optional `host`, sent to
     `POST /v1/tasks/{id}/move`; it answers the task's `id`, `host` and
     `status`: 037 rules 135 to 142), `switch_session` (which moves a session, named by the
     `session_id` `get_task` carries beside its agent, to the model or agent
     it is given, refusing `default` as a model the way `update_task` does;
     its description says what each switch does: a switch to another agent
     starts a new session on a briefing, a handoff of the old conversation
     and a resume, and a switch on the same agent keeps the conversation),
     `complete_goal` — the last six are what it supervises the goal with
     once the plan is under way (003) — and `post_to_session` (039).
   - **agent**: `get_task`, `complete_step`, `fail_step`, `fail_task`,
     `get_diff`, `open_pull_request` (a title and a body; the daemon runs
     the forge's own CLI and answers the URL it opened, rather than the
     agent: 030), the tools of the request its task opened — `get_pull_request`
     (the request's DTO, its description, failed checks and `behind_base`,
     read off the forge at the call, plus the worktree, the repository path
     and the login), `list_comments` (read off the forge at the call;
     `unanswered_only` narrows it to the threads that wait on the login),
     `get_comment` (one `comment_id`, read off the forge at the call),
     `reply_comment` (one `comment_id` and a `body`; the daemon posts it),
     `escalate_comment` (one `comment_id` and a `reason`; rule 16),
     and `post_to_session` (039). Twelve tools. It works one workflow column on its
     task, and its instructions name the task and the column.
     `complete_step` moves to the next column, or ends the task from the
     last; `fail_step` moves to the previous column, or fails the task
     from the first; both end its turn (030), and so does `fail_task`. `complete_step`'s
     description is the one owner of the column report a column ends on:
     the outcome in one line, the revision checked, each check with its
     command and result, each assumption made and each open concern,
     fifteen lines at most. `fail_step`'s description is the one owner of
     the return report a column is sent back with: each must-fix finding,
     with its file, its failure and the fix wanted. No skill restates a
     field of either report; `coding` names the report by its name alone,
     and so does the agent seat's `code-review` supplement, which maps the
     skill's return of the work to `fail_step` (006 rule 21). Nothing the forge holds is
     stored, so each request read is the forge's now (026). Each request
     tool finds the request through
     `GET /v1/pull-requests?task=<id>&role=author`, and says to call
     `open_pull_request` first where there is none. The server keeps the
     id of the first lookup that finds a request, and later request tools
     make no lookup. A lookup that finds none keeps nothing. A session with
     `ARIADNE_PULL_REQUEST_ID` makes no lookup. The server keeps only the
     id: every read of the request stays live. `get_pull_request` reads the
     request first, then the repository and the session at the same time. No agent tool resolves a
     thread.
   - **pull request reviewer** — a session with `ARIADNE_PULL_REQUEST_ID`
     set and seat `reviewer` (029): `get_pull_request`, `get_diff` (on a
     request it reads `/v1/pull-requests/{id}/diff`, and `since` narrows it
     to the commits after that sha, `stat` gives the changed files with
     their line counts, and `path` reads one file's diff; the query is
     URL-encoded: `tools.rs::the_pull_request_reviewer_tools_call_the_routes_of_the_sessions_request`), `list_comments`, `get_comment`,
     `reply_comment`, `escalate_comment` (one `comment_id` of a thread it
     opened, and a `reason`; rule 16), `submit_review` (one round: an
     `event` of `request_changes` or `comment`, and the round's new inline
     `comments` of `path`, `line`, `body` and a `priority` of
     `P0`, `P1` or `P2`), `resolve_thread` (one `comment_id` of a thread it
     opened, once a push fixed it). Eight tools, and no
     task tool and no message tool: the task a review operation's goal
     gives the session is the daemon's (029 rule 10b), so the session has
     no step or task to write to, and the user reaches it through its
     console. No tool approves or merges: the user does. A tool is added
     to the seat by naming it in `McpSeat::PullRequestReviewer`'s list
     beside its `#[tool]` in `tools.rs`; each one calls a route under
     `/v1/pull-requests/{id}` that the daemon accepts from the request's
     own sessions alone.
   - **pull request keeper** — a session with `ARIADNE_PULL_REQUEST_ID`
     set and seat `keeper` (032), on a request of the user's own asked for
     by hand: `get_pull_request`, `get_diff`, `list_comments`,
     `get_comment`, `reply_comment`, `escalate_comment`. Six tools, and no task tool and no message tool, the same as the
     reviewer's: it has no goal, task or staffed agent to write to, and
     the user reaches it through its console. It resolves no thread and
     submits no review: those stay the reviewer seat's alone.
   - **explainer** — a session of seat `explainer` (044), on a task or on a
     request: `get_diff` and `submit_explanation` (`steps`, each a `title`,
     a `body` and its `anchors` of `path`, `start_line`, `end_line` and
     `side`). Two tools. Its supplement names both, and `list_skills` never lists its skill
     (017 rule 10).

   `get_diff` takes `stat` and `path` on a task as well.
5. A call to a tool outside the seat's list is refused by name rather than
   forwarded. Its wording, and a tool's own refusal or built result string,
   hold to the two readable STE rules (006 rule 11).
6. A tool with no task in scope takes the session's own task, and refuses with
   an instruction to pass one where there is neither.
7. The daemon's 4xx refusal — a transition the task cannot make, a column a
   session is not the agent of — comes back as bad parameters carrying the
   daemon's sentence, not as a server failure.
8. The tool listing carries cache hints (fresh for 0 ms, private to this
   session), because clients of protocol 2026-07-28 reject a listing without
   them and the tools then silently never load.
9. `list_skills` lists only skills that can staff a task agent, and gives the
   name and the one-line summary of each one and nothing else. The document
   is what the agent staffed on the skill reads; an orchestrator choosing
   between skills reads the line. The orchestrator's own skill and the review
   session's stay available through the API and CLI, but are not a task
   staffing choice. `pr-babysit` is a task skill, so it lists beside the
   others. It also leaves out a skill with no document, shipped,
   written, or blank space only: a dropped skill's row stays for the old
   staffing that still names it (017 rule 7) and reads as empty, and the
   catalog never offers it as a fresh choice. A skill with a document,
   shipped or written, still lists.
10. Removed: `read_messages` left the MCP, and the route behind it is gone (018).
11. Removed: `send_message` left the MCP. `post_to_session` writes between the
    seats (039).
12. A value the schema offers is a value the tool takes. The schema an agent
    reads is derived from the parameter types, and the value it sends back is
    deserialized from them, so a spelling set on one of the two alone offers
    a word and then refuses it.
13. Readiness and draft promotion have no seat tools. The daemon owns both (026 rule 27).
14. Every tool result is compact JSON on one line. It leaves out each
    object field whose value is `null`, an empty array or an empty object, at
    every depth; `false`, `0` and a string stay. A write answers a short
    acknowledgement, not the full task or goal:
    - `complete_step`, `fail_step`, `fail_task`, `retry_task` and
      `cancel_task` answer the task's `id`, `status` and `step`.
    - `create_task` and `update_task` answer the same three, and for each
      agent its `step`, `model`, `effort` and `skills`. `create_task` adds
      the `host` of the task: the one it names, or the one the daemon picked.
    - `open_pull_request` answers the task's `id`, `status`, `step` and
      `pr_url`.
    - `submit_explanation` answers the `status` of the explanation.
    - `complete_goal` answers the goal's `id` and `status`.
    - `write_plan` answers the new `revision` and its `problems`, each with its
      `line` and `message`. `read_plan` answers the `revision`, its `author`, the
      `approved_revision`, the `problems` and the `text`. Both keep a `null` and an
      empty `problems`, which says that the user can approve the document.

    A tool description that names an empty field says it is left out: a model
    with no rank has no `rank` field.
15. Every tool description says, in this order and only where the tool
    needs it: what the tool does, when to call it and when not, the field
    the agent fills by name, and what the result holds. It stays under 300
    characters, since five seats read their listing on every session and
    small local models read it too. A parameter text says what the value
    is and where it comes from. So `complete_step` and `fail_step` say "in
    `reason`", `get_comment`, `reply_comment` and `resolve_thread` say "by
    its `comment_id`", `get_pull_request` says to call it on a task only
    after `open_pull_request`, `submit_review` says to call it once every
    round and that a round with nothing new sends an empty `body` and no
    `comments`, so nothing is posted
    (`tools.rs::submit_review_names_the_quiet_submit`) and that a call
    refused for a path or line outside the diff is corrected and called
    again (same test), `complete_step`,
    `fail_step` and `fail_task` end on "End your turn after this call."
    (`mcp.rs::each_shared_rule_is_written_in_its_owner_alone`), every write of rule 14
    names what it returns, and `get_task`, `list_tasks`, `get_pull_request`
    and `list_comments` name the fields of their result. The ticket format
    stays the `orchestration` skill's: `create_task` points to "the ticket
    your skill lays out" and restates no section. The `Priority` doc
    carries the three ranks of the `pr-reviewer` skill in its words. These
    came from the refusals real sessions got: `complete_step` with no
    `reason`, `get_comment` with no `comment_id`, `get_pull_request` on a
    task with no request.
16. `escalate_comment` takes a `comment_id`, `rc-<n>` or `ic-<n>`, and a
    short `reason`. It posts the trimmed reason to
    `POST /v1/pull-requests/{id}/comments/{comment_id}/escalate` (026
    rule 15), and refuses an empty reason before any call. The call
    posts no comment on the forge. The agent seat, the keeper seat and the
    reviewer seat list it beside their request tools. The orchestrator seat
    does not list it. The reviewer seat calls it on a thread its own review
    opened, and the daemon refuses any other comment (026 rule 15, 029
    rule 11). The user sees the thread in Needs attention (031 rule 17).
17. `create_task` takes an optional `host`: `local` or the `name` of a `ready` host.
    The tool sends it as `CreateTaskRequest.host` (001 rule 17). A call with no `host`
    sends none, so the daemon places the task when it can start (037 rules 128 to 134),
    and the answer gives no host name until then. The daemon refuses
    a named host that cannot run the task (037 rule 95), and a create that no host can
    run (037 rule 132). The tool gives that refusal.
18. For legacy mirrors, the daemon routes `update_task`, `retry_task`, `cancel_task` and
    `switch_session` for a sent far task to its host. A host that is not
    `ready` refuses the write by name and status. A task still held by its
    dependencies is changed on the goal's daemon. Linked goals close with
    their origin goal, including after a host returns (001 rules 20 and 21).

19. A remote task's `get_task` reads its saved workflow columns from the task context (012).
    It requires no worker goal. Local and legacy tasks continue to read their goal columns.

20. Existing source MCP task tools also operate through references for new remote tasks (037 rules 102 through 110).
    Tool addresses retain the task ID and worker staffing IDs. Source dependency control failures remain visible through source reads.

21. A task agent can start its MCP server with a task ID and no goal ID.
    `get_task` uses the task's saved `steps` for a goal-less task, without fetching a goal.
    Its step tools retain their usual gates and permissions.
    `post_to_session` refuses an orchestrator recipient for a goal-less task.
    MCP `create_task` still requires the orchestrator's goal and creates only goal tasks.
22. The agent of a task with no workflow calls `complete_step` and `fail_step` with no column (001 rule 26).

23. The orchestrator and task agent seats offer `set_title`. It takes
    a `title` and infers the goal or task ID from the session. It calls
    the corresponding title route in 012 and returns the item's ID and
    title. The daemon enforces which title the session can replace.

## Acceptance criteria

- Rule 23: `mcp.rs::every_seat_has_the_tools_its_playbook_names_and_no_others`
  proves tool visibility. `tools.rs::set_title_sends_the_title_to_the_session_subject`
  proves the request for each owning seat.

- Rule 22: `standalone_tasks::a_task_with_no_workflow_is_finished_by_its_agents_complete_step`, `standalone_tasks::a_failed_task_with_no_workflow_runs_again_after_a_retry`.

- Rule 21: `standalone_tasks::saved_columns_run_without_a_goal_and_cleanup_after_finish`.
  `tools.rs::reading_a_goal_less_task_uses_its_saved_columns_without_reading_a_goal` proves the MCP read.

- Rule 18: far writes, session switches, held tasks, host refusals and linked
  goal endings are checked by the tests for 001 rules 20 and 21.

- Every launch hands the agent the `ariadne mcp serve` server and the
  session context it reads
  (`adapters.rs::a_spawn_plans_a_new_session_briefed_and_pinned`,
  `::every_launch_carries_the_session_context`).
- The explainer reads its change and submits its steps
  (`tools.rs::the_explainers_tools_read_its_change_and_put_its_steps`), and is
  told to ask nothing
  (`mcp.rs::the_explainer_seat_reads_a_task_or_a_request_and_is_told_to_ask_nothing`).
  Its supplement names both calls
  (`defaults.rs::a_supplement_is_picked_by_its_skill_and_its_seat`), and the skill catalog leaves its skill out
  (`tools.rs::the_skill_catalog_excludes_orchestrator_only_skills`).
- `list_models` holds only the models an agent can be staffed on, narrowed to
  an `agent_id` on request
  (`tools.rs::the_catalog_an_agent_sees_holds_only_the_models_it_can_be_staffed_on`).
- The catalog reaches the orchestrator with the efforts on it
  (`tools.rs::the_catalog_reaches_the_orchestrator_with_the_efforts_on_it`), and
  with the rank of each model and what that rank means, under a description
  that names the two ends of the ladder
  (`tools.rs::the_rank_of_each_model_reaches_the_orchestrator`).
- `move_task` posts its host to the move route and answers the task's id,
  host and status (`tools.rs::a_moved_task_answers_its_new_host`).
- Every seat has the tools its playbook names and no others
  (`mcp.rs::every_seat_has_the_tools_its_playbook_names_and_no_others`), and
  every allowed tool is one the router actually serves
  (`::every_allowed_tool_is_one_the_router_serves`).
- `create_task` and `update_task` take `agents` alone, one per column, and a
  created task is pinned to what the orchestrator named
  (`tools.rs::a_workflow_task_staffs_one_agent_for_each_column`,
  `::a_created_task_is_pinned_to_what_the_orchestrator_named`,
  `::an_edit_takes_default_for_the_effort_and_refuses_it_as_a_model`).
- The agent seat lists its seventeen step tools and nothing of a review
  (`mcp.rs::the_agent_seat_lists_its_step_tools_and_nothing_of_a_review`).
- `escalate_comment` posts its trimmed reason to the escalate route of the
  comment, and refuses an empty reason with no call
  (`tools.rs::escalating_a_comment_posts_its_reason_to_the_escalate_route`).
  The agent, keeper and reviewer seats list it
  (`mcp.rs::the_agent_seat_lists_its_step_tools_and_nothing_of_a_review`,
  `::the_pull_request_keeper_seat_lists_its_tools_and_no_task_or_message_tool`,
  `::the_pull_request_reviewer_seat_lists_its_tools_and_no_task_or_message_tool`).
- Step calls post their bodies to the complete and fail routes
  (`tools.rs::step_tools_post_their_bodies_to_the_step_routes`), and
  `complete_step` sends `no_change` only where the agent sets it
  (`::complete_step_posts_no_change_only_where_it_is_set`).
- `complete_step`'s description names the column report's five fields in
  order and its line cap; `fail_step`'s description names the return
  report's finding fields, and its `no_change` field says when nothing is
  left to land and asks for the base commit that holds the work
  (`tools.rs::complete_step_and_fail_step_define_their_reports`). No
  description runs past 300 characters
  (`tools.rs::no_tool_is_described_at_length`).
- `switch_session` is offered to the orchestrator alone
  (`tools.rs::switch_session_is_offered_to_the_orchestrator_alone`), posts
  the pin to the session's switch endpoint
  (`::switch_session_posts_the_pin_to_the_switch_endpoint`), and refuses
  `default` as a model (`::switch_session_refuses_default_as_a_model`).
- Every session is told how Ariadne is reached
  (`mcp.rs::every_session_is_told_how_ariadne_is_reached`), only the
  orchestrator is told to ask, and a column's agent is told to work alone
  and ask only where the task cannot go on without the answer, and every
  seat is told to ask with the question tool of its own client, the
  orchestrator for every question and never in its turn text, every other
  seat in its turn text where it has none, with the recommended option first
  (`::only_the_orchestrator_is_told_to_ask`), and no session is told of a
  conversation (`::no_session_is_told_of_a_conversation`).
- Every session is told to load a deferred tool before it calls it
  (`mcp.rs::every_session_is_told_to_load_a_deferred_tool_before_it_calls_it`).
- Each seat's instructions hold its seat text and its skill index, after
  the session rules, with the supplements between the two
  (`mcp.rs::each_seat_is_told_its_seat_text_and_its_skill_index_after_the_rules`),
  and the launcher hands the server the supplements and the index
  (`adapters.rs::a_pull_request_session_tells_its_mcp_server_the_request_and_no_goal`,
  `it/prompts.rs::a_review_columns_agent_is_launched_with_the_code_review_supplement`).
- The header names the seat and no id, and only the agent, reviewer and
  keeper seats get the check block
  (`mcp.rs::the_header_names_no_id_and_only_checking_seats_get_the_check_block`).
- The tool texts read exactly so
  (`mcp.rs::the_tool_texts_read_as_the_spec_words_them`):
  - `list_tasks` says "as a summary".
  - `list_models` says "an agent", not "a slot".
  - `open_pull_request` says it "returns" the URL, not "answers" it.
  - The `post_to_session` `body` doc is "The whole post. Write it so that the
    recipient needs no follow-up question."
  - The `submit_review` `body` doc starts "Start with `Reviewed <sha>.` on
    its own line."
  - The `Priority` doc is "The rank: P0 is a critical risk to behavior,
    data or security. P1 is a proven defect, an unmet requirement or a rule
    violation. P2 is an optional improvement."
- Asking the user, the end of a turn, the check block and the trailer rule
  are each written in their owner alone
  (`mcp.rs::each_shared_rule_is_written_in_its_owner_alone`).
- The shared rules stay small (`mcp.rs::the_shared_rules_stay_small`).
- Every text the server hands an agent — instructions and tool descriptions —
  is Simplified Technical English
  (`mcp.rs::every_text_the_server_hands_an_agent_is_simplified_technical_english`).
- The agent's request tools find the request its task opened, then call its
  routes
  (`tools.rs::the_agents_request_tools_call_the_routes_of_the_request_its_task_opened`),
  and say to open one where there is none
  (`tools.rs::an_agent_with_no_request_is_told_to_open_one`).
- The first lookup that finds the request keeps its id, and a lookup that
  finds none keeps nothing
  (`tools.rs::a_found_request_id_is_kept_and_no_later_tool_looks_it_up`,
  `::a_lookup_that_finds_no_request_is_made_again`). A review or keeper
  session makes no lookup
  (`tools.rs::the_pull_request_reviewer_tools_call_the_routes_of_the_sessions_request`).
  `get_pull_request` reads the request, then the repository and the session
  (`tools.rs::the_agents_request_tools_call_the_routes_of_the_request_its_task_opened`),
  and starts the last two reads before either is answered
  (`tools.rs::the_repository_and_session_reads_start_before_either_is_answered`).
- The pull request reviewer seat lists its eleven tools and no task or
  message tool
  (`mcp.rs::the_pull_request_reviewer_seat_lists_its_tools_and_no_task_or_message_tool`);
  its diff, review, report, resolve and escalation call the routes of the
  session's request
  (`tools.rs::the_pull_request_reviewer_tools_call_the_routes_of_the_sessions_request`).
- A review session's MCP server is told the request, and the seat decides
  its tools: a goal and task in its environment give it no task tool
  (`adapters.rs::a_pull_request_session_tells_its_mcp_server_the_request_and_no_goal`).
- The pull request keeper seat lists its six request tools and no task or
  message tool (032)
  (`mcp.rs::the_pull_request_keeper_seat_lists_its_tools_and_no_task_or_message_tool`).
- A refused call reaches the agent in the daemon's words
  (`mcp.rs::a_refused_call_reaches_the_agent_in_the_daemons_words`), and the
  refusal naming a tool outside the seat's list is itself Simplified
  Technical English (`mcp.rs::the_seat_refusal_is_simplified_technical_english`).
- The skill catalog excludes orchestrator-only and review-session skills,
  lists `pr-babysit` as a task skill, and gives a name and a
  summary per skill and nothing else
  (`tools.rs::the_skill_catalog_excludes_orchestrator_only_skills`). It also
  excludes a skill with no document, shipped or written, or one of blank
  space only, while a skill with a real one still lists
  (`tools.rs::the_skill_catalog_excludes_a_skill_with_no_document`).
- Every refusal a tool builds, and every result string it writes in place
  of the daemon's own JSON, is Simplified Technical English
  (`tools.rs::every_refusal_and_result_string_is_simplified_technical_english`).
- No seat lists `wait_for_user`, `withdraw_wait_for_user`, `send_message` or
  `read_messages`, no shipped text names one, and a call to one is refused
  by name
  (`mcp.rs::no_session_text_names_a_tool_that_left_and_a_call_to_it_is_refused`).

- A result is compact and drops empty fields at every depth
  (`tools.rs::a_result_is_compact_and_drops_empty_fields_at_every_depth`);
  a write answers its short acknowledgement
  (`tools.rs::a_write_answers_a_short_acknowledgement`,
  `::a_created_task_answers_its_standing_and_its_staffing`,
  `::every_other_write_answers_a_short_acknowledgement`), and a model
  with no rank has no `rank` field
  (`::the_rank_of_each_model_reaches_the_orchestrator`).

- `list_tasks` reads every page of `GET /v1/tasks?goal=<goal id>`, then each
  task on `GET /v1/tasks/{id}`. It returns `goal_steps`, the goal columns
  once, and `tasks`, oldest first. Each task holds `id`, `title`,
  `status`, `step`, `depends_on`, `branch`, `pr_url`, `reason`, `stalled`
  and `agents`, with each agent as `get_task` gives it. It holds no
  `description`, `usage`, timestamps or goal columns
  (`tools.rs::listing_tasks_gives_the_goal_columns_once_and_task_summaries`).
- `get_task` gives the task with `goal_steps` and without `usage`,
  `created_at` and `updated_at`. A `null` `pr_url`, `reason` or
  `merge_commit` is no field, by the result format above
  (`tools.rs::reading_a_task_drops_usage_and_timestamps`).
  A remote task uses `execution_context.workflow.steps` for `goal_steps` without fetching a worker goal
  (`tools.rs::reading_a_remote_task_uses_its_saved_columns_without_reading_a_goal`).
- `list_hosts` gives `name`, `status`, `sync.state`,
  `sync.missing_repositories`, `stats`, `pressure`, `held` and `held_reason`
  of each host in the order of `GET /v1/hosts`, and nothing else; `list_models` with a `host` reads that host's models
  (`tools.rs::the_hosts_and_the_models_of_a_host_reach_the_orchestrator`).
- `list_hosts` is in the orchestrator seat alone
  (`mcp.rs::every_seat_has_the_tools_its_playbook_names_and_no_others`).
- Seat lists include readiness for agents and keepers alone:
  `mcp.rs::every_seat_has_the_tools_its_playbook_names_and_no_others`.
- Rule 17: `create_task` offers `host`, sends the host it is given, and sends none
  where it is given none
  (`tools.rs::a_created_task_passes_its_host_to_the_daemon`).
- Rules 4 and 14: `read_plan` reads the plan document of the goal and answers
  its revision, author, approved revision, problems and text
  (`tools.rs::the_plan_is_read_with_its_revision_and_its_problems`).
  `write_plan` sends the text on its base revision, and answers the new
  revision and each problem, an empty list too
  (`tools.rs::the_plan_is_written_on_its_base_revision`).
- Rule 14: `create_task` answers the host of the task
  (`tools.rs::a_created_task_answers_its_standing_and_its_staffing`).

## Sources

`crates/ariadne-cli/src/commands/mcp.rs`,
`crates/ariadne-cli/src/commands/mcp/tools.rs`.

Initialization uses rmcp's `ServerConfig` for the instructions and tool
capabilities returned by `get_info`.
