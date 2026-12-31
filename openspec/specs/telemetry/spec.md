# Telemetry Specification

## Purpose

One telemetry store, apart from `ariadne.db`, holds operational logs and metric
samples from the daemon, CLI, and desktop through OpenTelemetry. It has its own
retention and daemon-log read routes.

In scope:

- the telemetry database and its schema
- the write and read API over it
- the OpenTelemetry SDK pipeline that feeds it from the daemon's own `tracing`
  events and metrics
- hourly rollup and retention
- `GET /v1/logs` and `GET /v1/logs/stream` read from it

Out of scope:

- OTLP ingest implementation (a separate task writes through the API here)
- PromQL evaluation and a `/api/v1/*` or `/loki/api/v1/*` query surface (a later
  task reads through the API here)
- any metric instrument beyond `ariadne.telemetry.records`
- any change to the `ariadne.db` schema

## Requirements

### Requirement: Second database for telemetry
The telemetry store SHALL open a second SQLite database, `<home>/telemetry.db`,
under the same pragmas as `ariadne.db`: WAL journaling, one single-connection
write pool and one multi-connection read pool.

#### Scenario: The telemetry file
- **WHEN** the daemon opens the telemetry store
- **THEN** it opens `<home>/telemetry.db` apart from `ariadne.db`

### Requirement: Independent checkpoint of the telemetry file
The telemetry store SHALL have an independent checkpoint that folds its
write-ahead log back in off the commit path, for the same reason as the checkpoint
of `ariadne.db`.

#### Scenario: A commit
- **WHEN** a write commits
- **THEN** the checkpoint runs apart from the commit

### Requirement: Own migrations of the telemetry store
The migrations of the telemetry store SHALL live in
`crates/ariadne-store/telemetry-migrations/`, numbered from their own `0001`,
independent of the numbers in `crates/ariadne-store/migrations/`.

#### Scenario: Two numberings
- **WHEN** a telemetry migration is added
- **THEN** its number is counted apart from those of `ariadne.db`

### Requirement: Guard of both migration directories
`scripts/check-migrations.sh` SHALL guard both directories the same way: a
migration already on `main` must not be edited, deleted or retyped, and a new one
must be a correctly numbered regular file — each directory's ceiling is its own.

#### Scenario: An edited telemetry migration
- **WHEN** a telemetry migration on `main` is edited
- **THEN** the guard rejects it

#### Scenario: A telemetry migration numbered too low
- **WHEN** a new telemetry migration has a number below its directory's ceiling
- **THEN** the guard rejects it

#### Scenario: An independent new number
- **WHEN** a telemetry migration is added with its own next number
- **THEN** the guard accepts it, whatever the number of the other directory

### Requirement: Row of a time series
The store SHALL hold one row per time series: id, name, kind (`gauge`, `counter`
or `histogram`), unit, description, labels as JSON, and a hash of the canonical
(sorted-key) label JSON for the find-or-create lookup every write makes.

#### Scenario: Two points of one series
- **WHEN** two metric points have the same name and labels
- **THEN** they share one series

