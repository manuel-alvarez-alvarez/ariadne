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

## Change or remove a gateway

```sh
ariadne ai-gateway ls
ariadne ai-gateway edit office --api-key "$NEW_KEY"
ariadne ai-gateway edit office --clear-api-key
ariadne ai-gateway rm office
```

`edit` changes only what you name.

## The key

The daemon keeps the key in its database and sends it to the gateway as a
bearer token. No command and no API answer shows it: `ls` prints `set`, or `—`
for a gateway with no key.

## Other hosts

`local` pushes each gateway to every host, with its key. Make your changes on
`local`. An address such as `http://127.0.0.1:8000/v1` means the host's own
machine there. For a gateway that every host must reach, give an address that
works from each one. See [what this daemon pushes to each
host](configuration.md#what-this-daemon-pushes-to-each-host).

The rules are in [the AI gateways specification](../specs/042-ai-gateways.md).
