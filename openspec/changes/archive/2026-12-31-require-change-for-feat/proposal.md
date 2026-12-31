## Why

OpenSpec is the one source of what Ariadne does, but nothing stops a new feature
from landing with no change folder.

## What Changes

- A new `OpenSpec change` workflow refuses a `feat` pull request that adds,
  renames, copies or edits no file under `openspec/changes/`.
- In scope: pull requests with the `feat` type. Out of scope: direct pushes to
  `main`, the types `fix`, `perf` and `revert`, and the content of a change
  folder, which the validator checks.

## Capabilities

### New Capabilities

### Modified Capabilities

- `install-service-and-release`: adds the check of `feat` pull requests.

## Impact

`.github/workflows/openspec-change.yml`, `scripts/check-feat-change.sh` and its
tests, and the two `AGENTS.md` pages.
