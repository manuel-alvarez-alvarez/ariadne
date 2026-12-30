---
id: 036
status: current
updated: 2026-12-30
areas: [store, daemon, api, cli, docs, ui]
commits: []
tests:
  - crates/ariadne-daemon/tests/it/dashboards.rs
  - crates/ariadne-daemon/tests/it/host_queries.rs
  - ui/dashboard/src/format-value.test.ts
  - ui/dashboard/src/shipped-dashboard.test.ts
  - ui/dashboard/src/theme.test.ts
  - ui/dashboard/src/page.test.tsx
  - ui/dashboard/src/plugins.test.ts
  - ui/dashboard/src/calendar-periods.test.ts
  - ui/dashboard/src/time-series-values.test.ts
  - ui/dashboard/src/range-totals.test.ts
  - ui/dashboard/src/bar-tooltip.test.tsx
---

# Dashboards

## Scope

Dashboard documents are editable Perses resources. In: the renderer's view
and edit mode, since it decides whether an edit reaches the daemon at all
(rule 10) and its look (rule 14). Out: the rest of the desktop renderer — its layout, wiring and
message protocol are spec 015's.

## Behavior

1. Ariadne ships `default` and stores overrides in `dashboards`.
2. A document is a Perses `Dashboard` with its matching metadata name and an object spec.
3. The REST catalog creates, lists, reads, replaces, deletes and resets dashboard documents.
4. Dashboard changes publish fat created, updated and deleted events.
5. The CLI exposes `dashboard ls`, `get`, `set`, `reset` and `rm`.
6. The shipped `default` document uses Perses layouts that refer to named
   panels, with installed Prometheus, Loki and panel plugins.
7. It has 15 panels in four sections, all open, in this order. Every panel
   is laid out once, and the document holds no other panel.

   | Section | Panels |
   | --- | --- |
   | Now | Active tasks, Needs you now, Live sessions, Tasks finished, Success rate, Cost |
   | Activity and spend | Tasks ended per `$bucket` by status, Cost per `$bucket` by model, Tokens per `$bucket` by model |
   | Health | Agent launches by outcome, API requests by status, Scheduler pass, Daemon memory, Database size |
   | Logs | Warnings and errors |
8. Its `repo` and `model` variables list the label values of the token, cost
   and task-ending metrics, and filter every panel whose metric carries that
   label. They are spliced in with `regexliteral` escaping, so a model id
   such as `claude-acp:opus[1m]` matches itself only. Its `bucket` variable
   (hour, 6 hours, day) is the width of each bar over time, set as both the
   window and the query's minimum step; rule 17 says where the bars of the
   Activity and spend panels start.
9. A total over the selected range is an `instant` query that reads
   `[$__range] @ end()`. It ends at the exact end of the range, so a long
   range never shows less than a shorter one that ends at the same time. The
   renderer moves the end of a range query back to a whole step, and that
   step grows with the range. A series with nothing in the range drops out.
10. The desktop renderer opens a dashboard in view mode: Perses's own Edit
    button, not a prop the renderer sets, is what switches it into edit
    mode, and Perses's own Save and Cancel both return it to view mode —
    Save after writing the document through the daemon's `PUT`, Cancel by
    discarding the edit. A legend shows a value where one helps the reader:
    the per-bucket panels of tasks, cost and tokens show the sum of each
    series. The Health charts keep a plain list legend, with no values.
11. The shipped dashboard has display name `Default`. The desktop app uses a
    dashboard document's `spec.display.name` wherever it presents the
    dashboard to the user, falling back to its metadata name when absent;
    routes and mutations continue to use the metadata name. Copying a
    dashboard replaces its display name with the copy's metadata name.
12. No query in the shipped `default` document gives `NaN` over an empty
    range: a division whose denominator can be zero guards it with
    `> 0`, and a quantile over a histogram guards its result with an `and`
    over its own `+Inf` bucket's `increase()`. A query a guard leaves with
    no series answers with the renderer's own empty state, the same way a
    panel already filters out a zero with `> 0` elsewhere in the document.
    The desktop renderer turns a `NaN` panel value into that same empty
    state in any dashboard, including one the user wrote: `formatValue`,
    the one function every panel kind formats its numbers through, is
    patched in `@perses-dev/components` to answer a `NaN` with "No data"
    before any unit formatter sees it.
13. The Logs section has one table. It selects the records of every app
    service at the levels `warn` and `error`, and no other level. A saved
    override keeps its existing table until reset restores the current
    shipped document.
