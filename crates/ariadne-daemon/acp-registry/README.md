# The vendored ACP registry index

`registry.json` is a snapshot of the index the Agent Client Protocol
publishes, taken verbatim on **2026-12-28** from

    https://cdn.agentclientprotocol.com/registry/v1/latest/registry.json

It names every agent that a user can install, its current version, and where
its build or its package comes from. At every start, the daemon uses this
snapshot unless it has a newer stored index.

The index alone installs nothing. `ariadne agent install <id>` downloads the
version that the index names into `<ariadne home>/agents/<id>/<version>/`, and
an installed agent keeps its version until `ariadne agent upgrade <id>`. An
agent of the index on the daemon's `PATH` is not registered. See
[`agent-install`](../../../openspec/specs/agent-install/spec.md).

Refresh it by fetching that URL again and committing the file as it arrived.
Update this date and `SHIPPED_INDEX_DATE` in `src/acp_discovery.rs` together.
The daemon compares the stored index's fetch time with that date at midnight UTC.
