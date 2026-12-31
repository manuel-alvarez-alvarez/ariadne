# Rules of advisory-failure-diagnosis

Each row maps a rule of `specs/024-advisory-failure-diagnosis.md` to the requirements of
`openspec/specs/advisory-failure-diagnosis/spec.md` that hold it. The main requirement of
the rule comes first. `Introduction` is the text before the first heading.
A requirement that two rules state is in the row of each one.

| Old rule | Requirements |
| --- | --- |
| Introduction | Diagnosis shown beside its error<br>No retry or model switch from a diagnosis<br>Diagnosis keeps the attention |
| Scope | Only the model in use is read<br>No recovery policy informed |
| 1 | Setting of the diagnosis<br>Feature off |
| 2 | Failure considered after its error<br>Error never held back |
| 3 | Conditions of a diagnosis<br>Question of a diagnosis<br>Error that stands alone |
| 4 | One diagnosis at a time<br>Failure during a diagnosis<br>Time bound of a diagnosis<br>Content of a diagnosis request<br>Expired diagnosis<br>Deadline signal of a test |
| 5 | Permission decision aborts a diagnosis<br>Claim freed by an aborted diagnosis |
| 6 | Categories of a diagnosis<br>Invalid diagnosis answer<br>Invalid probabilities |
| 7 | Diagnosis event<br>Fields of a diagnosis event<br>Diagnosis keeps the session status<br>Diagnosis keeps the attention<br>Diagnosis is no activity<br>Diagnosis of a replaced launch<br>Replaced launch diagnosis changes nothing |
| 8 | Diagnosis shown beside its error<br>Line of a diagnosis<br>Diagnosis never in the error text<br>Diagnosis without its error |
| 9 | Shutdown cancels a diagnosis |
| Known gap | No action on a category |
