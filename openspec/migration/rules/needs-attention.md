# Rules of needs-attention

Each row maps a rule of `specs/031-needs-attention.md` to the requirements of
`openspec/specs/needs-attention/spec.md` that hold it. The main requirement of
the rule comes first.
A requirement that two rules state is in the row of each one.

| Old rule | Requirements |
| --- | --- |
| Scope | No item for a posted review<br>No item for the viewer's pending review |
| Desktop header: 1 | Attention count in the header<br>Hidden header indicator<br>Retry for a pending or unavailable read<br>Known items of a partial read<br>Retry action of a partial read |
| Desktop header: 2 | Popover of the header indicator<br>Popover after a selected target<br>Meaning of a popover target<br>Escape on the popover<br>Focus after Escape |
| Desktop header: 3 | Data of the popover<br>No poll by the popover<br>Header during a scroll |
| Desktop header: 4 | Attention blocks on the Goals board<br>Header during a scroll |
| Behavior: 1 | Attention route<br>Items of the list<br>Completeness of the list<br>Failed producer |
| Behavior: 2 | Fields of an attention item<br>Open of a target<br>Meaning of producer and reason |
| Behavior: 3 | Grouping on a reliable cause<br>Unknown items stay apart<br>Id from the shared key<br>Parts of the recovery ids<br>Grouping of quota items<br>Item for a descriptor-limit failure<br>Item for a missing forge CLI |
| Behavior: 4 | Evidence of the recovery producer<br>Quota item<br>Grouping of quota items<br>Quota item after automatic recovery<br>Cause in a quota item<br>Same candidates as automatic switching<br>Label of an affected quota session<br>Id of each affected quota session<br>Console links of a quota group<br>Item for a failed task<br>Retry of a failed task<br>Evidence of the orchestrator's answer<br>Edit of a failed task<br>Tag of a failure prompt<br>Record of a confirmed failure<br>Confirmation before the stop event<br>Turn that carried no failure<br>Second failure of a task<br>Cache of told situations<br>Claim of a goal attention delivery<br>Condition to skip a resend<br>Retry of an unconfirmed delivery<br>Fresh read of the confirmed list<br>Last read before the hand-off<br>Lock across the race<br>Queue key after a confirmation<br>Retry after a failed confirmation write<br>Goal with no automatic answer<br>Give-up mark of a goal<br>Stamp of the give-up mark<br>Wedged process of a given-up session<br>Clear of the give-up mark<br>Words of a taskless give-up<br>Wedged flag of a give-up mark<br>Count in a give-up summary<br>Disconnected flag and give-up<br>Item for a descriptor-limit failure<br>Item for another failed task<br>Since of a failed-task item<br>Item for a given-up orchestrator<br>Give-up item beside a failed task<br>Content of an orchestrator give-up item<br>Item for a given-up reviewer<br>Stamp of the reviewer mark<br>Clear of the reviewer mark<br>Request that wants no reviewer<br>Content of a reviewer give-up item<br>Item for a missing forge CLI<br>Other forge fetch errors<br>Error of a disabled integration<br>Item for a signed-out forge<br>Write of the signed-out marker<br>Call of the sign-out check<br>Conclusive credential rejection<br>Forbidden answer<br>Check that proves nothing<br>Store error in the recovery evidence |
| 5 | Item for a signed-out forge<br>Guess of an access item |
| 6 | Events that invalidate the list<br>Events of a mark write |
| 7 | Source of the client items<br>Raw statuses and flags<br>Board badges<br>Facts of a shown item<br>Default section of the CLI<br>Columns of the attention output<br>Target on Desktop<br>JSON output of the CLI<br>Quiet output of the CLI |
| 8 | Incomplete read is not all-clear<br>Table output of an incomplete read<br>Quiet output of an incomplete read<br>Incomplete read on Desktop<br>Title and badge of an unfinished read<br>JSON output of the CLI |
| 9 | Store error in the recovery evidence<br>Pull request that is gone |
| 10 | Registration of a producer<br>Complete producers |
| 11 | Item of a live session<br>Human permission only<br>Idle turn<br>Target of a session item<br>Permission block of an automatic allow<br>Permission block that stays |
| 11a | Answer of a permission in place<br>Id of a permission item<br>Read of a pending permission<br>Display of a pending permission<br>Click on an option<br>Session with no pending permission<br>New read of the trajectory<br>No poll of the trajectory |
| 11b | Item of a session that waits for login<br>Failed login<br>Clear of a login item |
| 12 | No request of the user<br>Routes of the agent requests<br>Migration that drops the requests<br>Typed console input<br>End of a turn<br>Request id of a prompt<br>Kind of a prompt<br>Turn file of the last release<br>Status after an old request event<br>Console block of an old request event |
| 13 | Items of the pull-request producer<br>Request without evidence |
| 14 | Review request item<br>Request that recovery already carries<br>Ask on the row<br>Withdrawn ask<br>Since of a review request item |
| 15 | Request that is ready to merge<br>Use of the readiness evidence |
| 16 | Source of mergeable<br>Merge state of GitHub<br>Draft evidence<br>Unknown mergeability |
| 17 | Item for an escalated thread<br>Seat of an escalation<br>One item for each thread<br>Name of a thread item<br>Stamp of an escalation<br>Content of an escalation item<br>Clear of an escalation item<br>Escalation of a closed request<br>Dismissal of one occurrence |
| 18 | Item for an open question<br>Source of the questions<br>Content of a question item<br>End of a question item<br>Question of a dead or inactive session<br>No second item for a question |
| Individual dismissal | Dismissal of one occurrence<br>Dismissal of an absent item<br>Clients of the dismissal<br>Encoding of the item id<br>Dismissal changes no work<br>Stored facts of a dismissal<br>Dismissals after a restart<br>Shrinking dismissed group<br>Return of a dismissed group<br>Extent of a dismissal<br>Missing items and dismissals<br>Collection during reconciliation<br>Change of the source revisions<br>Eligibility changes of forge reads<br>Return without a client read<br>Occurrence identity<br>Separate pull-request revisions<br>Change to another cause<br>Migration of the cause revisions<br>Legacy revisions<br>Revision of an escalated comment<br>Write that moves a comment revision<br>Dismissal of one thread<br>Dismissal of another cause<br>New escalation of a dismissed thread<br>Attention change event<br>Warning of an incomplete read<br>Rows of a missing read<br>Toast of a removed item<br>Notification history<br>Targets of recovery rows<br>Console links of recovery rows<br>Source of the client items<br>Incomplete read on Desktop<br>Retry action of a partial read<br>Table output of an incomplete read<br>Quiet output of an incomplete read<br>Quiet output of the CLI<br>Raw statuses and flags<br>Item of a live session<br>Question of a dead or inactive session |
| 19 | Item after a planning turn<br>Turn that raises no planning item<br>End of a planning item<br>Plan-ready item<br>Question in a plan-ready turn<br>User save after a plan-ready turn<br>Planning-input item<br>Records that the planning producer reads<br>Text of a planning turn<br>Automatic prompt of planning |
| 20 | Goal-done item<br>Content of the goal-done item<br>End of the goal-done item<br>Goal-done mark after a restart |
