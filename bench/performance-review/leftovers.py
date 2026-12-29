#!/usr/bin/env python3
"""List the processes that a test or a reproduction left behind. Stops none.

  leftovers.py [--minutes 30]

It reads /proc alone. It lists each tmux server, `ariadned` and its relays that
work on a home other than ~/.ariadne, with their age, their children, and
whether that home still exists. Run it before the work and after it: only a
process in both lists was there before.
"""
import argparse
import os
import pathlib
import re
import time

args = argparse.ArgumentParser()
args.add_argument("--minutes", type=float, default=30)
least = args.parse_args().minutes
real = os.path.realpath(os.path.expanduser("~/.ariadne"))
boot = time.time() - float(pathlib.Path("/proc/uptime").read_text().split()[0])
tick = os.sysconf("SC_CLK_TCK")
found, children = [], {}
for entry in pathlib.Path("/proc").iterdir():
    if not entry.name.isdigit():
        continue
    try:
        line = (entry / "cmdline").read_bytes().replace(b"\0", b" ").decode("utf-8", "replace").strip()
        fields = (entry / "stat").read_text().rsplit(")", 1)[1].split()
    except OSError:
        continue
    parent, began = int(fields[1]), boot + int(fields[19]) / tick
    children.setdefault(parent, []).append(int(entry.name))
    if re.match(r"\S*(tmux|ariadned)\b", line):
        found.append((began, int(entry.name), parent, line))


def descendants(pid):
    return sum(1 + descendants(child) for child in children.get(pid, []))


for began, pid, parent, line in sorted(found):
    home = re.search(r"(/tmp/[^/\s]+|/\S*?/\.ariadne)(?=[/\s]|$)", line)
    home = home.group(1) if home else "?"
    age = (time.time() - began) / 60
    if age < least or os.path.realpath(home) == real:
        continue
    kind = "tmux" if "tmux" in line.split()[0] else "relay" if " relay " in line else "ariadned"
    print(f"{pid:8} parent={parent:<8} {kind:8} age={age / 60:5.1f} h  under it={descendants(pid):<3} "
          f"home={'there' if os.path.exists(home) else 'gone '} {home}")
