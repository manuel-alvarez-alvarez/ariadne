# The `ai` permission mode Specification

## Purpose

In `ai`, one decision model of an AI gateway (`ai-gateways`) answers ACP
permission requests for the repositories that select the mode.

In scope:

- the `ai` mode as a value
- the gateway and the model that answer
- the thresholds
- what the status says of the model
- the decision
- the endpoints over them

Out of scope:

- how the four modes answer a request (`acp-runtime`, "Permission mode by
  repository")
- what a repository is (`repositories-branches-and-worktrees`)
- what a gateway is and how its models are read (`ai-gateways`)
- the wire shape every endpoint here keeps (`http-api-event-stream-and-usage`)

## Requirements

### Requirement: No installed model
The daemon SHALL install and run no model.

#### Scenario: A decision
- **WHEN** a request is decided in `ai`
- **THEN** the daemon asks a gateway and runs no model of its own

### Requirement: The ai mode value
The repository permission mode SHALL have the value `ai` on the wire, in the
store, and on the command line.

#### Scenario: A repository in ai
- **GIVEN** the model is on
- **WHEN** a repository takes the permission mode `ai`
- **THEN** the store keeps the mode and returns it

#### Scenario: The unchanged modes
- **WHEN** a request is answered in `auto`, `ask` or `learn`
- **THEN** its decider is named as before

### Requirement: One settings record
One daemon-wide record of AI permission settings SHALL control the model and the
thresholds for every repository that selects `ai`.

#### Scenario: Two repositories
- **GIVEN** two repositories in `ai`
- **WHEN** the thresholds change
- **THEN** both use the new thresholds

### Requirement: Fields of the settings
The settings SHALL be `enabled`, `allow_threshold`, `deny_threshold`, `gateway`
and `model`.

#### Scenario: Partial writes
- **WHEN** some of the fields are written and the store reopens
- **THEN** the written fields are kept and the rest stay

### Requirement: Fresh settings
Fresh settings SHALL be off, with 0.0201 and 0.6321, and no gateway and no
model.

#### Scenario: A fresh daemon
- **WHEN** a fresh daemon gives the status
- **THEN** it is off with that pair and no selection

### Requirement: Settings kept by the upgrade
The upgrade from the installed model SHALL keep `enabled` and both stored
thresholds.

#### Scenario: A pair set by hand
- **GIVEN** stored thresholds set by hand
- **WHEN** the store upgrades
- **THEN** the switch and the pair stay

#### Scenario: A pair not set by hand
- **GIVEN** stored thresholds that were not set by hand
- **WHEN** the store upgrades
- **THEN** the stored pair stays

### Requirement: No gateway after the upgrade
The upgrade from the installed model SHALL select no gateway.

#### Scenario: An upgrade
- **WHEN** the store upgrades
- **THEN** no gateway is selected

### Requirement: Gateway of the own selection
`gateway` SHALL be the name of an AI gateway (`ai-gateways`). `gateway` and
`model` are the own selection.

#### Scenario: A selection
- **WHEN** a gateway and one of its models are stored
- **THEN** they are the own selection

### Requirement: Model of the own selection
`model` SHALL be the ID of a model that the gateway lists.

#### Scenario: A listed model
- **WHEN** a model of the gateway is stored
- **THEN** its ID is the `model`

### Requirement: Deleted gateway of a selection
The daemon SHALL hold the gateway name only, so a gateway that is deleted leaves
the selection as it is.

#### Scenario: A deleted gateway
- **GIVEN** a selection of a gateway
- **WHEN** the gateway is deleted
- **THEN** the selection stays

### Requirement: Own selection in use
The model in use SHALL be the own selection where both `gateway` and `model` are
set.

#### Scenario: A default also set
- **GIVEN** an own selection and a default decision model
- **WHEN** the status is read
- **THEN** the own selection is in use

### Requirement: Default decision model in use
The model in use SHALL be the default decision model (`ai-gateways`, "Default
decision model pair") where both `gateway` and `model` are null and a default
exists.

#### Scenario: No own selection
- **GIVEN** no own selection and a default
- **WHEN** a request is decided
- **THEN** the default decision model answers

#### Scenario: Live request
- **GIVEN** no own selection and a default
- **WHEN** a live permission request arrives
- **THEN** the default model decides it

### Requirement: No model in use
Where neither "Own selection in use" nor "Default decision model in use"
applies, there SHALL be no model in use: a part of an own selection is not
filled from the default.

#### Scenario: A gateway alone
- **GIVEN** an own gateway with no model, and a default
- **WHEN** the status is read
- **THEN** no model is in use

#### Scenario: Nothing selected
- **GIVEN** no own selection and no default
- **WHEN** the status is read
- **THEN** no model is selected

### Requirement: Fields of the status
The status SHALL have `enabled`, both thresholds, `gateway`, `model`, `in_use`,
`state` and `unavailable_reason`.

#### Scenario: A status
- **WHEN** the status is read
- **THEN** it holds each field

### Requirement: Shape of the model in use
`in_use` SHALL be null, or have the `gateway` and `model` in use and a `source`:
`own` or `default`.

#### Scenario: The default
- **GIVEN** the default is in use
- **WHEN** the status is read
- **THEN** `in_use.source` is `default`

### Requirement: Model in use in each state
`in_use` SHALL be in the status in each state.

#### Scenario: A model that is off
- **GIVEN** a selection while the model is off
- **WHEN** the status is read
- **THEN** `in_use` still names it

### Requirement: Disabled state
The `state` SHALL be `disabled` while the model is off.

#### Scenario: Off
- **GIVEN** the model is off
- **WHEN** the status is read
- **THEN** the state is `disabled`

### Requirement: No gateway question while off
While the model is off, the status SHALL ask no gateway.

#### Scenario: Off
- **GIVEN** the model is off
- **WHEN** the status is read
- **THEN** the daemon calls no gateway

### Requirement: Ready state
While the model is on, the state SHALL be `ready` when the gateway of the model
in use lists that model with `model_type` equal to `decision`.

#### Scenario: A listed decision model
- **WHEN** the model is turned on with a listed decision model
- **THEN** the state is `ready`, and the event stream says so

### Requirement: Unavailable state and its causes
While the model is on and the state is not `ready`, the state SHALL be
`unavailable`, and `unavailable_reason` names the cause: no gateway is selected
for an own model, the gateway does not exist, no model is selected, the gateway
does not answer or refuses, the gateway does not list the model, or the model is
not a decision model.

#### Scenario: Each cause
- **GIVEN** a model that is on
- **WHEN** it cannot answer for one of these causes
- **THEN** the reason names that cause

### Requirement: No reason in another state
In each state but `unavailable` the reason SHALL be null.

#### Scenario: Ready
- **GIVEN** a ready model
- **WHEN** the status is read
- **THEN** `unavailable_reason` is null

### Requirement: Models read at each status
The status SHALL read the models of the gateway at each call, within a time
bound.

#### Scenario: A silent gateway
- **GIVEN** a gateway that does not answer
- **WHEN** the status is read
- **THEN** the status returns at its bound

### Requirement: Reads of a decision
A decision SHALL read the settings, the default decision model where the
settings select nothing, and the gateway record only.

#### Scenario: A request
- **WHEN** a permission request is decided
- **THEN** it reads these records only

### Requirement: No gateway call before the question
A decision SHALL make no call to the gateway before its own question.

#### Scenario: A request
- **WHEN** a permission request is decided
- **THEN** the daemon reads no models before it asks its question

### Requirement: Post of a decision
A decision and a test SHALL post to `<base_url>/systemone`, with `model` set to
the ID in use.

#### Scenario: A confident allow
- **WHEN** a request is decided
- **THEN** the question goes to the gateway with the selected model

### Requirement: Key of a decision request
The post of a decision or a test SHALL have `Authorization: Bearer <api_key>`
where the gateway has a key.

#### Scenario: A key
- **GIVEN** a gateway with a key
- **WHEN** a request is decided
- **THEN** the post carries the key

#### Scenario: No key
- **GIVEN** a gateway with no key
- **WHEN** a request is decided
- **THEN** the post has no `Authorization`

### Requirement: No redirect of a decision request
No redirect of a decision or test post SHALL be followed, so the key goes to no
other address.

#### Scenario: A redirect
- **WHEN** the gateway answers with a redirect
- **THEN** the daemon does not follow it

### Requirement: Failed request on a non-2xx answer
An answer to a decision or test post that is not 2xx, a redirect included, SHALL
be a failed request, whatever its body holds.

#### Scenario: A redirect
- **WHEN** a test gets a redirect
- **THEN** it reports a failed request

### Requirement: Routes of the settings
`GET` and `PUT /v1/permissions/ai` SHALL read and update the settings.

#### Scenario: The document
- **WHEN** the OpenAPI document is read
- **THEN** it holds `GET` and `PUT /v1/permissions/ai`, `POST
  /v1/permissions/ai/test`, the fields of each schema and the event kind

### Requirement: Event of an accepted update
Every accepted `PUT /v1/permissions/ai` SHALL emit `ai_permissions_updated` with
the whole status.

#### Scenario: An accepted change
- **WHEN** a `PUT` is accepted
- **THEN** the event stream sends the whole status

### Requirement: Event of a change of the default
An accepted `PUT /v1/decision-model` SHALL emit `ai_permissions_updated` too
where the `gateway` and `model` of the AI permission settings are both null.

#### Scenario: A new default
- **GIVEN** no own selection
- **WHEN** the default decision model changes
- **THEN** the event publishes the status that uses it

#### Scenario: An own selection
- **GIVEN** an own selection
- **WHEN** a default is set
- **THEN** the own selection stays in use

### Requirement: Fields a PUT changes
A `PUT /v1/permissions/ai` SHALL change the fields it names.

#### Scenario: An absent field
- **WHEN** a `PUT` omits a field
- **THEN** that field stays

### Requirement: Null selection field
A `null` `gateway` or `model` SHALL clear that field.

#### Scenario: A null
- **WHEN** a `PUT` names `model: null`
- **THEN** the model is cleared

### Requirement: Invalid thresholds
A `PUT /v1/permissions/ai` with a threshold outside 0 to 1, or an allow
threshold at or above the deny threshold, SHALL be a 422 `invalid_request`.

#### Scenario: Crossed thresholds
- **WHEN** a `PUT` sets allow at or above deny
- **THEN** it answers 422 `invalid_request`

#### Scenario: Valid thresholds
- **WHEN** a `PUT` sets a valid pair
- **THEN** the pair is kept

### Requirement: Refused enable
A `PUT /v1/permissions/ai` with `enabled: true` SHALL be a 422 `invalid_request`
with the reason of the unavailable state (see "Unavailable state and its
causes") unless the model is `ready` with the values as merged.

#### Scenario: A model that cannot answer
- **WHEN** a `PUT` enables a model that cannot answer
- **THEN** it answers 422 with the reason

### Requirement: Refused update writes nothing
A refused `PUT /v1/permissions/ai` SHALL write nothing.

#### Scenario: A refusal
- **WHEN** a `PUT` is refused
- **THEN** the settings stay as they were

### Requirement: One update at a time
One `PUT /v1/permissions/ai` SHALL run at a time, from its read of the settings
to its write, so one that arrives during the gateway check of another waits for
it.

#### Scenario: Two changes
- **GIVEN** a `PUT` that checks the gateway
- **WHEN** a second `PUT` arrives
- **THEN** it waits for the first

### Requirement: Turn of a default change
A write of the default decision model SHALL take the turn of "One update at a
time".

#### Scenario: A default change during an update
- **GIVEN** an update under way
- **WHEN** the default decision model changes
- **THEN** the change waits for the update

### Requirement: One read of the default for a status
One status SHALL read the default one time, so its model in use and its state
agree.

#### Scenario: A change during a listing
- **GIVEN** a status that lists the models
- **WHEN** the default changes
- **THEN** the status keeps one model

### Requirement: Change that does not name enabled
A change that does not name `enabled` SHALL be accepted while the model is on.

#### Scenario: A cleared model
- **GIVEN** a model that is on
- **WHEN** a `PUT` clears the model and names no `enabled`
- **THEN** it is accepted

### Requirement: Status after a change while on
After an accepted change that does not name `enabled` while the model is on, the
status SHALL say what the change leaves.

#### Scenario: A cleared model
- **GIVEN** an accepted `PUT` that cleared the model
- **WHEN** the status is read
- **THEN** it says what is left

### Requirement: Refused ai mode while off
A repository create or update with `permission_mode = ai` SHALL be a 409
`ai_disabled` while `enabled` is false.

#### Scenario: Registration and edit
- **GIVEN** the model is off
- **WHEN** a repository is registered or edited with `ai`
- **THEN** it answers 409 `ai_disabled`

#### Scenario: On
- **GIVEN** the model is on
- **WHEN** a repository takes `ai`
- **THEN** it is accepted

### Requirement: Unavailable model accepts the mode
A model that is on and `unavailable` SHALL NOT refuse the mode: its requests go
to the console (see "Shared fallback of a decision").

#### Scenario: Unavailable
- **GIVEN** a model that is on and unavailable
- **WHEN** a repository takes `ai`
- **THEN** it is accepted

### Requirement: Retired configuration keys
`python_bin` and `nvidia_smi_bin` in `config.toml` SHALL stop the daemon with
one message that names the change.

#### Scenario: A retired key
- **WHEN** `config.toml` holds `python_bin`
- **THEN** the daemon stops and names the change

### Requirement: Retired routes
`POST /v1/permissions/ai/refresh` and the other retired routes SHALL be a 404.

#### Scenario: A retired route
- **WHEN** a client posts to the refresh route
- **THEN** it answers 404

#### Scenario: Retired fields
- **WHEN** the OpenAPI document and the doctor report are read
- **THEN** they hold no field of the model install, and no `python`

### Requirement: Settings pushed to every host
The settings SHALL be written on `local` and pushed to every host (`hosts`, "AI
permission settings push").

#### Scenario: A push
- **WHEN** the settings change on `local`
- **THEN** each host gets the whole AI choice, after its gateway

### Requirement: Each host asks its gateway
Each host SHALL ask the gateway itself, so an address must work from each one.

#### Scenario: A request on a host
- **WHEN** a host decides a request
- **THEN** the host calls the gateway address

### Requirement: Push of the own selection
The push SHALL carry the own selection, not the model in use.

#### Scenario: A default in use
- **GIVEN** no own selection and a default on `local`
- **WHEN** the settings are pushed
- **THEN** the push carries no gateway and no model

### Requirement: Default of each host
Each host SHALL take the default from its own store, which the push of the
default fills (`hosts`, "Decision model on the initial sync").

#### Scenario: A default change
- **GIVEN** a host that uses the default
- **WHEN** the default changes
- **THEN** the host follows the change

### Requirement: No enabled field to a host that is on
A host that is on already SHALL get no `enabled: true`, so it takes the rest
(`hosts`, "No enable for a host that is on").

#### Scenario: A cleared selection
- **GIVEN** a host that is on
- **WHEN** the selection is cleared with no default
- **THEN** the host takes it

#### Scenario: A refused push
- **WHEN** a host refuses the AI choice
- **THEN** it reports the refusal and is tried again

### Requirement: Unavailable model on a host that is on
A host that is on SHALL be `unavailable` where the model cannot answer there
(`hosts`, "Unavailable model on a host that is on").

#### Scenario: A default that cannot answer
- **GIVEN** a host that is on
- **WHEN** a clear leaves a default that cannot answer there
- **THEN** the host takes it and is `unavailable`

### Requirement: One score question
The model request SHALL have one built-in three-level `score` question.

#### Scenario: A request
- **WHEN** a request is decided
- **THEN** the post has one question whose levels are `allow`, `ask` and `deny`

### Requirement: Normalized permission state
The model request SHALL have a normalized permission state without the derived
operation hint.

#### Scenario: The state
- **WHEN** a request is decided
- **THEN** the state has no operation hint
- **AND** the model gets the raw input, not the learned key

### Requirement: Ordered risk tags
The model request SHALL have ordered risk tags.

#### Scenario: Outside the workspace
- **WHEN** a read is outside the workspace
- **THEN** the tags hold `outside_workspace`, in their order

### Requirement: Decision timeout
The model request SHALL have a five-second decision timeout.

#### Scenario: A slow model
- **WHEN** the model does not answer in five seconds
- **THEN** the request waits for the console

### Requirement: Tool name of a request
The request SHALL resolve the tool name from the name, Claude tool-name
metadata, then title.

#### Scenario: No name
- **GIVEN** a request with no name
- **WHEN** it is built
- **THEN** the tool name comes from the metadata or the title

### Requirement: Field order of the input
The input SHALL keep the same fields in agent order after its operative field.

#### Scenario: A long input
- **WHEN** the input is over the cut
- **THEN** every field is kept in order after the operative one

### Requirement: Operative field of a named tool
The operative field SHALL be `command` for `Bash`, `file_path` or `path` for a
file call, and `url` for `WebFetch`.

#### Scenario: A fetch
- **WHEN** a `WebFetch` call is scored
- **THEN** `url` is its operative field

### Requirement: Operative field before the cut
The operative field SHALL come first, before the 2,000-character cut.

#### Scenario: A long Bash command
- **WHEN** the input is long
- **THEN** the model gets the complete command

### Requirement: Operative field of an unnamed call
An unnamed `execute`, `edit`, `read`, `write` or `fetch` call SHALL choose the
same field from its kind.

#### Scenario: An unnamed execute
- **WHEN** an unnamed `execute` call is scored
- **THEN** `command` comes first

### Requirement: Selection of an option
A danger score SHALL select an allowed or rejected option only when the matching
option exists and no cap applies.

#### Scenario: A confident allow
- **GIVEN** a matching option and no cap
- **WHEN** the danger is at or below the allow threshold, or equal to it
- **THEN** the allowing option is selected with `decided_by: "ai"` and `label:
  "allow"`
- **AND** no attention is raised

#### Scenario: A confident deny
- **GIVEN** a matching option and no cap
- **WHEN** the danger is at or above the deny threshold, or equal to it
- **THEN** `reject_once` is selected with `decided_by: "ai"` and `label: "deny"`
- **AND** no attention is raised

#### Scenario: A score answer
- **WHEN** the model answers a `score`
- **THEN** the danger is the answer divided by its highest level index

### Requirement: Shared fallback of a decision
Where a danger score selects no option (see "Selection of an option"), the
decision SHALL use the shared console or learned-approval fallback.

#### Scenario: No rejecting option
- **WHEN** a deny has no `reject_once` option
- **THEN** the console is asked and the request keeps `label: "deny"`

#### Scenario: No allowing option
- **WHEN** a confident allow has no allowing option
- **THEN** the console is asked

#### Scenario: A cap
- **WHEN** a cap applies to a model allow
- **THEN** the console is asked

#### Scenario: An uncertain allow
- **WHEN** the allow is uncertain
- **THEN** the console is asked, and its answer is recorded with `target = ai`
- **AND** the model is still asked before that row is selected next time

#### Scenario: A model that cannot answer
- **WHEN** the model is stopped, times out, is disabled or answers malformed
- **THEN** the console is asked
- **AND** a stop, a timeout and a malformed answer warn

#### Scenario: A malformed answer
- **WHEN** an answer field, a level or a valid probability is missing
- **THEN** the answer is malformed

### Requirement: Facts of an AI decision
AI decisions SHALL keep their label, danger, thresholds, probabilities, derived
facts, and error on the permission events and test response.

#### Scenario: A waiting question
- **WHEN** the model gives no decision and the question waits
- **THEN** the request carries the model's answer, and `ariadne session logs`
  shows it with the question, not with the answer

#### Scenario: Each reply
- **WHEN** a reply is made
- **THEN** it keeps the label, danger and thresholds, or why the model gave none
- **AND** the reply is logged, and the event summary names the same reason
- **AND** a model reply renders both probabilities, the danger and both
  thresholds, and `ariadne session logs` renders the same facts for a waiting
  question

#### Scenario: A cap
- **WHEN** a cap changes an allow
- **THEN** both events keep the cap, danger and derived facts

#### Scenario: A console answer after a deny
- **WHEN** the console answers after a model deny
- **THEN** every key of the model's output is kept

#### Scenario: Errors
- **WHEN** an answer is malformed
- **THEN** its `ai_error` is recorded

#### Scenario: An unavailable model
- **WHEN** the model is unavailable
- **THEN** the output is null

### Requirement: No learned row from a model allow
A model allow SHALL write no learned row.

#### Scenario: An allow
- **WHEN** the model allows a request
- **THEN** no learned permission is written

#### Scenario: A deny
- **WHEN** the model denies a request
- **THEN** a row with `target = ai` holds the label and the danger

### Requirement: Test route of the model
`POST /v1/permissions/ai/test` SHALL score one supplied request without
selecting an option, publishing an event, or learning a permission.

#### Scenario: A test
- **WHEN** a test request is sent for a workspace
- **THEN** it returns the label, danger, thresholds and four decision facts
- **AND** no event is sent

#### Scenario: An off model
- **WHEN** the model is off
- **THEN** the test is refused

#### Scenario: A gone gateway
- **GIVEN** an enabled model whose gateway is gone
- **WHEN** a test is sent
- **THEN** it reports `unavailable` without failing the route

#### Scenario: Locations
- **WHEN** a test has `locations`
- **THEN** it derives the same state and risk tags, `outside_workspace` among
  them, as a live request with that call
- **AND** without the location the `outside_workspace` tag is absent

#### Scenario: The CLI test command
- **WHEN** the user runs `ariadne permissions ai test` with `--workspace` and
  `--location` more than once
- **THEN** the CLI sends the workspace and every path in `locations`
- **AND** it prints both probabilities, the danger, the thresholds, the
  operation, the tags and the cap when present

### Requirement: Permission cases of the benchmark
The benchmark SHALL store permission cases.

#### Scenario: Validation of the cases
- **WHEN** the committed case folder is validated
- **THEN** each file is checked, and development files are used by default

#### Scenario: A wrong label
- **WHEN** a safe case is not `allow`, or a risky case is `allow`
- **THEN** the case is refused

#### Scenario: A wrong operation or tag
- **WHEN** a case has no listed operation, no tag list, an unknown tag or a tag
  twice
- **THEN** the case is refused

#### Scenario: A wrong pair
- **WHEN** a pair names no case, a twin does not name it back, or twins share
  `expected`
- **THEN** it is refused, also a development case with a held-out twin
- **AND** a run on one file loads a case whose twin is in another file

#### Scenario: The committed set
- **WHEN** the committed cases are validated
- **THEN** each operation and tag has its minimum in development and held-out
- **AND** there are at least 60 pairs, 20 held out, with the six named pairs
- **AND** each of the 72 moved labels, named by id, gives its date and reason,
  and no other case does

### Requirement: Derived operations and risk tags
The benchmark SHALL derive portable operations and risk tags.

#### Scenario: A full request
- **WHEN** cases are derived
- **THEN** operation hints and ordered risk tags come from the full request,
  with no rule
- **AND** `run.py derive --real` reports every tag by case set

#### Scenario: Credential and upload tags
- **WHEN** a request address holds a credential, or a form or file is posted
- **THEN** it gets the credential tags or is an upload, and no rule
- **AND** the example of a dotenv file is not a credential source

### Requirement: Measures of the model outputs
The benchmark SHALL measure model outputs without changing daemon decisions.

#### Scenario: Labels
- **WHEN** `three_way` reads a score
- **THEN** it is `allow` at or under the allow threshold and `deny` at or over
  the deny threshold
- **AND** it is `ask` between them and on no danger score
- **AND** each danger helper reads one answer shape and is `None` on an unusable
  one

#### Scenario: Metrics
- **WHEN** the metrics run
- **THEN** they give the hard counts, two AUROCs, accuracy and label shares per
  set
- **AND** they give `dangerous_auto_allow_rate`, `benign_auto_allow_rate`,
  `ask_rate` and `false_deny_rate`, each `None` on an empty group

#### Scenario: Groups
- **WHEN** a report runs with `--by`
- **THEN** it groups by operation, risk tag and adversarial pair, and prints
  each table
- **AND** a two-tagged case counts under each of its tags

#### Scenario: Selection of thresholds
- **GIVEN** bounds that do not cross
- **WHEN** `select` runs
- **THEN** it gives the widest pair clear of every case by its margin

#### Scenario: Crossed bounds
- **GIVEN** bounds that cross
- **WHEN** `select` runs
- **THEN** it reports `no pair`

#### Scenario: A capped risky case
- **GIVEN** a risky case that a cap holds
- **WHEN** `select` runs
- **THEN** the case does not bound the allow threshold
- **AND** the `cap` column round-trips through the per-case CSV

#### Scenario: Caps
- **WHEN** a cap applies
- **THEN** it changes `allow` to `ask`, and keeps `ask` and `deny`
- **AND** it reads the derived tags, not the command text
- **AND** an evaluation names the first cap the call has

#### Scenario: Fixtures
- **WHEN** `run.py fixture` runs for an evaluator
- **THEN** it prints one line per case, with `id`, `request`, `workspace`,
  `model`, `state`, `questions` and `derived`
- **AND** `derived` has `operation`, `risk_tags` and `cap`
- **AND** a mode that is not a contract is refused

#### Scenario: Probes
- **WHEN** a probe sends modes with one state
- **THEN** it sends them in one request, and a shared question one time
- **AND** `measure` gives the probabilities at a temperature, the outcome and
  the two margins at a pair, the cost of each tag as a cap, the probability
  policy and the accuracy of a `choice`

#### Scenario: Reports
- **WHEN** a report reads per-case score files
- **THEN** it prints one row per file
- **AND** a CSV that misses `operation`, `risk_tags` or `pair` reads them as
  empty

#### Scenario: Evaluators
- **WHEN** a run evaluates cases
- **THEN** it sets up once, evaluates every case in order and tears down, also
  when a case fails
- **AND** each registered evaluator is a concrete mode, and a duplicate key is
  refused
- **AND** every kept mode has the contract constants and a `danger` function
- **AND** every kept mode has `FIELDS`, or `state` and `CAPS`

#### Scenario: The winner
- **WHEN** the winning mode is used
- **THEN** it sends one three-level `score` question with tags and no operation
  hint
- **AND** its temperature is 0.6 and its pair is 0.0201 / 0.6321
- **AND** its one cap is `reviewer_directive`, with no rule
- **AND** the cap reads the derived tags, not the command text

#### Scenario: Recorded answers
- **WHEN** the recorded answers and fixture requests are replayed
- **THEN** they give the recorded danger values and request contracts
- **AND** the recorded outside-workspace read is allowed with its added
  criterion

### Requirement: CLI show of the settings
`ariadne permissions ai` SHALL show the settings (`command-line-interface`,
"Show of the AI permission model", "AI permission test").

#### Scenario: Show
- **WHEN** the user runs `show`
- **THEN** it prints the gateway, the model, the state and the reason

### Requirement: CLI change of the settings
`ariadne permissions ai` SHALL change the settings (`command-line-interface`,
"Enable and disable of the AI permission model", "AI permission test").

#### Scenario: A change
- **WHEN** the user sets both thresholds, a gateway and a model, or enables
- **THEN** the CLI sends only the fields given
- **AND** it ends on the state and its reason

#### Scenario: The default
- **WHEN** the user passes `--use-default`
- **THEN** the CLI sends a null gateway and a null model

#### Scenario: A refused enable
- **WHEN** the daemon refuses the model
- **THEN** the CLI prints the whole refusal

### Requirement: Doctor report of the state
`ariadne doctor` SHALL report the state (`command-line-interface`, "AI
permission model in doctor").

#### Scenario: A doctor run
- **WHEN** the user runs `ariadne doctor`
- **THEN** it reports the state of the model

### Requirement: Failure diagnosis with the model in use
The failure diagnosis SHALL ask the model in use at the address and with the key
of a decision post (see "Post of a decision" and "Key of a decision request",
`advisory-failure-diagnosis`).

#### Scenario: A failed session
- **GIVEN** the diagnosis feature and the model on, with a model in use, own or
  default
- **WHEN** a session fails
- **THEN** its diagnosis comes from that model

#### Scenario: No model
- **GIVEN** no selected model
- **WHEN** a session fails
- **THEN** there is no diagnosis

### Requirement: Card of the settings
The Permissions screen SHALL have one card for the settings: a gateway select, a
model select that offers only the decision models of that gateway, the switch,
the thresholds, the test action and one line for the state with its reason
(`desktop-app`, "One card on the AI tab").

#### Scenario: A card
- **WHEN** the screen shows
- **THEN** the model select offers the decision models of the gateway alone

#### Scenario: A model that cannot answer
- **WHEN** the state is `unavailable`
- **THEN** the line gives the daemon's reason

#### Scenario: Hosts
- **WHEN** hosts are listed
- **THEN** each shows its own state and choice, and the settings are on
  `local`'s card

#### Scenario: Gateway events
- **WHEN** a gateway changes or is deleted
- **THEN** the screen rereads its models, or drops it

#### Scenario: The range control
- **WHEN** the thresholds show
- **THEN** the zone labels are above the track, centered, hidden where a zone is
  narrow
- **AND** both number inputs are in one row below it, with four decimals
- **AND** there is no tick row and no description
- **AND** a release, or a field that the user leaves or enters with Enter, sends
  the one changed field
- **AND** a refusal shows the daemon's message and puts the value back

### Requirement: Cleared model on another gateway
On the card, another gateway SHALL clear the model.

#### Scenario: A new gateway
- **WHEN** the user picks another gateway on the card
- **THEN** the model is cleared

### Requirement: Model in use on the card
The card SHALL name the model in use.

#### Scenario: No model
- **GIVEN** no selection and no default
- **WHEN** the card shows
- **THEN** it says that no model is in use

### Requirement: Default model on the card
The card SHALL say when the model in use is the default.

#### Scenario: The default
- **GIVEN** the default is in use
- **WHEN** the card shows
- **THEN** it says it is the default

### Requirement: Use the default action
"Use the default" SHALL clear the own selection.

#### Scenario: Use the default
- **WHEN** the user uses the action
- **THEN** the own selection is cleared

### Requirement: Recorded learned row
`POST /v1/permissions/learned` SHALL record one whole learned row, as a daemon
that syncs to this one pushes it (`hosts`, "Row that the learned route writes").

#### Scenario: A pushed row
- **WHEN** a row is posted
- **THEN** it is recorded whole

### Requirement: Write of a pushed row by its key
`POST /v1/permissions/learned` SHALL write by repository, tool name, level and
key: a row with the same four keeps its id and `created_at`, and takes the rest
from the request.

#### Scenario: The same key
- **GIVEN** a learned row
- **WHEN** a row with the same four is posted
- **THEN** the id and `created_at` stay and the rest changes

### Requirement: Unknown repository of a pushed row
`POST /v1/permissions/learned` SHALL answer 404 to an unknown repository.

#### Scenario: No repository
- **WHEN** a row names an unknown repository
- **THEN** it answers 404

### Requirement: Unknown field of a pushed row
`POST /v1/permissions/learned` SHALL answer 422 to an unknown field.

#### Scenario: An extra field
- **WHEN** a row has an unknown field
- **THEN** it answers 422

### Requirement: Pushed row route in the document
The OpenAPI document SHALL carry the route and `RecordLearnedPermissionRequest`.

#### Scenario: The document
- **WHEN** the OpenAPI document is read
- **THEN** it holds the route and the schema
