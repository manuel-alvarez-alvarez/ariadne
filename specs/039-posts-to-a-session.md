---
id: posts-to-a-session
status: current
updated: 2026-12-10
areas: [api, daemon, mcp]
commits: []
tests:
  - crates/ariadne-daemon/tests/it/posts.rs
  - crates/ariadne-daemon/tests/it/far_tasks/posts.rs
  - crates/ariadne-daemon/tests/it/acp_console.rs
  - crates/ariadne-daemon/tests/it/questions.rs
  - crates/ariadne-cli/src/commands/mcp/tools.rs
  - crates/ariadne-cli/src/commands/mcp.rs
---

# Posts to a session

One agent, or the orchestrator, puts text straight into the live session of
another, on one host or across hosts, and nothing is stored.

## Scope

In: what a post is, who may send and receive one, what the recipient reads,
each refusal, and posts between the source orchestrator and the agent of a
worker-protocol task on another host (037 rule 101).

Out: the stored message channel and its relay across hosts, which are
gone (018), a forward for legacy mirror tasks (037 rules 96 to 100), questions to
the user across hosts, and the session rules, prompts and skills.

## Behavior

1. A **post** is text for the live session of one recipient. The daemon
   queues it as a prompt in that session and writes no row. Ariadne stores
   no agent message (018).
2. The MCP tool is `post_to_session` (013). The orchestrator seat and the
   agent seat list it. The reviewer and keeper seats do not.
3. It takes `to` (`orchestrator` or a column id), an optional `task_id` and a
   `body`. With no `task_id`, it takes the task of the session. The daemon
   route is `POST /v1/tasks/{id}/posts` with `{"to", "body"}`. The header
   `x-ariadne-session` names the sender.
4. The prompt names the sender: `your orchestrator`, or the column, the task
   id and the task title. It fences the body as data (006 rules 18 and 19).
   It tells the recipient to answer a question with `post_to_session` to the
   address of the sender.
5. A post to a recipient in a turn waits behind that turn and arrives as the
   next turn.
6. A post never answers a pending permission or a pending question of the
   recipient, and does not clear the attention of the recipient.
7. The daemon refuses a post when the recipient's column is not the current
   column of the task, and says so.
8. The daemon refuses a post when the recipient has no live session, and says
   so.
9. The daemon refuses a post to a column that the task does not staff, to a
   task of another goal, and to a legacy mirror task. Each refusal says why.
10. A refusal for a wrong address names each address that works: the
    orchestrator and the current column, each only while its session is
    live, and it says so where none works, never an address that cannot receive. Each refusal
    is a bad request, and the tool returns it as bad parameters with the
    sentence of the daemon (013 rule 7).
11. The daemon refuses a post to the own session of the sender, and says so.
12. The tool description permits a question, an answer or a blocker report
    only. It tells the sender to end its turn after a question, because the
    answer arrives as a new turn.

### Across hosts

13. A post of the source orchestrator to a column of a worker-protocol task
    goes to the worker, at `POST /v1/remote-tasks/{id}/posts` with
    `{"source_daemon_id", "to", "body"}` and no session header. The source
    refuses the post while the host of the task is not `ready`, and says so.
14. The worker applies rules 1 and 4 to 10 to that post, with the source
    orchestrator as the sender. The prompt names `your orchestrator` and the
    answer address `orchestrator`. A refusal of the worker returns to the
    orchestrator as a bad request with the sentence of the worker.
15. The source opens the event stream of each `ready` host with `source` set
    to its persistent daemon ID (012 rule 5). While that stream is open, the
    worker sends each post of its agents to `orchestrator` as a `source_post`
    frame (`{"id", "task_id", "column", "body"}`) on the newest open stream
    of the source, and on no other.
16. The worker refuses a post to `orchestrator` when no stream of the source
    is open, and says so. Its refusals name `orchestrator` as an address only
    while a stream of the source is open.
17. The source puts each `source_post` frame into the live orchestrator
    session of the source goal as the next turn. The prompt names the column
    of the sender, and the id and the title of the task as the source goal
    knows it (037 rule 105). The answer address is that column and task.
18. No daemon holds a post for a later stream or a later `ready`. A post
    arrives one time at most: a reconnect or a `resync` of the stream does
    not deliver it again. A frame for an orchestrator with no live session
    is dropped, and rule 20 tells the sender.
19. A legacy mirror task refuses each post in the two directions: the source
    refuses a post to it, and its host refuses a post of its agent to
    `orchestrator`. Each refusal says that a post does not cross to a mirror
    and names no other tool.

20. When the source drops a `source_post` frame because the orchestrator of
    the source goal has no live session, it sends one notice to the worker,
    at `POST /v1/remote-tasks/{id}/posts` with `dropped` set to the reason
    and `body` set to the dropped body. The worker puts it into the live
    session of the column of the sender as the next turn. The notice says
    that the post did not reach `orchestrator`, gives the reason, quotes the
    dropped body as data, and asks for no answer. It writes no row. The
    source holds no notice: a refusal of the worker drops it, and a
    reconnect or a `resync` makes no second one. A post that reaches the
    orchestrator makes none.

### When a post arrives

