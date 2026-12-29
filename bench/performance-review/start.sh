#!/usr/bin/env bash
# Start sandbox.sh in the background, wait until the daemon answers, and print
# how long that took. End the daemon with stop.sh before the next start.
#
#   start.sh HOME_DIR ARIADNED [SECONDS]      then: stop.sh HOME_DIR
#
# It refuses a home that a sandbox still uses, so no test can reach the daemon
# of the test before it. HOME_DIR/daemon.pid is the pid of the daemon.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
source "$here/guard.sh"
home=$(sandbox_home "$1")
if ! flock -n "$home/sandbox.lock" true; then
  echo "a sandbox still uses $home; run stop.sh $home first" >&2
  exit 3
fi
rm -f "$home/ariadne.sock" "$home/sandbox.pid" "$home/daemon.pid"
began=$(date +%s%N)
INFO="$home/sandbox.json" setsid "$here/sandbox.sh" "$@" > "$home/daemon.log" 2>&1 &
pid=$!
echo "$pid" > "$home/sandbox.pid"
until curl -s -o /dev/null --unix-socket "$home/ariadne.sock" http://localhost/v1/health; do
  kill -0 "$pid" 2>/dev/null || { cat "$home/daemon.log" >&2; exit 1; }
  sleep 0.02
done
took=$((($(date +%s%N) - began) / 1000000))
# The first process of the sandbox is bwrap; the daemon is its one child.
first=$(sed -n 's/.*"child-pid": *\([0-9]*\).*/\1/p' "$home/sandbox.json")
daemon=$(pgrep -P "$first" -f '^/sandbox/ariadned')
echo "$daemon" > "$home/daemon.pid"
workers=$(tr '\0' '\n' < "/proc/$daemon/environ" | sed -n 's/^TOKIO_WORKER_THREADS=//p')
echo "ready after $took ms; daemon $daemon; async threads: ${workers:-default}"
