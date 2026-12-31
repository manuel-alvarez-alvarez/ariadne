# Rules of models-effort-and-pins

Each row maps a rule of `specs/011-models-effort-and-pins.md` to the requirements of
`openspec/specs/models-effort-and-pins/spec.md` that hold it. The main requirement of
the rule comes first. A requirement that two rules state is in the row of each
one.

| Old rule | Requirements |
| --- | --- |
| 1 | Spelling of a model<br>Split at the first colon |
| 2 | Both halves of a model<br>Refused model strings<br>Request without a model |
| 3 | Request without a model |
| 4 | Agent of the registry |
| 5 | Storage of a pin<br>Split at launch |
| 6 | Effort belongs to its model<br>Pin with no effort<br>Effort set on its own |
| 7 | Default effort<br>Request without a model |
| 8 | Effort checked against its model<br>Efforts of a listed model<br>Listed model with no effort<br>Efforts of an unlisted model |
| 9 | Moving the pin whole |
| 10 | Pin of the orchestrator<br>Pins of the staffed agents<br>Column that shares a session<br>Switch of a shared session |
| 11 | Frozen pin of a session<br>New session on an edited pin<br>Switch moves the pin<br>Switch with a gateway model<br>Same-agent switch<br>Resume after a same-agent switch<br>Cross-agent switch |
| 12 | Agents of the registry<br>Id of a registry entry<br>Pins on installed agents |
| 13 | Form of a registry id<br>Id that spells a CLI name<br>Configured entry over installed<br>First configured entry of an id<br>Rejected registry entries |
| 14 | Probe at startup<br>Refresh of the probe cache<br>Protocol of a probe<br>Session of a probe<br>No prompt in a probe |
| 15 | Rejected agents<br>Degraded agents |
| 16 | Catalog from discovery only<br>Models of an accepted agent<br>Model option with no choices<br>Efforts from the thought level<br>Option named model or effort |
| 16a | Rows of gateway models<br>Id of a gateway row<br>Gateway field<br>No efforts of a gateway row<br>Gateway row replaces an agent row<br>Fixed rank of a gateway row<br>Rank write for a gateway row<br>Batch that ranks a gateway row<br>Gateway row of a ready host only<br>Sync of a gateway rank<br>Ranking of a gateway row<br>No automatic switch with a gateway row<br>Enabled switch of a gateway row |
| 17 | Description and efforts of a model<br>User rank of a model<br>Ladder of the ranks<br>Meaning of each rank<br>Use of the rank sentence<br>Rank in the model list<br>Rank write<br>Null rank<br>Rank of an unknown id<br>Unknown rank<br>Separate storage of ranks<br>Rank across off and on<br>Rank of a new model<br>Rank and the orchestrator<br>Agent not accepted<br>No bare agent in the catalog |
| 17a | Ranking after a refresh<br>Refresh without waiting for the ranking<br>Background ranking<br>Models that the ranking asks about<br>Models that the ranking skips<br>User rank during the ranking<br>Push of a new rank<br>Question of the ranking<br>No flagship or local from the ranking<br>Questions that wait together<br>Time limit of a question<br>Failed question<br>Silent host in the ranking<br>Storage of each answer<br>One ranking at a time<br>Run after a refresh during a ranking<br>Status of the ranking<br>Status with no ranking<br>Ranking event<br>Refresh with no decision model<br>Ranking on a managed host<br>Ranking at a daemon start<br>Ranking and the ai permission mode |
| 18 | Turning a model off<br>Stored subtraction from discovery |
| 19 | Turned-off model in the catalog<br>Manual pin of a turned-off model<br>Turned-off model left out of automation<br>Turned-off models in the desktop picker<br>Switch decides the columns<br>Picker turns the switch on<br>Kept switch of the picker |
| 20 | Work on a turned-off model<br>Effort edit on a turned-off model |
| 21 | Turning off an unknown id<br>Turning off the last model |
| 22 | Pin shape check of the desktop |
| 23 | Sync of model settings<br>Unknown id in a sync<br>Catalog list after a sync<br>Sync that turns off the last model |
| 24 | Batch of model settings<br>Null and absent fields of a batch<br>Unknown id in a batch<br>Answer of a batch<br>Rank in the batch answer<br>Empty or malformed batch<br>Unknown rank in a batch<br>Batch that disables the whole catalog<br>Serialized enabled writes<br>Concurrent writes that disable everything<br>Concurrent writes that keep a model |
| 25 | Ids of the write routes<br>Id that no daemon carries<br>Last-model rule of the local catalog<br>Push of model settings |