14. The desktop renderer wears the app's look, in light and dark mode. Its
    theme module, `ui/dashboard/src/theme-tokens.ts`, holds the app's tokens as sRGB:
    background, card, popover, foreground, muted, muted foreground, border,
    input, primary, primary foreground, destructive and the radius. The dark
    border and input keep the app's alpha, and each token's `oklch()` source
    is kept beside it so a drift too small to move the sRGB value still fails. `page.tsx`, through `theme.ts`, extends Perses's own
    `getTheme` and `generateChartsTheme` with them, so panels, menus, dialogs,
    the time picker and buttons use the app's surfaces, text, borders, primary
    colour and radius, and the charts' axes, grid lines, tooltips and legends
    use the same tokens. The font is Geist, from the package's own bundle. The
    chart series colours stay the default Perses palette. A `theme` message
    from the host switches the mode and, with it, the tokens.
15. The Cost panel shows the total cost in the selected range, and `Cost per
    $bucket by model` shows the cost with time, stacked by model. Both read
    `ariadne_cost_total` (035) in USD, under the `repo` and `model`
    variables. Both give the charges themselves, also of a cost that a model
    recorded one time only (033 rule 3g, 034 rule 11).
16. On all hosts (037), the Now panels, the Activity and spend panels, Agent
    launches by outcome and API requests by status give global totals. Their
    series names hold no host. Scheduler pass, Daemon memory and Database size
    give series for each host, and their series names hold `{{host}}`.
    Warnings and errors reads the logs of every host.
17. The three panels per `$bucket` by status and by model draw one bar for
    each local calendar period: a day from local midnight, six hours from
    00:00, 06:00, 12:00 or 18:00, or one local hour. Their queries carry
    `calendarPeriods`, and the renderer asks the daemon one window
    `(start, end]` for each period, evaluated at its end. A width shorter than
    a quarter hour gets the plain range query, with no calendar bars.
    a. The bars run from the period that holds the start of the range to the
       period that holds its end. Each bar counts its whole period, also
       where the range starts or ends inside it.
    b. The period that is not complete has a bar too, the last one. It counts
       from the start of the period to now.
    c. The time of a bar, on the axis and in its tooltip, is the start of its
       period. The tooltip of a stacked bar gives that date and time.
    d. When the clock changes, a day or six hours is one bar of its real
       length, and an hour that the clock shows two times is two bars. Each
       charge counts in one bar, one time.
    e. The periods follow the time zone of the machine that shows the
       dashboard. These panels read `xincrease` (034 rule 11a): what a counter
       rose between its values, with nothing extrapolated. So a period that is
       not complete holds what was counted in it. Past the raw retention, it
       reads quarter-hour rows (033 rule 4b). Each zone offset is a whole
       number of quarter hours, so each charge stays in its period.

## Acceptance criteria

1. `dashboards.rs` proves CRUD, validation, reset safety and the fat events.
2. `ui/dashboard/src/shipped-dashboard.test.ts` passes the shipped document
   through the installed Perses layout converter, lays out every panel
   once, names only declared or built-in variables, and proves the legend
   values of rule 10. `::has its four sections open, each with its own panels
   in order` proves rule 7, and `::filters each panel by the repo and model
   variables its metric has a label for` and `::lists the %s values of the
   token, cost and task metrics` prove rule 8.
3. The renderer opens `ViewDashboard` out of edit mode, on first load and
   again after a remount
   (`ui/dashboard/src/page.test.tsx::opens the dashboard in view mode, not
   Perses's own editing mode`, `::remounts ViewDashboard with the fresh
   document on a reload message`).
4. `ui/src/routes/dashboards.test.tsx::lists display names in the picker, falls
   back to metadata names, and keeps the id in the iframe` and `::uses the
   selected dashboard's display name in Reset and Delete confirmations`,
   `ui/src/features/dashboard/new-dashboard-dialog.test.tsx::offers Empty and
   Copy of the current dashboard's display name when one is given`, and
   `::replaces the copied dashboard's display name with its new name`,
   `ui/src/features/dashboard/rename-dashboard-dialog.test.tsx::titles the
   dialog with the dashboard's display name`, and
   `ui/dashboard/src/shipped-dashboard.test.ts::uses Default as its display
   name while retaining default as its metadata name` prove the shipped name,
   desktop labels, and fallback of rule 11.
5. `dashboards.rs::no_panel_query_in_the_shipped_dashboard_gives_nan_over_an_empty_range`
   sweeps every Prometheus query of the shipped document over a range with
   every counter held flat rather than absent, and proves none answers
   `NaN`. `ui/dashboard/src/format-value.test.ts` proves the patched
   `formatValue` of rule 12 answers a `NaN` with "No data".
6. `dashboards.rs::the_log_table_of_the_shipped_dashboard_reads_warnings_and_errors_alone`
   proves rule 13's shipped query. `dashboards.rs::resetting_a_built_in_dashboard_restores_its_shipped_document`
   proves reset restores the shipped document.
