#!/usr/bin/env bash
# Run as: scripts/openspec.sh ARGS..., for example `validate --all --strict`.
# Runs the OpenSpec CLI at the one version this repository pins, through npx,
# so a host needs Node and no global install. The hook, CI and every agent call
# the CLI through this script, which turns its telemetry off on each call.
set -euo pipefail

# The one place that holds the pinned version.
OPENSPEC_VERSION="2.5.0"

export OPENSPEC_TELEMETRY=0
exec npx --yes "@fission-ai/openspec@$OPENSPEC_VERSION" "$@"
