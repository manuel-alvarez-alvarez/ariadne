## MODIFIED Requirements

### Requirement: Auto-merge request
For an open GitHub task request in a `request-merged` column that is not a draft
and whose head has no failed check, an enabled setting SHALL make the daemon
request `enablePullRequestAutoMerge` once with `SQUASH` and the request title as
`commitHeadline`. While the request is a draft, the daemon SHALL make no
auto-merge request and SHALL NOT spend its attempt.

#### Scenario: A pending head
- **WHEN** the head of such a request has pending checks
- **THEN** auto-merge is armed once

#### Scenario: A failed head
- **WHEN** the head of such a request has a failed check
- **THEN** auto-merge is not armed

#### Scenario: A mutation that GitHub confirms
- **WHEN** GitHub does not confirm the mutation
- **THEN** the daemon does not take auto-merge as accepted

#### Scenario: A draft
- **WHEN** the request is a draft
- **THEN** GitHub is not asked, and the task has no auto-merge error event

#### Scenario: A draft that is marked ready
- **GIVEN** a draft that the daemon did not ask auto-merge for
- **WHEN** a read shows the request out of draft
- **THEN** auto-merge is armed once
