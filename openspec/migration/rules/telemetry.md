# Rules of telemetry

Each row maps a rule of `specs/033-telemetry.md` to the requirements of
`openspec/specs/telemetry/spec.md` that hold it. The main requirement of
the rule comes first. A requirement that two rules state is in the row of each
one.

| Old rule | Requirements |
| --- | --- |
| 1 | Second database for telemetry<br>Independent checkpoint of the telemetry file<br>Own migrations of the telemetry store<br>Guard of both migration directories |
| 2 | Row of a time series<br>Sample of a change<br>Index of the samples not rolled up<br>Series of a histogram<br>Row of an hourly rollup<br>Row of a quarter<br>Row of a log record<br>Service of a log record |
| 3 | Batch write of log records<br>Batch write of metric points<br>Read API for PromQL and Loki queries<br>Read of log records by filter<br>Read of series by label matchers<br>Read of samples and rollups<br>Read of label names and values<br>Read of metric metadata<br>Read of many series |
| 3a | Sample written only on a change<br>Export of one writer<br>Writer of an export<br>Series held by an export<br>Comparison with the newest export<br>No change of a counter<br>No change of a gauge<br>No change of a histogram<br>No delta values<br>Two values at one time<br>Export behind the last hourly pass |
| 3b | Export times of each writer |
| 3c | End of a series<br>End of series at a restart<br>End of a series of a failed gauge read |
| 3d | Point of each export<br>No point without an export<br>Query as from every export |
| 3e | Late export from a clock that stepped back<br>Next export after a late one<br>Late sample in its hour<br>Late sample and the carried value |
| 3f | Samples from before change-only storage |
| 3g | Zero before the first value of a USD counter<br>Zero written with the value<br>No zero for other counters |
| 4 | Hourly retention job<br>Rollup of old samples<br>Rise kept in the hourly row<br>One count for each export<br>Writes of the hourly pass<br>Repeated rollup and late sample<br>Rise after a late sample<br>No rise once the samples are gone<br>Deletion of old data<br>Removal of series metadata<br>Checkpoint after retention<br>Positive retention keys |
| 4a | Value kept for a series that holds it<br>Export times before the cutoff<br>Series with no sample left |
| 4b | Quarter rows of expired counter samples<br>No quarters for a late expired sample<br>Quarter rows go with the hour |
| 5 | Logger provider over tracing<br>Global meter provider<br>Threads of the providers<br>Shared runtime of the exporters<br>Resource of the daemon<br>Service name of a log batch<br>Standard output beside the pipeline<br>Shutdown of the providers |
| 6 | Metric of the pipeline<br>Own export of the counter<br>Service name on every point<br>Colliding attribute moved aside<br>Service read from the reserved key |
| 7 | Log routes read the store<br>Query parameters of the log routes<br>Opening snapshot of the stream<br>Follow of the stream<br>No replay of the stream<br>Fields of a log line<br>Message of a log line |
| 8 | Flags of daemon logs |
| 9 | Filters of the desktop logs drawer<br>Reconnect on a picked filter |
| 10 | Log export of the CLI<br>Level selection of the CLI<br>CLI telemetry off<br>Native shell logs in desktop diagnostics<br>Levels of the native shell<br>Agent events outside telemetry |