7. `ui/dashboard/src/theme.test.ts::match the app's light tokens in
   ui/src/index.css`, `::match the app's dark tokens in ui/src/index.css`
   and `::match the app's radius` read `ui/src/index.css` and fail when a
   token there differs from the module (rule 14's tokens), by its
   `oklch()` source text as well as its converted sRGB value;
   `::keep the dark border and input alpha` proves the alpha.
8. `theme.test.ts::uses the light surfaces, text, borders, primary and radius`,
   `::uses the dark surfaces, text, borders, primary and radius` and `::styles
   panels, menus, dialogs and buttons from the tokens` prove the MUI theme;
   `::extends Perses's theme: its alert override and small fields survive`
   proves it extends and does not replace.
9. `theme.test.ts::comes from the package's own bundle, imported at the entry`
   and `::sets the Geist font on the root and on the variants that carry a
   family` prove the font.
10. `theme.test.ts::draws light axes, grid lines, tooltips and legends from the
    tokens` and `::draws dark axes, grid lines, tooltips and legends from the
    tokens` prove the charts; `::keeps the default Perses series palette`
    proves the series colours.
11. `page.test.tsx::switches to the matching theme tokens on a theme message`
    proves the mode switch of rule 14.
12. `shipped-dashboard.test.ts::%s shows the cost in USD, under both variables`
    proves the two panels of rule 15, and
    `dashboards.rs::the_cost_panel_totals_the_cost_the_variables_select`
    proves the total of the Cost panel, and
    `dashboards.rs::the_cost_panels_of_the_shipped_dashboard_read_the_cost_counter`
    proves that their queries read the exported counter and give a single
    spend as it is, just after its export and at the last instant of the
    window. `dashboards.rs::the_cost_panels_keep_the_charges_of_a_rolled_up_hour_across_a_restart`
    proves that both keep the charges of an hour past the raw retention, and
    `::the_cost_panels_give_each_hour_its_own_charge_from_raw_samples_and_rollups`
    that consecutive hours each keep their own.
13. `host_queries.rs::the_shipped_dashboard_totals_work_and_keeps_daemon_resources_per_host`
    proves rule 16 on two hosts and on one host.
14. `calendar-periods.test.ts` proves rule 17 through the Prometheus query
    plugin: `::are one for each local day, the last with today so far, in %s`,
    `::start at 00:00, 06:00, 12:00 and 18:00 for six hours, in %s` and
    `::start at each local hour for one hour, in %s`, in zones east and west
    of UTC and with offsets that are not full hours. `::show today when the
    first charge is today, on a range of seven days` proves 17b and the axis
    that holds that bar, `::are whole periods on a range that ended before
    now` 17a, and `::lose and repeat no charge in %s around %s` with `::give
    the hour the clock shows two times a bar each time` 17d. `::are the plain
    query's own for bars shorter than a quarter hour` proves that such a width
    gets no calendar bars, and `::are the plain query's own without the
    calendar mark` keeps every other query as it was.
15. `time-series-values.test.ts::keeps the time of each calendar bar around a
    day of %i hours` and `bar-tooltip.test.tsx::gives the date and time of the
    bar, its series and its value, in %s` prove 17c, on the series that
    `calendar-periods.test.ts::mark their series, so that the chart keeps the
    time of each one` marks. `::puts a sample of each other series on the
    grid, as Perses does` and `::leaves the tooltip of a bar chart that asks
    for no calendar periods to Perses` keep every other chart as it was.
16. `shipped-dashboard.test.ts::draws a bar for each calendar period in the
    three charts over time alone` and `plugins.test.ts::runs a Prometheus
    query marked for calendar periods over local days` prove that rule 17
    reaches those panels alone.
17. `dashboards.rs::the_bars_give_what_their_counter_rose_and_extrapolate_nothing`
    proves 17e's count of a period, and
    `::the_bars_keep_each_charge_in_its_period_past_the_raw_retention` that of
    a rolled-up hour, also where two periods meet inside it.
18. `range-totals.test.ts::counts up to now on a short and on a long range, in
    %s` proves the end of the totals of rule 9 through the installed
    Prometheus query plugin.

## Known gap

- The time zone selector of the dashboard's toolbar changes the labels of the
  bars, not their periods.
- Usage whose raw samples expired before the store kept quarter rows counts
  at the end of its UTC hour. So does usage with a sample that arrived after
  its hour expired. In a zone whose offset is not a full hour, a bar there can
  hold usage of the period before.
- A bar of tokens or ended tasks can miss a count: the first of a new series,
  and the first after a daemon restart that is not lower than the value
  before. Only a cost starts from a written zero (033 rule 3g).
- A host whose daemon does not know `xincrease` refuses the queries of these
  three panels when it is named alone. With `all`, this daemon evaluates
  them, and that host's expired usage counts at the end of its UTC hour (037,
  rule 18).

## Sources

- Objective: Keep editable Perses dashboards in the database with a shipped default.
