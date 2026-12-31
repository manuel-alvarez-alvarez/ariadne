# Telemetry query APIs Specification

## Purpose

Perses's and Grafana's standard Prometheus and Loki plugins read the daemon's
metrics and logs through two query APIs over the telemetry store (`telemetry`).
`ariadne query <expr>` prints the answer of a PromQL expression.

In scope:

- the Prometheus and Loki routes
- the Prometheus name translation
- the supported PromQL and LogQL
- the rollup reads
- `ariadne query`

Out of scope:

- the same routes on another host or on all hosts (`hosts`)
- recording metrics (the exporter belongs to `telemetry`)
- the stats ledger and `/v1/stats/*` (`metrics`)
- the dashboards that call these routes (`desktop-app`, `dashboards`)

## Requirements

### Requirement: Prometheus instant query route
`GET, POST /api/v1/query` SHALL be a Prometheus route with `query` and `time`.

#### Scenario: A call
- **WHEN** the route is called
- **THEN** it answers an instant query

### Requirement: Prometheus parse query route
`GET, POST /api/v1/parse_query` SHALL be a Prometheus route with `query`.

#### Scenario: A parse query
- **WHEN** `parse_query` is called with either request form
- **THEN** it answers the Prometheus AST, and malformed PromQL answers 400
  `bad_data`

### Requirement: Prometheus range query route
`GET, POST /api/v1/query_range` SHALL be a Prometheus route with `query`,
`start`, `end` and `step`.

#### Scenario: A range query
- **WHEN** a range query is called
- **THEN** it answers a matrix with one point per step

### Requirement: Prometheus labels route
`GET, POST /api/v1/labels` SHALL be a Prometheus route with `match[]`, `start`
and `end`.

#### Scenario: A call
- **WHEN** the route is called
- **THEN** it answers the labels

### Requirement: Prometheus label values route
`GET /api/v1/label/{name}/values` SHALL be a Prometheus route with `match[]`,
`start` and `end`.

#### Scenario: A call
- **WHEN** the route is called
- **THEN** it answers the values of the label

### Requirement: Prometheus series route
`GET, POST /api/v1/series` SHALL be a Prometheus route with `match[]`, `start`
and `end`.

#### Scenario: A call
- **WHEN** the route is called
- **THEN** it answers the series

### Requirement: Prometheus metadata route
`GET /api/v1/metadata` SHALL be a Prometheus route with `metric` and `limit`.

#### Scenario: A call
- **WHEN** the route is called
- **THEN** it answers the metadata, the histogram under its family name

### Requirement: Prometheus health route
`GET /-/healthy` SHALL be a Prometheus route.

#### Scenario: A call
- **WHEN** the route is called
- **THEN** it answers

### Requirement: Form body of a POST
A `POST` body SHALL be form-encoded, and its parameters join those of the query
string.

#### Scenario: A form-posted range query
- **WHEN** a range query is posted as a form
- **THEN** it answers a matrix with one point per step

#### Scenario: Both places
- **WHEN** a request has parameters in the query string and in the body
- **THEN** they are merged

### Requirement: Repeated match parameter
A repeated `match[]` SHALL keep every value.

#### Scenario: Two selectors
- **WHEN** a request has two `match[]` values
- **THEN** both are kept

### Requirement: Time bounds of the discovery routes
A `start` or `end` on the three discovery routes SHALL narrow them to the series
with a raw sample, or the rollup of an hour, between the two; a missing one is
open.

#### Scenario: A series with no sample between
- **WHEN** `start` and `end` leave no sample of a series between them
- **THEN** the series is not listed

### Requirement: Prometheus envelope
Each Prometheus answer SHALL be the standard envelope:
`{"status": "success", "data": …}`, or a `400` with
`{"status": "error", "errorType": "bad_data", "error": …}`.

#### Scenario: A successful query
- **WHEN** a query succeeds
- **THEN** the answer has `status` `success` and `data`

### Requirement: Text of a query error
The `error` SHALL name what was wrong: the unsupported function, aggregation,
operator, modifier or stage, or the bad parameter.

