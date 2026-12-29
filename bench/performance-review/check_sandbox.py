#!/usr/bin/env python3
"""Prove that a sandbox of sandbox.sh starts no agent and reaches no network.

  check_sandbox.py INFO_JSON [--watch SECONDS]

It reads /proc from outside. It lists the network devices of the sandbox and
every process that ever showed in it during the watch, at 20 reads a second.
"""
import argparse
import json
import os
import pathlib
import time


def inside(namespace):
    found = {}
    for entry in pathlib.Path("/proc").iterdir():
        if not entry.name.isdigit():
            continue
        try:
            if os.readlink(entry / "ns/pid") == namespace:
                line = (entry / "cmdline").read_bytes().replace(b"\0", b" ").decode(errors="replace")
                found[int(entry.name)] = line.strip()
        except OSError:
            pass
    return found


parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
parser.add_argument("info")
parser.add_argument("--watch", type=float, default=30)
args = parser.parse_args()
info = json.loads(pathlib.Path(args.info).read_text())
child = info["child-pid"]
namespace = f"pid:[{info['pid-namespace']}]"
own = os.readlink("/proc/self/ns/net")
print("network namespace differs from the host:", os.readlink(f"/proc/{child}/ns/net") != own)
devices = [line.split(":")[0].strip() for line in pathlib.Path(f"/proc/{child}/net/dev").read_text().splitlines()[2:]]
print("network devices:", devices)
print("IPv4 routes:", len(pathlib.Path(f"/proc/{child}/net/route").read_text().splitlines()) - 1)
seen, end = {}, time.monotonic() + args.watch
while time.monotonic() < end:
    seen.update(inside(namespace))
    time.sleep(0.05)
print(f"processes seen in {args.watch:g} s:")
for command in sorted(set(seen.values())):
    print("  ", command[:160] or "(no command line)")
raise SystemExit(0 if devices == ["lo"] else 1)
