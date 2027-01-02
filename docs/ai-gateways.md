# AI gateways

An AI gateway is a server with an OpenAI-compatible API, such as oMLX on your
own machine. Give Ariadne its address and a name, and the daemon lists the
models it has. Ariadne marks the decision models, and runs Claude Code on the
models that you select.

## Add a gateway

Give the address up to and including `/v1`:

```sh
ariadne ai-gateway add omlx --base-url http://127.0.0.1:8000/v1
ariadne ai-gateway add office --base-url https://ai.example.com/v1 --api-key "$OFFICE_KEY"
```

A name has letters, digits, `-` and `_`. The names `local` and `all` are
reserved. The daemon does not call the gateway when you add it.

## See its models

```sh
ariadne ai-gateway models omlx
```

The daemon asks the gateway at each call, and waits up to 3 seconds. The table
shows the ID and the type of each model, and a mark on each decision model. A
decision model is one that the gateway lists with `"model_type": "decision"`.
A gateway that gives no type has no decision model.

When the gateway does not answer or refuses, the command prints the reason in
the gateway's own words.

## Choose the default decision model

```sh
ariadne ai-gateway default omlx d3-ultra
ariadne ai-gateway default
ariadne ai-gateway default --clear
```

Ariadne accepts a model that the named gateway lists as a decision model.
The desktop app marks the default. Removing the gateway keeps the selection
until you clear it or choose another model. The [AI permission
mode](permissions.md#the-ai-permission-model) asks this model, unless you give
it a gateway and a model of its own.

A refresh of the agents on `local` asks the default decision model to [rank
each unranked model](configuration.md).

## Run Claude Code on a model

Select each model that you want to run as a coding model:

```sh
ariadne ai-gateway coding add omlx qwen3-coder
ariadne ai-gateway coding ls omlx
ariadne ai-gateway coding rm omlx qwen3-coder
```

Ariadne accepts a chat model: one that the gateway lists with the type `llm` or
`vlm`, or with no type. The gateway must answer when you add a model. You can
remove a model while the gateway is down.

The model is then in the catalog of Claude Code as
`claude-acp:<gateway>/<model>`:

```sh
ariadne models ls
ariadne task create -d "Add rate limiting" --repo ~/projects/api \
    --model claude-acp:omlx/qwen3-coder
```

`ariadne agent refresh` reads the gateways again. A gateway that does not
answer, or that no longer lists the model, has no row in the catalog.

A session on this model starts Claude Code with the settings that
`omlx launch claude` uses. The gateway must therefore also serve the Anthropic
API, `/v1/messages`, at the same address. Your Claude login is not used.

- The model has no effort. Its rank is always `local`, and you cannot change it.
- `ariadne models disable` and `enable` work on it as on any other model.
- The session does not start when the gateway does not answer, or when the
  context window is below 49,152 tokens. The error says why.
- A [switch](resuming-sessions.md) to or from this model starts a new session
  with a handoff.
- The [automatic switch](cli.md#exhausted-models-and-automatic-switching) does
  not choose it, and does not leave it.

## Change or remove a gateway

```sh
ariadne ai-gateway ls
ariadne ai-gateway edit office --api-key "$NEW_KEY"
ariadne ai-gateway edit office --clear-api-key
ariadne ai-gateway rm office
```

`edit` changes only what you name.

## In the desktop app

Open **AI Gateways** in the sidebar. The screen shows one section for each
gateway. The header of a section shows the name, the base URL and these pills:

- **Key**: **Set** or **None**.
- **Models**: the number of models.
- **Coding**: the number of coding models.
- **Default**: the default decision model. Only the gateway that holds it has
  this pill.

The models are in a table under the header. A narrow window stacks each row of
the table, with a word before each value.

- **Add gateway** asks for a name, a base URL and an optional API key.
- Click the chevron in a header to fold or open the section.
- **Edit** changes a gateway. The name stays. Leave **API key** empty to keep
  the stored key, or select **Clear key** to remove it.
- **Remove**, in the **⋮** menu of the header, removes a gateway after you
  confirm.
- The models table shows the ID, the type, the context window, the owner and the
  Ariadne use of each model.
- The type reads **Decision** for a decision model and **Chat** for a chat
  model. A chat model has the type `llm` or `vlm`, or no type. Point at
  **Chat** to see the type that the gateway gives. Another model shows its type.
- The Ariadne use reads **Coding** or **Not used** for a chat model. It reads
  **Default** or **Not default** for a decision model. Another model shows
  **—**.
- When a gateway does not answer, **Models** reads **Not answering**. The section
  shows the reason. Click **Retry** to read the models again.
- Select **Set as default** in the **⋮** menu of a decision model. The model
  then reads **Default**, and its menu has **Clear default**.
- Select **Use for coding** in the **⋮** menu of a chat model to add it to the
  coding models. The model then reads **Coding**. Select **Remove from coding**
  to remove it.
- Select a model to open its details in a side panel. The panel shows every
  field that has a value for the model, and whether it is a coding model.

The **Agents** screen shows the rank of a gateway model as **Local**. You cannot
change it, and a bulk rank edit skips the model.

The screen reads and writes `local`, whichever host the picker selects.

## The key

The daemon keeps the key in its database and sends it to the gateway as a
bearer token. No command and no API answer shows it: `ls` prints `set`, or `—`
for a gateway with no key.

Claude Code has the key in its environment when it runs on a model of the
gateway. If the agent prints the key, Ariadne shows `[key]` in its place in the
console, the events and the log.

## Other hosts

`local` pushes each gateway to every host, with its key and its coding models.
A host lists a coding model only where the gateway answers from that host and
has the model. Then `local` pushes the default decision model. Older hosts that lack this route still take the other
settings. A host that supports the route but lacks the selected gateway
reports a sync error for the default. Clear the default or select another
model to let sync finish.

Make your changes on `local`. An address such as `http://127.0.0.1:8000/v1`
means the host's own machine there. For a gateway that every host must reach, give an address that
works from each one. See [what this daemon pushes to each
host](configuration.md#what-this-daemon-pushes-to-each-host).

The rules are in [`ai-gateways`](../openspec/specs/ai-gateways/spec.md).
