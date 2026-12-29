#!/usr/bin/env python3
"""Report what a daemon measured about itself. Reads telemetry.db read-only.

  telemetry_report.py [~/.ariadne/telemetry.db]

It prints aggregates alone: no title, no path, no id. Counters start again at
zero when the daemon does, so each fall of a counter starts a new run.
"""
import collections
import json
import os
import sqlite3
import sys
from datetime import datetime

path = os.path.expanduser(sys.argv[1] if len(sys.argv) > 1 else "~/.ariadne/telemetry.db")
db = sqlite3.connect(f"file:{path}?mode=ro", uri=True)
db.execute("PRAGMA query_only = ON")


def series(name):
    for one, labels in db.execute("SELECT id, labels FROM metric_series WHERE name = ?", (name,)):
        rows = db.execute("SELECT ts, value FROM metric_samples WHERE series_id = ? ORDER BY ts", (one,)).fetchall()
        yield json.loads(labels), rows


def grown(rows):
    """The increase of a counter over its samples, restarts included."""
    total, last = 0.0, 0.0
    for _, value in rows:
        total += value - last if value >= last else value
        last = value
    return total


def seconds(text):
    return datetime.fromisoformat(text.replace("Z", "+00:00")).timestamp()


print("== requests: count, total seconds, average, share over 1 s, most in one minute")
table = collections.defaultdict(lambda: [0.0, 0.0, 0.0, 0.0])
key = lambda labels: f"{labels['http.request.method']} {labels['http.route']} {labels['http.response.status_code']}"
for labels, rows in series("http.server.request.duration_count"):
    table[key(labels)][0] += grown(rows)
    peak = max((b - a for (_, a), (_, b) in zip(rows, rows[1:])), default=0)
    table[key(labels)][3] = max(table[key(labels)][3], peak)
for labels, rows in series("http.server.request.duration_sum"):
    table[key(labels)][1] += grown(rows)
for labels, rows in series("http.server.request.duration_bucket"):
    if float(labels.get("le", "inf").replace("+Inf", "inf")) == 1.0:
        table[key(labels)][2] += grown(rows)
for route, (count, total, under, peak) in sorted(table.items(), key=lambda row: -row[1][1])[:24]:
    if count:
        print(f"{count:7.0f} {total:8.1f} s {1000 * total / count:7.0f} ms {100 * (1 - under / count):5.0f}% {peak:5.0f}  {route}")

print("== scheduler pass: average by hour of the day it ended in")
hours = collections.defaultdict(dict)
for part in ("sum", "count"):
    for _, rows in series(f"ariadne.scheduler.tick.duration_{part}"):
        for (_, a), (ts, b) in zip(rows, rows[1:]):
            if b >= a:
                hours[ts[:13]][part] = hours[ts[:13]].get(part, 0) + b - a
print("  ".join(f"{h[5:]}h={1000 * v['sum'] / v['count']:.1f}" for h, v in sorted(hours.items()) if v.get("count")), "ms")

print("== daemon CPU by minute")
for _, rows in series("process.cpu.time"):
    use = sorted(((100 * (b - a) / (seconds(t) - seconds(s)), t) for (s, a), (t, b) in zip(rows, rows[1:])
                  if b >= a and 0 < seconds(t) - seconds(s) < 120), reverse=True)
    if use:
        print(f"minutes={len(use)} median={use[len(use) // 2][0]:.1f}% highest:",
              ", ".join(f"{p:.0f}% at {t[5:16]}" for p, t in use[:8]))

print("== statements over 1 s")
slow = collections.defaultdict(list)
for (attributes,) in db.execute("SELECT attributes FROM log_records WHERE target = 'sqlx::query'"):
    row = json.loads(attributes)
    slow[" ".join((row.get("db.statement") or row["summary"]).split())[:110]].append((row["elapsed_secs"], row["rows_returned"]))
for statement, times in slow.items():
    print(f"{len(times)} x up to {max(times)[0]:.1f} s, {max(t[1] for t in times)} rows: {statement}")

print("== host holds: start, metric, value at the start, duration")
open_holds, episodes = {}, []
for ts, body, attributes in db.execute(
        "SELECT ts, body, attributes FROM log_records WHERE body LIKE 'the host hold %' ORDER BY ts"):
    row = json.loads(attributes)
    if body.endswith("started"):
        # A second start with no end between them: the daemon stopped in the hold.
        open_holds[row["metric"]] = episode = [ts, row["metric"], row["value"], None]
        episodes.append(episode)
    elif row["metric"] in open_holds:
        episode = open_holds.pop(row["metric"])
        episode[3] = seconds(ts) - seconds(episode[0])
for ts, metric, value, took in episodes:
    print(f"{ts[:19]}  {metric}  {value:.1f}  {'no end in the log' if took is None else f'{took:.0f} s'}")
ended = [took for *_, took in episodes if took is not None]
print(f"holds={len(episodes)} total={sum(ended):.0f} s longest={max(ended, default=0):.0f} s")
print("== size")
samples, first, last = db.execute("SELECT COUNT(*), MIN(ts), MAX(ts) FROM metric_samples").fetchone()
if samples == 0 or first == last:
    raise SystemExit("too few samples to report the growth")
days = (seconds(last) - seconds(first)) / 86400
size = os.path.getsize(path)
print(f"{size / 1e6:.0f} MB, {samples} samples over {days:.2f} days: {samples / days / 1e6:.2f} M samples and {size / days / 1e6:.0f} MB a day")
print("samples in the newest hour:", db.execute("SELECT COUNT(*) FROM metric_samples WHERE ts > strftime('%Y-%m-%dT%H:%M:%S', ?, '-1 hour')", (last,)).fetchone()[0])
print("series:", db.execute("SELECT COUNT(*) FROM metric_series").fetchone()[0])
