# Dashboards

See what the work did, as a dashboard: panels of charts, tables and text
over the daemon's own metrics and logs, edited in place rather than read
only. Ariadne ships one, `default`, and keeps any others you save over it or
add.

## What the screen shows

Open **Dashboards** in the sidebar. The picker at the top names every dashboard
the daemon knows; pick one to open it below. What opens is a real Perses
dashboard — the same open-source tool, embedded — so every panel it draws
reads straight off the daemon: a chart's query runs against the daemon's own
Prometheus-compatible metrics API, and a log panel's against its
Loki-compatible one. Nothing here aggregates on its own; a panel is only ever
as fresh as the query behind it.

## The Default dashboard

The shipped **Default** dashboard has 15 panels in four open sections:

| Section | What it shows |
| --- | --- |
| **Now** | Active tasks, Needs you now, Live sessions, Tasks finished, Success rate and Cost |
| **Activity and spend** | Tasks ended by status, and Cost and Tokens by model, for each hour, six hours or day |
| **Health** | Agent launches by outcome, API requests by status, Scheduler pass, Daemon memory and Database size |
| **Logs** | One table of the app logs at the warning and error levels, from every service |

**Repository** and **Model** narrow each panel whose metric has that label:
the tasks that ended, the cost and the tokens. The other panels ignore these two
filters. **Per** sets the width of each bar.

With **All** hosts picked, the panels of work, spend and traffic give totals
for all hosts together. These are all of **Now**, all of **Activity and
spend**, Agent launches and API requests. Scheduler pass, Daemon memory and
Database size show each host's daemon separately, with the host name. The log
table shows the records of every host.

In **Activity and spend**, each bar covers one local calendar period: a day
from midnight, six hours from 00:00, 06:00, 12:00 or 18:00, or one hour. The
axis and the tooltip give the start of the period. The last bar is not
complete: it holds what the current period has so far. The first bar covers its
whole period, also where the selected range starts inside it.

On a day when the clock changes, a bar is one hour shorter or longer. The
periods follow the time zone of your computer, not the time zone selector of
the dashboard.

A bar shows what its counter rose in the period, with no estimate. It can miss
the first tokens or ended task of a new model, or after a daemon restart. In a
time zone with a half-hour or quarter-hour offset, usage from before this
version can show in the next bar. This applies only after its raw metric
retention ends. A host with an older daemon shows no bars when you select it
alone.

**Cost** is the total in USD that the usage added in the selected range. See
[Where the cost shows](configuration.md#where-the-cost-shows).

## Creating, copying, renaming and deleting

**New dashboard**, beside the picker, asks for a name and what it starts
from: **Empty**, a blank dashboard with nothing on it, or `Copy of
<picked dashboard>`, which takes the picked dashboard's own panels, layouts,
variables and time settings and files them under the new name — a starting
point rather than a blank one.

**Rename** and **Delete** are in the **⋮** menu of the header.

**Rename** files the picked dashboard's document under the new name and
then removes the old one, so a name already taken, or any other refusal,
leaves the old dashboard exactly as it was. **Delete** asks for confirmation
first, since there is no undo. Neither is offered for the built-in `default`
dashboard: reset it instead.

Whichever of the three you use, the picker opens on the dashboard it names —
the new one after a create or a rename, and a remaining one after a delete.

## Editing a panel

The dashboard opens read-only. Click **Edit**, in the dashboard's own
toolbar, to add a panel, resize or move one, change a query, or edit the
text of a Markdown panel, the same way you would in Perses itself. **Save**
writes the change and returns to the read-only view; **Cancel** discards it
and returns there too.

## Saving

Save from the dashboard's own toolbar. It writes the whole document back to
the daemon, so every panel, every variable and the layout itself are kept
together, not just the one thing you touched. A save made from another
window, or from the CLI, shows up here too: the screen notices and reopens
the dashboard on what was just saved, rather than leaving you looking at what
you had open before.

## Resetting

**Reset**, in the **⋮** menu of the header, throws away everything saved over a shipped
dashboard and puts it back on the one Ariadne ships. It is disabled once a
dashboard is already on that shipped document — there is nothing to go back
to — and it asks before it acts, since there is no undo. A dashboard that is
entirely your own has no shipped document behind it, so there is nothing to
reset it to.

A saved edit to **Default** is an override, so it keeps its own panels when
Ariadne ships a new Default. Click **Reset** to get the current one. Reset
replaces the whole saved dashboard with the current shipped
document. Copy any custom panels first if you want to keep them.

## From the CLI

`ariadne dashboard` lists and shows the daemon's dashboards from the
terminal, the way `ariadne skill` and `ariadne workflow` do for theirs: a
shipped one is reset rather than deleted, and one of your own is deleted
rather than reset. See [Using the CLI](cli.md) for the table flags and
`--format json` every command shares.
