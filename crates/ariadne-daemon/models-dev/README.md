# The vendored model prices

`prices.json` is a snapshot of `https://models.dev/api.json`, reduced to the
token prices of the `anthropic`, `openai` and `google` providers. The daemon
ships it, and uses it where it has no newer fetch of its own. See
[`model-prices`](../../../openspec/specs/model-prices/spec.md).

Make it again with:

```sh
cargo run -p ariadne-daemon --example price-snapshot
```

The command writes the file, with the time in `taken_at`. Commit it as it is.
Do not edit it by hand.
