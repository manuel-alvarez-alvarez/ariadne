# Rules of goal-and-task-lifecycle

Each row maps a rule of `specs/001-goal-and-task-lifecycle.md` to the
requirements of `openspec/specs/goal-and-task-lifecycle/spec.md` that hold it.
The main requirement of the rule comes first.
A requirement that two rules state is in the row of each one.

| Old rule | Requirements |
| --- | --- |
| 1 | Goal statuses<br>Terminal goal statuses |
| 2 | Opening status of a goal<br>Sessions of a new goal<br>Approval of the plan makes the goal active<br>Approval of the plan starts the tasks |
| 3 | Completion of a goal<br>Completion with an unfinished task<br>Cancellation of a goal<br>Reason on the tasks of a cancelled goal<br>No completion by the daemon<br>Completion in one transaction |
| 4 | Task statuses<br>Terminal task statuses<br>Failed task is retryable<br>Status of a task on its columns |
| 5 | Transition table<br>Move from pending to ready<br>Move from ready back to pending<br>Wait of a retried task<br>Move from ready to in progress<br>Finish through complete_step<br>Finish of a merged request<br>Retry of a failed task |
| 6 | Who cancels a task<br>Who fails a task<br>Refusal of a cancellation |
| 7 | Sentence of a refused transition |
| 8 | Transition and audit row in one transaction<br>No move to the same status |
| 9 | Ending reason of a task<br>Ending reason in task inspect |
| 10 | Dependencies gate a task<br>Dependency cycles<br>Blocking dependency<br>Failure from a failed dependency<br>Dependency that waits for a retry<br>Start on the upstream branches<br>Branch of a stacked task<br>Conflict of the upstream branches<br>Reason of an upstream conflict<br>Notice of an upstream conflict<br>Dependencies that keep the wait for finished<br>Failure of a stacked task<br>Request column of a stacked task<br>Reason of a stacked start<br>Stacked upstreams of a task<br>Stacked list keeps the first start<br>Stacked record at an upgrade<br>Empty stacked list<br>Event when an upstream finishes<br>Stacked fields of a moved task |
| 11 | No numbers about the plan |
| 12 | Retry returns to the first column<br>Retry with an unstaffed column<br>Ready task with an unstaffed column |
| 13 | Deletion of a goal |
| 14 | Linked goal on creation<br>Linked object of a goal<br>OpenAPI description of the link<br>No planning for a linked goal<br>Repeated create of a linked goal<br>Repositories of a repeated create<br>Create after an ended linked goal<br>One linked goal for overlapping creates<br>Linked goals at an upgrade |
| 15 | Origin daemon holds dependencies<br>Dependencies in a linked goal<br>Origin task of a task<br>Origin task only in a linked goal<br>One task for each origin task<br>New task in an ended linked goal<br>Task list by origin task<br>Origin task on another host |
| 16 | Base of a linked task branch<br>Remote of the base fetch<br>Gate and diff of a linked task<br>Base of the comparison of other tasks |
| 17 | Task on the goal's own daemon<br>Far task on a named host<br>Task with no host<br>Origin task with no host<br>Move of a task |
| 18 | Host of a task<br>Unreachable host of a far task<br>Pending host of a task<br>OpenAPI description of the task host |
| 19 | Dependencies of a legacy far task<br>Merge of a far task<br>Start after a far dependency<br>Failed dependency of a far task<br>Cancelled far task |
| 20 | Write to a sent far task<br>Mirror of a far write<br>Host of a far write<br>Write to a held far task<br>Switch of a far session |
| 21 | Ending of the linked goals<br>Ending for a down host |
| 22 | Remote worker draft<br>Stable task ID of a draft<br>Goal ID of a draft<br>Source goal on the worker<br>Draft waits for authorization<br>Revision of a draft<br>Revision of an authorization<br>Repeated creation of a draft<br>Repeated authorization<br>Authorization after a cancellation<br>Retry of an authorized task<br>Dependencies of remote execution<br>Recovery of a fenced dependency<br>Transaction of the recovery<br>User transitions unchanged<br>Existing tasks and linked goals |
| 23 | Source references for remote tasks<br>Dependency failure on a worker<br>Existing mirrors |
| 24 | Upgrade that drops the messages<br>Deletion after the upgrade |
| 25 | Task without a goal<br>Required fields of a task without a goal<br>Title of a task without a goal<br>No dependencies without a goal<br>Local task without a goal<br>Far task without a goal<br>Placement of a task without a goal<br>Start of a local task without a goal<br>Null goal ID<br>List of tasks without a goal<br>Task rules without a goal<br>Upgrade that accepts a null goal |
| 26 | Optional workflow<br>Staffing with no workflow<br>Fields of a task with no workflow<br>Launch with no workflow<br>No gate with no workflow<br>Complete step with no workflow<br>Fail step with no workflow<br>Cleanup of a finished task with no workflow<br>Failed task with no workflow<br>Retry and cancel with no workflow<br>Instructions of an agent with no workflow<br>Workflow of a goal task |
| 27 | Optional title<br>Default title<br>Title from an empty description |
| 28 | Provenance of a title<br>Replacement of a supplied title<br>Title of a goal task<br>Protected titles<br>Branch name after a new title |
