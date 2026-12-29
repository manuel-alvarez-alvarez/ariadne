#!/usr/bin/env python3
"""Measure how long file work in a handler blocks an async thread.

  WORKERS=1 ./start.sh HOME_DIR ARIADNED 90
  file_work.py update HOME_DIR             update a skill with many files
  stop.sh HOME_DIR
  file_work.py plant  HOME_DIR [FILES]     leave a cut worktree for the next start

`update` sends PUT /v1/skills/{name} and reads /v1/health beside it, at a fixed
rate. With one async thread, the slowest health read is the longest block. The
bundle stays under the 2 MB body limit of the daemon. `plant` makes a
directory that Git does not know, as an interrupted explanation can leave; the
next start of the daemon deletes it before it answers.
"""
import http.client
import json
import os
import pathlib
import socket
import statistics
import sys
import threading
import time

mode, home = sys.argv[1], os.path.realpath(sys.argv[2])
if not os.path.exists(os.path.join(home, ".performance-review")):
    raise SystemExit(f"refusing {home}: make_home.py did not make it")


def call(method, path, body=None):
    connection = http.client.HTTPConnection("localhost")
    connection.sock = socket.socket(socket.AF_UNIX)
    connection.sock.connect(os.path.join(home, "ariadne.sock"))
    began = time.perf_counter()
    connection.request(method, path, body, {"content-type": "application/json"})
    answer = connection.getresponse()
    text = answer.read()
    if answer.status != 200:
        raise SystemExit(f"{method} {path}: {answer.status} {text[:200]}")
    return 1000 * (time.perf_counter() - began), text


def probe(stop, out):
    while not stop.is_set():
        out.append(call("GET", "/v1/health")[0])
        time.sleep(0.002)


def update():
    name = json.loads(call("GET", "/v1/skills")[1])[0]["name"]
    for files in (0, 10, 100, 1000, 10000):
        bundle = [{"path": f"d{n // 100}/f{n}", "bytes": [120], "executable": False} for n in range(files)]
        body = json.dumps({"files": bundle}, separators=(",", ":"))
        times, waits, stop = [], [], threading.Event()
        thread = threading.Thread(target=probe, args=(stop, waits))
        thread.start()
        for _ in range(5):
            times.append(call("PUT", f"/v1/skills/{name}", body)[0])
        stop.set()
        thread.join()
        print(f"{files:6} files, {len(body) / 1e3:7.1f} kB: update p50={statistics.median(times):7.1f} max={max(times):7.1f} ms"
              f" | /v1/health beside it p50={statistics.median(waits):5.1f} max={max(waits):7.1f} ms")
    call("PUT", f"/v1/skills/{name}", '{"files":[]}')


def plant():
    files = int(sys.argv[3]) if len(sys.argv) > 3 else 20000
    root = pathlib.Path(home, "worktrees", "explain-perf-review")
    for n in range(files):
        if n % 100 == 0:
            (root / f"d{n // 100}").mkdir(parents=True)
        (root / f"d{n // 100}" / f"f{n}").write_bytes(b"x" * 4096)
    print(f"planted {files} files of 4 kB")


{"update": update, "plant": plant}[mode]()
