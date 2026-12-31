# Rules of the-ai-permission-mode

Each row maps a rule of `specs/022-ai-permission-mode.md` to the requirements of
`openspec/specs/the-ai-permission-mode/spec.md` that hold it. The main requirement of
the rule comes first.
A requirement that two rules state is in the row of each one.

| Old rule | Requirements |
| --- | --- |
| Scope | No installed model |
| 1 | The ai mode value |
| 2 | One settings record |
| 3 | Fields of the settings<br>Fresh settings<br>Settings kept by the upgrade<br>No gateway after the upgrade |
| 4 | Gateway of the own selection<br>Model of the own selection<br>Deleted gateway of a selection<br>Own selection in use<br>Default decision model in use<br>No model in use |
| 5 | Fields of the status<br>Shape of the model in use<br>Model in use in each state<br>Disabled state<br>No gateway question while off<br>Ready state<br>Unavailable state and its causes<br>No reason in another state |
| 6 | Models read at each status<br>Reads of a decision<br>No gateway call before the question |
| 7 | Post of a decision<br>Key of a decision request<br>No redirect of a decision request<br>Failed request on a non-2xx answer |
| 8 | Routes of the settings<br>Event of an accepted update<br>Event of a change of the default |
| 9 | Fields a PUT changes<br>Null selection field<br>Invalid thresholds<br>Refused enable<br>Refused update writes nothing<br>One update at a time<br>Turn of a default change<br>One read of the default for a status<br>Change that does not name enabled<br>Status after a change while on |
| 10 | Refused ai mode while off<br>Unavailable model accepts the mode |
| 11 | Retired configuration keys<br>Retired routes |
| 12 | Settings pushed to every host<br>Each host asks its gateway<br>Push of the own selection<br>Default of each host<br>No enabled field to a host that is on<br>Unavailable model on a host that is on |
| 13 | One score question<br>Normalized permission state<br>Ordered risk tags<br>Decision timeout<br>Tool name of a request<br>Field order of the input<br>Operative field of a named tool<br>Operative field before the cut<br>Operative field of an unnamed call |
| 14 | Selection of an option<br>Shared fallback of a decision |
| 15 | Facts of an AI decision<br>No learned row from a model allow |
| 16 | Test route of the model |
| 17 | Permission cases of the benchmark<br>Derived operations and risk tags<br>Measures of the model outputs |
| 18 | CLI show of the settings<br>CLI change of the settings<br>Doctor report of the state |
| 19 | Failure diagnosis with the model in use |
| 20 | Card of the settings<br>Cleared model on another gateway<br>Model in use on the card<br>Default model on the card<br>Use the default action |
| 21 | Recorded learned row<br>Write of a pushed row by its key<br>Unknown repository of a pushed row<br>Unknown field of a pushed row<br>Pushed row route in the document |
