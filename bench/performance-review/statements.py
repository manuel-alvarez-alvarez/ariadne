#!/usr/bin/env python3
"""Add up the statements in the log of a sandbox.

  RUST_LOG=info,sqlx::query=debug ./start.sh HOME_DIR ARIADNED 60
  curl -s -o /dev/null --unix-socket HOME_DIR/ariadne.sock http://localhost/v1/tasks
  ./stop.sh HOME_DIR
  statements.py HOME_DIR/daemon.log

It prints the count, the total time and the slowest run of each statement.
"""
import collections
import re
import sys

rows = collections.defaultdict(list)
plain = re.compile(r"\x1b\[[0-9;]*m")
for line in open(sys.argv[1], errors="replace"):
    line = plain.sub("", line)
    summary = re.search(r'summary="(.*?)" db\.statement', line)
    seconds = re.search(r"elapsed_secs=([0-9.e-]+)", line)
    if summary and seconds:
        rows[" ".join(summary.group(1).split())[:100]].append(1000 * float(seconds.group(1)))
for summary, times in sorted(rows.items(), key=lambda row: -sum(row[1]))[:20]:
    print(f"{len(times):6} x total={sum(times):9.1f} ms mean={sum(times) / len(times):7.2f} max={max(times):8.2f}  {summary}")
