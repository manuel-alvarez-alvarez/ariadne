# Advisory failure diagnosis Specification

## Purpose

An optional second opinion on why an ACP session's turn failed, shown beside the
daemon's own error.

In scope:

- `ai_failure_diagnosis`
- the classifier that reads a failed turn's error through the AI permission
  model, the model in use of "Own selection in use" and "Default decision model
  in use" in `the-ai-permission-mode`
- the `session.diagnosis` event it may produce
- showing that event's category beside the `session.error` it is about, in the
  console, the CLI and the desktop app

Out of scope:

- what makes a prompt exhausted (`acp-runtime`, "Exhausted prompt")
- the switch a scheduler starts from it (`scheduler-attention-and-watchdogs`)
- which gateway and model answer (`the-ai-permission-mode`, `ai-gateways`)
- progress detection or any other automatic recovery policy

Known gaps:

- The five categories are measured only on a synthetic corpus: real-shaped but not
  production data, and no claim here is made about production accuracy or latency.

## Requirements

### Requirement: No retry or model switch from a diagnosis
A diagnosis SHALL never be a reason to retry or to switch models.

#### Scenario: A temporary category
- **WHEN** a diagnosis says `temporary`
- **THEN** no retry and no model switch follows from it

### Requirement: Only the model in use is read
The diagnosis SHALL read the model in use and nothing else about which gateway
and model answer.

#### Scenario: A diagnosis
- **WHEN** a failure is considered
- **THEN** only the model in use is read

### Requirement: No recovery policy informed
The diagnosis SHALL NOT change or inform progress detection or any other
automatic recovery policy.

#### Scenario: A failed turn
- **WHEN** a diagnosis is recorded
- **THEN** progress detection and recovery act as without it

### Requirement: Setting of the diagnosis
`ai_failure_diagnosis` (`config.toml`, default `false`, and portable: `hosts`,
"Live failure diagnosis") SHALL turn the feature on.

#### Scenario: Default
- **WHEN** `config.toml` does not set it
- **THEN** it is off

#### Scenario: Strict read
- **WHEN** `config.toml` sets it
- **THEN** it is read strictly

### Requirement: Feature off
With `ai_failure_diagnosis` off, nothing in this spec SHALL run: the ACP runtime
behaves exactly as `acp-runtime` describes alone.

#### Scenario: Disabled
- **GIVEN** the feature is off
- **WHEN** a turn fails
- **THEN** there is no diagnosis and the error is as before

### Requirement: Failure considered after its error
On a failed prompt, the daemon SHALL consider it for a diagnosis once the
`session.error` payload is built, recorded and published, `exhausted` and
`exhausted_reason` included, exactly as "Exhausted fields of a session error" in
`acp-runtime` sets them.

#### Scenario: A failed prompt
- **WHEN** a prompt fails
- **THEN** the error is published first, then considered

#### Scenario: A disagreement
- **WHEN** the model disagrees with `exhausted_reason`
- **THEN** the recorded exhaustion and the scheduler's decision stay

### Requirement: Error never held back
The error SHALL never be held back for a diagnosis: nothing about the session's
own end, or about the `exhausted_reason` decision, waits on it.

#### Scenario: A slow model
- **GIVEN** a diagnosis that does not answer
- **WHEN** a turn fails
- **THEN** the error and the session's end do not wait

### Requirement: Conditions of a diagnosis
A diagnosis SHALL be considered only when the AI permission model is on and the
gateway of its model in use exists (`the-ai-permission-mode`).

#### Scenario: No model
- **GIVEN** no selected model
- **WHEN** a turn fails
- **THEN** there is no diagnosis

### Requirement: Question of a diagnosis
The `choice` question SHALL go to the same `<base_url>/systemone`, with the same
key and the same model ID, as a permission decision: the own selection, else the
default decision model.

#### Scenario: A selected gateway
- **GIVEN** the feature and the model on, with an own selection
- **WHEN** a session fails
- **THEN** the question goes to that gateway with its key and model

#### Scenario: The default
- **GIVEN** the feature and the model on, with no own selection
- **WHEN** a session fails
- **THEN** the default decision model is asked

### Requirement: Error that stands alone
A model that is off, has no model in use, or does not answer SHALL leave the
error to stand alone, as it does with the feature off.

#### Scenario: No answer
- **WHEN** the model does not answer
- **THEN** the error stands alone

### Requirement: One diagnosis at a time
At most one diagnosis request SHALL run at a time, daemon-wide, claimed with a
compare-and-swap.

#### Scenario: Two failures
- **WHEN** two turns fail together
- **THEN** one request runs

### Requirement: Failure during a diagnosis
A failure considered while one is already running SHALL be left undiagnosed
rather than queued.

#### Scenario: A busy classifier
- **GIVEN** a diagnosis in flight
- **WHEN** a second turn fails
- **THEN** the second is skipped, not queued

### Requirement: Time bound of a diagnosis
A diagnosis request SHALL be bounded in time (five seconds by default).

#### Scenario: A slow model
- **GIVEN** the model has the request
- **WHEN** the deadline passes
- **THEN** the connection closes

### Requirement: Content of a diagnosis request
A diagnosis request SHALL carry a bounded snapshot of the one error's message
and structured data, with no repository files, other events, or transcripts.

#### Scenario: A request
- **WHEN** a failure is sent to the model
- **THEN** it holds only that error's message and data

### Requirement: Expired diagnosis
Expiry SHALL drop the request and record no diagnosis.

#### Scenario: Expiry
- **WHEN** a request expires
- **THEN** the store holds no diagnosis

### Requirement: Deadline signal of a test
The integration test SHALL be able to supply a deadline signal and fire it after
the model receives the request.

