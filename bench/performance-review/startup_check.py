#!/usr/bin/env python3
"""Time PRAGMA foreign_key_check, cold and warm, on a copy of a database.

  startup_check.py HOME_DIR/ariadne.db

Cold means that the page cache of the file was dropped with posix_fadvise, so
only the named copy is affected. Then it times the check table by table.
"""
import os
import sqlite3
import sys
import time

path = sys.argv[1]
if os.path.realpath(path).startswith(os.path.expanduser("~/.ariadne/")):
    raise SystemExit("give a copy, not the database of the user")


def timed(sql, cold):
    if cold:
        fd = os.open(path, os.O_RDONLY)
        os.fsync(fd)
        os.posix_fadvise(fd, 0, 0, os.POSIX_FADV_DONTNEED)
        os.close(fd)
    db = sqlite3.connect(f"file:{path}?mode=ro", uri=True)
    db.execute("PRAGMA cache_size = -65536")
    began = time.perf_counter()
    rows = db.execute(sql).fetchall()
    took = 1000 * (time.perf_counter() - began)
    db.close()
    return took, len(rows)


print(f"size: {os.path.getsize(path) / 1e6:.0f} MB")
for cold in (True, True, True, False, False, False):
    took, bad = timed("PRAGMA foreign_key_check", cold)
    print(f"foreign_key_check {'cold' if cold else 'warm'}: {took:.0f} ms, {bad} violations")
db = sqlite3.connect(f"file:{path}?mode=ro", uri=True)
tables = [r[0] for r in db.execute("SELECT name FROM sqlite_master WHERE type = 'table'")]
costs = sorted(((*timed(f'PRAGMA foreign_key_check("{t}")', True), t) for t in tables), reverse=True)
for took, _, table in costs[:5]:
    print(f"  {table}: {took:.0f} ms cold")
