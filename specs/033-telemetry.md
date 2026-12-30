---
id: telemetry
status: current
updated: 2026-12-30
areas: [store, daemon, cli, ui, scripts]
commits: []
tests:
  - crates/ariadne-store/src/telemetry/labels.rs
  - crates/ariadne-store/src/telemetry/logs.rs
  - crates/ariadne-store/src/telemetry/metrics.rs
  - crates/ariadne-store/src/telemetry/retention.rs
  - crates/ariadne-daemon/src/telemetry/retention.rs
  - crates/ariadne-daemon/src/telemetry/metrics_exporter.rs
  - crates/ariadne-daemon/src/config.rs
  - crates/ariadne-daemon/tests/it/logs.rs
  - crates/ariadne-daemon/tests/it/telemetry_query.rs
  - crates/ariadne-store/tests/telemetry_changes_migration.rs
  - scripts/tests/check-migrations.sh
  - ui/src/features/system/daemon-log-stream.test.ts
  - ui/src/features/system/daemon-logs-drawer.test.tsx
---

# Telemetry

One telemetry store, apart from `ariadne.db`, holds operational logs and
metric samples from the daemon, CLI, and desktop through OpenTelemetry.
It has its own retention and daemon-log read routes.

## Scope

In: the telemetry database and its schema, the write and read API over it,
the OpenTelemetry SDK pipeline that feeds it from the daemon's own
`tracing` events and metrics, hourly rollup and retention, and
`GET /v1/logs` / `GET /v1/logs/stream` read from it.

Out: OTLP ingest implementation (a separate task writes through the API
here); PromQL evaluation and a `/api/v1/*` or `/loki/api/v1/*` query surface
(a later task reads through the API here); any metric instrument beyond
`ariadne.telemetry.records`; any change to the `ariadne.db` schema.

## Behavior

### The store

1. `ariadne-store`'s `telemetry` module opens a second SQLite database,
   `<home>/telemetry.db` (`telemetry_db_path`), under the same pragmas as
   `ariadne.db`: WAL journaling, one single-connection write pool, one
   multi-connection read pool, and an independent `checkpoint` that folds
   its write-ahead log back in off the commit path, the same reason
   `Store::checkpoint` does for `ariadne.db`. Its migrations live in
   `crates/ariadne-store/telemetry-migrations/`, numbered from their own
   `0001`, independent of `crates/ariadne-store/migrations/`'s own numbers.
   `scripts/check-migrations.sh` guards both directories the same way: a
   migration already on `main` must not be edited, deleted or retyped, and
   a new one must be a correctly numbered regular file — each directory's
   ceiling is its own.