### Requirement: Sample of a change
The store SHALL hold one sample row per change of a series (see "Sample written
only on a change"): series id, timestamp and value, indexed by series and time and
by time alone.

#### Scenario: A changed value
- **WHEN** the value of a series changes
- **THEN** one sample row is added

### Requirement: Index of the samples not rolled up
A partial index on the time SHALL cover the samples that are not rolled up yet.

#### Scenario: The hourly read
- **WHEN** the hourly read looks for new samples
- **THEN** it uses the partial index

### Requirement: Series of a histogram
A histogram SHALL have no table of its own: it is stored the Prometheus way, as
three ordinary series sharing a name stem — `<name>_bucket` (one series per
bucket, labelled `le` with that bucket's upper bound or `+Inf`), `<name>_sum` and
`<name>_count` — each with cumulative bucket counts.

#### Scenario: A histogram point
- **WHEN** a histogram is written
- **THEN** it becomes the `_bucket`, `_sum` and `_count` series

### Requirement: Row of an hourly rollup
The store SHALL hold one hourly rollup row per series per UTC hour: min, max, sum,
count, first, last and rise (see "Rise kept in the hourly row").

#### Scenario: An hour of samples
- **WHEN** an hour of raw samples of a series is rolled up
- **THEN** they make one row

### Requirement: Row of a quarter
The store SHALL also hold one row per counter per quarter of an expired hour (see
"Quarter rows of expired counter samples").

#### Scenario: An expired counter hour
- **WHEN** retention deletes the raw samples of a counter
- **THEN** quarter rows are kept for it

### Requirement: Row of a log record
The store SHALL hold one row per log record: id, event timestamp, observed
timestamp, severity number, severity text, body, service, scope, target,
attributes as JSON, trace id and span id; indexed by time and by service and
time.

#### Scenario: A written record
- **WHEN** a log record is written
- **THEN** it can be read back by time and by service

### Requirement: Service of a log record
`service` SHALL always be the emitting resource's `service.name`.

#### Scenario: A record of the daemon
- **WHEN** the daemon writes a log record
- **THEN** its service is `ariadned`

### Requirement: Batch write of log records
The write API SHALL accept a batch of log records, in one transaction.

#### Scenario: A batch of records
- **WHEN** a batch of log records is written
- **THEN** they read back oldest first

### Requirement: Batch write of metric points
The write API SHALL accept a batch of metric points — name, kind, unit,
description, labels, timestamp, value — in one transaction.

#### Scenario: An invalid timestamp
- **WHEN** a metric point has an invalid timestamp
- **THEN** it is refused before its metric is written

### Requirement: Read API for PromQL and Loki queries
The read API SHALL be wide enough for a PromQL evaluator and a Loki-shaped log
query to need no SQL of their own.

#### Scenario: Equivalent timestamp forms
- **WHEN** a range is read with equivalent forms of one timestamp
- **THEN** they share the same inclusive boundaries

### Requirement: Read of log records by filter
The read API SHALL read log records by filter: tail, service, level at or above,
since, and before an id.

#### Scenario: Tail, service and level
- **WHEN** records are read with a tail, a service and a level
- **THEN** only the newest N records that match come back, oldest first

#### Scenario: An unknown level
- **WHEN** a read names an unknown level
- **THEN** it is refused rather than matching nothing

### Requirement: Read of series by label matchers
The read API SHALL read series by label matchers (`=`, `!=`, `=~`, `!~`), matched
against a series' name under the reserved label `__name__` the same as any other.

#### Scenario: Equality and inequality
- **WHEN** an `=` or `!=` matcher is applied
- **THEN** it matches the label value

#### Scenario: A missing label
- **WHEN** a series lacks the label of a matcher
- **THEN** it matches only the empty string

#### Scenario: The name label
- **WHEN** a matcher names `__name__`
- **THEN** it matches the series name rather than a label

#### Scenario: Regex matchers
- **WHEN** a `=~` or `!~` matcher is applied
- **THEN** it matches or negates the pattern

#### Scenario: An unreadable regex
- **WHEN** a matcher has an invalid regex
- **THEN** it is refused rather than panicking

#### Scenario: No matcher
- **WHEN** the matcher list is empty
- **THEN** every series matches

#### Scenario: A list of series
- **WHEN** series are listed with matchers
- **THEN** the list is narrowed by them

### Requirement: Read of samples and rollups
The read API SHALL read samples and rollups of one series over a time range.

#### Scenario: A time range
- **WHEN** samples or rollups of a series are read over a range
- **THEN** those in the range come back

### Requirement: Read of label names and values
The read API SHALL read every label name and every value of one label, each
narrowed by matchers.

#### Scenario: Names and values across series
- **WHEN** label names and values are read with matchers
- **THEN** they come from the matching series

### Requirement: Read of metric metadata
The read API SHALL read a metric's kind, unit and description by name.

#### Scenario: One metric
- **WHEN** the metadata of a metric is read
- **THEN** it answers the kind and the unit

### Requirement: Read of many series
The read API SHALL also read many series over one range.

#### Scenario: Several series
- **WHEN** several series are read over one range
- **THEN** one reader gives all of them

### Requirement: Sample written only on a change
The store SHALL write a sample only when the value of its series changes.

#### Scenario: Unchanged series
- **WHEN** an export holds unchanged series
- **THEN** it adds no row to any metric table

### Requirement: Export of one writer
An *export* SHALL be the points of one writer at one time.

#### Scenario: Points of one time
- **WHEN** a writer sends points with one time
- **THEN** they are one export

### Requirement: Writer of an export
The writer SHALL be the `service.name` under `__resource_service_name__` (see
"Service name on every point"). Points with no such label have one writer
together.

#### Scenario: Two writers
- **WHEN** one writer exports
- **THEN** it does not end the series of another writer

### Requirement: Series held by an export
An export SHALL hold each series that its writer has at that time. The metric
exporter gives all points of one collection one time.

#### Scenario: One collection
- **WHEN** the metric exporter exports one collection
- **THEN** every instrument has the same time

### Requirement: Comparison with the newest export
The store SHALL compare each value, bit for bit, with the value of the series in
the newest export.

#### Scenario: A value that moves in its last bit
- **WHEN** a value differs from the newest export in one bit
- **THEN** it is a change

### Requirement: No change of a counter
For a counter, "no change" SHALL mean that the running total is the same. The
daemon exports cumulative totals, so a missing sample means no increase.

#### Scenario: A counter that does not move
- **WHEN** a counter exports the same total
- **THEN** no sample is stored

### Requirement: No change of a gauge
For a gauge, "no change" SHALL mean that the reading is the same. A gauge with no
observation is not "no change": its series ends at that export (see "End of a
series").

#### Scenario: A gauge with no observation
- **WHEN** a gauge has no observation in an export
- **THEN** its series ends

### Requirement: No change of a histogram
For a histogram, the store SHALL compare each `_bucket`, `_sum` and `_count`
series on its own. Each one holds a running total, so the counter rule applies to
each.

#### Scenario: One bucket moves
- **WHEN** only one bucket of a histogram moves
- **THEN** only its series gets a sample

### Requirement: No delta values
No writer SHALL send delta values. A delta value needs a different rule.

#### Scenario: The exporter
- **WHEN** the daemon exports a counter
- **THEN** it sends the running total, not a delta

### Requirement: Two values at one time
One series can get two values at one time. The store SHALL keep both, and the
series holds the one written last.

#### Scenario: Two values at one time
- **WHEN** a series gets two values at one time
- **THEN** it holds the one written last

#### Scenario: Retention of two values at one time
- **WHEN** retention meets two values of a series at one time
- **THEN** it keeps the value written last

### Requirement: Export behind the last hourly pass
The store SHALL write each point, changed or not, of an export that is the newest
of its writer but older than the last hourly pass: no later pass reads that time
again, so only a stored sample counts in its hour.

#### Scenario: An export behind the last pass
- **WHEN** an export is older than the last hourly pass
- **THEN** it counts in its hour, and a series that it does not hold ends

### Requirement: Export times of each writer
The store SHALL keep the export times of each writer, one row for each writer and
hour. An export adds no row for each series.

#### Scenario: An export of unchanged series
- **WHEN** an export holds unchanged series
- **THEN** only the export time of its writer and hour is kept

### Requirement: End of a series
A series SHALL end at the first export of its writer that does not hold it. When
it returns, the store writes its value again.

#### Scenario: A series absent from an export
- **WHEN** an export does not hold a series
- **THEN** a read gives it no point until it returns

### Requirement: End of series at a restart
A restart of the daemon SHALL end each series that the first new export does not
hold.

#### Scenario: A series gone after a restart
- **WHEN** the first export after a restart does not hold a series
- **THEN** the series ends

### Requirement: End of a series of a failed gauge read
A failed gauge read (`metrics`, "Failed gauge read") SHALL end the series too.

#### Scenario: A failed read
- **WHEN** the read of a gauge fails
- **THEN** its series ends

### Requirement: Point of each export
A read SHALL give each export its point: it returns the stored samples, and for
each export with no sample of the series, the value that the series holds then.

#### Scenario: An unchanged series
- **WHEN** an unchanged series is read over several exports
- **THEN** it has a point at every export

### Requirement: No point without an export
A time with no export SHALL have no point.

#### Scenario: A time between exports
- **WHEN** a time has no export
- **THEN** the read gives no point for it

### Requirement: Query as from every export
A query SHALL get the same points as from a store of every export.

#### Scenario: A query on an unchanged series
- **WHEN** a query reads an unchanged series
- **THEN** it answers as if each export was stored

### Requirement: Late export from a clock that stepped back
An export older than the newest one of its writer comes from a clock that stepped
back, and the store SHALL write each of its points.

#### Scenario: A late export
- **WHEN** a late export is written
- **THEN** it adds its own points and changes no other read

### Requirement: Next export after a late one
The store SHALL keep the value that the next export reads for each series after a
late export.

#### Scenario: The export after a late one
- **WHEN** an export follows a late one
- **THEN** it compares with the value from before the late export

### Requirement: Late sample in its hour
The hourly pass SHALL count a late sample older than the last pass in its own
hour.

#### Scenario: A sample behind the last pass
- **WHEN** a late sample is older than the last pass
- **THEN** it counts in its own hour

### Requirement: Late sample and the carried value
A late sample SHALL NOT change the value that the pass carries forward.

#### Scenario: A late export behind the last pass
- **WHEN** a late export is behind the last pass
- **THEN** the carried value stays

### Requirement: Samples from before change-only storage
Samples from before change-only storage SHALL read as they are stored. The
migration ends each series of that time, so no export repeats them.

#### Scenario: An upgraded database
- **WHEN** an upgraded database reads its old samples
- **THEN** they read as they were

### Requirement: Zero before the first value of a USD counter
A counter in USD that a process starts SHALL hold zero one millisecond before its
first value, so `increase()` counts that value, also where it is the only one.

#### Scenario: A first export of a USD counter
- **WHEN** a counter in USD is first exported, also after a restart of its process
- **THEN** it reads zero just before its first value

### Requirement: Zero written with the value
The metric exporter SHALL give the zero with the export, and the store writes the
two in one transaction. A write that stops keeps neither.

#### Scenario: A write that stops
- **WHEN** a write stops between the zero and the value
- **THEN** neither is kept

### Requirement: No zero for other counters
Other counters SHALL get no zero.

#### Scenario: A counter that is not in USD
- **WHEN** another counter is first exported
- **THEN** it gets no zero

### Requirement: Hourly retention job
A daemon job SHALL run the retention once an hour.

#### Scenario: One tick
- **WHEN** the job runs once
- **THEN** it rolls up metrics and deletes what is past its cutoff, logs and
  metrics alike

### Requirement: Rollup of old samples
Each run SHALL roll every raw metric sample older than an hour into its hourly row
and mark that raw sample as represented.

#### Scenario: Samples older than an hour
- **WHEN** a run finds raw samples older than an hour
- **THEN** they are in their hourly rows, and the raw samples stay through their
  retention window

### Requirement: Rise kept in the hourly row
Beside min, max, sum, count, first and last, the hourly row SHALL keep `rise`:
what a counter rose within the hour, each value after a reset included.

#### Scenario: A rise over a reset
- **WHEN** a counter resets within an hour, also where two passes roll the hour
- **THEN** the rise counts each value after the reset

### Requirement: One count for each export
Each export SHALL count once in the hourly row, also where it stored no sample
(see "Point of each export").

#### Scenario: An unchanged series
- **WHEN** an unchanged series is rolled up
- **THEN** each export counts once, and each value stays exact to the last bit

### Requirement: Writes of the hourly pass
The pass SHALL read the new samples by the partial index of the samples not rolled
up, mark them with one statement, and write many hourly rows in one statement.

#### Scenario: A writer during the rollup
- **WHEN** a writer waits while the pass selects its samples
- **THEN** its raw sample is kept

### Requirement: Repeated rollup and late sample
A repeated rollup SHALL ignore represented samples, while a late sample merges
with the preserved hourly summary.

#### Scenario: A late sample after expiry
- **WHEN** a late sample comes for an expired hour
- **THEN** the expired history stays and the sample merges into it

### Requirement: Rise after a late sample
A late sample can fall between samples that the row already counts, so the pass
SHALL read the rise of that hour again from its samples in their order.

#### Scenario: A late sample within a rolled hour
- **WHEN** a late sample falls within a rolled hour
- **THEN** the rise is that of the samples in order

### Requirement: No rise once the samples are gone
Where the raw samples of the hour are gone, the row SHALL keep no rise from then
on, also where the counter had not moved in that hour.

#### Scenario: A flat hour with its order lost
- **WHEN** a late sample comes for a flat rolled hour whose raw samples are gone
- **THEN** the row has no rise

### Requirement: Deletion of old data
Raw samples SHALL remain until the pass deletes, by whole hours, samples older
than `telemetry_samples_days` (default 7), log records older than
`telemetry_logs_days` (default 14), and rollups older than
`telemetry_rollups_days` (default 365).

#### Scenario: Whole hours
- **WHEN** retention deletes raw samples
- **THEN** it deletes whole hours

#### Scenario: A pass on old samples
- **WHEN** one pass runs on samples past their retention
- **THEN** it rolls them up and then deletes them

#### Scenario: A wider window
- **WHEN** a two-hour-old sample is within a thirty-day window
- **THEN** it stays queryable as raw data

#### Scenario: Cutoffs of records and samples
- **WHEN** retention runs
- **THEN** it deletes only the records, the samples and the rollups older than
  their own cutoffs

#### Scenario: A sample that was never rolled up
- **WHEN** an old raw sample was never rolled up
- **THEN** retention can delete it

### Requirement: Removal of series metadata
The pass SHALL remove series metadata only when neither raw samples nor hourly
summaries refer to the series.

#### Scenario: A series with hourly data
- **WHEN** the raw samples of a series are gone and its hourly rows stay
- **THEN** the series stays

### Requirement: Checkpoint after retention
The pass SHALL then checkpoint the telemetry file the way the daemon checkpoints
`ariadne.db`. SQLite can reuse freed pages for later writes without reducing the
file's allocated size.

#### Scenario: A finished pass
- **WHEN** a retention pass ends
- **THEN** the telemetry file is checkpointed

### Requirement: Positive retention keys
All three retention keys MUST be a positive number of days; a non-positive one is
refused at startup and by `ariadned --check-config`, by name.

#### Scenario: A config that says nothing
- **WHEN** `config.toml` says nothing about telemetry
- **THEN** every key keeps its default

#### Scenario: Keys from the config
- **WHEN** `config.toml` sets the telemetry keys
- **THEN** they are read

#### Scenario: A window that is not positive
- **WHEN** a retention window is zero or less
- **THEN** the start and `--check-config` refuse it by name

### Requirement: Value kept for a series that holds it
Retention SHALL keep the value of a series that still holds it: it moves the
newest expired sample of such a series to the first export that it keeps.

#### Scenario: An unchanged series
- **WHEN** retention runs on a series that has not changed
- **THEN** its value stays readable

### Requirement: Export times before the cutoff
Retention SHALL delete the export times before the cutoff.

#### Scenario: Old exports
- **WHEN** retention runs
- **THEN** the export times before the cutoff are deleted

### Requirement: Series with no sample left
A series with no sample left SHALL hold no value, so its next export stores one.

#### Scenario: A series emptied by retention
- **WHEN** the next export of an emptied series comes
- **THEN** it stores a sample

### Requirement: Quarter rows of expired counter samples
Before it deletes the raw samples of a counter, retention SHALL keep one quarter
row for each quarter of an hour that has a stored sample: its first and last
value, and the rise between them, each value after a reset included.

#### Scenario: Expired counter samples
- **WHEN** counter samples expire
- **THEN** quarter rows are left

### Requirement: No quarters for a late expired sample
A late sample of an expired hour leaves the hourly row with no rise, so no query
SHALL read the quarters of that hour (see "No rise once the samples are gone").

#### Scenario: A late sample of an expired hour
- **WHEN** a late sample comes for an expired hour
- **THEN** its hourly row has no rise, and no query reads its quarters

### Requirement: Quarter rows go with the hour
The quarter rows of an hour SHALL go with its hourly row.

#### Scenario: An hourly row that expires
- **WHEN** retention deletes an hourly row
- **THEN** its quarter rows go too

### Requirement: Logger provider over tracing
The daemon SHALL build a logger provider of the OpenTelemetry SDK and bridge
`tracing` into it.

#### Scenario: A tracing event
- **WHEN** the daemon emits a `tracing` event
- **THEN** it reaches the telemetry store as a log record

### Requirement: Global meter provider
The daemon SHALL build a meter provider with a periodic reader, set as the
process's global meter provider, so a later task records through the global meter
with no knowledge of the store underneath.

#### Scenario: A meter from the global provider
- **WHEN** code records through the global meter
- **THEN** the metric reaches the telemetry store

### Requirement: Threads of the providers
Both the logger provider's batch processor and the meter provider's periodic reader
SHALL run on their own plain thread.

#### Scenario: An export
- **WHEN** either provider exports
- **THEN** it runs on its own thread

### Requirement: Shared runtime of the exporters
The log and the metric exporter SHALL block their SDK worker thread on their SQLite
write, run on one Tokio runtime that they share for the life of the process, with
one worker thread, `telemetry-export`.

```
Not a runtime per export: a pool returns each connection on a task spawned on the
runtime that dropped it, and a runtime dropped with that task still waiting kept
the store's one write connection from coming back, so the next export waited out
its timeout.
```

#### Scenario: Two exports one after the other
- **WHEN** an export follows another
- **THEN** the write connection is back, and the export does not wait out its
  timeout

### Requirement: Resource of the daemon
The resource both providers share SHALL carry `service.name=ariadned` and
`service.version` from the crate version.

#### Scenario: A record of the daemon
- **WHEN** the daemon exports
- **THEN** the records and points carry the service `ariadned`

### Requirement: Service name of a log batch
The log exporter SHALL learn the service name that a batch's records carry from the
resource that the SDK sets on it, since a log batch carries no resource of its
own.

#### Scenario: A log batch
- **WHEN** a batch is exported
- **THEN** its records have the service name of the resource

### Requirement: Standard output beside the pipeline
The daemon's stdout log layer SHALL be unaffected; the two run side by side.

#### Scenario: A log line
- **WHEN** the daemon logs
- **THEN** the line reaches stdout and the telemetry store

### Requirement: Shutdown of the providers
Both providers SHALL be shut down, flushing whatever they had queued, on daemon
exit.

#### Scenario: A daemon that exits
- **WHEN** the daemon exits
- **THEN** the queued records and points are flushed

### Requirement: Metric of the pipeline
One metric SHALL prove the pipeline end to end: `ariadne.telemetry.records`, a
`u64` counter with labels `signal` (`"log"` or `"metric"`) and `service`,
incremented by each exporter with the number of rows it just wrote.

#### Scenario: An exported record
- **WHEN** a log record is exported
- **THEN** the counter moves

### Requirement: Own export of the counter
The counter's own write SHALL be collected and exported the same way on the next
periodic collection.

#### Scenario: The next collection
- **WHEN** the next periodic collection runs
- **THEN** it exports the counter

### Requirement: Service name on every point
The metric exporter SHALL also put the resource's `service.name` on every point it
writes, under the reserved label key `__resource_service_name__`, after the
point's attributes, so the resource always wins.

#### Scenario: A point of the daemon
- **WHEN** the exporter writes a point
- **THEN** it has the resource's service name under the reserved key

### Requirement: Colliding attribute moved aside
An attribute that already uses the reserved key SHALL move to
`exported___resource_service_name__` (another `exported_` is added while that key
is taken), so no attribute value is lost.

#### Scenario: A colliding attribute
- **WHEN** a point has an attribute with the reserved key
- **THEN** the resource's service takes the key, and the attribute moves aside

### Requirement: Service read from the reserved key
The query routes SHALL read the service from this key (`telemetry-query-apis`,
"Source of the service labels").

#### Scenario: A query
- **WHEN** a query route reads a point
- **THEN** it takes the service from `__resource_service_name__`

### Requirement: Log routes read the store
`GET /v1/logs` and `GET /v1/logs/stream` SHALL read the telemetry store rather than
an in-memory ring.

#### Scenario: The snapshot
- **WHEN** `GET /v1/logs` is read
- **THEN** it returns the captured lines in order

#### Scenario: The OpenAPI document
- **WHEN** the OpenAPI document is read
- **THEN** both routes are in it

### Requirement: Query parameters of the log routes
The query parameters of the log routes SHALL be `tail` (default 200), `service`,
`level` (at or above; an unknown level is refused with 400) and `since`.

#### Scenario: An explicit tail
- **WHEN** a tail is set
- **THEN** the snapshot has the last N lines

#### Scenario: No tail
- **WHEN** no tail is set
- **THEN** the snapshot is still bounded

#### Scenario: A service
- **WHEN** a service is set
- **THEN** the snapshot has only that service

#### Scenario: A level
- **WHEN** a level is set
- **THEN** the snapshot and the deltas have that level and above

#### Scenario: An unknown level
- **WHEN** an unknown level is set
- **THEN** the answer is 400

#### Scenario: A since filter
- **WHEN** a live `since` filter has another precision or offset
- **THEN** it is normalized

### Requirement: Opening snapshot of the stream
The stream SHALL subscribe before its opening snapshot; the snapshot's persisted
last ID drops only duplicate broadcasts, so a record committed during that handoff
is still in either the snapshot or a delta.

#### Scenario: An export during the opening
- **WHEN** a record is exported while the stream opens
- **THEN** it is in the snapshot or a delta

### Requirement: Follow of the stream
The stream SHALL then follow records through a broadcast that the log exporter
feeds as it writes each batch.

#### Scenario: A snapshot and then deltas
- **WHEN** records are logged after the stream opens
- **THEN** they come as deltas

#### Scenario: Hostile content
- **WHEN** a record has content that could break the framing
- **THEN** it survives the SSE framing

#### Scenario: Waits of the log tests
- **GIVEN** a test that waits for stored records or the next stream message
- **WHEN** the wait passes the patience for the telemetry pipeline
- **THEN** the first failed wait is reported, with no retry of the test
- **AND** seven of the waits that starve under full load are bounded to two
  retries

### Requirement: No replay of the stream
There SHALL still be no replay, so a follower that falls behind reconnects and
starts over from a fresh snapshot.

#### Scenario: A follower behind
- **WHEN** a follower falls behind
- **THEN** it reconnects and gets a fresh snapshot

### Requirement: Fields of a log line
`LogLineDto` SHALL carry `service` beside `ts`, `level`, `target` and `message`.

#### Scenario: A line
- **WHEN** a log line is read
- **THEN** it has those fields

### Requirement: Message of a log line
The `message` of a log line SHALL be the record's body with every attribute
appended as ` key=value`, the same shape the daemon's old in-process capture layer
rendered live.

#### Scenario: A record with attributes
- **WHEN** a record has attributes
- **THEN** the message has each as ` key=value`

### Requirement: Flags of daemon logs
`ariadne daemon logs` SHALL gain `--service` and `--level`, each forwarded as the
matching query parameter to both the snapshot and the stream route.

#### Scenario: A service and a level
- **WHEN** `ariadne daemon logs` runs with `--service` and `--level`
- **THEN** both routes get those parameters

### Requirement: Filters of the desktop logs drawer
The desktop logs drawer SHALL gain a service filter (all, `ariadned`,
`ariadne-desktop`, `ariadne-cli`) and a level filter (all, trace, debug, info,
warn, error), as two selects beside the drawer's title.

#### Scenario: A filtered stream URL
- **WHEN** a service and a level are picked
- **THEN** the stream URL carries them as query parameters

#### Scenario: Everything picked
- **WHEN** a filter picks everything
- **THEN** the query string is left off

### Requirement: Reconnect on a picked filter
Picking either filter SHALL reopen the stream on the new filter, replacing what was
shown.

#### Scenario: A picked filter
- **WHEN** the user picks a service and a level
- **THEN** the drawer reconnects with them

### Requirement: Log export of the CLI
The CLI SHALL export operational tracing logs at `info` and above by default.

#### Scenario: A command with logs
- **WHEN** a CLI command logs at info and warning
- **THEN** the OTLP records keep level, scope and attributes

### Requirement: Level selection of the CLI
`RUST_LOG` SHALL select the CLI's tracing levels and targets.

#### Scenario: A set RUST_LOG
- **WHEN** `RUST_LOG` names levels and targets
- **THEN** the CLI follows them

### Requirement: CLI telemetry off
`ARIADNE_TELEMETRY=off` SHALL disable the CLI's exports.

#### Scenario: Telemetry off
- **WHEN** `ARIADNE_TELEMETRY=off`
- **THEN** the CLI exports nothing

### Requirement: Native shell logs in desktop diagnostics
When desktop diagnostics are enabled, native shell log events SHALL join browser
failures and warnings under `ariadne-desktop`, with target `tauri`.

#### Scenario: Diagnostics enabled
- **WHEN** diagnostics are enabled and the shell logs
- **THEN** the log is exported at its level, with its target and fields

### Requirement: Levels of the native shell
The shell SHALL record `info` and above in release builds too.

#### Scenario: A release build
- **WHEN** a release build runs
- **THEN** the shell records `info` and above

### Requirement: Agent events outside telemetry
Agent events and transcripts SHALL remain outside telemetry.

#### Scenario: A session
- **WHEN** an agent session runs
- **THEN** its events and transcript are not exported as telemetry
