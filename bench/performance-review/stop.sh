#!/usr/bin/env bash
# End the sandbox of start.sh, and return only when its daemon has ended.
#
#   stop.sh HOME_DIR
#
# Every process of a sandbox holds HOME_DIR/sandbox.lock, so a free lock means
# that none is left.
set -euo pipefail
source "$(dirname "$0")/guard.sh"
home=$(sandbox_home "$1")
# A held lock means that sandbox.pid names a live sandbox and not a new process.
if ! flock -n "$home/sandbox.lock" true; then
  kill "$(cat "$home/sandbox.pid")"
  flock -w 30 "$home/sandbox.lock" true || { echo "the sandbox of $home did not end in 30 s" >&2; exit 1; }
fi
rm -f "$home/sandbox.pid" "$home/daemon.pid"
echo "no daemon uses $home"
