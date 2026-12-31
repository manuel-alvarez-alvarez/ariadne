# Rules of dashboards

Each row maps a rule of `specs/036-dashboards.md` to the requirements of
`openspec/specs/dashboards/spec.md` that hold it. The main requirement of
the rule comes first. A requirement that two rules state is in the row of each
one.

| Old rule | Requirements |
| --- | --- |
| 1 | Shipped default dashboard<br>Store of overrides |
| 2 | Form of a dashboard document |
| 3 | Create a dashboard<br>List the dashboards<br>Read a dashboard<br>Replace a dashboard<br>Delete a dashboard<br>Reset a dashboard |
| 4 | Dashboard events |
| 5 | Dashboard list command<br>Dashboard get command<br>Dashboard set command<br>Dashboard reset command<br>Dashboard remove command |
| 6 | Layouts of the shipped document<br>Plugins of the shipped document |
| 7 | Sections and panels of the shipped dashboard<br>One layout for each panel<br>No other panel |
| 8 | Values of the repo and model variables<br>Filter of the repo and model variables<br>Escaping of the variables<br>Bucket variable |
| 9 | Query of a range total<br>Series with nothing in the range |
| 10 | View mode of a dashboard<br>Save of an edit<br>Cancel of an edit<br>Legend values of the bar panels<br>Legends of the Health charts |
| 11 | Display name of the shipped dashboard<br>Display name in the desktop app<br>Metadata name in routes and mutations<br>Display name of a copy |
| 12 | No NaN from a shipped query<br>Empty state of a guarded query<br>NaN value of a panel |
| 13 | Table of the Logs section<br>Records of the log table<br>Log table of a saved override |
| 14 | App look of the renderer<br>Tokens of the theme<br>Alpha and source of the tokens<br>Theme of panels and controls<br>Theme of the charts<br>Font of the renderer<br>Colours of the chart series<br>Theme message of the host |
| 15 | Cost panel<br>Cost over time panel<br>Query of the cost panels<br>Charges of the cost panels |
| 16 | Global totals on all hosts<br>Series of each host<br>Logs of every host |
| 17 | Bar of each calendar period<br>Window of each calendar period<br>Width shorter than a quarter hour |
| 17a | Extent of the calendar bars<br>Whole period of a bar |
| 17b | Bar of the period not complete |
| 17c | Time of a bar<br>Tooltip of a stacked bar |
| 17d | Bars across a clock change<br>One count for each charge |
| 17e | Time zone of the periods<br>Count of a bar<br>Bars past the raw retention |
