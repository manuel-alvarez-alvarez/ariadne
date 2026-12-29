# AI gateways

An AI gateway is a server with an OpenAI-compatible API, such as oMLX on your
own machine. Give Ariadne its address and a name, and the daemon lists the
models it has. Ariadne marks the decision models.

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
The models table marks the default. Removing the gateway keeps the selection
until you clear it or choose another model. The [AI permission
mode](permissions.md#the-ai-permission-model) asks this model, unless you give
it a gateway and a model of its own.

A refresh of the agents on `local` asks the default decision model to [rank
each unranked model](configuration.md).

## Change or remove a gateway

```sh
ariadne ai-gateway ls
ariadne ai-gateway edit office --api-key "$NEW_KEY"
ariadne ai-gateway edit office --clear-api-key
ariadne ai-gateway rm office
```

`edit` changes only what you name.

## In the desktop app

Open **AI Gateways** in the sidebar. The table shows the name, the base URL, and
`set` or `—` for the key of each gateway.

- **Add gateway** asks for a name, a base URL and an optional API key.
- Each row has a **⋮** menu with **Show models**, **Edit** and **Remove**.
- **Edit** changes a gateway. The name stays. Leave **API key** empty to keep
  the stored key, or select **Clear key** to remove it.
- **Remove** removes a gateway, after you confirm.
- **Show models** shows the models of a gateway in a table: the ID, the type, the
  context window and the owner. Each decision model has a **decision** badge.
  When the gateway does not answer, it shows the reason.
- Select **Set as default** in the **⋮** menu of a decision model. The selected
  model shows a **default** badge, and its menu has **Clear default**.
- Select **Use for coding** in the **⋮** menu of a chat model to add it to the coding models. A
  chat model has the type `llm` or `vlm`, or no type. The model shows a
  **coding** badge. Select **Remove from coding** to remove it.
- Select a model to open its details in a side panel. The panel shows every
  field that the gateway gives for the model, and whether it is a coding model.

The **Agents** screen shows the rank of a gateway model as **Local**. You cannot
change it, and a bulk rank edit skips the model.

The screen reads and writes `local`, whichever host the picker selects.

## The key

The daemon keeps the key in its database and sends it to the gateway as a
bearer token. No command and no API answer shows it: `ls` prints `set`, or `—`
for a gateway with no key.

## Other hosts

`local` pushes each gateway to every host, with its key. Then it pushes the
default decision model. Older hosts that lack this route still take the other
settings. A host that supports the route but lacks the selected gateway
reports a sync error for the default. Clear the default or select another
model to let sync finish.

Make your changes on `local`. An address such as `http://127.0.0.1:8000/v1`
means the host's own machine there. For a gateway that every host must reach, give an address that
works from each one. See [what this daemon pushes to each
host](configuration.md#what-this-daemon-pushes-to-each-host).

The rules are in [the AI gateways specification](../specs/042-ai-gateways.md).
