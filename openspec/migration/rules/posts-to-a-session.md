# Rules of posts-to-a-session

Each row maps a rule of `specs/039-posts-to-a-session.md` to the requirements
of `openspec/specs/posts-to-a-session/spec.md` that hold it. The main
requirement of the rule comes first. A requirement that two rules state is in
the row of each one.

| Old rule | Requirements |
| --- | --- |
| 1 | Post<br>Post as a queued prompt<br>No stored message of a post |
| 2 | post_to_session tool<br>Seats that list the post tool<br>Seats without the post tool |
| 3 | Parameters of a post<br>Task of a post<br>Post route<br>Sender header |
| 4 | Sender in the prompt<br>Fenced body of a post<br>Answer address of a post |
| 5 | Post to a recipient in a turn |
| 6 | Post and a pending permission or question<br>Post and the attention of the recipient |
| 7 | Post to a column that is not current |
| 8 | Post to a recipient with no live session |
| 9 | Wrong targets of a post |
| 10 | Addresses in a refusal<br>Refusal as a bad request<br>Refusal as bad parameters |
| 11 | Post to the sender itself |
| 12 | Purpose of the post tool<br>End of turn after a question |
| 13 | Post to a worker column<br>Post while the host is not ready |
| 14 | Rules of a post on the worker<br>Names in the worker prompt<br>Refusal of the worker to the orchestrator |
| 15 | Event stream of a ready host<br>source_post frame |
| 16 | Post with no open source stream<br>orchestrator in worker refusals |
| 17 | Delivery of a source_post frame<br>Prompt of a source_post<br>Answer address of a source_post |
| 18 | No held post<br>Single delivery of a post<br>Frame with no live orchestrator |
| 19 | Post to a legacy mirror task<br>Post from a legacy mirror task<br>Words of a mirror refusal |
| 20 | Dropped post notice<br>Delivery of a dropped notice<br>Content of a dropped notice<br>No stored notice<br>No held notice<br>No notice for a delivered post |
| 21 | Receipt of a post<br>arrives of a receipt<br>waits_on of a receipt<br>note of a receipt<br>Receipt of the post tool |
| 22 | Receipt of a worker post<br>Unknown arrival<br>Tool on an older daemon |