#### Scenario: An unsupported function
- **WHEN** a query uses an unsupported function
- **THEN** the answer is 400 `bad_data` that names it

#### Scenario: Other unsupported parts
- **WHEN** a query uses an unsupported aggregation, operator, subquery or modifier
- **THEN** the error names it

### Requirement: Forms of a time and a step
A time SHALL be Unix seconds or RFC 3339. A step is a number of seconds or a
Prometheus duration (`1m30s`).

#### Scenario: Each spelling
- **WHEN** a time or a duration is spelled in each form, Loki nanoseconds included
- **THEN** it is read

### Requirement: Default step of a range query
A range query with no `step` SHALL step by the span over 250, rounded up to a
whole second.

#### Scenario: No step
- **WHEN** a range query has no `step`
- **THEN** it steps by the span over 250 in whole seconds

### Requirement: Refused ranges
A range query SHALL refuse an end before its start, a step of zero or less, and
more than 11,000 points.

#### Scenario: Too many points
- **WHEN** a range query has more than 11,000 points, also over the widest span
- **THEN** it is refused

### Requirement: Times the store can hold
A PromQL query with a selector SHALL refuse a time before the year 0 or after the
year 9999, its own or one that the selector reads: the store holds no sample
there.

#### Scenario: A time the store cannot hold
- **WHEN** a query with a selector has such a time
- **THEN** the answer is `bad_data`

### Requirement: Query with no selector
A query with no selector reads no sample, and SHALL answer at any time.

#### Scenario: A scalar expression at a far time
- **WHEN** a query with no selector has a time the store cannot hold
- **THEN** it answers

### Requirement: Loki range query route
`GET /loki/api/v1/query_range` SHALL be a Loki route with `query`, `start`,
`end`, `limit`, `direction` and `step`.

#### Scenario: A call
- **WHEN** the route is called
- **THEN** it answers a range query

### Requirement: Loki instant query route
`GET /loki/api/v1/query` SHALL be a Loki route with `query`, `time`, `limit` and
`direction`.

#### Scenario: A call
- **WHEN** the route is called
- **THEN** it answers an instant query

### Requirement: Loki labels route
`GET /loki/api/v1/labels` SHALL be a Loki route with `start` and `end`.

#### Scenario: A call
- **WHEN** the route is called
- **THEN** it answers the labels

### Requirement: Loki label values route
`GET /loki/api/v1/label/{name}/values` SHALL be a Loki route with `start` and
`end`.

#### Scenario: A call
- **WHEN** the route is called
- **THEN** it answers the values of the label

### Requirement: Loki series route
`GET /loki/api/v1/series` SHALL be a Loki route with `match[]`, `start` and `end`.

#### Scenario: A call
- **WHEN** the route is called
- **THEN** it answers the series

### Requirement: Empty index stats route
`GET /loki/api/v1/index/stats` SHALL answer
`{"streams": 0, "chunks": 0, "entries": 0, "bytes": 0}`.

#### Scenario: The index stats
- **WHEN** the route is called
- **THEN** it answers zero streams, chunks, entries and bytes

### Requirement: Empty index volume route
`GET /loki/api/v1/index/volume` SHALL answer an empty vector.

#### Scenario: The index volume
- **WHEN** the route is called
- **THEN** it answers an empty vector

### Requirement: Loki time bounds
A Loki time SHALL be nanoseconds, Unix seconds or RFC 3339, kept to the
nanosecond: a line is in when `start <= ts < end`, exactly, though the store holds
milliseconds.

#### Scenario: A bound one nanosecond past a line
- **WHEN** a bound is 1 ns past a stored line
- **THEN** it decides the line exactly

### Requirement: Defaults of a log query
A log query SHALL read the last hour by default, newest first, at most 100 lines.

#### Scenario: A query with no bounds
- **WHEN** a log query has no bounds
- **THEN** it reads the last hour, newest first, at most 100 lines

