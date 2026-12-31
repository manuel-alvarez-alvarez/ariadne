# Rules of explanations

Each row maps a rule of `specs/044-explanations.md` to the requirements of
`openspec/specs/explanations/spec.md` that hold it. The main requirement of
the rule comes first.
A requirement that two rules state is in the row of each one.

| Old rule | Requirements |
| --- | --- |
| Scope | No forge comment from an explanation |
| 1 | Subject of an explanation<br>Start of a task explanation<br>Start of a request explanation<br>Answer of a start<br>Start on a kept key<br>Body of a start request |
| 2 | One running explanation for a subject<br>Turns of two starts<br>Answer of an overlapping start<br>No worktree of an overlapping start<br>No session of an overlapping start<br>Overlapping start after another outcome<br>Stored ended explanation |
| 3 | Start by the user only<br>Session start of a far task |
| 4 | Worktree of a task explainer<br>Cut worktree of a task<br>Explainer in the cut worktree<br>Cut worktree in the briefing<br>Cut worktree not recorded on the task<br>Failed cut<br>No worktree after a failed cut<br>Task with no change<br>Task with no known range<br>Worktree of a request explainer<br>Task worktree for a request explainer<br>Directory with no checkout<br>Cut worktree of a request<br>Failed fetch, range or cut of a request<br>No worktree after a failed request start |
| 5 | Pick of the model and the effort<br>Required model of a start<br>Optional effort of a start<br>Refused picks<br>Reason of a refused pick<br>Status of a refused pick<br>Model that the catalog does not list<br>Wait for the pick<br>Pick that the agent does not take<br>No turn after a refused pick<br>Failed explanation of a refused pick<br>Cut worktree of a refused pick<br>No fallback model<br>Model of an AI gateway<br>Meaning of the 202 answer<br>No pin of a task or a review |
| 6 | Pinned commits of a start<br>Change of a task<br>Change of a request<br>Base of a request<br>Pinned commits that do not move |
| 7 | Agent that does not start<br>Failed explanation of an agent that does not start<br>Agent that does not confirm the pick<br>End of an unconfirmed agent<br>Cut worktree of an unconfirmed agent<br>Start after the client closes<br>Wait of the source for a far start |
| 8 | New explainer session<br>Subject named by the session<br>No column agent |
| 9 | Explainer skill only<br>Edit of the explainer skill<br>Reset of the explainer skill<br>Content of the explainer skill<br>Read without writes<br>Text of the explainer seat<br>Supplement of the explainer seat<br>No question from the explainer |
| 10 | One briefing as the first turn<br>Content of the briefing<br>Instruction of the briefing<br>Fenced fields of a request<br>Fenced fields of a review task |
| 11 | Tools of the explainer<br>Refused calls of the explainer |
| 12 | Diff of the pinned commits<br>Other change refused |
| 13 | Submission route<br>Submission from another caller<br>Submission to an ended explanation |
| 14 | Check of the anchors<br>Anchor path not in the change<br>Old path of a renamed file<br>Invalid line range of an anchor<br>Walkthrough with no step<br>Explanation after a refused submission |
| 15 | Accepted submission<br>Status after an accepted submission<br>End of the session after a submission |
| 16 | Failed explanation of a turn with no submission<br>Failed explanation of a dead session<br>Error of a failed explanation |
| 17 | No resume of an explainer<br>Refused resume and switch by the user<br>Explanations of gone processes at a restart |
| 18 | Explainer past the end of its task<br>Removal of the worktree<br>Running explanation at a removal<br>Cleanup of a task with a cut worktree<br>Removal of a cut worktree<br>Cut worktrees at a restart |
| 19 | Explanation gone with its subject<br>Running explainer of a removed subject |
| 20 | Read of the last explanation<br>Read with no explanation<br>Session id of a far explanation<br>Open of a far explainer session |
| 21 | Explanation update event<br>Event of a far explanation |
| 22 | Fields of an explanation<br>Fields of a step<br>Fields of an anchor<br>Body of a start request<br>Model and effort that an explanation ran on<br>Explanation of an old host<br>Subject kinds<br>Explanation statuses<br>Sides of an anchor<br>Step name in the OpenAPI document |
| 23 | Key of an explanation<br>Absent effort in the key<br>Start on a kept key<br>No session for a kept key<br>No worktree for a kept key<br>Read answer after a kept start<br>Event of a kept start |
| 24 | Failed explanation is no entry |
| 25 | Body of a far start<br>Status of a far start<br>Rules on the host of a far task |
| 26 | Shipped explainer skill<br>Template of the explainer skill<br>Whole diff read<br>Read without writes<br>Overview step<br>Later steps<br>Number of steps<br>Size limits of a step<br>Places named in a step body<br>No copied code in a step body<br>Limits of the skill not checked |
