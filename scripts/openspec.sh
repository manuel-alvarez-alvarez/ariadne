#!/usr/bin/env bash
# Run the OpenSpec CLI on this repository, at the one version it is pinned to.
# The pre-push hook, CI and every agent call the CLI only through this script:
#   scripts/openspec.sh validate --all --strict
# It needs Node 22.20 or later and no OpenSpec install: npx gets the package
# once, and then runs it from the npm cache.
set -euo pipefail

# The pinned version. The hook and CI take it from here. .github/AGENTS.md lists it.
OPENSPEC_VERSION="2.5.0"

cd "$(dirname "$0")/.."

# Each of the two switches turns off the telemetry and the version check.
export OPENSPEC_TELEMETRY=0
export DO_NOT_TRACK=1

exec npx --yes --prefer-offline "@fission-ai/openspec@$OPENSPEC_VERSION" "$@"
