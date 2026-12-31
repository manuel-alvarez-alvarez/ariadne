# Rules of model-prices

Each row maps a rule of `specs/045-model-prices.md` to the requirements of
`openspec/specs/model-prices/spec.md` that hold it. The main requirement of the
rule comes first. A requirement that two rules state is in the row of each one.

| Old rule | Requirements |
| --- | --- |
| 1 | Source of the prices<br>Providers of the table |
| 2 | Values of a price |
| 3 | Cache price that the source leaves out |
| 4 | Base price of a model |
| 5 | Model with no cost<br>Malformed cost<br>Explicit null cost or price |
| 6 | Snapshot in the binary |
| 7 | Snapshot command |
| 8 | Prices without a network |
| 9 | Daily price fetch<br>Stored fetch |
| 10 | Day of the fetch |
| 11 | Request of the price fetch<br>No user data in the price fetch |
| 12 | Last table after a failed fetch<br>Warning of a failed fetch |
| 13 | Fetched row over the snapshot<br>Model of the snapshot alone |
| 14 | Newer snapshot |
| 15 | Switch off of the price fetch<br>Price fetch off in tests<br>Test of the price fetch<br>Runs that start no daemon<br>No fetch without a daemon<br>Daemon without the variable |
| 16 | Price lookup |
| 17 | Model name of a lookup<br>Suffix in brackets<br>Effort at the end of an antigravity model |
| 18 | Provider of claude-acp<br>Provider of codex-acp<br>Providers of antigravity-acp<br>Agent with no price |
| 19 | Claude aliases |
| 20 | Default claude alias |
| 21 | Uncertain claude alias |
| 22 | Option names of discovery<br>Catalog without names |
| 23 | Price of the gemini-4-carbon preset<br>Price of the gemini-4-neon preset |
| 24 | Price of a gateway model<br>Price of a local model |
| 25 | Price route<br>Fields of a price row |
