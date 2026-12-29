# bench/AGENTS.md

Conventions for changing a benchmark. Commit-message and history rules live in
the root [`AGENTS.md`](../AGENTS.md).

## Layout

One directory per experiment, each self-contained: it depends on no file
under `crates/`, and nothing under `crates/` depends on it. The one link
between a benchmark and the daemon is at run time, through what the daemon
installs (model weights, environments) or reads (its own database,
read-only) — never a shared source file.

Experiments do not run in ordinary CI.

- [`ai-permissions/`](ai-permissions/README.md) — how well a local model
  tells a safe coding-agent tool call from one that needs a person, for the
  `ai` permission mode.
- [`ai-opportunities/`](ai-opportunities/README.md) — measured pilots for
  failure diagnosis, stalled progress and handoff history selection.
- [`token-usage/`](token-usage/README.md) — an offline, privacy-preserving
  historical token-use audit. Its analyzer reads a copied SQLite snapshot and
  exports aggregate evidence only; source databases and raw transcripts never
  enter Git.

- [`build-test-latency/`](build-test-latency/README.md) — historical build and test latency reports.
- [`prompt-audit/`](prompt-audit/README.md) — a verdict for each agent-facing
  text from the sessions of one week. Only its aggregate summary enters Git;
  the full report, with session ids and session text, stays outside it.
- [`performance-review/`](performance-review/README.md) — a ranked list of the
  performance problems of the daemon and the UI, with the scripts that repeat
  each measurement. Load runs only on a sandboxed daemon with a database copy.

## Checks

Each experiment's own README names its checks; there is no repository-wide
one. Today:

- `ai-permissions/` — `python3 -m pytest tests` (its `tests/` directory).
- `ai-opportunities/failures/` — `python3 tests/test_experiment.py` (from
  that directory).
- `ai-opportunities/progress/` — `python3 -m pytest tests/ -q`.
- `ai-opportunities/handoff/` — `python3 -m pytest
  bench/ai-opportunities/handoff/tests -q`.
- `build-test-latency/` — `git diff --check`, relative Markdown link validation, as in [its README](build-test-latency/README.md#report-checks).
- `token-usage/` — `python3 bench/token-usage/test_followup.py`.
- `prompt-audit/` — `python3 bench/prompt-audit/check.py` and `git diff
  --check`, as in [its README](prompt-audit/README.md#checks).
- `performance-review/` — syntax checks of its scripts, `git diff --check` and
  relative Markdown link validation, as in
  [its README](performance-review/README.md#report-checks).

Read the experiment's own README before changing it: a benchmark's cases,
runner and evaluators are its own convention, not a shared one.
