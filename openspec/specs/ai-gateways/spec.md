# AI gateways Specification

## Purpose

An AI gateway is an OpenAI-compatible API that the user names. The daemon keeps
its address and its key, lists its models, and marks the decision models. Claude
Code runs sessions on the chat models that the user selects.

In scope:

- the stored gateways, their routes and events
- the read of their models
- the default decision model
- the coding models
- the sync digest
- `ariadne ai-gateway`
- the desktop app's data layer and page

Out of scope:

- what a decision model is used for
- the order of the host pushes, which is in `hosts` (`hosts`, "Push on ready",
  "Order of the AI gateway push", "Decision model on the initial sync")

Known gaps:

- A key that the agent prints in two parts, one in each of two live chunks, is
  not replaced in those chunks. The stored message has `[key]`.

## Requirements

### Requirement: Fields of a gateway record
A gateway SHALL be a stored record: `name` (the key), `base_url`, `api_key` (or
none), `coding_models`, `created_at` and `updated_at`.

#### Scenario: A stored gateway
- **WHEN** the daemon opens its database again
- **THEN** the gateway record is still there

### Requirement: List of the gateways
`GET /v1/ai-gateways` SHALL list the gateways by name.

#### Scenario: Two gateways
- **WHEN** a client lists them
- **THEN** they are in name order

### Requirement: Read of one gateway
`GET /v1/ai-gateways/{name}` SHALL read one gateway.

#### Scenario: One gateway
- **WHEN** a client reads it by name
- **THEN** the answer is that gateway

### Requirement: Create of a gateway
`POST /v1/ai-gateways` SHALL create one gateway.

#### Scenario: A new gateway
- **WHEN** a client posts it
- **THEN** the gateway is created

### Requirement: Answer of a create
A create of a gateway SHALL answer `201`.

#### Scenario: A new gateway
- **WHEN** a client posts it
- **THEN** the answer is `201`

### Requirement: Create with a name that exists
A create with a name that exists SHALL be a `409`.

#### Scenario: A taken name
- **WHEN** a client posts a name that a gateway has
- **THEN** the answer is `409`

### Requirement: Replace of a gateway
`PUT /v1/ai-gateways/{name}` SHALL write the address and the key, and add the
row where no gateway has the name.

#### Scenario: A change
- **WHEN** a client puts a gateway that exists
- **THEN** the address and the key are written

#### Scenario: A new name
- **WHEN** a client puts a name that no gateway has
- **THEN** the row is added

### Requirement: Answer of a replace
A `PUT` of a gateway SHALL answer `200`, for a gateway that exists and for a new
one.

#### Scenario: A change
- **WHEN** a client puts a gateway that exists
- **THEN** the answer is `200`

#### Scenario: A new name
- **WHEN** a client puts a name that no gateway has
- **THEN** the answer is `200`

