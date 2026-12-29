#!/usr/bin/env python3
"""Sample the CPU of one process and of the host from /proc, once a second.

It only reads /proc, so it is safe against the daemon of the user. It ends by
itself after --seconds, or when its parent process ends.

  sample_cpu.py record --pid PID --seconds 3600 --out cpu.csv
  sample_cpu.py report cpu.csv
"""
import argparse
import csv
import os
import time

HZ = os.sysconf("SC_CLK_TCK")
# The hold rule of crates/ariadne-daemon/src/host_load.rs and timeouts.rs.
CHECK, SETTLE, HOLD = 5, 60, 90.0


def process_seconds(pid):
    with open(f"/proc/{pid}/stat") as f:
        fields = f.read().rpartition(")")[2].split()
    return (int(fields[11]) + int(fields[12])) / HZ


def host_ticks():
    with open("/proc/stat") as f:
        ticks = [int(v) for v in f.readline().split()[1:9]]
    return sum(ticks), ticks[3] + ticks[4]


def record(args):
    parent, end = os.getppid(), time.monotonic() + args.seconds
    with open(args.out, "w", newline="") as f:
        out = csv.writer(f)
        out.writerow(["epoch", "process_percent", "host_percent"])
        at, cpu, (total, idle) = time.monotonic(), process_seconds(args.pid), host_ticks()
        while time.monotonic() < end and os.getppid() == parent:
            time.sleep(1)
            try:
                now, cpu2, (total2, idle2) = time.monotonic(), process_seconds(args.pid), host_ticks()
            except FileNotFoundError:
                break
            host = 100 * (1 - (idle2 - idle) / max(1, total2 - total))
            out.writerow([f"{time.time():.1f}", f"{100 * (cpu2 - cpu) / (now - at):.1f}", f"{host:.1f}"])
            f.flush()
            at, cpu, total, idle = now, cpu2, total2, idle2


def holds(host, step, average=1):
    """Replay the hold rule. `average` is the number of checks averaged."""
    held, below, starts, lengths, began = False, None, 0, [], 0
    checks = [sum(host[i:i + step]) / step for i in range(0, len(host) - step + 1, step)]
    for i in range(len(checks)):
        window = checks[max(0, i - average + 1):i + 1]
        value, at = sum(window) / len(window), i * CHECK
        if value >= HOLD:
            if not held:
                held, starts, began = True, starts + 1, at
            below = None
        elif held:
            below = at if below is None else below
            if at - below >= SETTLE:
                held, below = False, None
                lengths.append(at - began)
    return starts, lengths


def report(args):
    with open(args.csv) as f:
        rows = list(csv.DictReader(f))
    if not rows:
        raise SystemExit("no samples")
    for column in ("process_percent", "host_percent"):
        values = sorted(float(row[column]) for row in rows)
        at = lambda q: values[min(len(values) - 1, int(q * len(values)))]
        print(f"{column}: n={len(values)} p50={at(.5)} p90={at(.9)} p99={at(.99)} max={values[-1]}"
              f" over60={sum(v >= 60 for v in values)} over90={sum(v >= 90 for v in values)}")
    burst = []
    for row in rows + [{"epoch": "0", "process_percent": "0"}]:
        if float(row["process_percent"]) >= args.burst:
            burst.append(row)
        elif burst:
            clock = time.strftime("%H:%M:%S", time.localtime(float(burst[0]["epoch"])))
            peak = max(float(r["process_percent"]) for r in burst)
            print(f"  burst at {clock}: {len(burst)} s, peak {peak}%")
            burst = []
    host = [float(row["host_percent"]) for row in rows]
    for average in (1, 6):
        starts, lengths = holds(host, CHECK, average)
        print(f"hold replay, average of {average * CHECK} s: starts={starts} held_s={lengths}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    commands = parser.add_subparsers(dest="command", required=True)
    one = commands.add_parser("record")
    one.add_argument("--pid", type=int, required=True)
    one.add_argument("--seconds", type=int, default=3600)
    one.add_argument("--out", required=True)
    two = commands.add_parser("report")
    two.add_argument("csv")
    two.add_argument("--burst", type=float, default=40)
    options = parser.parse_args()
    record(options) if options.command == "record" else report(options)
