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
| 11 | Request of the price fetch |
| 12 | Failed price fetch<br>Bad price document |
| 13 | Fetched row over the snapshot<br>Model of the snapshot alone |
| 14 | Newer snapshot |
| 15 | Switch off of the price fetch<br>Price fetch off in tests<br>Test of the price fetch<br>Runs that start no daemon<br>Daemon without the variable |
| 16 | Price lookup |
| 17 | Model name of a lookup<br>Suffix in brackets<br>Effort at the end of an antigravity model |
| 18 | Providers of each agent<br>Agent with no price |
| 19 | Claude aliases |
| 20 | Default claude alias |
| 21 | Uncertain claude alias |
| 22 | Option names of discovery<br>Catalog without names |
| 23 | Antigravity presets |
| 24 | Gateway and local models |
| 25 | Price route<br>Fields of a price row |