### Requirement: Routes under a host
Every route SHALL also be served under `/v1/hosts/{host}/` (`hosts`, "Query
routes under a host", "Forward of a query to a host", "Shape of an all answer",
"Skip of a failed host").

#### Scenario: A host route
- **WHEN** a query route is called under a host
- **THEN** it is served

### Requirement: Routes on both routers
Both routers SHALL serve every route.

#### Scenario: Both listeners
- **WHEN** a route is called on the socket and on the TCP listener
- **THEN** both serve it

### Requirement: CORS of the TCP router
The TCP router SHALL add CORS for the origins it allows
(`http-api-event-stream-and-usage`).

#### Scenario: An allowed origin
- **WHEN** an allowed origin calls a query on the TCP router
- **THEN** the answer has CORS

### Requirement: Characters of a Prometheus name
A metric name and an attribute name SHALL have each character outside
`[a-zA-Z0-9_]` replaced by `_`.

#### Scenario: A dotted name
- **WHEN** a name has a dot
- **THEN** it has `_` in its place

### Requirement: Unit suffix of a name
A unit SHALL add its suffix (`s` → `_seconds`, `ms` → `_milliseconds`, `By` →
`_bytes`, and the other UCUM time and byte units); a unit in braces adds nothing.

#### Scenario: A unit in braces
- **WHEN** a unit is in braces
- **THEN** no suffix is added

### Requirement: Total suffix of a counter
A counter SHALL add `_total` after the unit. `ariadne.tokens` reads
`ariadne_tokens_total`.

#### Scenario: A counter with a unit
- **WHEN** a counter has a unit
- **THEN** `_total` comes after the unit suffix

### Requirement: Names of a histogram
A histogram is stored as `_bucket` series with an `le` label beside `_sum` and
`_count` (`telemetry`), and the unit SHALL go before that suffix, which is kept:
`ariadne.task.lead_time` in seconds reads
`ariadne_task_lead_time_seconds_bucket`.

#### Scenario: A histogram with a unit
- **WHEN** a histogram with a unit is translated
- **THEN** the unit precedes the histogram suffix

#### Scenario: Components marked
- **WHEN** a histogram is translated
- **THEN** its components are marked, with `service` and `job` added

### Requirement: Component only beside buckets
A `_sum` or `_count` SHALL be a histogram component only beside such buckets.

#### Scenario: A plain sum
- **WHEN** a series ends in `_sum` with no buckets beside it
- **THEN** it is no histogram component

### Requirement: Histogram family in metadata
`/api/v1/metadata` SHALL list the histogram under its family name with type
`histogram`.

#### Scenario: Metadata
- **WHEN** the metadata is read
- **THEN** the histogram is under its family name

### Requirement: Service and job labels
Every series SHALL carry `service` and `job`, both its resource's `service.name`.

#### Scenario: A grouped instant query
- **WHEN** an instant query answers a grouped vector
- **THEN** its series have Prometheus names with `service` and `job`

