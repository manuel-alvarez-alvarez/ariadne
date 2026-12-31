# Rules of metrics

Each row maps a rule of `specs/035-metrics.md` to the requirements of
`openspec/specs/metrics/spec.md` that hold it. The main requirement of
the rule comes first. A requirement that two rules state is in the row of each
one.

| Old rule | Requirements |
| --- | --- |
| Introduction | Meter of the instruments<br>Storage of the instruments<br>One source of stats<br>Drop of the stats ledger table<br>Removal of the stats routes |
| 1 | One recorder |
| 2 | No id or path in an attribute<br>Repository attribute<br>Model attribute<br>No agent attribute<br>Tool name label<br>Call details in the transcript<br>Newly recorded points alone |
| 3 | Label of an absent value |
| 4 | Monotonic counters<br>Unit of a histogram<br>Buckets of a histogram |
| 5 | Prometheus name of an instrument |
| 6 | Recording of task metrics |
| 7 | Recording of a goal ending<br>Two endings of one goal |
| 8 | Recording of attention<br>Flag raised before the daemon started |
| 9 | Recording of a run end<br>One count for a launch<br>Ends from before the daemon started |
| 10 | Step of a usage write |
| Group 1: what the work did | Counter of ended tasks<br>Lead time of a task<br>Time of a task in a status<br>Counter of ended goals<br>Lead time of a goal<br>Counter of ended sessions<br>Lifetime of a session<br>Counter of tokens<br>Counter of cost<br>Counter of switches<br>Counter of permission answers<br>Wait for a permission<br>Counter of raised flags<br>Counter of cleared flags<br>Wait of a flag |
| 11 | Step of a usage write<br>No record for a falling delta |
| 11a | Cost of a usage write<br>No record for no added cost<br>Startup backfill not counted |
| 12 | Landed attribute<br>Model of a task<br>Task with no column |
| 13 | Answer attribute of a permission |
| 14 | Step attribute |
| Group 2: live state | Gauge of active tasks<br>Gauge of active goals<br>Gauge of live sessions<br>Gauge of pending flags |
| 15 | Counts read on each collection<br>Runtime of a gauge read<br>Failed gauge read<br>Zero for an emptied attribute set<br>Series of a gauge that observes nothing |
| Group 3: daemon health | Duration of a request<br>Duration of a scheduler pass<br>Counter of launches<br>Duration of a launch<br>Duration of a forge fetch<br>Counter of webhook deliveries<br>Gauge of event stream followers<br>Counter of stream resyncs<br>Gauge of database size<br>Counter of retention deletes<br>Counter of CPU time<br>Gauge of memory |
| 16 | Route template of a request<br>Routes that are not timed |
| Group 4: agent activity | Counter of turns<br>Duration of a turn<br>Counter of tool calls<br>Counter of AI permission decisions<br>Latency of AI permission decisions |
| 17 | Drop of the stats ledger table<br>Removal of the stats routes |
