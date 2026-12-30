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
   window and the query's minimum step.
9. A total over the selected range reads `[$__range] @ end()`, so every step
   of the range query shows the whole range and a series with nothing in
   it drops out instead of showing a count from before the range.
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

## Sources

- Objective: Keep editable Perses dashboards in the database with a shipped default.
