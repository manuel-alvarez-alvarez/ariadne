#!/usr/bin/env bash
# Run one ariadned on a temporary home, inside a sandbox it cannot leave.
#
#   sandbox.sh HOME_DIR ARIADNED [SECONDS]
#
# The sandbox has its own network with loopback alone, its own process table,
# and no view of the real home, of an agent CLI or of `gh`. Every process in it
# ends with this script, and at the latest after SECONDS (default 1800).
# LOG_GIT=1 writes each git call to HOME_DIR/git-calls.log. GH_DELAY=2 makes the
# stand-in for `gh` take 2 s before it fails. WORKERS=1 gives the daemon one
# async thread, so each block of that thread delays every request.
set -euo pipefail
home=$(realpath "$1") binary=$(realpath "$2") seconds=${3:-1800}
case "$home" in "$HOME/.ariadne"*) echo "refusing the real home" >&2; exit 2 ;; esac
# Every process below inherits this lock, so it stays held until the last ends.
exec 9>"$home/sandbox.lock"
flock -n 9 || { echo "a sandbox still uses $home" >&2; exit 3; }
work=$(mktemp -d /tmp/perf-sandbox.XXXXXX)
child=
trap '[ -z "$child" ] || kill "$child" 2>/dev/null || true; wait; rm -rf "$work"' EXIT
trap 'exit 143' TERM INT HUP
mkdir -p "$work/bin"
for tool in git sh cat sleep; do ln -s "$(command -v "$tool")" "$work/bin/$tool"; done
# What the daemon runs in place of `gh`. It answers nothing, after GH_DELAY.
printf '#!/bin/sh\nsleep "%s"\necho "$@" >> /home/user/gh-calls.log\necho "no network here" >&2\nexit 1\n' \
  "${GH_DELAY:-0}" > "$work/bin/gh"
chmod +x "$work/bin/gh"
if [ -n "${LOG_GIT:-}" ]; then
  rm "$work/bin/git"
  printf '#!/bin/sh\necho "$@" >> /home/user/git-calls.log\nexec /usr/bin/git "$@"\n' > "$work/bin/git"
  chmod +x "$work/bin/git"
fi
exec 3>"${INFO:-/dev/null}"
timeout "$seconds" bwrap \
  --unshare-net --unshare-pid --unshare-ipc --die-with-parent --new-session \
  --ro-bind /usr /usr --symlink usr/lib /lib --symlink usr/lib /lib64 \
  --symlink usr/bin /bin --ro-bind /etc/passwd /etc/passwd --ro-bind /etc/localtime /etc/localtime \
  --ro-bind /etc/ssl /etc/ssl --ro-bind /etc/ca-certificates /etc/ca-certificates \
  --proc /proc --dev /dev --tmpfs /tmp \
  --bind "$home" /home/user --ro-bind "$work/bin" /sandbox/bin --ro-bind "$binary" /sandbox/ariadned \
  --clearenv --setenv HOME /home/user --setenv ARIADNE_HOME /home/user --setenv PATH /sandbox/bin \
  ${RUST_LOG:+--setenv RUST_LOG "$RUST_LOG"} \
  ${WORKERS:+--setenv TOKIO_WORKER_THREADS "$WORKERS"} \
  --info-fd 3 --chdir /home/user \
  /sandbox/ariadned &
child=$!
wait "$child"
