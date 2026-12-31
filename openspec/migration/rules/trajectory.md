# Rules of trajectory

Each row maps a rule of `specs/040-trajectory.md` to the requirements of
`openspec/specs/trajectory/spec.md` that hold it. The main requirement of
the rule comes first. `Introduction` is the text before the first heading.
A requirement that two rules state is in the row of each one.

| Old rule | Requirements |
| --- | --- |
| Introduction | No fold in a client |
| Scope | No grouping by the daemon |
| 1 | Lane and facts columns<br>Columns that a query reads<br>No payload in a query<br>Migration of the columns |
| 2 | Lane of an event<br>Events of the session's lane |
| 3 | Facts of an event<br>No content of an attention step in the facts |
| 4 | Columns derived at insert<br>Call id of a stored call update<br>State of an abandoned call |
| 5 | Fill of the old rows |
| 6 | Fill that runs once<br>Fill again for a later fact<br>Migrations that run the fill again |
| 7 | Safe stop of the fill<br>Batches of the fill<br>Kept batches of a stopped fill<br>Resume of a stopped fill |
| 8 | Cost of the fill |
| 9 | Open of a turn<br>Id of a turn<br>Prompt of a turn<br>Turn before the first prompt<br>Lifecycle notes before the first prompt<br>Brief of a prompt<br>Brief in the turn<br>Brief as the system prompt<br>Cancelled-turn note apart from the brief<br>Content and text beside the brief<br>Brief of an earlier prompt |
| 10 | Turn that an event joins<br>Lifecycle note during a turn<br>Lifecycle note between turns |
| 11 | Running state of a turn<br>Turn ended by a stop<br>Stop reason of a turn<br>Turn ended by a session error<br>Turn ended by a session event or a prompt |
| 12 | No streaming after the turn end<br>Open calls at the turn end |
| 13 | Content of a closed turn<br>Earlier steps of a closed turn<br>Form of a question step<br>Answers of a question step<br>Form and answers on every path |
| 14 | Steps of a running turn<br>Newest running tool title<br>Snapshots and updates carry the tool title<br>No running tool title |
| 15 | Answer of a turn<br>Answer step of a turn<br>Step of a user message<br>No turn for a user message<br>User message as no answer<br>No source on agent messages |
| 16 | Attention of a turn<br>Attention limits on every path<br>Refill of the attention<br>One revision for an event and its refill<br>Row filled by a successful load<br>Failed load of a refill<br>Count of the attention past the limits<br>Steps route for the attention left out<br>Answered step out of the attention<br>Notices of a turn<br>No info note in the notices<br>Count of the notices past the limit<br>Compaction in the notices<br>Change of a compaction in the notices<br>Id of a notice step<br>Steps route for the notices left out<br>Notice limit on every path<br>No notice in the attention |
| 17 | Lane of the activity of a turn<br>Counts of the activity |
| 18 | Id of a step<br>Item id of a message or a thought |
| 19 | Open of a streaming step<br>Later chunk of a run<br>Stored whole of a run<br>End of streaming of a run<br>Streaming ended by another event<br>Late chunk |
| 20 | Id of a streamed run<br>Run without an item id<br>Whole of a run without an item id |
| 21 | Step of a tool call<br>Changes of an open call<br>Detail revision of a change<br>Update with no open call<br>State of an abandoned call<br>Pending call in its row<br>Call that waits for permission<br>New open of a running call |
| 22 | Fields that an update omits<br>Cold read of a call<br>Payloads of a call in a cold read<br>Preview of a call<br>Diff stat of a call<br>Locations from the diffs<br>Diff counts on a row<br>Path subject in the working directory<br>Path subject below home<br>Line number of a subject<br>Title of an MCP call<br>Raw data of a call detail<br>Cleanup of a command preview |
| 23 | Step of a permission request<br>Call that a permission asks about<br>Reply to a permission<br>Removal of an allowed Ariadne tool step<br>Request that the daemon answers itself<br>No attention for an answered request<br>Call of a request that the daemon answers<br>Print of an answered request |
| 24 | Step of a question<br>Text of a question step<br>Close of a question step<br>Other field of a choice<br>Keys of an other answer<br>Stored text of an other answer<br>Empty other value<br>Legacy request with a question<br>Legacy request with no question |
| 25 | Step of a session error<br>Diagnosis of an error<br>Errors counted from the head<br>Error payloads of a read |
| 26 | Note steps of session events<br>Warning for a pin fallback<br>Lane of a note<br>Step of a notice<br>Severity of a notice step<br>Severity from the facts of a notice |
| 27 | Step of a compaction<br>Change of a compaction step<br>Summary of a compaction step<br>Newest change of a compaction<br>One compaction step in a lane<br>Turn of a compaction<br>Update of a compaction with no first event<br>Compaction updates of a steps page<br>Compaction updates of a turn read<br>Update from outside the shown turns |
| 28 | Blob URL of a content block<br>Adjacent text blocks |
| 29 | Unknown event kind<br>Event without the fields of a later daemon |
| 30 | Step of a subagent<br>Changes of a subagent<br>Subagents of a snapshot<br>Ended subagent<br>Seed of a subagent in a read<br>Place of the step of a subagent<br>No step for a subagent with no first event<br>Unlisted subagent with no first event |
| 31 | Lane of a subagent event<br>Activity of a subagent |
| 32 | Plan of a lane<br>Plan id on the wire<br>Plan named by its first event<br>Plan names in a read<br>Update of a plan<br>Plan of another type<br>Plan of the old kind<br>Removed plan<br>Removed plan opened again<br>Removed markdown plan<br>Open markdown plan in the consoles<br>Plan change op |
| 33 | Session from the row<br>Session patch of an update event<br>Running turn of the session<br>Idle status with no running turn<br>Row unchanged by the idle reading<br>Display state in the session<br>Read of the display state after the follow<br>Send now of the session<br>Prompt capabilities of the session<br>Live display state update<br>Patch of a display state change<br>Staffing fields from the row<br>Patch of a staffing change<br>Seat and step of the session<br>Agent of the session<br>Model of the session<br>Effort of the session<br>Model with no option<br>Effort with no option<br>Host of the session<br>Host unchanged under a hub<br>Grouped values of a config option<br>Value of an option that is not text<br>Commands of the agent<br>Stored command list of an earlier daemon<br>Reported empty command list<br>Stored command list in a cold read |
| 34 | Events and heads of the fold<br>One path for the index of a turn<br>Steps from full events<br>Opener of a step in the index<br>Newest change of a step in the index |
| 35 | Pairs outside the held turns |
| 36 | Payload budget of a read |
| 37 | Newest event of a read |
| 38 | Order of the loaded rows<br>Budget of the turn wholes<br>Turn whose whole does not fit<br>Newest turn over the budget<br>Budget left for the other rows<br>Size of the largest whole |
| 39 | Older turns with attention in a read |
| 40 | First event from before the shown turns |
| 41 | Snapshot route<br>Turns of a snapshot |
| 42 | Page of older turns<br>Close of the last older turn |
| 43 | Subagent query of the trajectory<br>Lane with no turn |
| 44 | Page of a turn's steps<br>Cursor of a steps page<br>Unknown cursor<br>Cursor of a run<br>Page cut short by the budget<br>Close of a paged turn<br>Steps of a subagent<br>Unknown turn |
| 45 | Frames of the trajectory stream<br>Consecutive revisions<br>Turn upsert<br>New snapshot on a reconnect |
| 46 | One hub for each session<br>Same revisions for all subscribers<br>Concurrent first subscribers<br>Resync of a subscriber that falls behind<br>Closed stream after a fall behind<br>End of a hub |
| 47 | Turns that a hub keeps<br>Turns held by heads alone<br>Head-held turn not shown<br>Turn that a later event lets fit<br>Reload that sees what the hub has seen<br>Failed reload<br>Refused reload |
| 48 | Routes of a remote session<br>Host name through the forwarder |
| 49 | Call detail route<br>Events of a call detail<br>Open calls at the turn end<br>Payloads of a call detail<br>Detail revision of a call detail<br>Pending call in a call detail<br>Call that opens after its turn |
| 50 | Typed detail of a call<br>Later field of a call<br>Command detail<br>Command directory from the terminal<br>Kept part of a long output<br>Truncated flag of a long output<br>Output cut by the runtime<br>Code fence of a command output<br>Line endings of a command output<br>Replaced progress in a command output<br>Line breaks of a command output<br>Diff detail<br>Unified text of a diff<br>File detail<br>Numbered wrapper of a read<br>Notice in a read output<br>Read text in no wrapper<br>First line of a text in no wrapper<br>Search detail<br>Fetch detail<br>Terminal of another call<br>Output of a terminal<br>Call that runs in a terminal<br>Text of a call that runs in a terminal<br>Call with no terminal<br>Command output from a terminal and content<br>Generic detail<br>Language of a detail |
| 51 | Output text of a call<br>Raw output with no text<br>Raw data of a call detail<br>No raw data by default |
| 52 | Running call in the detail<br>Unstored progress of a call |
| 53 | Blob route<br>Isolation of a blob response<br>Headers of a remote blob<br>Index of a blob |
| 54 | Unknown item of a detail<br>Unknown blob<br>Item among the step openers |
| 55 | Detail and blob routes of a remote session<br>Forwarded blob bytes<br>Alias in a forwarded blob URL<br>Forwarded raw data |
| 56 | Segments of a turn<br>Lane of the segments<br>Steps of a run<br>Shown steps of a turn<br>Answer beside the segments<br>Leading run of a long turn |
| 57 | Fields of a run segment<br>Call counts by status<br>Call counted by its own step<br>Cursor of a run segment<br>Run with no cursor<br>Times of a run<br>Time of a run with no stored event<br>Open end of the last run |
| 58 | Segments built as steps open<br>Same segments cold and warm<br>Same turns cold and warm |
| 59 | Place of a step<br>Counter of the places<br>Place kept by an update<br>Same place on every path<br>Place of a streamed message<br>Step without a place<br>Order of steps in a console |