21. The daemon that queues a post answers a receipt (`PostReceiptDto`),
    read off the recipient just before the post is queued. `arrives` is
    `now` for a recipient between turns and `after_turn` for one in a
    turn or one that owes a turn, such as its startup prompt. `waits_on` names what holds that turn open until someone answers
    it: `question` for an open question of the recipient to the user,
    `permission` for a permission request that waits for an answer. `note`
    says the same in one sentence, and for a post that waits it tells the
    sender not to post it again. The tool returns the receipt with
    `posted`.
22. The source passes on the receipt of the worker for a post to a worker
    column. `arrives` is `unknown` for a post that goes to the orchestrator
    of the source as a `source_post` frame, and for a worker of an older
    build that answers no body. A tool that reaches a daemon of an older
    build that answers no body returns `posted` alone.

## Acceptance criteria

- A post reaches the live session as a prompt that names the sender, fences
  the body and names the answer address, and writes no row
  (`posts.rs::a_post_reaches_the_live_session_as_a_prompt_and_writes_no_row`).
- A post to an agent in a turn waits behind it and arrives once, as the next
  turn, and its receipt says `after_turn`
  (`posts.rs::a_post_to_an_agent_in_a_turn_waits_and_arrives_as_the_next_turn`).
- A post leaves a pending permission and its attention alone, waits behind the
  blocked turn, and arrives after the console answer; its receipt names the
  permission
  (`acp_console.rs::a_post_leaves_a_pending_permission_and_its_attention_alone`).
- Rule 21: a post to an agent between turns says `now`
  (`posts.rs::a_post_reaches_the_live_session_as_a_prompt_and_writes_no_row`),
  and a post to an agent held by its own question names the question, tells
  the sender not to post again, and arrives once after the answer
  (`questions.rs::a_post_to_an_agent_held_by_its_question_says_it_waits_on_the_question`).
  The tool returns the receipt with `posted`, and `posted` alone from a
  daemon that answers no body
  (`tools.rs::post_to_session_returns_when_the_post_arrives`,
  `::post_to_session_posts_to_the_posts_route_and_says_to_end_the_turn`).
- The orchestrator sends and receives a post
  (`posts.rs::the_orchestrator_posts_and_is_posted_to`).
- A post to a column that is not current, to a column the task does not
  staff, to a task of another goal, to a recipient with no live session and
  to the own session of the sender is refused with its reason
  (`posts.rs::a_post_that_cannot_land_is_refused_with_the_reason`,
  `::a_post_to_a_column_without_a_live_session_names_the_address_that_works`,
  `::a_post_to_an_orchestrator_without_a_live_session_names_the_address_that_works`).
- The tool posts to the route of the task, and its description permits a
  question, an answer or a blocker report and tells the sender to end the turn
  (`tools.rs::post_to_session_posts_to_the_posts_route_and_says_to_end_the_turn`).
- The seats list the tool as rule 2 says
  (`mcp.rs::the_agent_seat_lists_its_step_tools_and_nothing_of_a_review`).
- Rules 13 and 14: the source orchestrator's post reaches the worker column as
  a turn and writes no row, and rule 22: its receipt is the worker's
  (`far_tasks::posts::the_source_orchestrator_posts_to_a_worker_column_as_a_turn`),
  and the worker refuses a column that is not current, not staffed or not
  live with its sentence
  (`::the_worker_refuses_a_post_by_the_local_rules_with_its_sentence`).
- Rules 13 and 18: the source refuses a post while the host is not `ready`
  (`::the_source_refuses_a_post_while_the_host_is_not_ready`).
- Rules 15 and 17: a worker agent's post reaches the source orchestrator as a
  turn that names its column, task id and title, and writes no row
  (`::a_worker_agent_posts_to_the_source_orchestrator_as_a_turn`).
- Rules 16 and 18: the worker refuses a post with no open stream of the
  source, and does not hold it for the stream that opens later
  (`::the_worker_refuses_a_post_while_no_stream_of_the_source_is_open`).
- Rule 18: a reconnect of the stream delivers a post no second time
  (`::a_reconnect_of_the_stream_delivers_a_post_no_second_time`).
- Rule 19: the source refuses a post to a legacy mirror task
  (`::the_source_refuses_a_post_to_a_legacy_mirror_task`), and the host of a
  legacy mirror task refuses a post of its agent to `orchestrator`
  (`posts.rs::a_post_from_a_legacy_mirror_task_to_its_orchestrator_is_refused`).

- Rule 20: a dropped post makes one notice in the session of the sender, and
  a post that reaches the orchestrator makes none
  (`far_tasks::posts::the_source_tells_a_worker_agent_that_its_post_was_dropped`,
  `::a_post_that_reaches_the_orchestrator_makes_no_notice`).

## Known gap

The source drops a notice that the worker refuses, for instance when the
sender has no live session any more, and holds no notice for a later
reconnect.

## Sources

`crates/ariadne-daemon/src/http/posts.rs`,
`crates/ariadne-daemon/src/source_posts.rs`,
`crates/ariadne-daemon/src/far/posts.rs`,
`crates/ariadne-daemon/src/agents/prompts.rs` (`post_briefing`),
`crates/ariadne-cli/src/commands/mcp/tools.rs`.