### Requirement: Source of the service labels
The query routes SHALL read the service name from the reserved label key
`__resource_service_name__` alone (`telemetry`, "Service read from the reserved
key"); the key is not shown.

#### Scenario: The reserved key
- **WHEN** a series has attributes named `service` and `job`
- **THEN** `service` and `job` come from the reserved key alone

### Requirement: Attributes named service or job
An attribute named `service` or `job` SHALL show as `exported_service` or
`exported_job` (another `exported_` is added while that key is taken), so no
attribute sets either label.

#### Scenario: An attribute of the same name
- **WHEN** a point has an attribute `job`
- **THEN** it shows as `exported_job`

### Requirement: Series from before the reserved key
A series stored before the exporter added the key SHALL show `ariadned`.

#### Scenario: An old series
- **WHEN** a series has no reserved key
- **THEN** its service is `ariadned`

### Requirement: Parse and check before a read
A query SHALL be parsed with `promql-parser` 0.11 and checked before any read.

#### Scenario: A query outside the subset
- **WHEN** a query is outside the subset
- **THEN** it is refused before the store is read

### Requirement: Supported PromQL subset
The PromQL subset SHALL be this one:

```
- instant and range selectors with `=`, `!=`, `=~` and `!~` (the regular
  expressions anchored); `offset`
- the `@` modifier with a timestamp, `start()` or `end()`
- `rate`, `irate`, `increase`, `xincrease`, `delta`, `idelta`
- `sum`, `avg`, `min`, `max`, `count`, `topk`, `bottomk`, `quantile`, with `by`
  and `without`
- `avg_over_time`, `sum_over_time`, `min_over_time`, `max_over_time`,
  `count_over_time`, `last_over_time`, `quantile_over_time`, `changes`
- `histogram_quantile`
- `+`, `-`, `*`, `/`, `%`, `^` and the comparison operators with or without
  `bool`, between scalars, between a vector and a scalar, and between vectors
  with `on`, `ignoring`, `group_left` and `group_right`
- `and`, `or`, `unless`
- `abs`, `ceil`, `floor`, `round`, `clamp`, `clamp_min`, `clamp_max`, `absent`,
  `time`, `vector`, `scalar`, `label_replace`, `label_join`, `sort`, `sort_desc`
```

#### Scenario: Selectors
- **WHEN** selectors use the four matchers
- **THEN** they match, with the lookback applied

#### Scenario: An offset
- **WHEN** a selector has `offset`
- **THEN** it reads an earlier sample

#### Scenario: Aggregations
- **WHEN** the aggregations group with `by` and `without`
- **THEN** they group as Prometheus does

#### Scenario: Windows
- **WHEN** an `_over_time` function reduces a window
- **THEN** it reduces each window

#### Scenario: Instant functions
- **WHEN** the instant functions, label transforms, `absent`, `time`, `vector`,
  `scalar`, `sort` or `sort_desc` run
- **THEN** each transforms its input

#### Scenario: A histogram quantile
- **WHEN** `histogram_quantile` runs
- **THEN** it interpolates within a bucket

#### Scenario: Set operators
- **WHEN** `and`, `or` or `unless` run
- **THEN** they match on labels

#### Scenario: Scalar arithmetic
- **WHEN** an arithmetic or comparison operator has a scalar, with `bool` or unary
  minus
- **THEN** it gives the Prometheus result

### Requirement: At modifier
The `@` modifier SHALL pin a selector to its time at every step.

#### Scenario: Start, end and a time
- **WHEN** a selector has `@ start()`, `@ end()` or `@ <time>`, with `offset`
- **THEN** it is pinned to that time

### Requirement: At modifier in a series selector
In a `match[]` selector, `@` SHALL be refused.

#### Scenario: A match selector with at
- **WHEN** a `match[]` selector has `@`
- **THEN** it is refused

### Requirement: Refused PromQL
A subquery, `fill`, `or` inside a selector, and every other function, aggregation
and operator SHALL answer `bad_data` naming it.

#### Scenario: A subquery
- **WHEN** a query has a subquery
- **THEN** the answer is `bad_data` that names it

### Requirement: Lookback delta
The lookback delta SHALL be 5 minutes: an instant selector takes a series' latest
sample in the 5 minutes up to its time.

#### Scenario: A sample older than the lookback
- **WHEN** the latest sample is older than 5 minutes
- **THEN** the instant selector gives no point

### Requirement: Extrapolation of rate functions
`rate`, `increase` and `delta` SHALL extrapolate to the window's edges the way
Prometheus does, and `rate` and `increase` add a counter reset back.

#### Scenario: Prometheus results
- **WHEN** `rate`, `increase`, `irate`, `idelta` or `changes` run
- **THEN** they follow Prometheus

### Requirement: Charges of a USD counter
A counter in USD is money, and its `increase` SHALL give its charges in the
window, from the value it held at the window's start, with no extrapolation, and
`rate` gives them for each second.

#### Scenario: Exact charges
- **WHEN** `increase` runs on a USD counter, also after a reset
- **THEN** it gives the exact charges

#### Scenario: Cost panels
- **WHEN** the cost panels read raw samples and rollups
- **THEN** each hour has its own charge at each minute the window starts at

### Requirement: One point with no earlier value
With no value from before the window, one point of a USD counter SHALL give no
answer.

#### Scenario: A single first point
- **WHEN** a USD counter has one point and none before the window
- **THEN** there is no answer

### Requirement: Charges past the raw retention
Past the raw retention, all that a rolled-up hour charged SHALL count at the end
of that hour: the rise into its first value, and its `rise` (`telemetry`, "Rise
kept in the hourly row"), also over a reset. This holds at each minute the
window starts at.

#### Scenario: A rolled-up hour
- **WHEN** a USD counter is read from a rolled-up hour
- **THEN** its whole charge counts at the end of the hour

### Requirement: Row with no rise
A row with no `rise` SHALL give the change from its first value to its last.

#### Scenario: A row without rise
- **WHEN** a rolled-up row has no `rise`
- **THEN** its change is from its first to its last value

### Requirement: Metric name through functions
Arithmetic and functions SHALL drop `__name__`; a comparison that filters keeps
it, and `last_over_time`, `sort`, `sort_desc`, `label_replace` and `label_join`
keep it.

#### Scenario: Arithmetic
- **WHEN** an arithmetic expression runs on a selector
- **THEN** the result has no name

### Requirement: Labels of a vector match
One-to-one matching SHALL keep only the `on` labels, or drop the `ignoring` ones;
`group_left` and `group_right` keep the many side's labels and copy the named
labels from the one side.

#### Scenario: Vector matching
- **WHEN** vectors match with `on`, `ignoring`, `group_left` or `group_right`
- **THEN** the labels of the result follow these rules

### Requirement: Refused vector matches
A one-to-one match that finds two series on one side SHALL refuse, and so does any
match whose results land on one label set twice.

#### Scenario: A grouped collision
- **WHEN** a grouped match collides on one label set
- **THEN** it is refused

### Requirement: Clamp of NaN
`clamp`, `clamp_min` and `clamp_max` SHALL keep a `NaN` value or bound as `NaN`,
as Go's `math.Min` and `math.Max` do.

#### Scenario: A NaN bound
- **WHEN** a clamp has a `NaN` value or bound
- **THEN** the result is `NaN`

### Requirement: xincrease function
`xincrease`, not a function of Prometheus, SHALL give for each counter what
`increase` gives a counter in USD: the rise from the value held at the window's
start, each value after a reset included, with nothing extrapolated.

#### Scenario: Bar charts
- **WHEN** bars use `xincrease`
- **THEN** they give what their counter rose and extrapolate nothing

### Requirement: xincrease with one point
With no value from before the window, one point of `xincrease` SHALL give no
answer.

#### Scenario: A single point
- **WHEN** `xincrease` has one point and none before the window
- **THEN** there is no answer

### Requirement: xincrease over quarter rows
Past the raw retention, `xincrease` SHALL read the quarter rows of a rolled-up
hour (`telemetry`, "Quarter rows of expired counter samples"), so a window that
starts and ends at a quarter of an hour stays exact. The first of them starts
from the hour's first value.

#### Scenario: A rolled-up hour with a rise
- **WHEN** `xincrease` reads a rolled-up hour that has its `rise`
- **THEN** it reads the quarter rows

#### Scenario: Charges past the raw retention
- **WHEN** bars read periods past the raw retention
- **THEN** each charge stays in its period

### Requirement: Hour with no quarter row
An hour with no quarter row, or with no `rise`, SHALL count whole at its end.

#### Scenario: A row without quarters
- **WHEN** a rolled-up hour has no quarter row
- **THEN** it counts whole at its end

### Requirement: Read API of the evaluator
The evaluator SHALL read through the telemetry store's read API only: one list of
the series, then the samples and rollups of each series a selector names, and the
quarters of each counter with a rolled-up hour, over the whole span the query
needs.

#### Scenario: One query
- **WHEN** a query is evaluated
- **THEN** it reads the store through the read API alone

### Requirement: One read for all steps
Each step SHALL be evaluated over that one read.

#### Scenario: A range query
- **WHEN** a range query has many steps
- **THEN** the store is read once

### Requirement: Sample of each export
The read SHALL give one sample for each export, also where the store wrote none
(`telemetry`, "Query as from every export"). So a missing sample means "no
change" to each query and dashboard.

#### Scenario: An unchanged series
- **WHEN** a query reads an unchanged series
- **THEN** it counts each export, and reads no point after the series ends

### Requirement: Retention of rollups and quarters
Beyond the raw retention a series SHALL have only hourly rollups, and a counter the
quarter rows that only `xincrease` reads.

#### Scenario: An old series
- **WHEN** a series is older than the raw retention
- **THEN** its rollups answer

### Requirement: Selector on a rollup
An hour with no raw sample SHALL read its rollup: an instant selector sees the
rollup's `last` through the hour and the lookback after it.

#### Scenario: A raw hour
- **WHEN** an hour has raw samples
- **THEN** its rollup is ignored

### Requirement: Over-time functions on a rollup
`min_over_time`, `max_over_time`, `avg_over_time`, `sum_over_time` and
`count_over_time` SHALL fold the rollup's `min`, `max`, `sum` and `count` in
whole.

#### Scenario: A sum over a rollup
- **WHEN** `sum_over_time` reads a rolled-up hour
- **THEN** it adds the rollup's `sum`

### Requirement: Other range functions on a rollup
Other range functions SHALL see a rollup as its `first` and `last`.

#### Scenario: Another function
- **WHEN** another range function reads a rolled-up hour
- **THEN** it sees the first and the last value

### Requirement: Result type of a query
An instant query SHALL answer `vector`, `scalar`, `string` or, for a bare range
selector, `matrix`. A range query answers `matrix`, one series per label set across
the steps.

#### Scenario: A range query
- **WHEN** a range query runs
- **THEN** the answer is a matrix

### Requirement: Refused expression of a range query
A range query with an expression that is neither a scalar nor an instant vector
SHALL refuse it.

#### Scenario: A range selector in a range query
- **WHEN** a range query has a bare range selector
- **THEN** it is refused

### Requirement: Spelling of values
A value SHALL be a string, with `NaN`, `+Inf` and `-Inf` spelled the Prometheus
way.

#### Scenario: Special values
- **WHEN** a value is not a number or infinite
- **THEN** it is spelled the Prometheus way

### Requirement: Labels of a Loki stream
A Loki stream SHALL have the labels `service`, `level` (the severity text in lower
case), `scope` and `target`; an empty one is left out.

#### Scenario: A record with no scope
- **WHEN** a record has an empty scope
- **THEN** the stream has no `scope` label

### Requirement: Entry of a streams answer
A `streams` answer SHALL carry each line's nanosecond timestamp as a string and
the record's rendered message as the line: the body, then every attribute appended
as ` key=value`.

#### Scenario: A streams answer
- **WHEN** a streams query answers
- **THEN** each line has its nanosecond time and its rendered message

### Requirement: Same rendering as the log route
A diagnostic field that a `tracing` event carries SHALL read in a Loki line the
same way it reads in `/v1/logs` (`telemetry`, "Fields of a log line").

```
Such as a native skill collision's `name`, `shared_path`, `native_path`,
`entry_kind` and `outcome` (skills-and-staffed-agents).
```

#### Scenario: A diagnostic line
- **WHEN** a record has diagnostic attributes
- **THEN** its Loki line has the same ` key=value` pairs as `/v1/logs`

### Requirement: Line filter on the rendered text
A line filter SHALL match against that same rendered text.

#### Scenario: A filter on an attribute
- **WHEN** a filter matches an attribute in the rendered text
- **THEN** the line matches

### Requirement: Supported LogQL subset
The LogQL subset SHALL be this one:

```
- a stream selector over those labels with `=`, `!=`, `=~` and `!~` (anchored)
- the line filters `|=`, `!=`, `|~` and `!~` (not anchored)
- a label filter such as `| level="error"`
- `count_over_time` and `rate` over a log selector with a range, alone or under
  `sum` or `sum by (...)`, the `by` before or after
```

#### Scenario: Selectors
- **WHEN** a selector uses the four matchers
- **THEN** they are anchored

#### Scenario: Line and label filters
- **WHEN** filters are applied
- **THEN** they narrow the lines

#### Scenario: Metric queries
- **WHEN** `count_over_time` or `rate` runs
- **THEN** it counts per stream or sums

### Requirement: Refused LogQL
A parser stage (`json`, `logfmt` and the rest), `without`, a numeric label filter
and every other function SHALL answer `400` naming it.

#### Scenario: A parser stage
- **WHEN** a query has a parser stage
- **THEN** the answer is 400 that names it

### Requirement: Result type of a LogQL metric query
A metric query SHALL answer `matrix` from `query_range` and `vector` from `query`.

#### Scenario: A sum by over a count
- **WHEN** `sum by` over `count_over_time` runs on `query_range`
- **THEN** it answers a matrix

### Requirement: Empty window of a metric query
A step with no line in its window SHALL have no point.

#### Scenario: A quiet window
- **WHEN** a window has no line
- **THEN** the step has no point

### Requirement: Instant query of the command
`ariadne query <expr>` SHALL run an instant query at now. `--at <rfc3339 | span>`
moves the instant.

#### Scenario: Now or a moment
- **WHEN** `ariadne query` runs with and without `--at`
- **THEN** it runs at that moment or at now

### Requirement: Range query of the command
`--since <span | rfc3339>` SHALL run a range query from then to now, one point per
`--step <span>`; the default step is the span over 250, rounded up to a whole
second.

#### Scenario: A range with no step
- **WHEN** `--since` has no `--step`
- **THEN** the step is the span over 250

#### Scenario: Spans
- **WHEN** a span is given to the command
- **THEN** it parses

### Requirement: Exclusive flags of the query command
`--at` and `--since` SHALL exclude each other, and `--step` needs `--since`.

#### Scenario: Conflicting flags
- **WHEN** `--at` comes with `--since`, or `--step` with no `--since`
- **THEN** the command is refused

### Requirement: Table of a query result
The table SHALL have one column per label of the result, then `VALUE`; a range
adds `TIME` first, and prints one row per point, by time. A scalar prints one
`VALUE`.

#### Scenario: An instant table
- **WHEN** an instant query answers a vector
- **THEN** there is a column per label, then `VALUE`

#### Scenario: A range table
- **WHEN** a range query answers
- **THEN** there is one row per time

#### Scenario: A scalar
- **WHEN** the result is a scalar
- **THEN** one value is printed

### Requirement: Table flags of the query command
The table flags of `command-line-interface` SHALL apply, and `-q` prints the
first column.

#### Scenario: A listing command
- **WHEN** the command tree is classified
- **THEN** `query` is a listing that takes the table flags

### Requirement: JSON format of the query command
`--format json` SHALL print the daemon's answer whole.

#### Scenario: JSON
- **WHEN** `ariadne query` runs with `--format json`
- **THEN** it prints the whole answer

### Requirement: Daemon error of the query command
A daemon error SHALL print its `error` sentence.

#### Scenario: A refused query
- **WHEN** the daemon refuses a query
- **THEN** the command prints the error sentence

### Requirement: Host of the query command
`ariadne query --host NAME|all` SHALL read another host or all (`hosts`, "Query
command on a host").

#### Scenario: All hosts
- **WHEN** `ariadne query --host all` runs
- **THEN** it reads all hosts

### Requirement: Removal of the stats command
`ariadne stats` SHALL be removed, and the CLI no longer reads `/v1/stats/*`
(`metrics`).

#### Scenario: The command tree
- **WHEN** the command tree is read
- **THEN** it has no `stats` command
