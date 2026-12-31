# Rules of telemetry-query-apis

Each row maps a rule of `specs/034-telemetry-query.md` to the requirements of
`openspec/specs/telemetry-query-apis/spec.md` that hold it. The main requirement of
the rule comes first. A requirement that two rules state is in the row of each
one.

| Old rule | Requirements |
| --- | --- |
| 1 | Prometheus instant query route<br>Prometheus parse query route<br>Prometheus range query route<br>Prometheus labels route<br>Prometheus label values route<br>Prometheus series route<br>Prometheus metadata route<br>Prometheus health route<br>Form body of a POST<br>Repeated match parameter<br>Time bounds of the discovery routes |
| 2 | Prometheus envelope<br>Text of a query error |
| 3 | Forms of a time and a step<br>Default step of a range query<br>Refused ranges<br>Times the store can hold<br>Query with no selector |
| 4 | Loki range query route<br>Loki instant query route<br>Loki labels route<br>Loki label values route<br>Loki series route<br>Empty index stats route<br>Empty index volume route<br>Loki time bounds<br>Defaults of a log query |
| 5 | Routes under a host<br>Routes on both routers<br>CORS of the TCP router |
| 6 | Characters of a Prometheus name<br>Unit suffix of a name<br>Total suffix of a counter |
| 7 | Names of a histogram<br>Component only beside buckets<br>Histogram family in metadata |
| 8 | Service and job labels<br>Source of the service labels<br>Attributes named service or job<br>Series from before the reserved key |
| 9 | Parse and check before a read<br>Supported PromQL subset<br>At modifier<br>At modifier in a series selector<br>Refused PromQL |
| 10 | Lookback delta |
| 11 | Extrapolation of rate functions<br>Charges of a USD counter<br>One point with no earlier value<br>Charges past the raw retention<br>Row with no rise<br>Metric name through functions<br>Labels of a vector match<br>Refused vector matches<br>Clamp of NaN |
| 11a | xincrease function<br>xincrease with one point<br>xincrease over quarter rows<br>Hour with no quarter row |
| 12 | Read API of the evaluator<br>One read for all steps<br>Sample of each export |
| 13 | Retention of rollups and quarters<br>Selector on a rollup<br>Over-time functions on a rollup<br>Other range functions on a rollup |
| 14 | Result type of a query<br>Refused expression of a range query<br>Spelling of values |
| 15 | Labels of a Loki stream<br>Entry of a streams answer<br>Same rendering as the log route<br>Line filter on the rendered text |
| 16 | Supported LogQL subset<br>Refused LogQL |
| 17 | Result type of a LogQL metric query<br>Empty window of a metric query |
| 18 | Instant query of the command<br>Range query of the command<br>Exclusive flags of the query command |
| 19 | Table of a query result<br>Table flags of the query command<br>JSON format of the query command<br>Daemon error of the query command |
| 19a | Host of the query command |
| 20 | Removal of the stats command |
