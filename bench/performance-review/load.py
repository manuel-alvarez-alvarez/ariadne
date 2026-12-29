#!/usr/bin/env python3
"""Load the daemon of sandbox.sh over its socket and time a fast read beside it.

  load.py HOME_DIR [PATH]      PATH defaults to /v1/tasks
"""
import http.client
import os
import socket
import statistics
import sys
import threading
import time

home, slow = os.path.realpath(sys.argv[1]), sys.argv[2] if len(sys.argv) > 2 else "/v1/tasks"
if not os.path.exists(os.path.join(home, ".performance-review")):
    raise SystemExit(f"refusing {home}: make_home.py did not make it")


def get(path):
    connection = http.client.HTTPConnection("localhost")
    connection.sock = socket.socket(socket.AF_UNIX)
    connection.sock.connect(os.path.join(home, "ariadne.sock"))
    began = time.perf_counter()
    connection.request("GET", path, headers={"accept-encoding": "gzip"})
    answer = connection.getresponse()
    body = answer.read()
    assert answer.status == 200, (path, answer.status, body[:200])
    return 1000 * (time.perf_counter() - began)


def reader(path, end, out):
    while time.perf_counter() < end:
        out.append(get(path))


for readers in (0, 1, 2, 4, 6):
    end, times, threads = time.perf_counter() + 6, [], []
    for _ in range(readers):
        threads.append(threading.Thread(target=reader, args=(slow, end, times)))
        threads[-1].start()
    goals, health = [], []
    while time.perf_counter() < end:
        health.append(get("/v1/health"))
        goals.append(get("/v1/repositories"))
        time.sleep(0.02)
    for thread in threads:
        thread.join()
    show = lambda v: f"p50={statistics.median(v):6.1f} max={max(v):6.1f}" if v else "-"
    print(f"{readers} readers of {slow}: {show(times)} ms | /v1/health {show(health)} ms | /v1/repositories {show(goals)} ms")
