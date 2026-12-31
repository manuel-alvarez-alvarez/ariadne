# Rules of http-api-event-stream-and-usage

Each row maps a rule of `specs/012-http-api-events-and-usage.md` to the requirements of
`openspec/specs/http-api-event-stream-and-usage/spec.md` that hold it. The main requirement of
the rule comes first. A requirement that two rules state is in the row of each
one.

The old spec conflicts with itself, with the code or with another spec in these
places.

- Acceptance says the learned permission routes refuse `POST` with 405. Rule 26
  and the code accept `POST /v1/permissions/learned`. The capability keeps each
  statement.
- Rule 13 cites rule 31 of spec 022, which that spec no longer has. No current
  rule number replaces it, so the mark names the whole capability
  `the-ai-permission-mode`.

| Old rule | Requirements |
| --- | --- |
| Behavior: 1 | Unix socket of the daemon<br>Mode of the unix socket<br>TCP address for the desktop app<br>Refusal of a non-loopback TCP address<br>Host of a TCP request<br>Origin of a TCP request<br>Allowed origins<br>Origin check on the unix socket<br>Host of a request on the unix socket<br>CORS of the daemon |
| Behavior: 2 | Source of the API types<br>Endpoints in the OpenAPI document<br>Redirect of the docs route<br>Swagger UI of the docs route<br>Document of the Swagger UI<br>Forge webhook ingress |
| Behavior: 3 | Refusal envelope<br>Sentence of a refused transition<br>Unknown field in a request body<br>Name of the unknown field<br>Unknown field in a response<br>Workflow of a goal request<br>Workflow of a goal answer<br>Agents of a task request<br>Column of a task<br>No landing on a task<br>Form of a merge commit in a request<br>Request URL of a task<br>Request URL of a task with an operation<br>Stored request URL of a task with an operation<br>Stacked dependencies of a task<br>Absent stacked dependencies |
| Behavior: 4 | Fat event of each write<br>Transition in a task event |
| Behavior: 5 | Format of the stream<br>Heartbeat at the start of the stream<br>Filters of the stream<br>Resync of a client that lags<br>Close of a lagging stream<br>Posts of a source daemon |
| Behavior: 6 | CORS of the daemon<br>Refused Host or Origin<br>No CORS headers on a refusal |
| Behavior: 7 | Session events on the stream<br>Frame of an agent event<br>Whole agent event in the listing |
| Behavior: 8 | HTTP access to a session<br>Switch route of a session<br>Console routes of a session<br>Trajectory routes of a session<br>Terminal WebSocket of a session<br>Messages of the terminal WebSocket<br>No access to the terminal of an agent<br>No endpoint for agent reports<br>Session listing<br>Far sessions in the session listing<br>Fields of a session page<br>Fields of a session entry<br>Column of a session entry<br>Host of a session<br>Daemon of a session and a task<br>Fields of the session query<br>Absolute path of the directory filter<br>Match of the directory filter<br>Title filter<br>Activity bounds<br>Default activity window<br>Removal of the window<br>Live sessions on the default page<br>Ended sessions on a page<br>Activity that is missing<br>Order of the session entries<br>Limit of a session page<br>Content of a session cursor<br>Page after a cursor<br>Unreadable session cursor<br>Task listing<br>Limit and cursor of the task list<br>Unreadable task cursor<br>Filters of the task list<br>Live tasks filter<br>Fields of a task page<br>Fields of a task row<br>Running field of a task row<br>Usage of a task row<br>Operation of a task row<br>Execution context of a task row<br>Columns of a task row with no goal<br>Agent of a task row with no workflow<br>Absent fields of a task row<br>Absent host of a task row<br>Absent daemon ID of a task row<br>Full task of one read<br>Parts that a task row does not have<br>Size of a task page<br>No routes for unowned conversations<br>Removal of unowned sessions<br>Removal of the session title column<br>Data of owned sessions |
| 9 | Whole record of an ingested event<br>Events that mark a session running<br>Stop event<br>Session end event<br>Permission request event<br>Exhausted session error<br>Other session error<br>No liveness from a wait or an error<br>Events that move nothing<br>Live-only console events<br>Reach of the live-only events<br>Status written last<br>Guard of the status write |
| 10 | Idle report<br>Permission reply |
| 11 | Attention only on an awaited agent<br>Events of an agent that nobody awaits |
| 12 | Events of the current launch<br>Report of an earlier launch<br>Session end of an earlier launch<br>Event that names no launch |
| 13 | Summary of an agent event<br>Summary of a tool call<br>Summary of a tool call update<br>Summary of the words of an agent<br>Summary of a permission reply<br>Relative paths in a summary<br>No working directory in a summary<br>Length of a summary<br>Summary of an unreadable payload |
| 14 | Usage report of an event<br>Malformed usage report<br>Event of a dropped report<br>Absent cache write counter<br>Models and cost of a stop report<br>Usage written during a turn |
| 15 | Usage of each session and source<br>Replacement of the totals of a source<br>Usage of a task and a goal<br>Usage of a column agent<br>Usage of a session with no report<br>Removal of usage<br>Context window of a session<br>Fields of a usage<br>Computed cost of a source<br>Priced tokens of each model<br>Price of a write<br>Stored cost after a price change<br>Reported cost<br>Tokens after a reported cost<br>Cost in another currency<br>Cost of a launch from a saved total<br>Total that the figures hold<br>Test of a carried total<br>Test with no token count<br>Total of a launch with no usage read<br>Repeated test of the total<br>Settled figures of the test<br>Tokens after a report with no usage<br>Cost of a launch from a total by the figures<br>Spend of the earlier launches<br>Session cost of a carried total<br>Cost of a launch below zero<br>Order of the launches<br>Settling of the reported totals<br>Model with no price<br>Source with no cost<br>Total of the costs<br>Answer of a usage write<br>Backfill of past usage<br>Price of the backfill<br>Mark of a backfilled cost<br>Backfill of a model with no price<br>One run of the backfill<br>Data that the backfill keeps<br>Backfill with an agent that does not answer<br>Estimate of a running launch<br>New spend of a running launch<br>Past point of a taken-over launch<br>Unprocessed response in the past counters<br>Order of the lines of a Claude transcript<br>Past usage of a taken-over launch<br>Past usage with no past point<br>Report over an estimate<br>Batched read of goals<br>Batched read of tasks<br>Skills in a batched read |
| 16 | Usage from the transcript<br>Source of transcript usage<br>Total of a Codex rollout<br>Counters of a Codex total<br>Count of a Codex launch<br>Codex total that starts again<br>Repeated Codex total<br>Turn after a repeated Codex total<br>Cache writes of Codex<br>Model of Codex tokens<br>Claude Code transcript<br>Claude requests<br>Price of a Claude request<br>Antigravity transcript<br>Counters of an Antigravity request<br>Price of an Antigravity request<br>Prompt of an Antigravity line<br>No times of the Antigravity lines<br>Floor of a finished Antigravity turn<br>Figure of a running Antigravity turn<br>Spend beyond the Antigravity lines<br>Reads while lines are owed<br>Last read at the end of the agent<br>Floor of the lines<br>Requests of a resumed Antigravity launch<br>Antigravity reader with no transcript<br>Relayed Antigravity launch<br>Cache writes of an Antigravity launch<br>Antigravity launch from before the reader<br>Antigravity prompt with no line<br>Count of a resumed launch<br>Transcript poll<br>Last read of a turn<br>Fallback to the prompt response<br>Usage of one prompt response<br>Counters of a prompt response<br>Turns of a launch in the fallback<br>Totals of the fallback on the stop<br>One report of a launch<br>Price of tokens with no model<br>Price on an AI gateway<br>Cached share |
| 17 | Agent flag listing<br>Replacement of agent flags<br>Flags of an unknown agent<br>Flags at a launch |
| 18 | Log of the daemon |
| 19 | Doctor report |
| 20 | ACP agent listing<br>Refresh of the ACP registry<br>No install on a refresh<br>Warning for a refused index<br>Last good index<br>Probe after a failed index<br>Answer after a failed index<br>Fields of an ACP agent answer<br>HTTPS registry URL<br>Redirect of the registry download<br>Index entry that names a shell<br>Words of an index command<br>Split-string flag of env<br>Rest of the index |
| 21 | Event page<br>Ascending order of events<br>Descending order of events |
| 22 | Cursor after an event<br>Cursor before an event<br>Next descending page |
| 23 | Filters of the event listing<br>Events of a goal |
| 24 | Removal of events<br>Packed payload<br>Unpacked payload<br>One statement for an event row<br>Events of a far task<br>Session ids of far events |
| 25 | AI permission status route<br>AI permission settings route<br>AI permission test route<br>Event of an AI permission change<br>Scope of the AI permission event |
| 26 | Routes of the learned permissions<br>Scope write of a learned permission<br>No create by a person<br>Push of a learned row<br>Repository filter of learned permissions<br>Order of learned permissions<br>Fields of a learned permission<br>Body of a scope write<br>Answer of a scope write<br>Scope write for an unknown row<br>Scope write with a bad scope<br>Event of a new learned row<br>Event of a written learned row<br>Event of a deleted learned row<br>Learned fields of a permission reply<br>Learned fields of an unattended request<br>Learned fields with no row<br>Learned fields in the reply schema<br>Learned values of a family answer |
| 27 | Switch settings of the config<br>Default of automatic switching<br>Shipped exhausted patterns<br>Configured exhausted patterns |
| 28 | Exhausted attention |
| 29 | Routes of agent questions<br>No agent-request route for questions<br>Open questions of a session<br>Schema of a question<br>Questions of an unknown session<br>Answer of a question<br>Content of an answer<br>Result for the agent<br>Second answer to a question<br>Question that is not open<br>Answers of the terminal console |
| Pull request events (026) | Event of changed pull requests<br>Pull requests in memory<br>No request in the pull request event<br>Scope of the pull request event |
| Forge settings events (027) | Event of the forge settings<br>Publication of the forge settings event<br>Scope of the forge settings event |
| Host events (037) | Event of a host<br>Publication of the host event<br>Scope of the host event<br>Host listing |
| AI gateway events (042) | Event of a written AI gateway<br>No key in a gateway event<br>Event of a removed AI gateway<br>Scope of the AI gateway events |
| Explanation events (044) | Event of an explanation<br>Publication of the explanation event<br>Scope of a task explanation event<br>Scope of a pull request explanation event |
| Plan document events (046) | Event of a plan document<br>Scope of the plan document event in the stream |
| Issue events (028) | Event of changed issues<br>Issues not stored<br>No issue in the issue event<br>Scope of the issue event |
| Remote worker task protocol: 1 | Remote task protocol route |
| Remote worker task protocol: 2 | Route of a remote draft<br>Fields of a remote draft<br>Answer of a new remote draft<br>Repeated remote draft<br>Different request for a remote draft<br>Edit of a remote draft |
| Remote worker task protocol: 3 | Authorization of a remote draft<br>Refused authorization<br>No remote drafts from agent sessions |
| Remote worker task protocol: 4 | Execution context of a local task<br>Execution context of a remote task<br>Execution owner<br>Revision of a remote draft<br>Authorized revision<br>Meanings of the task fields<br>Goal id of a remote task<br>Later execution changes<br>No worker goal |
| Remote worker task protocol: 5 | Dependency control capability<br>Worker without the capability |
| Remote worker task protocol: 6 | Route of a dependency failure<br>Draft that a dependency failure fails<br>Audit of a dependency failure<br>Revision after a dependency failure<br>Answer of a dependency failure<br>Replay of a dependency failure<br>Conflict of a dependency failure<br>Dependency failure of a later attempt |
| Remote worker task protocol: 7 | Route of a dependency retry<br>Conditions of a dependency retry<br>Effect of a dependency retry<br>Authorization after a dependency retry<br>Replay of a dependency retry<br>Stale retry revision<br>Agent sessions on dependency operations<br>Unchanged transitions and retries |
| Remote worker task protocol: 8 | References of remote tasks<br>Shapes of the existing task routes<br>Execution context of a source projection<br>Scope of source aliases<br>Stale source snapshot<br>Direct reads of a worker task |
| Task read routes | Types of the task reads<br>Task reads with no session<br>Head and base of a task read |
| Task read routes: 1 | Range of an unmerged task<br>Range of a merged task<br>Range on an unborn base<br>Task with no branch<br>Reads of a review or babysit task<br>Reads of a kept request<br>Commits of a request with no row<br>Fetches for a request with no row<br>Base of a merged request with no row<br>Unknown range of a request |
| Task read routes: 2 | Diff of a task<br>Options of the task diff<br>Diff of an explainer |
| Task read routes: 3 | Tree of a task<br>Base commit of the tree<br>Entries of the tree<br>Fields of a tree entry |
| Task read routes: 4 | File of a task<br>Large file<br>Binary file<br>Text of a symlink<br>Path that names no file |
| Task read routes: 5 | Refused path<br>File read with no path |
| Task read routes: 6 | Reads of commits |
| Task read routes: 7 | Served paths<br>Quoted paths<br>Quoted path in fields and queries<br>Check of a quoted path |
| Titles: 1 | Optional title of a creation<br>Title of a creation response<br>Source of a title |
| Titles: 2 | Title replacement routes<br>Callers of a title replacement<br>Replacement of a fixed title<br>Blank replacement title |
| Titles: 3 | Event of a title replacement |