2. `metric_series` holds one row per time series: id, name, kind (`gauge`,
   `counter` or `histogram`), unit, description, labels as JSON, and a hash
   of the canonical (sorted-key) label JSON for the find-or-create lookup
   every write makes. `metric_samples` holds one row per change of a series
   (rule 3a): series id, timestamp, value, indexed by series and time and by
   time alone. A partial index on the time covers the samples with
   `rolled_up = 0`. A
   histogram has no table of its own: it is stored the Prometheus way, as
   three ordinary series sharing a name stem — `<name>_bucket` (one series
   per bucket, labelled `le` with that bucket's upper bound or `+Inf`),
   `<name>_sum` and `<name>_count` — each with cumulative bucket counts.
   `metric_rollups_1h` holds one row per series per UTC hour: min, max, sum,
   count, first, last and rise (rule 4). `metric_quarters` holds one row per
   counter per quarter of an expired hour (rule 4b). `log_records` holds one row per log record: id,
   event timestamp, observed timestamp, severity number, severity text,
   body, service, scope, target, attributes as JSON, trace id, span id;
   indexed by time and by service and time. `service` is always the
   emitting resource's `service.name`.
3. The write API accepts a batch of log records (`TelemetryStore::write_logs`)
   and a batch of metric points — name, kind, unit, description, labels,
   timestamp, value (`TelemetryStore::write_metrics`) — each in one
   transaction. The read API is wide enough for a PromQL evaluator and a
   Loki-shaped log query to need no SQL of their own: log records by filter
   (tail, service, level at or above, since, before an id —
   `TelemetryStore::read_logs`); series by label matchers (`=`, `!=`, `=~`,
   `!~`, matched against a series' name under the reserved label
   `__name__` the same as any other — `TelemetryStore::list_series`);
   samples and rollups of one series over a time range
   (`TelemetryStore::read_samples`, `read_rollups`); every label name and
   every value of one label, each narrowed by matchers
   (`TelemetryStore::label_names`, `label_values`); and a metric's kind,
   unit and description by name (`TelemetryStore::metric_metadata`).
   `TelemetryStore::sample_reader` reads many series over one range.

3a. The store writes a sample only when the value of its series changes.
    An *export* is the points of one writer at one time. The writer is the
    `service.name` under `__resource_service_name__` (rule 6). Points with
    no such label have one writer together. An export holds each series that
    its writer has at that time. The metric exporter gives all points of one
    collection one time. The store compares each value, bit for bit, with the
    value of the series in the newest export. "No change" means this for
    each kind:

    - Counter: the running total is the same. The daemon exports cumulative
      totals, so a missing sample means no increase.
    - Gauge: the reading is the same. A gauge with no observation is not "no
      change". Its series ends at that export (rule 3c).
    - Histogram: the store compares each `_bucket`, `_sum` and `_count`
      series on its own. Each one holds a running total, so the counter rule
      applies to each.

    No writer sends delta values. A delta value needs a different rule.

    One series can get two values at one time. The store keeps both, and the
    series holds the one written last.

    An export can be the newest of its writer, but older than the last hourly
    pass. The store writes each of its points, changed or not. No later pass
    reads that time again, so only a stored sample counts in its hour.
3b. The store keeps the export times of each writer in `metric_exports`, one
    row for each writer and hour. An export adds no row for each series.
3c. A series ends at the first export of its writer that does not hold it
    (`metric_series_ends`). When it returns, the store writes its value
    again. A restart of the daemon ends each series that the first new export
    does not hold. A failed gauge read (035, rule 15) ends the series too.
3d. A read gives each export its point. `read_samples` returns the stored
    samples. For each export with no sample of the series, it also returns
    the value that the series holds then. A time with no export has no
    point. A query gets the same points as from a store of every export.
3e. An export older than the newest one of its writer comes from a clock
    that stepped back. The store writes each of its points. It keeps the
    value that the next export reads for each series. The hourly pass counts
    a late sample older than the last pass in its own hour. The sample does
    not change the value that the pass carries forward.
3f. Samples from before change-only storage read as they are stored. The
    migration ends each series of that time, so no export repeats them.
3g. A counter in USD that a process starts holds zero one millisecond before
    its first value, so `increase()` counts that value, also where it is the
    only one. The metric exporter gives the zero with the export, and the
    store writes the two in one transaction
    (`TelemetryStore::write_metrics_from_zero`). A write that stops keeps
    neither. Other counters get no zero.

### Retention

4. A daemon job, `ariadne_daemon::telemetry::retention`, runs once an hour
   (`Timeouts::telemetry_retention`). Each run rolls every raw metric
   sample older than an hour into its `metric_rollups_1h` row and marks that
   raw sample as represented. Beside min, max, sum, count, first and last,
   the row keeps `rise`: what a counter rose within the hour, each value
   after a reset included. Each export counts once in the row, also where
   it stored no sample (rule 3d). The pass reads the new samples by the
   partial index of rule 2. It marks them with one statement, and writes
   many hourly rows in one statement. A repeated rollup ignores represented samples,
   while a late sample merges with the preserved hourly summary. A late
   sample can fall between samples that the row already counts, so the pass
   reads the rise of that hour again from its samples in their order. Where
   the raw samples of the hour are gone, the row keeps no rise from then on,
   also where the counter had not moved in that hour. Raw samples
   remain until it deletes, by whole hours, samples older than
   `telemetry_samples_days` (default 7), log records older than
   `telemetry_logs_days` (default 14), and rollups older than
   `telemetry_rollups_days` (default 365). It removes series metadata only
   when neither raw samples nor hourly summaries refer to the series. It
   then checkpoints the telemetry file the way `crate::checkpoint` does for
   `ariadne.db`. SQLite can reuse freed pages for later writes without
   reducing the file's allocated size. All
   three retention keys must be a positive number of days; a non-positive
   one is refused at startup and by `ariadned --check-config`, by name.
4a. Retention keeps the value of a series that still holds it. It moves the
    newest expired sample of such a series to the first export that it
    keeps. It deletes the export times before the cutoff. A series with no
    sample left holds no value, so its next export stores one.
4b. Before it deletes the raw samples of a counter, retention keeps one
    `metric_quarters` row for each quarter of an hour that has a stored
    sample: its first and last value, and the rise between them, each value
    after a reset included. A late sample of an expired hour leaves the hourly
    row with no rise (rule 4), so no query reads the quarters of that hour.
    The quarter rows of an hour go with its hourly row.

### The OpenTelemetry pipeline

5. The daemon builds an `SdkLoggerProvider`, bridging `tracing` into it
   through `opentelemetry-appender-tracing`'s `OpenTelemetryTracingBridge`,
   and an `SdkMeterProvider` with a `PeriodicReader`, set as the process's
   global meter provider (`opentelemetry::global::set_meter_provider`), so
   a later task records through `opentelemetry::global::meter` with no
   knowledge of the store underneath. Both the logger provider's batch
   processor and the meter provider's `PeriodicReader` run on their own
   plain thread. The two custom exporters (`StoreLogExporter`,
   `StoreMetricExporter`) block that SDK worker thread on their SQLite write,
   run on one Tokio runtime they share for the life of the process
   (`telemetry::export`, one worker thread, `telemetry-export`). Not a
   runtime per export: a pool returns each connection on a task spawned on
   the runtime that dropped it, and a runtime dropped with that task still
   waiting kept the store's one write connection from coming back, so the
   next export waited out its timeout. The
   resource both providers share carries `service.name=ariadned` and
   `service.version` from the crate version; `LogExporter::set_resource`
   is how the log exporter learns the service name a batch's records carry,
   since a `LogBatch` carries no resource of its own. The daemon's stdout
   `fmt` layer is unaffected; the two run side by side. Both providers are
   shut down (flushing whatever they had queued) on daemon exit.
6. One metric proves the pipeline end to end: `ariadne.telemetry.records`,
   a `u64` counter with labels `signal` (`"log"` or `"metric"`) and
   `service`, incremented by each exporter with the number of rows it just
   wrote — so the counter's own write is itself collected and exported the
   same way on the next periodic collection.
   The metric exporter also puts the resource's `service.name` on every
   point it writes, under the reserved label key
   `__resource_service_name__`, after the point's attributes, so the
   resource always wins. An attribute that already uses the key moves to
   `exported___resource_service_name__` (another `exported_` is added
   while that key is taken), so no attribute value is lost. The query
   routes read the service from this key (034, rule 8).

### The log routes

7. `GET /v1/logs` and `GET /v1/logs/stream` read `TelemetryStore::read_logs`
   rather than an in-memory ring. Query parameters: `tail` (default 200),
   `service`, `level` (at or above; an unknown level is refused with 400),
   and `since`. The stream subscribes before its opening snapshot; the
   snapshot's persisted last ID drops only duplicate broadcasts, so a record
   committed during that handoff is still in either the snapshot or a delta.
   It then follows records through a broadcast
   (`ariadne_daemon::telemetry::LogStream`) the log exporter feeds as it
   writes each batch; there is still no replay, so a follower that falls
   behind reconnects and starts over from a fresh snapshot.
   `LogLineDto` carries `service` beside `ts`, `level`, `target` and
   `message`; its `message` is the record's body with every attribute
   appended as ` key=value` (`ariadne_api::logs::render_message`), the same
   shape the daemon's old in-process capture layer rendered live.
8. `ariadne daemon logs` gains `--service` and `--level`, each forwarded as
   the matching query parameter to both the snapshot and the stream route.
9. The desktop logs drawer gains a service filter (all, `ariadned`,
   `ariadne-desktop`, `ariadne-cli`) and a level filter (all, trace, debug,
   info, warn, error), as two selects beside the drawer's title; picking
   either reopens the stream on the new filter, replacing what was shown.
10. The CLI exports operational tracing logs at `info` and above by default.
    `RUST_LOG` selects its tracing levels and targets, and
    `ARIADNE_TELEMETRY=off` disables its exports. When desktop diagnostics
    are enabled, native shell log events join browser failures and warnings
    under `ariadne-desktop`, with target `tauri`. The shell records `info`
    and above in release builds too. Agent events and transcripts remain
    outside telemetry.

## Acceptance criteria

- Label matchers (`=`, `!=`, `=~`, `!~`), including against the reserved
  `__name__` label, and an unreadable regex refused rather than panicking:
  `ariadne-store::telemetry::labels::tests::eq_and_ne_match_the_label_value`,
  `::a_missing_label_matches_only_the_empty_string`,
  `::the_name_label_matches_the_series_name_rather_than_a_label`,
  `::regex_operators_match_and_negate`,
  `::an_invalid_regex_is_reported_rather_than_panicking`,
  `::an_empty_matcher_list_matches_everything`.
- An export of unchanged series adds no row to any metric table (rule 3a):
  `ariadne-store::telemetry::metrics::tests::an_export_of_unchanged_series_stores_no_row`.
  All instruments of one collection have one time:
  `ariadne-daemon::telemetry::metrics_exporter::tests::every_instrument_of_one_export_has_the_same_time`.
- A counter in USD reads zero just before its first value, also after a
  restart of its process, and another counter gets no zero (rule 3g)
  (`ariadne-daemon::telemetry::metrics_exporter::tests::a_counter_in_usd_reads_zero_just_before_its_first_export`).
- A write that stops between the zero and the value keeps neither (rule 3g)
  (`ariadne-store::telemetry::metrics::tests::a_stopped_write_keeps_neither_the_zero_nor_the_value`).
- A read gives each export its point, ends a series that an export does not
  hold, and keeps writers apart (rules 3c and 3d):
  `ariadne-store::telemetry::metrics::tests::an_unchanged_series_reads_a_point_at_every_export`,
  `::a_series_absent_from_an_export_reads_no_point_until_it_returns`,
  `::an_export_of_one_writer_does_not_end_the_series_of_another`,
  `telemetry_query.rs::an_unchanged_series_answers_as_if_each_export_was_stored`.
- At one time, a series holds the value written last (rule 3a):
  `ariadne-store::telemetry::metrics::tests::of_two_values_at_one_time_the_series_holds_the_one_written_last`,
  `ariadne-store::telemetry::retention::tests::retention_keeps_the_value_written_last_at_one_time`.
- A late export changes no other read and no carried value (rule 3e):
  `ariadne-store::telemetry::metrics::tests::a_late_export_adds_its_own_points_and_changes_no_other_read`,
  `::a_late_export_behind_the_last_pass_does_not_change_the_carried_value`.
  An export behind the last pass counts in its hour, and a series that it
  does not hold ends (rules 3a and 3c):
  `::an_export_behind_the_last_pass_counts_in_its_hour`.
- An upgraded database reads its old samples as before (rule 3f):
  `telemetry_changes_migration.rs::an_upgrade_reads_the_old_samples_as_they_were`.
- A rollup counts each export once and keeps each value exact:
  `ariadne-store::telemetry::metrics::tests::a_rollup_counts_each_export_of_an_unchanged_series_once`,
  `::a_rollup_keeps_each_value_to_the_last_bit`. The hourly read uses the
  partial index: `::the_hourly_read_uses_the_partial_index`.
- Retention keeps the value of an unchanged series (rule 4a):
  `ariadne-store::telemetry::retention::tests::retention_keeps_the_value_of_an_unchanged_series`.
- Log records are written and read back oldest first, narrowed by tail,
  service and level, an unknown level refused, and retention deletes only
  what is older than its cutoff:
  `ariadne-store::telemetry::logs::tests::written_records_read_back_oldest_first`,
  `::tail_keeps_only_the_newest_n_records`,
  `::service_and_level_narrow_the_read`,
  `::an_unknown_level_is_refused_rather_than_silently_matching_nothing`,
  `::retention_deletes_only_records_older_than_the_cutoff`.
- A repeat metric point of the same name and labels shares one series;
  series listing, label names and values narrow by matcher; metadata
  answers a metric's kind and unit; a series' hour of raw samples rolls
  into one row while raw samples remain through their retention window;
  and retention deletes old samples and old rollups on their own cutoffs:
  `ariadne-store::telemetry::metrics::tests::repeat_points_of_the_same_name_and_labels_share_one_series`,
  `::list_series_is_narrowed_by_label_matchers`,
  `::label_names_and_values_are_read_across_matching_series`,
  `::metadata_reports_kind_and_unit`,
  `::rollup_keeps_raw_samples_until_their_retention_cutoff`,
  `::equivalent_timestamp_forms_share_inclusive_range_boundaries`,
  `::an_invalid_timestamp_is_refused_before_its_metric_is_written`,
  `::a_writer_waiting_after_rollup_selection_keeps_its_raw_sample`,
  `::delete_old_samples_removes_a_raw_sample_that_was_never_rolled_up`,
  `::delete_old_rollups_keeps_only_the_rollup_within_its_cutoff`.
- A rollup keeps the rise of a counter within its hour, over a reset, also
  where two passes roll the hour (rule 4)
  (`ariadne-store::telemetry::metrics::tests::a_rollup_keeps_the_rise_of_its_hour`).
- A late sample within a rolled hour gives the rise of the samples in order,
  and no rise where the raw samples of the hour are gone (rule 4)
  (`ariadne-store::telemetry::metrics::tests::a_late_sample_within_a_rolled_hour_gives_the_rise_in_order`,
  `::a_late_sample_within_a_flat_rolled_hour_gives_no_rise_once_its_order_is_lost`).
- Expired counter samples leave quarter rows, which go with the hourly rows
  (rule 4b)
  (`ariadne-store::telemetry::retention::tests::expired_counter_samples_leave_quarter_rows_as_long_as_their_hours`).
- Raw samples go by whole hours (rule 4)
  (`ariadne-store::telemetry::retention::tests::retention_deletes_raw_samples_by_whole_hours`).
- One retention pass rolls up before raw retention deletes, so a sample stays
  queryable as raw data until its configured cutoff:
  `ariadne-store::telemetry::retention::tests::one_pass_rolls_up_and_then_deletes_raw_samples_past_retention`,
  `::a_two_hour_old_sample_survives_a_thirty_day_raw_retention_window`,
  `::rollups_keep_expired_history_and_merge_late_samples`,
  `::retention_removes_series_only_after_raw_and_hourly_data_expire`.
- The daemon's own hourly job rolls up metrics and deletes what is past its
  cutoff, logs and metrics alike, in one pass:
  `ariadne-daemon::telemetry::retention::tests::one_tick_rolls_up_metrics_and_deletes_what_is_past_its_cutoff`.
- The telemetry keys are read from `config.toml` with their defaults, and a
  non-positive retention window is refused at startup and by
  `--check-config`, by name:
  `config.rs::a_config_file_that_says_nothing_keeps_every_default`,
  `::telemetry_keys_are_read_from_config`,
  `::telemetry_retention_days_must_be_positive_at_start_and_check`.
- `GET /v1/logs` and `GET /v1/logs/stream` read the telemetry store: order,
  tail (explicit and the default), service and level filters, an unknown
  level refused with 400, the stream's opening snapshot and its deltas,
  hostile content surviving SSE framing, both routes in the OpenAPI
  document, and the pipeline's own counter moving on an exported record:
  `logs.rs::flaky::the_snapshot_returns_captured_lines_in_order`,
  `::tail_limits_the_snapshot_to_the_last_n_lines`,
  `logs.rs::the_default_snapshot_is_bounded_even_without_an_explicit_tail`,
  `::service_narrows_the_snapshot_to_one_service`,
  `logs.rs::flaky::level_narrows_the_snapshot_to_that_level_and_above`,
  `logs.rs::an_unknown_level_is_a_bad_request`,
  `logs.rs::flaky::the_stream_opens_with_a_snapshot_then_follows_with_deltas`,
  `ariadne_daemon::http::logs::tests::an_export_during_stream_initialization_is_in_the_snapshot`,
  `::a_live_since_filter_normalizes_fractional_precision_and_offsets`,
  `logs.rs::flaky::hostile_log_content_survives_sse_framing`,
  `logs.rs::both_endpoints_are_in_the_openapi_document`,
  `logs.rs::flaky::the_pipeline_counts_exported_log_records_on_its_own_metric`.
- Log integration tests wait for stored records or the next stream message
  under `Timeouts::telemetry_pipeline_patience`. They report the first failed
  wait without retrying the test:
  `logs.rs::the_default_snapshot_is_bounded_even_without_an_explicit_tail`,
  `::service_narrows_the_snapshot_to_one_service`.
- Seven of those waits still starved past their patience under the full
  suite's load on every core at once, each observed failing and passing on
  one unchanged revision: `flaky_test!` bounds them to two retries
  (`crates/AGENTS.md#checks`):
  `logs.rs::flaky::the_snapshot_returns_captured_lines_in_order`,
  `::tail_limits_the_snapshot_to_the_last_n_lines`,
  `::level_narrows_the_snapshot_to_that_level_and_above`,
  `::level_narrows_the_stream_snapshot_and_its_deltas`,
  `::the_stream_opens_with_a_snapshot_then_follows_with_deltas`,
  `::hostile_log_content_survives_sse_framing`,
  `::the_pipeline_counts_exported_log_records_on_its_own_metric`.
- The metric exporter stores the resource's service name under the
  reserved key, and moves a colliding attribute aside without losing it
  (`telemetry/metrics_exporter.rs::tests::the_resource_service_wins_and_a_colliding_attribute_moves_aside`,
  `logs.rs::flaky::the_pipeline_counts_exported_log_records_on_its_own_metric`).
- `check-migrations.sh` guards `telemetry-migrations/` the same way it
  guards `migrations/`, each numbered from its own `0001`
  (`scripts/tests/check-migrations.sh`: `telemetry-reject-edit`,
  `telemetry-reject-low-number`,
  `telemetry-accept-add-independent-of-the-other-directory`).
- The desktop log stream carries a service and level filter as query
  parameters, or none where the filter picks everything, and the drawer
  reconnects with the picked filter:
  `daemon-log-stream.test.ts::daemonLogStreamUrl > carries a service and level filter as query parameters`,
  `::leaves the query string off when the filter picks everything`,
  `daemon-logs-drawer.test.tsx::reconnects with a service and level filter when one is picked`.
- CLI info and warning records retain level, scope, and attributes in OTLP
  (`ariadne-cli::telemetry::tests::enabled_command_logs_keep_levels_targets_and_fields`).
  The desktop records native log messages with context when enabled
  (`ui/src/telemetry/provider.test.tsx::forwards native shell logs at their level when diagnostics are enabled`,
  `ui/src/telemetry/telemetry.test.ts::exports operational info with its target and fields`).

## Sources

`crates/ariadne-store/telemetry-migrations/`,
`crates/ariadne-store/src/telemetry/`,
`crates/ariadne-daemon/src/telemetry/`,
`crates/ariadne-daemon/src/http/logs.rs`,
`crates/ariadne-daemon/src/config.rs`,
`crates/ariadne-daemon/src/timeouts.rs`,
`crates/ariadne-api/src/logs.rs`,
`crates/ariadne-cli/src/commands/daemon.rs`,
`scripts/check-migrations.sh`,
`ui/src/features/system/daemon-log-stream.ts`,
`ui/src/features/system/daemon-logs-drawer.tsx`.
