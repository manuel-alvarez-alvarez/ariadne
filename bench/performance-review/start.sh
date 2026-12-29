#!/usr/bin/env bash
# Start sandbox.sh in the background, wait until the daemon answers, and print
# how long that took. It prints the pid to end the sandbox with.
#
#   start.sh HOME_DIR ARIADNED [SECONDS]      then: kill PID
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
home=$(realpath "$1")
began=$(date +%s%N)
INFO="$home/sandbox.json" setsid "$here/sandbox.sh" "$@" > "$home/daemon.log" 2>&1 &
pid=$!
until curl -s -o /dev/null --unix-socket "$home/ariadne.sock" http://localhost/v1/health; do
  kill -0 "$pid" 2>/dev/null || { cat "$home/daemon.log" >&2; exit 1; }
  sleep 0.02
done
echo "ready after $((($(date +%s%N) - began) / 1000000)) ms; end it with: kill $pid"
echo "$pid" > "$home/sandbox.pid"
