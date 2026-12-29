#!/usr/bin/env python3
"""List the processes that a test, a reproduction or an ended task left. Stops none.

  leftovers.py [--minutes 30]

It reads /proc alone. A process is a leftover when its working directory was
deleted, or when it is a tmux server or an `ariadned` on a home other than
~/.ariadne. Every process under a leftover is listed too, so each pid of a
group is in the output. Run it before the work and after it: only a process
in both lists was there before.
"""
import argparse
import os
import pathlib
import re
import time

parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
parser.add_argument("--minutes", type=float, default=30)
least = parser.parse_args().minutes
real = os.path.expanduser("~/.ariadne")
boot = time.time() - float(pathlib.Path("/proc/uptime").read_text().split()[0])
tick = os.sysconf("SC_CLK_TCK")
table, children = {}, {}
for entry in pathlib.Path("/proc").iterdir():
    if not entry.name.isdigit():
        continue
    try:
        line = (entry / "cmdline").read_bytes().replace(b"\0", b" ").decode("utf-8", "replace").strip()
        fields = (entry / "stat").read_text().rsplit(")", 1)[1].split()
        rss = int((entry / "statm").read_text().split()[1]) * os.sysconf("SC_PAGE_SIZE")
        place = os.readlink(entry / "cwd")
    except OSError:
        continue  # it ended, or it belongs to another user
    age = (time.time() - boot - int(fields[19]) / tick) / 60
    table[int(entry.name)] = (int(fields[1]), age, rss, place, line)
    children.setdefault(int(fields[1]), []).append(int(entry.name))


def left(pid):
    _, age, _, place, line = table[pid]
    if age < least:
        return False
    other = re.search(r"(?:-S|--home) (/\S+)", line)
    ours = re.match(r"\S*(tmux|ariadned)\b", line) and other and not other.group(1).startswith(real)
    return bool(ours) or place.endswith(" (deleted)")


def show(pid, depth, seen):
    parent, age, rss, place, line = table[pid]
    seen.add(pid)
    words = line.split()
    socket = re.search(r"-S (/\S+)/", line)
    kind = os.path.basename(words[0]) if words else "?"
    if kind == "ariadned" and " relay " in line:
        kind = "relay"
    print(f"{'  ' * depth}{pid} {kind}  parent={parent} age={age / 60:.1f} h rss={rss / 1e6:.0f} MB"
          + (f"  {socket.group(1) if socket else place}" if depth == 0 else ""))
    for child in sorted(children.get(pid, [])):
        show(child, depth + 1, seen)


seen = set()
for pid in sorted((p for p in table if left(p)), key=lambda p: -table[p][1]):
    parent = table[pid][0]
    if pid not in seen and not (parent in table and left(parent)):
        show(pid, 0, seen)
print(f"{len(seen)} processes, {sum(table[pid][2] for pid in seen) / 1e6:.0f} MB")
