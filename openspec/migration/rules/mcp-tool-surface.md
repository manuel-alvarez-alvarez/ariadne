# Rules of mcp-tool-surface

Each row maps a rule of `specs/013-mcp-tool-surface.md` to the requirements of
`openspec/specs/mcp-tool-surface/spec.md` that hold it. The main requirement of
the rule comes first. A requirement that two rules state is in the row of each
one.

The old spec conflicts with itself or with the code in these places. The
capability keeps each statement.

- Acceptance counts seventeen step tools for the agent seat and eleven tools for
  the reviewer seat. Rule 4 says twelve and eight. The code lists thirteen and
  eight.
- Acceptance says the seat lists include readiness for agents and keepers. Rule
  13 says no seat has it.
- Acceptance says the `no_change` field of `fail_step` says when nothing is left
  to land. In the code, `complete_step` has that field and `fail_step` has none.
- Rule 3 keeps the routes behind the conversation tools. Rule 10 says the route
  behind `read_messages` is gone.

| Old rule | Requirements |
| --- | --- |
| 1 | Spawn of the MCP server<br>Identity from the environment<br>Proxy to the REST API<br>Request sessions<br>Explainer sessions |
| 2 | Header of the instructions<br>No id in the header<br>Session rules of every seat<br>Block of the plain words of a skill<br>Order of the instructions<br>Supplements from the launcher<br>Skill index from the launcher<br>No supplement<br>Load of deferred tools<br>Check block<br>STE and trailer line<br>No repeat of the shared rules |
| 3 | Question rule by seat<br>Questions of the orchestrator<br>Questions of a column agent<br>Questions of a keeper<br>Questions of the explainer<br>No channel in the question rule<br>Question tool of the client<br>Question tool of the orchestrator<br>Turn-text fallback<br>Answer as a tool result<br>No names in the question rules<br>Form of the recommended option<br>No hint or withdrawal<br>No conversation tools<br>No shipped text names a removed tool<br>Conversation routes stay |
| 4 | Seat filtering<br>Five seats<br>Tools of the orchestrator seat<br>Staffing of create_task<br>Fields of a staffed agent<br>Model of every agent<br>Staffing replacement by update_task<br>Default model refused by update_task<br>Catalog of list_models<br>Fields of a listed model<br>Narrowing of list_models<br>Models of a host<br>list_hosts of the orchestrator alone<br>Fields of list_hosts<br>Order of list_hosts<br>Empty values of list_hosts<br>Plan document tools<br>Input of move_task<br>Answer of move_task<br>switch_session<br>Default model refused by switch_session<br>Description of switch_session<br>Supervision tools<br>Tools of the agent seat<br>Twelve tools of the agent seat<br>open_pull_request<br>get_pull_request<br>list_comments<br>get_comment<br>reply_comment<br>Column of a task agent<br>complete_step<br>fail_step<br>End of the turn after a step call<br>Owner of the column report<br>Owner of the return report<br>No restated report fields<br>Live request reads<br>Lookup of the request<br>No request yet<br>Kept request id<br>Empty lookup<br>No lookup in a request session<br>Only the id kept<br>Reads of get_pull_request<br>No thread resolution by agents<br>Tools of the pull request reviewer seat<br>Eight tools of the reviewer seat<br>Diff of a request<br>Diff since a commit<br>Diff statistics of a request<br>Diff of one file<br>URL encoding of the diff query<br>submit_review<br>resolve_thread<br>No task or message tool of the reviewer<br>No approval or merge tool<br>Addition of a reviewer tool<br>Routes of the reviewer tools<br>Tools of the pull request keeper seat<br>Six tools of the keeper seat<br>No task or message tool of the keeper<br>No resolve or review of the keeper<br>Tools of the explainer seat<br>Two tools of the explainer seat<br>Supplement of the explainer<br>Explanation skill left out of list_skills<br>Diff statistics on a task<br>Input of escalate_comment<br>Threads of the reviewer |
| 5 | Refusal of a tool outside the seat<br>STE of refusals |
| 6 | Own task by default<br>No task to take |
| 7 | Refusal of the daemon |
| 8 | Cache hints of the listing |
| 9 | Skills of list_skills<br>Fields of a listed skill<br>Seat skills in the API and CLI<br>Babysit skill in the list<br>Skill with no document<br>Skill with a document |
| 10 | No conversation tools<br>Route of read_messages |
| 11 | No conversation tools<br>Writes between seats |
| 12 | Offered values are taken |
| 13 | No readiness tools |
| 14 | Compact results<br>Left-out empty fields<br>Short write acknowledgement<br>Answer of step and retry writes<br>Answer of staffing writes<br>Host in the answer of create_task<br>Answer of open_pull_request<br>Answer of submit_explanation<br>Answer of complete_goal<br>Answer of write_plan<br>Answer of read_plan<br>Empty values of the plan answers<br>Empty fields in descriptions<br>Fields of a listed model |
| 15 | Order of a tool description<br>Length of a tool description<br>Text of a parameter<br>Reason in the step descriptions<br>Comment id in the comment descriptions<br>Condition of get_pull_request<br>Every round in submit_review<br>Corrected call of submit_review<br>End of the turn in step descriptions<br>Result named by writes<br>Result fields of reads<br>Ticket format of create_task<br>Ranks in the Priority text |
| 16 | Input of escalate_comment<br>Call of escalate_comment<br>Empty escalation reason<br>No comment on the forge<br>Seats of escalate_comment<br>No escalate_comment of the orchestrator<br>Threads of the reviewer<br>Refusal of other comments<br>Escalation in Needs attention |
| 17 | Host of create_task<br>Host sent to the daemon<br>No host given<br>Refusal of a named host<br>Refusal when no host can run<br>Host refusal in the tool |
| 18 | Writes to legacy mirrors<br>Host not ready<br>Held tasks of a mirror<br>Linked goals |
| 19 | Columns of a remote task<br>Columns of local and legacy tasks |
| 20 | Tools on remote tasks<br>Ids in tool addresses<br>Source dependency failures |
| 21 | Start without a goal ID<br>Columns of a goal-less task<br>Step tools of a goal-less task<br>Posts of a goal-less task<br>create_task needs a goal |
| 22 | Task with no workflow |
| 23 | set_title seats<br>Input of set_title<br>Route of set_title<br>Title replacement |