#### Scenario: A test deadline
- **WHEN** a test fires its signal after the model gets the request
- **THEN** the request expires

### Requirement: Permission decision aborts a diagnosis
A permission decision needing the same model SHALL abort a diagnosis request
reaching it first, so the decision an agent's turn is blocked on never waits
behind an advisory nothing is blocked on.

#### Scenario: A hanging diagnosis
- **GIVEN** a diagnosis that does not answer
- **WHEN** a permission decision needs the model
- **THEN** the diagnosis is aborted and the decision is not delayed

### Requirement: Claim freed by an aborted diagnosis
The aborted request SHALL free its claim at once, so the next failure is free to
be considered.

#### Scenario: After an abort
- **GIVEN** an aborted diagnosis
- **WHEN** the next turn fails
- **THEN** it can be diagnosed

### Requirement: Categories of a diagnosis
The request SHALL classify the error into one of five categories: `exhausted`
(quota or rate allocation exhausted), `temporary` (worth retrying),
`auth_config` (a credential or configuration problem), `task_error` (the task or
its input failed), or `insufficient` (no reliable evidence either way).

#### Scenario: A category
- **WHEN** the model answers
- **THEN** the category is one of the five

### Requirement: Invalid diagnosis answer
An answer with no model identity, or an unknown category, SHALL NOT be a
diagnosis at all.

#### Scenario: No identity
- **WHEN** an answer names no model, or an empty one
- **THEN** it is not a diagnosis

#### Scenario: Malformed
- **WHEN** an answer is malformed
- **THEN** there is no diagnosis

### Requirement: Invalid probabilities
Where the category and the model identity validate but the probabilities do not
— missing one of the five, out of `[0, 1]`, or not finite — the category and
model identity SHALL be kept and the probabilities not.

#### Scenario: A missing probability
- **WHEN** one of the five is missing
- **THEN** the category and identity are kept without probabilities

### Requirement: Diagnosis event
A diagnosis that validates SHALL be recorded as a `session.diagnosis` event,
through the same ingestion every agent event takes
(`http-api-event-stream-and-usage`).

#### Scenario: A valid answer
- **WHEN** a diagnosis validates
- **THEN** a `session.diagnosis` event is stored

### Requirement: Fields of a diagnosis event
The event SHALL have the session id, the launch id of the failure it is about,
the `error_event_id` of its `session.error`, the `category`, the model identity
the response itself names — never the one the request asked for — and the
probabilities where they validated.

#### Scenario: The error it names
- **WHEN** a diagnosis is stored
- **THEN** it names its error by id, also after a restart, with late events and
  with duplicate events

#### Scenario: The response's identity
- **WHEN** the response names another model than asked
- **THEN** the stored identity is the response's

### Requirement: Diagnosis keeps the session status
A diagnosis SHALL never move the session's status.

#### Scenario: A diagnosis event
- **WHEN** it is ingested
- **THEN** the status stays

### Requirement: Diagnosis keeps the attention
A diagnosis SHALL never raise or clear attention.

#### Scenario: A diagnosis event
- **WHEN** it is ingested
- **THEN** the attention stays

### Requirement: Diagnosis is no activity
A diagnosis SHALL never count as activity — read well after the failure, it is
not a word from the agent.

#### Scenario: A silent agent
- **WHEN** a diagnosis is ingested
- **THEN** it counts as no activity of the agent

### Requirement: Diagnosis of a replaced launch
A `session.diagnosis` from a launch a session has moved past SHALL still be
recorded, exactly as any other event is (`http-api-event-stream-and-usage`,
"Report of an earlier launch").

#### Scenario: A replaced launch
- **WHEN** a late diagnosis of an old launch arrives
- **THEN** it is recorded with that launch's id

### Requirement: Replaced launch diagnosis changes nothing
A `session.diagnosis` from a replaced launch SHALL change nothing either way.

#### Scenario: The current launch
- **WHEN** a late diagnosis of an old launch arrives
- **THEN** it disturbs nothing current

### Requirement: Diagnosis shown beside its error
A `session.diagnosis` SHALL be shown beside the `session.error` it names, as an
advisory, never in place of it.

#### Scenario: A late diagnosis
- **GIVEN** a session whose turn and process ended
- **WHEN** the diagnosis arrives
- **THEN** the console and the desktop app show it beside the failure
- **AND** the error still shows

### Requirement: Line of a diagnosis
`ariadne events`, `ariadne session logs`/`ariadne task logs`, the console, and
the desktop app's session activity SHALL all read a diagnosis's category as one
line under that error's own, labeled as the model's suggestion (`AI suggests:
…`).

#### Scenario: A log
- **WHEN** a diagnosed error is printed
- **THEN** one `AI suggests: …` line is under it

### Requirement: Diagnosis never in the error text
The diagnosis line SHALL never be folded into the error's own text.

#### Scenario: An error
- **WHEN** a diagnosed error is shown
- **THEN** the error text is the daemon's own

### Requirement: Diagnosis without its error
A diagnosis SHALL never be its own block: a build that cannot find the error it
names attaches it to nothing rather than inventing one.

#### Scenario: A scrolled-out error
- **GIVEN** the error block is out of what is folded
- **WHEN** the diagnosis is read
- **THEN** it attaches to nothing

### Requirement: Shutdown cancels a diagnosis
The daemon SHALL shut down once any diagnosis request in flight is cancelled;
none outlives the process that started it.

#### Scenario: A shutdown
- **GIVEN** a diagnosis in flight
- **WHEN** the daemon shuts down
- **THEN** the request is cancelled

### Requirement: No action on a category
The daemon SHALL NOT act on the category: it only shows it.

#### Scenario: Any category
- **WHEN** a diagnosis is recorded
- **THEN** the daemon takes no action from it