### Requirement: Coding models through a replace
A `PUT` of a gateway SHALL keep its coding models (see "Coding models of a
gateway").

#### Scenario: An update
- **WHEN** a client replaces a gateway with coding models
- **THEN** the coding models stay

### Requirement: Delete of a gateway
`DELETE /v1/ai-gateways/{name}` SHALL answer `204`.

#### Scenario: A delete
- **WHEN** a client deletes a gateway
- **THEN** the answer is `204`

### Requirement: Unknown gateway name
A name that no gateway has SHALL be a `404` with the code `unknown_ai_gateway`,
on every route but the `PUT`.

#### Scenario: An unknown name
- **WHEN** a client reads a gateway that does not exist
- **THEN** the answer is `404 unknown_ai_gateway`

### Requirement: Name of a gateway
A gateway name SHALL follow the host name rule (`hosts`, "Characters of a host
name"): letters, digits, `-` and `_`, and neither `local` nor `all`.

#### Scenario: A bad name
- **WHEN** a client creates a gateway with the name `local` or `all`
- **THEN** it is refused

### Requirement: Base URL of a gateway
`base_url` SHALL be an `http` or `https` URL with no user, query or fragment.

#### Scenario: A query
- **WHEN** a base URL has a query
- **THEN** it is refused

### Requirement: Trailing slash of a base URL
`base_url` SHALL be stored without a trailing slash.

#### Scenario: A slash
- **WHEN** a base URL ends in a slash
- **THEN** the stored value has none

### Requirement: Bad field of a gateway
A bad field SHALL be a `400` whose message names `ai_gateways.{name}.{field}`.

#### Scenario: A bad URL
- **WHEN** a client sends a bad `base_url`
- **THEN** the answer is `400` and names the field

### Requirement: Key that a header cannot carry
A key that an HTTP header cannot carry SHALL be a bad `api_key`.

#### Scenario: A key with a line break
- **WHEN** a client sends such a key
- **THEN** the answer is `400` for `api_key`

### Requirement: Gateway events
Every create, update and delete SHALL publish `ai_gateway_updated` or
`ai_gateway_deleted` with the whole `AiGatewayDto`.

#### Scenario: A change
- **WHEN** a gateway is created, updated or deleted
- **THEN** the event carries the gateway, without its key

#### Scenario: A frame on the CLI
- **WHEN** the CLI prints an AI gateway event
- **THEN** it names the gateway

### Requirement: Gateways in OpenAPI
The OpenAPI document SHALL carry the routes, the DTOs and both event kinds.

#### Scenario: The document
- **WHEN** a client reads the OpenAPI document
- **THEN** it has the gateway routes, DTOs and kinds

### Requirement: No key in an answer or event
No answer and no event SHALL carry `api_key`.

#### Scenario: A read
- **WHEN** a client reads a gateway with a key
- **THEN** the answer has no `api_key`

### Requirement: api_key_set of a gateway
Answers and events SHALL carry `api_key_set`, which says whether the gateway has
a key.

#### Scenario: A gateway with a key
- **WHEN** a client reads it
- **THEN** `api_key_set` is true

### Requirement: Key that a gateway repeats
Where a gateway repeats the key in an error or in the `details` of a model, the
answer SHALL have `[key]` in its place.

#### Scenario: A gateway error
- **WHEN** the gateway's error repeats the key
- **THEN** the answer has `[key]`

#### Scenario: Model details
- **WHEN** the details of a model repeat the key
- **THEN** the answer has `[key]`

### Requirement: Update with no key
An update with no `api_key` SHALL keep the stored key.

#### Scenario: No key in the body
- **WHEN** a client updates a gateway without `api_key`
- **THEN** the stored key stays

### Requirement: Update with an empty key
An empty `api_key` SHALL clear the key.

#### Scenario: An empty key
- **WHEN** a client sends an empty `api_key`
- **THEN** the key is cleared

### Requirement: Read of the models of a gateway
`GET /v1/ai-gateways/{name}/models` SHALL read `<base_url>/models` from the
gateway at each request.

#### Scenario: Two requests
- **WHEN** a client reads the models twice
- **THEN** the daemon reads the gateway twice

### Requirement: Authorization of a model read
The daemon SHALL send `Authorization: Bearer <api_key>` where the gateway has a
key, and no `Authorization` where it has none.

#### Scenario: A key
- **WHEN** the gateway has a key
- **THEN** the read sends it

#### Scenario: No key
- **WHEN** the gateway has no key
- **THEN** the read sends no `Authorization`

### Requirement: Answer of a model read
The answer of a model read SHALL be `{items: [{id, model_type, decision,
details}]}` in the order of the gateway.

#### Scenario: A list
- **WHEN** the gateway lists models
- **THEN** the answer keeps their order

### Requirement: model_type of a model
`model_type` SHALL be the gateway's own value, or null.

#### Scenario: No type
- **WHEN** the gateway gives no type
- **THEN** `model_type` is null

### Requirement: decision mark of a model
`decision` SHALL be true only where `model_type` is `decision`.

#### Scenario: A decision model
- **WHEN** `model_type` is `decision`
- **THEN** `decision` is true

### Requirement: details of a model
`details` SHALL be an object with every other field the gateway gives the model,
unchanged but for the key.

#### Scenario: Other fields
- **WHEN** the gateway gives more fields
- **THEN** `details` holds them unchanged

### Requirement: Unreachable gateway
A gateway that does not answer, refuses, or answers no model list SHALL be a
`502` with the code `ai_gateway_unreachable`.

#### Scenario: No answer
- **WHEN** the gateway does not answer
- **THEN** the answer is `502 ai_gateway_unreachable`

#### Scenario: A refusal
- **WHEN** the gateway refuses the read
- **THEN** the answer is `502 ai_gateway_unreachable`

#### Scenario: No model list
- **WHEN** the gateway answers no model list
- **THEN** the answer is `502 ai_gateway_unreachable`

### Requirement: Reason of an unreachable gateway
The message of the `502` SHALL have the reason: the gateway's own words where it
answered, up to 500 characters.

#### Scenario: A gateway error
- **WHEN** the gateway answers with an error
- **THEN** the message has its words

### Requirement: Redirect of a model read
A redirect of a model read SHALL be a refusal: the daemon does not follow it.

#### Scenario: A redirect
- **WHEN** the gateway redirects
- **THEN** the answer is `502` and the redirect is not followed

### Requirement: Time limit of a model read
The model read SHALL end after 3 seconds.

#### Scenario: A hanging gateway
- **WHEN** the gateway hangs
- **THEN** the read ends after 3 seconds with a `502`

### Requirement: Digest item of a gateway
The digest item `ai_gateway:<name>` SHALL cover `base_url` and `api_key`, on
`local` and on the host (`daemon-link`, "Digest of an AI gateway"). A key that
differs is a drift. The push is stated in "AI gateway push route" in `hosts`.

#### Scenario: A changed key on the host
- **WHEN** the key of a gateway differs on the host
- **THEN** the digest shows a drift and the source repairs it

### Requirement: ai-gateway commands
`ariadne ai-gateway` SHALL have `ls`, `add NAME --base-url URL [--api-key KEY]`,
`edit NAME [--base-url URL] [--api-key KEY | --clear-api-key]`, `rm NAME` and
`models NAME`.

#### Scenario: An add
- **WHEN** the user runs `ai-gateway add`
- **THEN** the CLI posts the gateway and prints its row

#### Scenario: A remove
- **WHEN** the user runs `ai-gateway rm NAME`
- **THEN** the gateway is deleted and its name printed

### Requirement: Output of ai-gateway ls
`ls` SHALL print the name, the base URL, and `set` or `—` for the key.

#### Scenario: A list
- **WHEN** the user runs `ai-gateway ls`
- **THEN** each row shows the URL and whether a key is set

### Requirement: Output of ai-gateway models
`models` SHALL print the ID, the type and a mark for a decision model.

#### Scenario: A decision model
- **WHEN** the user runs `ai-gateway models NAME`
- **THEN** the decision model has a mark

### Requirement: Changes of ai-gateway edit
`edit` SHALL change only what a flag names.

#### Scenario: One flag
- **WHEN** the user edits with `--base-url` only
- **THEN** the key stays

### Requirement: Flag of ai-gateway edit
`edit` SHALL need one flag.

#### Scenario: No flag
- **WHEN** the user runs `edit NAME` with no flag
- **THEN** nothing is written

### Requirement: Edit of an unknown gateway
`edit` SHALL write nothing for a name that no gateway has.

#### Scenario: An unknown name
- **WHEN** the user edits a name that no gateway has
- **THEN** nothing is written

### Requirement: Local-only gateway writes
`add`, `edit` and `rm` SHALL run on `local` only, because `local` syncs them
(`command-line-interface`, "Synced settings that are local only").

#### Scenario: A named host
- **WHEN** the user runs `ai-gateway add` with `--host`
- **THEN** the CLI refuses

### Requirement: Desktop patch of an updated gateway
`ai_gateway_updated` SHALL patch the gateway in the desktop app.

#### Scenario: An update
- **WHEN** the event arrives
- **THEN** the gateway is patched

### Requirement: Desktop reads after an updated gateway
`ai_gateway_updated` SHALL read the gateway lists, the models of the gateway and
the model catalog again in the desktop app.

#### Scenario: An update
- **WHEN** the event arrives
- **THEN** its models are read again

### Requirement: Desktop drop of a deleted gateway
`ai_gateway_deleted` SHALL drop the gateway and its models in the desktop app.

#### Scenario: A delete
- **WHEN** the event arrives
- **THEN** the gateway and its models are dropped

### Requirement: Desktop reads after a deleted gateway
`ai_gateway_deleted` SHALL read the gateway lists and the model catalog again in
the desktop app.

#### Scenario: A delete
- **WHEN** the event arrives
- **THEN** the lists and the catalog are read again

### Requirement: Catalog read after a gateway write
A write of the coding models and a removal SHALL read the catalog again too.

#### Scenario: A coding write
- **WHEN** the user changes the coding models
- **THEN** the model catalog is read again

### Requirement: AI Gateways page
The AI Gateways page SHALL show one section for each gateway of `local`.

#### Scenario: Two gateways
- **WHEN** the page opens
- **THEN** it shows one section for each

### Requirement: Gateway writes of the page
The page SHALL add, edit and remove the gateways.

#### Scenario: A removal
- **WHEN** the user removes a gateway after a confirmation
- **THEN** it is removed

#### Scenario: A created gateway
- **WHEN** the user adds a gateway
- **THEN** it is cached and the list is read again

#### Scenario: A replaced gateway
- **WHEN** the user replaces a gateway with no key in the request
- **THEN** its models are read again

### Requirement: No key on the page
The AI Gateways page SHALL never show a key.

#### Scenario: A gateway with a key
- **WHEN** the page shows it
- **THEN** no key is shown

### Requirement: Header of a gateway section
The header of a section SHALL show the name, the base URL and a pill for each of
its facts, with a word before each pill. **Key** reads **Set** or **None**.
**Models** reads how many models the gateway lists. **Coding** reads how many
coding models the gateway has (see "Coding models of a gateway").

#### Scenario: A gateway with a key
- **WHEN** the page shows its section
- **THEN** the header shows its base URL, **Key** **Set** and the counts

#### Scenario: Models that load
- **WHEN** the models still load
- **THEN** the count of the coding models shows

### Requirement: Coding pill always shows
The **Coding** pill SHALL always show, because the daemon stores the coding
models.

#### Scenario: A silent gateway
- **WHEN** the gateway does not answer
- **THEN** the **Coding** pill still shows

### Requirement: Default pill
The header of the gateway that holds the default decision model (see "Default
decision model pair") SHALL also have a **Default** pill with the model ID. No
other header has it.

#### Scenario: The default gateway
- **WHEN** a gateway holds the default, folded or not
- **THEN** its header alone shows the **Default** pill

### Requirement: Name and hint of a header pill
The accessible name and the hint of each header pill SHALL state its fact and
its value.

#### Scenario: A pill
- **WHEN** the user reads its hint
- **THEN** it states the fact and the value

### Requirement: Live header pills
The header pills SHALL follow `ai_gateway_updated` and `decision_model_updated`
with no reload.

#### Scenario: A new default
- **WHEN** `decision_model_updated` arrives
- **THEN** the matching header updates

### Requirement: Place of the models table
The models table (see "Columns of the models table") SHALL be directly under the
header, and inside no other table.

#### Scenario: A section
- **WHEN** the page shows a gateway
- **THEN** its table follows the header

### Requirement: Count of a silent gateway
Where a gateway does not answer (see "Unreachable gateway"), **Models** SHALL
read **Not answering** in place of the count.

#### Scenario: A silent gateway
- **WHEN** the gateway does not answer
- **THEN** **Models** reads **Not answering**

### Requirement: Reason of a silent gateway
The section of a gateway that does not answer SHALL show the reason, with a
Retry.

#### Scenario: A silent gateway
- **WHEN** the gateway does not answer
- **THEN** the section says the reason and has a Retry

### Requirement: Section of a failed model read
Where the read of the models fails for another reason, **Models** SHALL read
**Not loaded**.

#### Scenario: A daemon failure
- **WHEN** the daemon, not the gateway, fails
- **THEN** **Models** reads **Not loaded**

### Requirement: Open section at the start
A section SHALL start open.

#### Scenario: A first view
- **WHEN** the page shows a gateway
- **THEN** its section is open

### Requirement: Folding of a section
The chevron in the header of a section SHALL fold and open it.

#### Scenario: A fold
- **WHEN** the user presses the chevron
- **THEN** the section folds

### Requirement: State of a section chevron
`aria-expanded` of the chevron SHALL give the state of its section.

#### Scenario: A folded section
- **WHEN** the user folds a section
- **THEN** `aria-expanded` is false

### Requirement: Header of a folded section
A folded section SHALL keep its header.

#### Scenario: A folded section
- **WHEN** the user folds a section
- **THEN** its header stays

### Requirement: Model read on each opening
Each opening of a section SHALL read the models again.

#### Scenario: A second opening
- **WHEN** the user opens a folded section
- **THEN** the models are read again

### Requirement: Edit and Remove of a section
The header of a section SHALL have an **Edit** button and a menu with
**Remove**.

#### Scenario: A header
- **WHEN** the page shows a gateway
- **THEN** it has **Edit** and a menu with **Remove**

### Requirement: Focus after a dialog
A dialog SHALL give the focus back to the control that opened it.

#### Scenario: A closed dialog
- **WHEN** the user closes a dialog
- **THEN** the focus returns to its control

### Requirement: Focus after a control goes away
Where that control goes away, such as with a removed gateway or with the empty
state, the **Add gateway** button of the page SHALL take the focus.

#### Scenario: A removed gateway
- **WHEN** the section of a removed gateway goes away
- **THEN** **Add gateway** takes the focus

#### Scenario: The first gateway
- **WHEN** the first gateway replaces the empty state that added it
- **THEN** **Add gateway** takes the focus

### Requirement: Empty state of the page
With no gateway, the page SHALL show an empty state with **Add gateway**.

#### Scenario: No gateway
- **WHEN** the page opens with no gateway
- **THEN** it shows the empty state

### Requirement: Loading state of the page
The page SHALL show a skeleton while it reads the gateways.

#### Scenario: A slow read
- **WHEN** the gateways load
- **THEN** a skeleton shows

### Requirement: Failed read of the gateways
A failed read of the gateways SHALL show its reason and a Retry.

#### Scenario: A failed first read
- **WHEN** the read fails
- **THEN** the page shows the reason and a Retry

### Requirement: Failed later read of the gateways
A failed later read SHALL keep the sections under a warning.

#### Scenario: A failed reread
- **WHEN** a later read fails
- **THEN** the sections stay under a warning

### Requirement: Error of the default decision model
An error of the default decision model SHALL show once, above the sections.

#### Scenario: A failed default read
- **WHEN** the default decision model does not load
- **THEN** the page says so once

### Requirement: Wrap on a narrow screen
At 33.9rem, a long name, base URL or reason SHALL wrap, also in an error of the
whole page.

#### Scenario: Long values
- **WHEN** the screen is 33.9rem wide
- **THEN** long names, URLs and reasons wrap

#### Scenario: The reason and its Retry
- **WHEN** a long reason shows on the narrowest screen
- **THEN** it stays clear of its Retry

### Requirement: Long default model ID
A pill SHALL cut a long default model ID short.

#### Scenario: A long ID
- **WHEN** the default model ID is long
- **THEN** the pill cuts it

### Requirement: Hint of a cut model ID
The hint of a pill that cuts a default model ID SHALL hold the ID whole.

#### Scenario: A long ID
- **WHEN** the default model ID is long
- **THEN** the hint holds it whole

### Requirement: No sideways scroll of the page
The AI Gateways page SHALL never scroll sideways.

#### Scenario: A narrow screen
- **WHEN** the screen is 33.9rem wide
- **THEN** the page does not scroll sideways

### Requirement: Refusal at a field
An add or an edit SHALL show a refusal at the field it names.

#### Scenario: A taken name
- **WHEN** the name is taken
- **THEN** the refusal shows under the name field

#### Scenario: A 400 that names a field
- **WHEN** the daemon answers a `400` that names a field
- **THEN** the refusal shows under that field

### Requirement: Name through an edit
An edit SHALL keep the name.

#### Scenario: An edit
- **WHEN** the user edits a gateway
- **THEN** its name stays

### Requirement: Edit with no change
An edit SHALL write nothing when nothing changes.

#### Scenario: No change
- **WHEN** the user saves an unchanged gateway
- **THEN** nothing is written

### Requirement: Base URL of an edit
An edit SHALL always send `base_url`, which the `PUT` requires.

#### Scenario: A new key alone
- **WHEN** the user changes the key alone
- **THEN** the edit sends `base_url`

### Requirement: Key of an edit
An edit SHALL send `api_key` only for a new key, or `""` to clear it.

#### Scenario: A cleared key
- **WHEN** the user clears the key
- **THEN** the edit sends `api_key` `""`

#### Scenario: Only a new URL
- **WHEN** the user changes the base URL alone
- **THEN** the edit sends no `api_key`

#### Scenario: No key to clear
- **WHEN** the user edits a gateway with no key
- **THEN** the page offers no Clear key

#### Scenario: A new gateway with an empty key
- **WHEN** the user adds a gateway with an empty key
- **THEN** the request has no `api_key`

### Requirement: Columns of the models table
The models of a gateway SHALL be a table with the columns **Model**, **Type**,
**Context**, **Owner** and **Ariadne use**.

#### Scenario: A list
- **WHEN** a gateway lists models
- **THEN** the table has these columns

### Requirement: Context window of a model
The context window SHALL be the first of `max_model_len`, `context_length`,
`context_window` and `max_context_length` that is a positive number.

#### Scenario: Two names
- **WHEN** a model has `context_length` and `context_window`
- **THEN** `context_length` gives the window

### Requirement: Owner of a model
The owner SHALL be `owned_by`.

#### Scenario: An owner
- **WHEN** a model has `owned_by`
- **THEN** the **Owner** cell shows it

### Requirement: Missing fact of a model
What the gateway does not give SHALL be `—`.

#### Scenario: No owner
- **WHEN** the gateway gives no owner
- **THEN** the cell shows `—`

### Requirement: Model cell
The Model cell SHALL hold the ID alone. A long ID wraps inside its cell.

#### Scenario: A long ID
- **WHEN** a model has a long ID
- **THEN** it wraps inside its cell

### Requirement: Type pill
Type SHALL be a pill. It reads **Decision** for a decision model and **Chat**
for a chat model (see "Chat model"). A model of another kind shows its raw type.

#### Scenario: A decision model
- **WHEN** a model is a decision model
- **THEN** the pill reads **Decision**

#### Scenario: Another kind
- **WHEN** a model has another type
- **THEN** the pill shows the raw type

### Requirement: Hint of a Chat pill
The hint of a **Chat** pill SHALL also give the raw type, where the gateway
gives one.

#### Scenario: A raw type
- **WHEN** a chat model has the type `vlm`
- **THEN** the hint gives `vlm`

### Requirement: Pills of Ariadne use
Ariadne use SHALL hold one pill for each selection that the row menu offers. A
row whose menu offers both shows both. A row whose menu offers neither shows
`—`.

#### Scenario: Both selections
- **WHEN** the menu of a row offers both
- **THEN** the row has two pills

#### Scenario: No selection
- **WHEN** the menu of a row offers neither
- **THEN** the row shows `—`

### Requirement: Values of the coding pill
The coding selection (see "Coding control of a chat model") SHALL read
**Coding** or **Not used**.

#### Scenario: A model not selected
- **WHEN** a chat model is not a coding model
- **THEN** its pill reads **Not used**

### Requirement: Values of the default pill
The default selection (`desktop-app`, "Row of the default decision model") SHALL
read **Default** or **Not default**.

#### Scenario: A decision model that is not the default
- **WHEN** a decision model is not the default
- **THEN** its pill reads **Not default**

### Requirement: Tint of a selected value
A selected value, **Coding** or **Default**, SHALL have a tint.

#### Scenario: A selected value
- **WHEN** a model is a coding model
- **THEN** its pill has a tint

### Requirement: Muted value
A value that is not selected SHALL be muted.

#### Scenario: A value not selected
- **WHEN** a model is not a coding model
- **THEN** its pill is muted

### Requirement: Icons of the use values
Each of the four use values SHALL have its own icon.

#### Scenario: Four values
- **WHEN** the table shows them
- **THEN** each has its own icon

### Requirement: Skeleton of a loading default
While the default selection loads, a decision model SHALL show a skeleton.

#### Scenario: A slow default
- **WHEN** the default decision model loads
- **THEN** a decision model shows a skeleton

### Requirement: Name and hint of a use pill
The accessible name and the hint of each use pill SHALL state its fact and its
value.

#### Scenario: A pill
- **WHEN** the user reads its accessible name
- **THEN** it states the fact and the value

### Requirement: Side panel of a model
A click on the model row, or the keyboard at its ID, SHALL open the side panel.

#### Scenario: A click on a cell
- **WHEN** the user clicks any cell of a model
- **THEN** the side panel opens

#### Scenario: The keyboard
- **WHEN** the user presses the key at the ID
- **THEN** the side panel opens

### Requirement: Independent default action
The default action SHALL work independently (`desktop-app`, "Writes of the
default decision model").

#### Scenario: A default change
- **WHEN** the user sets a model as the default
- **THEN** the action works apart from the side panel

### Requirement: Fields of the side panel
The panel SHALL show the ID, the gateway, the type, whether it is a decision
model, whether it is a coding model, the context window, the owner and
`created`, in the design of "One design of the facts blocks" in `desktop-app`.

#### Scenario: A model
- **WHEN** its panel opens
- **THEN** it shows these fields

### Requirement: Other fields of the panel
Every other field SHALL follow under **Other fields**, by the gateway's own
name, with a list or an object as JSON.

#### Scenario: An object field
- **WHEN** the gateway gives an object field
- **THEN** it shows as JSON under **Other fields**

### Requirement: Field with no value
A field with no value SHALL NOT show.

#### Scenario: No owner
- **WHEN** the gateway gives no owner
- **THEN** the panel leaves it out

### Requirement: Escape of the side panel
Escape SHALL close the panel.

#### Scenario: Escape
- **WHEN** the user presses Escape
- **THEN** the panel closes

### Requirement: Focus after the side panel
Escape on the side panel SHALL give the focus back to the model.

#### Scenario: Escape
- **WHEN** the user presses Escape
- **THEN** the model has the focus

#### Scenario: A panel opened from the menu
- **WHEN** the user closes a panel that the menu of a folded row opened
- **THEN** the focus goes back to the menu

### Requirement: Chat model
A chat model SHALL be one whose `model_type` is `llm`, `vlm` or none.

#### Scenario: A model with no type
- **WHEN** a model has no type
- **THEN** it is a chat model

### Requirement: Coding control of a chat model
The menu of each chat model row SHALL have **Use for coding** or **Remove from
coding**, and no other menu has either.

#### Scenario: A chat model
- **WHEN** the user opens its menu
- **THEN** it has **Use for coding** or **Remove from coding**

#### Scenario: A decision model
- **WHEN** the user opens its menu
- **THEN** it has neither

### Requirement: Write of the coding control
The coding control SHALL write the whole list to `PUT
/v1/ai-gateways/{name}/coding-models`, in stored order, with an added model
last.

#### Scenario: An add
- **WHEN** the user adds a model
- **THEN** the write has the stored list with that model last

### Requirement: Stale ids in a coding write
The write of the coding control SHALL leave out a stored ID that the gateway no
longer lists as a chat model.

#### Scenario: A changed type
- **WHEN** a stored model is no longer a chat model
- **THEN** the write leaves it out

### Requirement: Refused coding write
A refusal of a coding write SHALL show its reason.

#### Scenario: A refusal
- **WHEN** the daemon refuses the write
- **THEN** the page shows the reason

### Requirement: Coding model in the table
A model in the gateway's `coding_models` SHALL read **Coding** in its row (see
"Columns of the models table").

#### Scenario: A coding model
- **WHEN** the table shows it
- **THEN** its row reads **Coding**

### Requirement: Coding model in the side panel
The side panel SHALL say whether the model is a coding model.

#### Scenario: A coding model
- **WHEN** its panel opens
- **THEN** it says so

### Requirement: Live coding marks
`ai_gateway_updated` SHALL update the row and the side panel with no reload (see
"Desktop patch of an updated gateway").

#### Scenario: An event
- **WHEN** the coding models change
- **THEN** the row and the panel update

### Requirement: Wide models table
From 60rem of table the columns SHALL lie side by side.

#### Scenario: A wide table
- **WHEN** the table is 60rem or more
- **THEN** the columns are side by side

#### Scenario: The longest values
- **WHEN** the columns hold the longest values
- **THEN** they fit side by side

### Requirement: Folded models table
Below 60rem the table SHALL fold as the Forge tables do (`desktop-app`, "Fold of
the Forge tables"): it shows no headings, and each row stacks its cells with the
model ID first. A word stands before each value: **Type**, **Context**,
**Owner** and **Ariadne**. The menu ends the last line.

#### Scenario: A narrow table
- **WHEN** the table is below 60rem
- **THEN** each row stacks its cells with a word before each value

### Requirement: Tab stops of a folded row
The row and then its menu SHALL be the tab stops of a folded row.

#### Scenario: The keyboard
- **WHEN** the user tabs through a folded table
- **THEN** each row and then its menu take the focus

#### Scenario: Each control
- **WHEN** the user walks the page with the keyboard
- **THEN** each control is reached in order

### Requirement: No sideways scroll of the table
The table SHALL NOT scroll sideways down to a width of 33.9rem.

#### Scenario: The narrowest width
- **WHEN** the width is 33.9rem
- **THEN** the table does not scroll sideways

#### Scenario: The coding controls
- **WHEN** the screen is the narrowest one
- **THEN** the coding controls of a model stay inside it

### Requirement: Default decision model pair
The store SHALL hold one pair of the default decision model, a gateway name and
a model ID, or no pair. The store gives the pair on a read.

#### Scenario: A set default
- **WHEN** a default is set
- **THEN** the store holds the gateway and the model

#### Scenario: A restart
- **WHEN** the daemon opens its database again
- **THEN** the pair is still there

### Requirement: Pair through a gateway deletion
A gateway deletion SHALL keep the pair.

#### Scenario: A deleted gateway
- **WHEN** the user deletes the gateway of the default
- **THEN** the pair stays

### Requirement: Read of the default decision model
`GET /v1/decision-model` SHALL read `{ gateway, model }`. Each field is a
string, or both are null.

#### Scenario: No default
- **WHEN** a client reads with no default
- **THEN** both fields are null

### Requirement: Write of the default decision model
`PUT /v1/decision-model` SHALL replace that pair with the same shape.

#### Scenario: A write
- **WHEN** a client puts a pair
- **THEN** it replaces the stored pair

### Requirement: Clear of the default decision model
Two nulls in the `PUT` SHALL clear the pair.

#### Scenario: A clear
- **WHEN** a client puts two nulls
- **THEN** the pair is cleared

#### Scenario: After a gateway deletion
- **GIVEN** the gateway of the default is deleted
- **WHEN** a client puts two nulls
- **THEN** the pair is cleared

### Requirement: Requirements of a default
A set of the default SHALL require a gateway that exists and an ID that the
gateway lists as a decision model.

#### Scenario: A listed decision model
- **WHEN** the gateway lists the ID as a decision model
- **THEN** the set is accepted

### Requirement: Refused default
An unknown gateway, an ineligible model or a half pair SHALL give a 400 with a
reason.

#### Scenario: An unknown gateway
- **WHEN** a client sets a gateway that does not exist
- **THEN** the answer is 400 with a reason

#### Scenario: An ineligible model
- **WHEN** the model is not a decision model
- **THEN** the answer is 400 with a reason

#### Scenario: A half pair
- **WHEN** a client sends one field alone
- **THEN** the answer is 400 with a reason

### Requirement: Failed model listing of a default
A failed model listing SHALL give a 502.

#### Scenario: A silent gateway
- **WHEN** the gateway does not list its models
- **THEN** the answer is 502

### Requirement: decision_model_updated event
Every successful write of the default SHALL publish `decision_model_updated`
with the two fields, including when a write repeats the stored choice or clears
it. The host pushes follow "Decision model on a change" in `hosts`.

#### Scenario: A repeated write
- **WHEN** a client puts the stored choice again
- **THEN** the event is published

#### Scenario: A clear
- **WHEN** a client clears the default
- **THEN** the event carries two nulls

### Requirement: ai-gateway default command
`ariadne ai-gateway default GATEWAY MODEL` SHALL set the pair.

#### Scenario: A set
- **WHEN** the user runs it with a gateway and a model
- **THEN** the pair is set

### Requirement: Clear of the default on the CLI
The `default` command with `--clear` SHALL clear the pair.

#### Scenario: A clear
- **WHEN** the user runs `ai-gateway default --clear`
- **THEN** the pair is cleared

### Requirement: Show of the default on the CLI
With no arguments, the `default` command SHALL show the pair or report that
there is no default.

#### Scenario: No default
- **WHEN** the user runs `ai-gateway default` with no default set
- **THEN** it reports that there is none

### Requirement: Local-only default writes
Only `local` SHALL accept CLI writes of the default (`command-line-interface`,
"Synced settings that are local only").

#### Scenario: A named host
- **WHEN** the user sets the default with `--host`
- **THEN** the CLI refuses

### Requirement: Default mark on the CLI
`ariadne ai-gateway models NAME` SHALL mark the row that matches both fields of
the default.

#### Scenario: The default model
- **WHEN** the user lists the models of the default gateway
- **THEN** the default row has a mark

### Requirement: Desktop controls of the default
The desktop controls of the default SHALL follow "Writes of the default decision
model" in `desktop-app`.

#### Scenario: A control
- **WHEN** the user sets the default on the desktop
- **THEN** it follows that rule

### Requirement: Coding models of a gateway
A gateway SHALL have a list of coding models: the ids of the models that a
coding agent can run on.

#### Scenario: A list
- **WHEN** the user selects two models
- **THEN** the gateway has these two ids

### Requirement: Empty default of the coding models
The list of coding models SHALL be empty by default.

#### Scenario: A new gateway
- **WHEN** a gateway is created
- **THEN** its coding models are empty

### Requirement: coding_models of AiGatewayDto
Every `AiGatewayDto` SHALL carry the list as `coding_models`, in stored order.

#### Scenario: A read
- **WHEN** a client reads a gateway
- **THEN** `coding_models` is in stored order

#### Scenario: The document
- **WHEN** a client reads the OpenAPI document
- **THEN** it has `coding_models`

### Requirement: Write of the coding models
`PUT /v1/ai-gateways/{name}/coding-models` with `{"models": [...]}` SHALL write
the whole list, without its duplicates.

#### Scenario: A duplicate
- **WHEN** the body names a model twice
- **THEN** the stored list has it once

### Requirement: Answer of a coding write
A write of the coding models SHALL answer `200` with the `AiGatewayDto`.

#### Scenario: A write
- **WHEN** the write succeeds
- **THEN** the answer is `200` with the gateway

### Requirement: Event of a coding write
A write of the coding models SHALL publish `ai_gateway_updated`.

#### Scenario: A write
- **WHEN** the write succeeds
- **THEN** the event is published

### Requirement: New coding model check
The gateway MUST list each model that is new to the list as a chat model: a
`model_type` of `llm` or `vlm`, or none. Another model is a `400` that names it.

#### Scenario: A chat model
- **WHEN** a new id is a chat model of the gateway
- **THEN** it is accepted

#### Scenario: Another model
- **WHEN** a new id is not a chat model
- **THEN** the answer is `400` and names it

#### Scenario: One read
- **WHEN** a write adds two models
- **THEN** the daemon reads the gateway one time

### Requirement: Silent gateway at a coding write
A gateway that does not answer at a write of the coding models SHALL give the
`502` of "Unreachable gateway".

#### Scenario: No answer
- **WHEN** the write adds a model and the gateway does not answer
- **THEN** the answer is that `502`

### Requirement: Removal without a gateway read
A write that only takes models away or moves them SHALL NOT read the gateway.

#### Scenario: A removal
- **WHEN** a write only removes a model
- **THEN** the gateway is not read

### Requirement: Synced write of the coding models
`synced: true` in the body SHALL store the list with no read of the gateway.

#### Scenario: A push
- **WHEN** the body has `synced: true`
- **THEN** the list is stored with no read

### Requirement: Sender of a synced write
Only a daemon that pushes its list to a host SHALL send `synced: true` (`hosts`,
"Coding models push").

#### Scenario: A host push
- **WHEN** the source pushes its coding models
- **THEN** the body has `synced: true`

#### Scenario: A drift on the host
- **WHEN** the coding models of the host differ
- **THEN** the digest finds it and the source repairs it

### Requirement: ai-gateway coding commands
`ariadne ai-gateway coding` SHALL have `ls NAME`, `add NAME MODEL...` and `rm
NAME MODEL...`.

#### Scenario: An add
- **WHEN** the user runs `coding add`
- **THEN** the list changes

### Requirement: Output of the coding commands
Each coding command SHALL print the list after its change.

#### Scenario: An add
- **WHEN** the user runs `coding add`
- **THEN** it prints the new list

### Requirement: Removal of a model not in the list
`rm` SHALL refuse a model that is not in the list.

#### Scenario: An unselected model
- **WHEN** the user removes a model that is not selected
- **THEN** nothing is written

### Requirement: Local-only coding commands
All three coding commands SHALL run on `local` only.

#### Scenario: A named host
- **WHEN** the user runs `coding add` with `--host`
- **THEN** the CLI refuses

### Requirement: Catalog row of a coding model
The catalog of `claude-acp` SHALL have the row `claude-acp:<gateway>/<model>`
for each coding model that the gateway of this daemon lists as a chat model
(`models-effort-and-pins`, "Rows of gateway models").

#### Scenario: A selected model
- **WHEN** the gateway lists a coding model as a chat model
- **THEN** the catalog has its row

### Requirement: Gateway reads of the catalog
The daemon SHALL read the gateways when it starts and on each refresh of the
agents.

#### Scenario: A refresh
- **WHEN** the user refreshes the agents
- **THEN** the gateways are read

### Requirement: Catalog after an added coding model
A write of the coding models that adds a model SHALL use, for the catalog, the
list that the check of the new model read (see "New coding model check").

#### Scenario: An add
- **WHEN** a write adds a model
- **THEN** the catalog uses the list that the check read

### Requirement: Catalog rows after another coding write
A write of the coding models that adds no model SHALL keep the catalog rows of
the models that stay.

#### Scenario: A removal
- **WHEN** a write removes a model
- **THEN** the other rows stay

### Requirement: Gateway read of a host after a push
A host that takes a push with a new model SHALL read its gateway after the
answer.

#### Scenario: A new model
- **WHEN** a push adds a model
- **THEN** the host reads its gateway after it answers

### Requirement: Silent gateway in the catalog
A gateway that does not answer SHALL give no catalog row.

#### Scenario: A silent gateway
- **WHEN** a refresh meets a silent gateway
- **THEN** it has no row for it

### Requirement: Refresh with a silent gateway
The refresh SHALL succeed where a gateway does not answer.

#### Scenario: A silent gateway
- **WHEN** a refresh meets a silent gateway
- **THEN** the refresh succeeds

### Requirement: Pin on a gateway
A pin SHALL be on a gateway where its agent can run on one, a stored gateway has
the name before the first `/` of its model, and the agent's own catalog does not
list the model.

#### Scenario: A gateway model
- **WHEN** all three conditions hold
- **THEN** the pin is on the gateway

#### Scenario: An own model
- **WHEN** the agent's own catalog lists the model
- **THEN** the pin is not on a gateway

### Requirement: Coding model of a pin
A coding model of the gateway SHALL always be on the gateway.

#### Scenario: A coding model
- **WHEN** a pin names a coding model
- **THEN** it is on the gateway

### Requirement: Environment of a gateway session
A session with such a pin SHALL start `claude-acp` with the environment that
`omlx launch claude` sets, as this block lists it:

```
- ANTHROPIC_BASE_URL: the base_url without its /v1.
- ANTHROPIC_AUTH_TOKEN: the key, or a placeholder where the gateway has none.
  ANTHROPIC_API_KEY is empty.
- ANTHROPIC_MODEL, ANTHROPIC_DEFAULT_OPUS_MODEL,
  ANTHROPIC_DEFAULT_SONNET_MODEL, ANTHROPIC_DEFAULT_HAIKU_MODEL and
  CLAUDE_CODE_SUBAGENT_MODEL: the model.
- CLAUDE_CODE_MAX_CONTEXT_TOKENS: the context window (see "Context window of
  a model"), where the gateway gives one. CLAUDE_CODE_AUTO_COMPACT_WINDOW has
  the same value where it is from 100,000 to 1,000,000.
- API_TIMEOUT_MS is 3000000, and CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC
  is 1.
```

#### Scenario: A gateway session
- **WHEN** a session starts on a gateway model
- **THEN** `claude-acp` runs against the gateway with this environment

#### Scenario: No key and no window
- **WHEN** the gateway has no key and gives no context window
- **THEN** the session sends a placeholder token and no window

### Requirement: No model option on a gateway session
The daemon SHALL NOT send the model or an effort as a configuration option to a
gateway session (`acp-runtime`, "Model of a gateway session from its
environment").

#### Scenario: A launch
- **WHEN** a gateway session starts
- **THEN** no model or effort option is sent

### Requirement: Session on the agent's own model
A session on the agent's own model SHALL get none of the gateway environment.

#### Scenario: An own model
- **WHEN** a session starts on the agent's own model
- **THEN** it gets no gateway setting

### Requirement: Model list before a launch
The launch SHALL read the model list of the gateway first.

#### Scenario: A launch
- **WHEN** a gateway session starts
- **THEN** the gateway list is read first

### Requirement: Failed gateway launch
The launch SHALL fail with the reason where the gateway does not answer, does
not list the chat model, or gives it a context window below 49,152 tokens.

#### Scenario: A silent gateway
- **WHEN** the gateway does not answer
- **THEN** the launch fails with the reason

#### Scenario: An unlisted model
- **WHEN** the gateway does not list the chat model
- **THEN** the launch fails with the reason

#### Scenario: A small window
- **WHEN** the context window is below 49,152 tokens
- **THEN** the launch fails with the reason

### Requirement: Switch of a gateway model
A switch to a gateway model, from one, or between two SHALL start a new session
with the handoff of "Cross-agent switch" in `sessions-terminals-and-logs`. The
environment of a running agent cannot change.

#### Scenario: A switch
- **WHEN** the user switches to a gateway model
- **THEN** a new session starts with the handoff

#### Scenario: From a gateway model
- **WHEN** the user switches from a gateway model
- **THEN** the session lands on the new model

### Requirement: Gateway read before the old agent stops
The daemon SHALL read the new gateway before it stops the old agent, so a
refused switch leaves the session as it is.

#### Scenario: A down gateway
- **WHEN** the switch targets a gateway that is down
- **THEN** the session stays as it is

### Requirement: Key in the agent environment
The agent SHALL have the key in its environment.

#### Scenario: A keyed gateway
- **WHEN** a session starts on it
- **THEN** the agent environment has the key

### Requirement: Key in the outputs of a gateway session
The daemon SHALL put `[key]` in the place of the key in all that a session on a
gateway gives out: the events, the live updates, the snapshot of a running turn,
the title, the commands and the login of the session, its open questions, and
the log lines.

#### Scenario: A printed key
- **WHEN** the agent prints the key
- **THEN** no event, answer or log carries it

#### Scenario: A running turn
- **WHEN** a client reads the snapshot
- **THEN** it carries no key

#### Scenario: An open question
- **WHEN** the session asks a question with the key
- **THEN** the question has `[key]`

### Requirement: Cleaned permission request
A permission request SHALL be cleaned before the daemon judges it. The learned
choice, its event and its push to the hosts therefore have `[key]` too.

#### Scenario: A request with the key
- **WHEN** a request has the key
- **THEN** the learned choice has `[key]`

### Requirement: Match of a cleaned choice
A later request of the same call SHALL still match the cleaned choice.

#### Scenario: A later request
- **WHEN** the same call comes again
- **THEN** it matches the choice

### Requirement: Cleaned text for the decision model
The decision model SHALL get the cleaned text of a permission request and of a
session error.

#### Scenario: A session error
- **WHEN** a session fails with the key in its error
- **THEN** the decision model and the error carry no key
