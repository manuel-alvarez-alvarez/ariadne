# Dashboards Specification

## Purpose

Dashboard documents are editable Perses resources.

In scope:

- the view and edit mode of the renderer, since it decides whether an edit
  reaches the daemon at all (see "View mode of a dashboard")
- the look of the renderer (see "App look of the renderer")

Out of scope:

- the rest of the desktop renderer: its layout, wiring and message protocol
  belong to `desktop-app`

Known gaps:

- The time zone selector of the dashboard's toolbar changes the labels of the
  bars, not their periods.
- Usage whose raw samples expired before the store kept quarter rows counts at
  the end of its UTC hour. So does usage with a sample that arrived after its hour
  expired. In a zone whose offset is not a full hour, a bar there can hold usage
  of the period before.
- A bar of tokens or ended tasks can miss a count: the first of a new series,
  and the first after a daemon restart that is not lower than the value before.
  Only a cost starts from a written zero (`telemetry`, "Zero before the first
  value of a USD counter").
- A host whose daemon does not know `xincrease` refuses the queries of the three
  panels per `$bucket` when it is named alone. With `all`, this daemon evaluates
  them, and that host's expired usage counts at the end of its UTC hour
  (`hosts`, "No quarter rows").

## Requirements

### Requirement: Shipped default dashboard
Ariadne SHALL ship a `default` dashboard.

#### Scenario: A new install
- **WHEN** the dashboards are listed on a new install
- **THEN** `default` is there

### Requirement: Store of overrides
Ariadne SHALL store the overrides of the dashboards in its database.

#### Scenario: A changed built-in dashboard
- **WHEN** a built-in dashboard is changed and then reset
- **THEN** the reset restores its shipped document

### Requirement: Form of a dashboard document
A dashboard document SHALL be a Perses `Dashboard` with its matching metadata
name and an object spec.

#### Scenario: A document that is not valid
- **WHEN** a document that is not valid is written
- **THEN** it is refused

### Requirement: Create a dashboard
The REST catalog SHALL create dashboard documents.

#### Scenario: A create
- **WHEN** a client creates a dashboard
- **THEN** the catalog stores it

### Requirement: List the dashboards
The REST catalog SHALL list dashboard documents.

#### Scenario: A list
- **WHEN** a client lists the dashboards
- **THEN** the catalog answers them

### Requirement: Read a dashboard
The REST catalog SHALL read dashboard documents.

#### Scenario: A read
- **WHEN** a client reads a dashboard
- **THEN** the catalog answers its document

### Requirement: Replace a dashboard
The REST catalog SHALL replace dashboard documents.

#### Scenario: A replace
- **WHEN** a client replaces a dashboard
- **THEN** the catalog stores the new document

### Requirement: Delete a dashboard
The REST catalog SHALL delete dashboard documents.

#### Scenario: A delete
- **WHEN** a client deletes a dashboard
- **THEN** the catalog removes it

### Requirement: Reset a dashboard
The REST catalog SHALL reset dashboard documents.

#### Scenario: A reset
- **WHEN** a built-in dashboard is reset
- **THEN** its shipped document is restored

### Requirement: Dashboard events
Dashboard changes SHALL publish fat `created`, `updated` and `deleted` events.

#### Scenario: A change
- **WHEN** a dashboard is created, updated or deleted
- **THEN** its fat event is published

### Requirement: Dashboard list command
The CLI SHALL expose `dashboard ls`.

#### Scenario: A run
- **WHEN** `ariadne dashboard ls` runs
- **THEN** it lists the dashboards

### Requirement: Dashboard get command
The CLI SHALL expose `dashboard get`.

#### Scenario: A run
- **WHEN** `ariadne dashboard get` runs
- **THEN** it prints the document

### Requirement: Dashboard set command
The CLI SHALL expose `dashboard set`.

#### Scenario: A run
- **WHEN** `ariadne dashboard set` runs
- **THEN** it writes the document

### Requirement: Dashboard reset command
The CLI SHALL expose `dashboard reset`.

#### Scenario: A run
- **WHEN** `ariadne dashboard reset` runs
- **THEN** it resets the dashboard

### Requirement: Dashboard remove command
The CLI SHALL expose `dashboard rm`.

#### Scenario: A run
- **WHEN** `ariadne dashboard rm` runs
- **THEN** it removes the dashboard

### Requirement: Layouts of the shipped document
The shipped `default` document SHALL use Perses layouts that refer to named
panels.

#### Scenario: The layout converter
- **WHEN** the shipped document passes through the Perses layout converter
- **THEN** its layouts refer to its named panels

#### Scenario: Variables of the document
- **WHEN** the shipped document is read
- **THEN** it names only declared or built-in variables

### Requirement: Plugins of the shipped document
The shipped `default` document SHALL use installed Prometheus, Loki and panel
plugins.

#### Scenario: A plugin of a panel
- **WHEN** a panel of the shipped document renders
- **THEN** its plugin is installed

### Requirement: Sections and panels of the shipped dashboard
The shipped document SHALL have these 15 panels in four sections, all open, in
this order:

```
| Section | Panels |
| --- | --- |
| Now | Active tasks, Needs you now, Live sessions, Tasks finished, Success rate, Cost |
| Activity and spend | Tasks ended per `$bucket` by status, Cost per `$bucket` by model, Tokens per `$bucket` by model |
| Health | Agent launches by outcome, API requests by status, Scheduler pass, Daemon memory, Database size |
| Logs | Warnings and errors |
```

#### Scenario: The sections
- **WHEN** the shipped dashboard opens
- **THEN** its four sections are open, each with its own panels in order

### Requirement: One layout for each panel
Every panel SHALL be laid out once.

#### Scenario: The layouts
- **WHEN** the shipped layouts are read
- **THEN** each panel is laid out once

### Requirement: No other panel
The shipped document SHALL hold no other panel.

#### Scenario: The panels
- **WHEN** the panels of the shipped document are read
- **THEN** they are the 15 panels of its sections

### Requirement: Values of the repo and model variables
The `repo` and `model` variables SHALL list the label values of the token, cost
and task-ending metrics.

#### Scenario: The values
- **WHEN** a variable lists its values
- **THEN** it lists those of the token, cost and task metrics

### Requirement: Filter of the repo and model variables
These variables SHALL filter every panel whose metric carries that label.

#### Scenario: A selected repository
- **WHEN** a repository is selected
- **THEN** each panel whose metric has the label is filtered by it

### Requirement: Escaping of the variables
The variables SHALL be spliced in with `regexliteral` escaping, so a model id
such as `claude-acp:opus[1m]` matches itself only.

#### Scenario: A model id with brackets
- **WHEN** `claude-acp:opus[1m]` is selected
- **THEN** only that model matches

### Requirement: Bucket variable
The `bucket` variable (hour, 6 hours, day) SHALL be the width of each bar over
time, set as both the window and the query's minimum step (see "Bar of each
calendar period").

#### Scenario: A day bucket
- **WHEN** `bucket` is a day
- **THEN** a day is both the window and the minimum step of the query

### Requirement: Query of a range total
A total over the selected range SHALL be an `instant` query that reads
`[$__range] @ end()`: it ends at the exact end of the range, so a long range never
shows less than a shorter one that ends at the same time.

```
The renderer moves the end of a range query back to a whole step, and that step
grows with the range.
```

#### Scenario: A short and a long range
- **WHEN** a short and a long range end at the same time
- **THEN** both totals end at that time, and the long range shows no less than the
  short one

### Requirement: Series with nothing in the range
A series with nothing in the range SHALL drop out.

#### Scenario: A quiet series
- **WHEN** a series has nothing in the range
- **THEN** it is not shown

### Requirement: View mode of a dashboard
The desktop renderer SHALL open a dashboard in view mode: Perses's own Edit
button, not a prop that the renderer sets, switches it into edit mode.

#### Scenario: A first load
- **WHEN** a dashboard loads
- **THEN** it is out of edit mode

#### Scenario: A remount
- **WHEN** a reload message remounts the view with a fresh document
- **THEN** it is out of edit mode

### Requirement: Save of an edit
Perses's own Save SHALL write the document through the daemon's `PUT` and then
return the dashboard to view mode.

#### Scenario: A save
- **WHEN** Save is clicked
- **THEN** the document is written and the dashboard is in view mode

### Requirement: Cancel of an edit
Perses's own Cancel SHALL discard the edit and return the dashboard to view mode.

#### Scenario: A cancel
- **WHEN** Cancel is clicked
- **THEN** the edit is gone and the dashboard is in view mode

### Requirement: Legend values of the bar panels
A legend SHALL show a value where one helps the reader: the per-bucket panels of
tasks, cost and tokens show the sum of each series.

#### Scenario: A bar panel
- **WHEN** a per-bucket panel renders
- **THEN** its legend shows the sum of each series

### Requirement: Legends of the Health charts
The Health charts SHALL keep a plain list legend, with no values.

#### Scenario: A Health chart
- **WHEN** a Health chart renders
- **THEN** its legend has no values

### Requirement: Display name of the shipped dashboard
The shipped dashboard SHALL have the display name `Default`.

#### Scenario: The shipped names
- **WHEN** the shipped document is read
- **THEN** its display name is `Default` and its metadata name is `default`

### Requirement: Display name in the desktop app
The desktop app SHALL use a dashboard document's `spec.display.name` wherever it
presents the dashboard to the user, falling back to its metadata name when
absent.

#### Scenario: The picker
- **WHEN** the picker lists the dashboards
- **THEN** it shows the display names, or the metadata names where absent

#### Scenario: The dialogs
- **WHEN** the Reset, Delete, Copy and Rename dialogs name a dashboard
- **THEN** they show its display name

### Requirement: Metadata name in routes and mutations
Routes and mutations SHALL continue to use the metadata name.

#### Scenario: A selected dashboard
- **WHEN** a dashboard is picked
- **THEN** the id in the frame is its metadata name

### Requirement: Display name of a copy
Copying a dashboard SHALL replace its display name with the copy's metadata name.

#### Scenario: A copy
- **WHEN** a dashboard is copied under a new name
- **THEN** its display name is the new name

### Requirement: No NaN from a shipped query
No query in the shipped `default` document SHALL give `NaN` over an empty range.

```
A division whose denominator can be zero guards it with `> 0`, and a quantile
over a histogram guards its result with an `and` over its own `+Inf` bucket's
`increase()`.
```

#### Scenario: Counters held flat
- **WHEN** each Prometheus query of the shipped document reads a range in which
  every counter is held flat rather than absent
- **THEN** none answers `NaN`

### Requirement: Empty state of a guarded query
A query that a guard leaves with no series SHALL answer with the renderer's own
empty state, the same way a panel already filters out a zero with `> 0` elsewhere
in the document.

#### Scenario: A guarded query with no series
- **WHEN** a guard leaves a query with no series
- **THEN** the panel shows the empty state

### Requirement: NaN value of a panel
The desktop renderer SHALL turn a `NaN` panel value into that same empty state in
any dashboard, including one the user wrote.

```
The one function that every panel kind formats its numbers through is patched in
Perses's components to answer a `NaN` with "No data" before any unit formatter
sees it.
```

#### Scenario: A NaN value
- **WHEN** a panel value is `NaN`
- **THEN** it reads "No data"

### Requirement: Table of the Logs section
The Logs section SHALL have one table.

#### Scenario: The Logs section
- **WHEN** the shipped dashboard is read
- **THEN** the Logs section has one table

### Requirement: Records of the log table
That table SHALL select the records of every app service at the levels `warn` and
`error`, and no other level.

#### Scenario: Warnings and errors
- **WHEN** the query of the log table runs
- **THEN** it reads warnings and errors alone

### Requirement: Log table of a saved override
A saved override SHALL keep its existing table until reset restores the current
shipped document.

#### Scenario: A reset override
- **WHEN** a saved override is reset
- **THEN** it has the current shipped table

### Requirement: App look of the renderer
The desktop renderer SHALL wear the app's look, in light and dark mode.

#### Scenario: Both modes
- **WHEN** the renderer is in light or in dark mode
- **THEN** it has the app's look

### Requirement: Tokens of the theme
The renderer's theme module SHALL hold the app's tokens as sRGB: background,
card, popover, foreground, muted, muted foreground, border, input, primary,
primary foreground, destructive and the radius.

#### Scenario: A token that differs
- **WHEN** a token or the radius of the app's style sheet differs from the module
- **THEN** the check of the tokens fails

### Requirement: Alpha and source of the tokens
The dark border and input SHALL keep the app's alpha, and each token's `oklch()`
source is kept beside it so a drift too small to move the sRGB value still fails.

#### Scenario: A small drift
- **WHEN** the `oklch()` source text of a token changes
- **THEN** the check of the tokens fails

#### Scenario: The dark border and input
- **WHEN** the dark tokens are read
- **THEN** border and input keep their alpha

### Requirement: Theme of panels and controls
The renderer SHALL extend Perses's own theme with these tokens, so panels, menus,
dialogs, the time picker and buttons use the app's surfaces, text, borders,
primary colour and radius.

#### Scenario: Light and dark surfaces
- **WHEN** the theme is built for a mode
- **THEN** it uses that mode's surfaces, text, borders, primary and radius

#### Scenario: Controls
- **WHEN** panels, menus, dialogs and buttons are styled
- **THEN** they are styled from the tokens

#### Scenario: Perses's own parts
- **WHEN** the theme is built
- **THEN** it is Perses's own theme, extended with these tokens

### Requirement: Theme of the charts
The renderer SHALL extend Perses's own charts theme with them, so the charts'
axes, grid lines, tooltips and legends use the same tokens.

#### Scenario: Light and dark charts
- **WHEN** the charts theme is built for a mode
- **THEN** axes, grid lines, tooltips and legends come from that mode's tokens

### Requirement: Font of the renderer
The font SHALL be Geist, from the package's own bundle.

#### Scenario: The font
- **WHEN** the renderer loads
- **THEN** Geist comes from the package's own bundle

#### Scenario: Variants with a family
- **WHEN** the theme is built
- **THEN** Geist is set on the root and on each variant that carries a family

### Requirement: Colours of the chart series
The chart series colours SHALL stay the default Perses palette.

#### Scenario: A chart with series
- **WHEN** a chart renders its series
- **THEN** they have the default Perses colours

### Requirement: Theme message of the host
A `theme` message from the host SHALL switch the mode and, with it, the tokens.

#### Scenario: A theme message
- **WHEN** the host sends a `theme` message
- **THEN** the theme tokens of that mode apply

### Requirement: Cost panel
The Cost panel SHALL show the total cost in the selected range.

#### Scenario: A filtered total
- **WHEN** the variables select a repository and a model
- **THEN** the Cost panel totals the cost that they select

### Requirement: Cost over time panel
`Cost per $bucket by model` SHALL show the cost with time, stacked by model.

#### Scenario: Two models
- **WHEN** two models have cost
- **THEN** the bars are stacked by model

### Requirement: Query of the cost panels
Both cost panels SHALL read `ariadne_cost_total` (`metrics`) in USD, under the
`repo` and `model` variables.

#### Scenario: The queries
- **WHEN** the two cost panels query
- **THEN** they read the exported cost counter in USD, under both variables

### Requirement: Charges of the cost panels
Both cost panels SHALL give the charges themselves, also of a cost that a model
recorded one time only (`telemetry`, "Zero before the first value of a USD
counter", `telemetry-query-apis`, "Charges of a USD counter").

#### Scenario: A single spend
- **WHEN** a model recorded a cost one time only
- **THEN** both panels give that charge itself

#### Scenario: A spend at the edges of the window
- **GIVEN** a cost recorded one time
- **WHEN** the panels read it just after its export, or at the last instant of the
  window
- **THEN** both panels give that charge itself

#### Scenario: A rolled-up hour across a restart
- **GIVEN** the charges of an hour past the raw retention
- **WHEN** the daemon restarts
- **THEN** both panels keep those charges

#### Scenario: Consecutive hours
- **WHEN** both panels read consecutive hours from raw samples and rollups
- **THEN** each hour keeps its own charge

### Requirement: Global totals on all hosts
On all hosts (`hosts`), the Now panels, the Activity and spend panels, Agent
launches by outcome and API requests by status SHALL give global totals. Their
series names hold no host.

#### Scenario: Two hosts
- **WHEN** the dashboard reads two hosts
- **THEN** these panels give totals with no host in the series names

### Requirement: Series of each host
On all hosts, Scheduler pass, Daemon memory and Database size SHALL give series
for each host, and their series names hold `{{host}}`.

#### Scenario: One host and two hosts
- **WHEN** the dashboard reads one host or two
- **THEN** each of these panels keeps a series for each host

### Requirement: Logs of every host
On all hosts, Warnings and errors SHALL read the logs of every host.

#### Scenario: Two hosts with logs
- **WHEN** two hosts have warnings
- **THEN** the table has the records of both

### Requirement: Bar of each calendar period
The three panels per `$bucket` by status and by model SHALL draw one bar for each
local calendar period: a day from local midnight, six hours from 00:00, 06:00,
12:00 or 18:00, or one local hour.

#### Scenario: Day bars
- **WHEN** `bucket` is a day, in a zone east or west of UTC, also with an offset
  that is not a full hour
- **THEN** there is one bar for each local day

#### Scenario: Six-hour and hour bars
- **WHEN** `bucket` is six hours or one hour
- **THEN** the bars start at 00:00, 06:00, 12:00 and 18:00, or at each local hour

### Requirement: Window of each calendar period
Their queries SHALL carry `calendarPeriods`, and the renderer asks the daemon one
window `(start, end]` for each period, evaluated at its end.

#### Scenario: A marked query
- **GIVEN** a `bucket` of a day, six hours or one hour
- **WHEN** a query marked for calendar periods runs
- **THEN** the daemon is asked one window for each period of that width

#### Scenario: A query with no mark
- **WHEN** a query has no calendar mark
- **THEN** it runs as the plain query

### Requirement: Width shorter than a quarter hour
A width shorter than a quarter hour SHALL get the plain range query, with no
calendar bars.

#### Scenario: A short width
- **WHEN** the width is shorter than a quarter hour
- **THEN** the panel sends its plain query

### Requirement: Extent of the calendar bars
The bars SHALL run from the period that holds the start of the range to the
period that holds its end.

#### Scenario: A range that ended before now
- **WHEN** the range ended before now
- **THEN** the bars run over whole periods of that range

### Requirement: Whole period of a bar
Each bar SHALL count its whole period, also where the range starts or ends inside
it.

#### Scenario: A range that starts inside a period
- **WHEN** the range starts inside a period
- **THEN** its bar counts the whole period

### Requirement: Bar of the period not complete
The period that is not complete SHALL have a bar too, the last one. It counts from
the start of the period to now.

#### Scenario: Today on a range of seven days
- **WHEN** the first charge is today, on a range of seven days
- **THEN** the chart shows today's bar, on an axis that holds it

### Requirement: Time of a bar
The time of a bar, on the axis and in its tooltip, SHALL be the start of its
period.

#### Scenario: A day of other length
- **WHEN** a calendar bar is around a day of 23 or 25 hours
- **THEN** its time is the start of its period

#### Scenario: A series with no calendar periods
- **WHEN** a chart draws a series that asks for no calendar periods
- **THEN** its samples stay on the grid of Perses

### Requirement: Tooltip of a stacked bar
The tooltip of a stacked bar SHALL give that date and time.

#### Scenario: A tooltip
- **WHEN** a stacked calendar bar is under the pointer
- **THEN** the tooltip gives the date and time of the start of its period
- **AND** its series and its value

#### Scenario: A bar chart with no calendar periods
- **WHEN** a bar chart asks for no calendar periods
- **THEN** its tooltip stays the one of Perses

### Requirement: Bars across a clock change
When the clock changes, a day or six hours SHALL be one bar of its real length,
and an hour that the clock shows two times is two bars.

#### Scenario: An hour shown two times
- **WHEN** the clock shows an hour two times
- **THEN** each time has a bar

### Requirement: One count for each charge
Across a clock change, each charge SHALL count in one bar, one time.

#### Scenario: Around a clock change
- **WHEN** charges lie around a clock change
- **THEN** none is lost or counted two times

### Requirement: Time zone of the periods
The periods SHALL follow the time zone of the machine that shows the dashboard.

#### Scenario: A machine in another zone
- **WHEN** the machine is in a zone east or west of UTC
- **THEN** the periods start in that zone

### Requirement: Count of a bar
These panels SHALL read `xincrease` (`telemetry-query-apis`, "xincrease
function"): what a counter rose between its values, with nothing extrapolated.
So a period that is not complete holds what was counted in it.

#### Scenario: A period's count
- **WHEN** a period's counter rose
- **THEN** its bar gives that rise and extrapolates nothing

### Requirement: Bars past the raw retention
Past the raw retention, the bars SHALL read quarter-hour rows (`telemetry`,
"Quarter rows of expired counter samples"). Each zone offset is a whole number
of quarter hours, so each charge stays in its period.

#### Scenario: A rolled-up hour where two periods meet
- **WHEN** two periods meet inside a rolled-up hour
- **THEN** each charge stays in its own period
