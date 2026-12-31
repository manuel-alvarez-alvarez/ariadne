# Rules of command-line-interface

Each row maps a rule of `specs/014-command-line-interface.md` to the requirements of
`openspec/specs/command-line-interface/spec.md` that hold it. The main requirement of
the rule comes first. A requirement that two rules state is in the row of each
one.

| Old rule | Requirements |
| --- | --- |
| 1 | Each action in both surfaces |
| 2 | Shape of the command tree<br>No agent launch from the tree |
| 2a | Daemon start<br>Daemon stop<br>Daemon restart<br>Daemon status<br>Daemon logs<br>Worker update and maintenance commands |
| 2b | Forge tunnel command |
| 3 | One help shape<br>No endpoint in help |
| 4 | Place of the display flags<br>Display flags only where honored |
| 5 | Hidden finished work |
| 6 | Spelling of a status filter<br>Several statuses on one flag<br>Unknown status value |
| 7 | Model and effort for every agent<br>Required model<br>Usage errors of models and efforts<br>Agent id as typed |
| 7a | Models listing<br>Models show<br>Enable and disable of models<br>Rank of a model |
| 8 | Flag for the empty list |
| 9 | Judgements about a goal from the CLI<br>Workflow of a new goal<br>Staffing of each task from the CLI<br>End of a goal |
| 10 | No task messages command |
| 11 | Task history table |
| 12 | Line of an event<br>Detail of an agent event<br>Detail of a tool call with no summary<br>Detail of a recorded tool result<br>Snapshot of the events command<br>Narrowing of the events snapshot |
| 13 | One line for a failure<br>Recovery commands of an attach failure<br>Envelope in JSON |
| 13a | Success with no body<br>Decode error of a JSON route<br>Envelope of a failed call |
| 14 | Exit code of each failure kind<br>Exit codes in help |
| 15 | Shells with completions<br>Live completion candidates<br>Completion of efforts<br>Installation of completions |
| 16 | Doctor on a daemon that does not start |
| 17 | Version of a tool<br>Old git warning |
| 18 | Orchestrator-only skills in the listing<br>Skill inspection<br>Skill document alone |
| 19 | Doctor report of agents<br>Capabilities in the doctor report<br>Agent verdict of doctor<br>Commands in the agent failure<br>Tool checks of doctor |
| 20 | Doctor sections as tables |
| 21 | Watch of the lists<br>One redraw for one change<br>Filters under watch<br>Redraw escapes on a terminal<br>Watch advertised on four commands<br>Goal list redraws on task changes |
| 22 | One fit for several tables<br>Unknown column<br>Columns of attention<br>Default output of attention<br>Items of attention |
| 23 | One heading style<br>Quiet output of several tables<br>Columns in quiet output |
| 24 | Human mutation output<br>Quiet mutation output<br>Inspect keys<br>Goal inspection of a workflow<br>Reading order of a request inspection<br>Missing session fields<br>Seat of a column agent<br>Subject column of a row<br>Words of a boolean column<br>Empty listings |
| 25 | Agent flags commands<br>Versions in the agent listing<br>Listing of available agents<br>Install, upgrade and uninstall of agents<br>Flags of an agent update<br>Flag value that looks like a CLI flag<br>Agent refresh<br>JSON of an agent refresh |
| 26 | Session listing page<br>Columns of the session list<br>Seat column of the session list<br>Task read for the seat column<br>Filters and pages of the session list<br>Date bounds of the session list<br>End of the session table<br>All pages of the session list<br>All with a cursor<br>JSON of the session list<br>Quiet session list<br>No session discover command |
| 27 | Attach commands<br>Whole id of an attach<br>Far session id<br>Revive of a finished task<br>Full-screen console on a terminal<br>Line protocol when redirected<br>Number answers a permission<br>Session send<br>End of a session that attach revived<br>Revived session at work<br>Second console of a revived session<br>Sessions that attach does not end<br>Typed turns in the logs<br>Folded turn<br>Attention of a folded turn<br>Steps of a log<br>Kind filter of a log<br>Tail of a log<br>Since filter of a log<br>Filters on the attention of a log<br>JSON of a log<br>Follow of a log<br>Older turns at the start of a follow<br>Each item one time<br>JSON of a follow<br>Reconnect of a follow<br>Turns that passed while the stream was down<br>Stored steps after a reconnect<br>Only what was not printed<br>Step before the header of its turn<br>Close after its turn closed<br>Line of a late close<br>Late diagnosis<br>End of a follow<br>Permission number in a piped console<br>Other lines of a piped console |
| 30 | Context window in session inspect<br>No context line with no report |
| 30a | Replaced session in session inspect |
| 31a | Session switch<br>Default values of a switch<br>Default effort of a switch<br>Output of a switch<br>Daemon refusal of a switch |
| 31b | Session resume<br>Relaunch notice of a resume<br>Session kill |
| 32 | AI permission commands<br>Permissions group help<br>Show of the AI permission model<br>JSON of the AI permission show<br>Enable and disable of the AI permission model<br>Set of the AI permission model<br>Use of the default model<br>Flags of a set<br>Only the given fields<br>State after a change<br>Local refusal of a bad threshold<br>Refusal of a model that cannot answer<br>Hint of a disabled model<br>Local writes of AI permission settings<br>AI permission show on every host |
| 33 | AI permission test<br>Tool title of a test<br>Invalid input of a test<br>Output of a test |
| 34 | AI permission model in doctor<br>No failure on the AI permission model<br>Model that doctor judges |
| 34b | Command telemetry<br>Telemetry logs<br>Telemetry switch<br>No prompt in telemetry<br>Flush at exit<br>Periodic export of long commands<br>Telemetry of daemon start |
| 34a | Learned permissions command<br>Columns of the learned list<br>AI column of the learned list<br>Show of a learned permission<br>Scope command of a learned permission<br>Local refusal of a scope<br>Daemon refusal of a scope<br>No add or edit of learned permissions<br>Repository of a learned command<br>JSON of the learned verbs |
| 35 | Query command<br>Query as a listing<br>No stats command |
| 36 | Workflow catalog commands<br>Workflow list<br>Workflow show<br>JSON of a workflow show<br>Document of a workflow write<br>Reset and removal of a workflow<br>Workflow check<br>Columns of a checked workflow<br>Invalid workflow of a check<br>Other refusals of workflow commands |
| 37 | Goal run through a named workflow<br>Default workflow of a repository<br>Completion of a workflow name<br>No landing flag<br>Repository removal |
| 38 | Agent slot of a task<br>Default skills of a slot<br>Staffing update of a task<br>No model flags on a task update<br>No author and reviewer flags<br>No author, reviewer or landing in help |
| 39 | Step column of the task list<br>Step filter of the task list<br>Task inspection<br>Columns in the task history |
| 39a | Task cancel<br>Task retry<br>Task diff<br>Display of a task diff |
| 40 | Task progress in the goal list<br>Goal inspection |
| 41 | Attach to a column<br>Session of the current column<br>Seat values<br>Agent seat of the session list<br>Six statuses of a filter |
| 42 | Review of a request<br>Model of a review ask<br>Required model of a review<br>Attach of a review<br>Stop of a review<br>Stop with asking flags<br>Output of a review command<br>Review again<br>Again with other flags |
| 42a | Search of requests<br>Refresh of requests<br>Return of a refresh |
| 43 | Host selection<br>Host value that looks like an address<br>Host registry of the CLI<br>Help of the host flag |
| 44 | Endpoint of local<br>Endpoint of a named host<br>Unknown host name<br>Host that is not ready<br>Local-only command with all<br>Local-only command with no registry<br>Spelling of a host status |
| 45 | Kind of each command path<br>Command kinds<br>Synced settings that are local only |
| 46 | List on all hosts<br>Failed host of a list<br>Single reads on all hosts kind<br>Merged watch on all hosts<br>Merged watch of attention<br>Followers on all hosts<br>Host name of a followed line<br>Host field of a followed event<br>Host of a log follower<br>Warning for a lost host<br>Failed snapshot of a watched host<br>No second warning for a retired host<br>Other hosts continue<br>No reconnect of dropped hosts<br>Interrupt of the followers<br>Local registry alone<br>Write with all |
| 46a | Form of a list on all hosts<br>Host column of a list on all hosts<br>Display of a list on all hosts<br>One summary of a list on all hosts<br>Attention on all hosts<br>Empty list on all hosts<br>Hints of a list on all hosts<br>JSON of a list on all hosts<br>Joined JSON object<br>Cursors of a list on all hosts<br>Cursor flag with all<br>Limit on all hosts<br>Filter ID that a host lacks<br>Filter ID that no host has |
| 46b | Single reads on all hosts<br>Warning of a failed single read<br>Read of one ID on all hosts<br>Host that lacks an ID<br>ID on two hosts<br>ID on no host<br>Failed host of an ID read<br>Attach on all hosts<br>Blocks of a read that every host answers<br>JSON of a read that every host answers<br>Exit code of a read that every host answers<br>Daemon logs on all hosts<br>Single reads with local alone |
| 47 | Local-only command with a host<br>Local-only commands |
| 48 | Host-owned writes on a named host<br>Host-owned repository commands<br>Synced flags on a named host |
| 48a | Daemon status of a named host<br>Daemon logs of a named host<br>Status and logs of local |
| 49 | Query on a host<br>Query through the local daemon<br>Query on an unknown host<br>Host column of a query<br>Warnings of a query on all hosts |
| 50 | Host list columns<br>Columns selection of the host list<br>JSON of the host list<br>Icon column of a host<br>Host references by name<br>Completion of a host name<br>Completion of an ID on a host |
| 51 | Host reconnect<br>Wait of a reconnect<br>Output of a reconnect<br>Exit code of a reconnect<br>Reconnect of local<br>Reconnect of an unknown host<br>Reconnect with no named host<br>Host flag on reconnect<br>Completion of reconnect |
| 52 | Host add |
| 53 | Host edit<br>Clear flags of a host edit<br>Host edit with no flag |
| 54 | Colors of a host<br>Completion of a host color<br>Color of a host<br>Endpoint of a host<br>Global endpoint before the subcommand<br>Exclusive host flags<br>Icon names of a host |
| 55 | Host removal<br>Completion of host edit and rm |
| 56 | Daemon errors of host commands<br>Error envelope of host commands<br>JSON of host writes |
| 57 | Daemon of host writes<br>Host all of host writes |
| 58 | Host column of the task list<br>Task list with no far task |
| 59 | Unreachable host of a task<br>Task with no host yet |
| 59a | All pages of the task list<br>No pages in the output |
| 60 | JSON of the task list<br>Host fields of the task list JSON<br>Details of a task in JSON |
| 61 | Task host column with all<br>Own host of a task with all<br>Task host in JSON with all<br>Projected task shown once |
| 62 | Goal of task create<br>Task create with no goal<br>Task create in a goal |
| 63 | Repository of a goal-less task<br>Dependencies of a goal-less task<br>Nothing sent for a refused goal-less create |
| 64 | Workflow of a goal-less task<br>Agents of a goal-less task with a workflow<br>Agent of a task with no workflow<br>Wrong agent slots of a task with no workflow |
| 65 | Host of a goal-less task<br>Body with no host<br>Goal-less create with all |
| 66 | Tasks with no goal<br>No-goal with goal |
| 67 | Task move<br>Output of a task move<br>Refused task move<br>Pending task move<br>Completion of a move target |
| 68 | Cost beside the tokens<br>Cost lines of an inspection<br>Spelling of a cost<br>Mark of an estimated cost<br>Empty cost<br>Cost fields in JSON |
| 69 | Optional title of a create<br>Title from the description<br>Title from an issue<br>Required title of a goal task |
