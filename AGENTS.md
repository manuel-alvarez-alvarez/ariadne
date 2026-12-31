# AGENTS.md

Ariadne is a docker-style orchestrator for AI coding agents: a daemon
(`ariadned`) that breaks goals into tasks and runs orchestrator, author and
reviewer agents on them until each one is finished, a CLI (`ariadne`) that
drives it, and a desktop app. What it is is [`README.md`](README.md), and how
it is used is the manual under [`docs/`](docs/README.md).

The conventions for changing it are split by area. This file holds what applies
everywhere; each area keeps its own, and names the checks to run there.

## Where the conventions are

Read the file for the area before changing anything under it. Only some agent
CLIs load a nested `AGENTS.md` by themselves, so a file that is not named here
is a file an agent may never see.

- [`.github/AGENTS.md`](.github/AGENTS.md) — the CI, release-please and
  release-assets workflows, and the rule that every CI check matches a
  command named in `crates/AGENTS.md` or `ui/AGENTS.md`.
- [`assets/AGENTS.md`](assets/AGENTS.md) — the branding and the two demo GIFs,
  and how each is regenerated.
- [`bench/AGENTS.md`](bench/AGENTS.md) — local experiments that select
  production defaults, each self-contained and outside CI.
- [`crates/AGENTS.md`](crates/AGENTS.md) — the Rust workspace: what each crate
  holds, and the cargo commands that test and lint it.
- [`docs/AGENTS.md`](docs/AGENTS.md) — the user-facing manual: installing,
  configuring and running Ariadne, and how a goal becomes a landed change.
  [`README.md`](README.md) is the front page over it: the pitch, the demos, a
  quick start, the top-level tree and the links.
- [`scripts/AGENTS.md`](scripts/AGENTS.md) — the installer and uninstaller,
  their shared step output, and the tests that drive them.
- [`specs/AGENTS.md`](specs/AGENTS.md) — what each subsystem does, as it
  stands, with every acceptance criterion tied to the test that proves it.
  Read the spec of the area you are changing, and change it in the same
  commit as the code.
- [`ui/AGENTS.md`](ui/AGENTS.md) — Ariadne Desktop under `ui/`: its layout, how
  it calls the daemon, query keys, the event stream, routes, keyboard chords,
  the shadcn setup, and the npm commands that check it.

Before changing anything, read the surrounding code and match its style,
naming and tooling.

## Writing OpenSpec text

Every person and every agent who writes under `openspec/` can use the full
vocabulary and syntax of [OpenSpec](https://github.com/Fission-AI/OpenSpec), as
its docs define them: every requirement keyword (`SHALL`, `MUST`, `SHOULD`,
`MAY` and their negative forms), every scenario step (`GIVEN`, `WHEN`, `THEN`,
`AND`), every delta section, and any plain English that states the behavior
well. Simplified Technical English does not apply to this text. This holds also
where the instructions of an agent ask for it in all text. Do not reject or
rewrite an OpenSpec text only because it breaks a rule of Simplified Technical
English.

## Processes you leave behind

Every agent and every check shares one machine, and a process you start in the
background outlives your shell — a session can end, time out or be killed at
any line, so a `kill` at the end of the script may never run — so a leftover
busy loop costs every later task on the machine, not only your own.

- To prove a flaky test holds under load, make each busy loop end with the
  shell that started it: `(while kill -0 $$ 2>/dev/null; do :; done) &`,
  never `(while :; do :; done) &`. `$$` is the starting shell even inside
  the subshell, so the loop stops within a moment when that shell dies,
  even by `kill -9`. Kill the loops yourself when the proof is done, too.
- To wait for a process, wait on its pid (`while kill -0 $pid; do sleep 5;
  done`), not on `pgrep -f '<pattern>'`. The pattern is in the waiting
  shell's own command line, so `pgrep -f` finds the waiter itself and the
  wait never ends.

## Checks

The git hooks run the checks. Before your first commit, run `git config
core.hooksPath`. If it does not print `.githooks`, run
`scripts/install-githooks.sh`. The setting is the repository's, so one
install reaches every worktree.

Run a hook by hand with `.githooks/pre-push`. It checks the areas the branch
changed since `origin/main`, uncommitted and untracked files included, the
same checks its push runs. `--all` checks every area; use it only when you
mean to. Never pass `--no-verify` or `-n` to `git commit` or `git push`. A
hook that refuses a commit or a push names the fix; make it, and commit
again.

Main pushes run the complete host-platform check set against the outgoing commit.
Other branch pushes retain scoped checks and omit the slow test suites.
Run `.githooks/pre-push --full` to run full checks manually.

The `post-checkout` hook writes the OpenSpec skills of Claude, Codex and
Antigravity into each new worktree. Git ignores them. To generate them by hand,
run `scripts/openspec-tools.sh`.
`git worktree add` runs the hook of its source checkout. It generates the files
only when that checkout is not bare and holds the hook. In each other case, run
the script by hand in the new worktree.

The pre-push areas (Rust, UI, dashboard, Tauri, OpenSpec) run at once. The hook prints
each area's output whole, in that order, when the area ends, fails when any
area fails, and stops every area still running when it fails or is stopped.

What each hook runs for an area is in that area's own file:
[`crates/AGENTS.md`](crates/AGENTS.md) for Rust,
[`ui/AGENTS.md`](ui/AGENTS.md) for the UI and the Tauri shell, and
[`scripts/AGENTS.md`](scripts/AGENTS.md) for OpenSpec.

## Testing a change

On a task branch, test what the change touched, and only that. The push hook
runs the scoped checks; main pushes and CI run every suite.

| What changed | What to run |
| --- | --- |
| Code in one crate | `cargo nextest run -p <crate>`, or for the daemon the affected `it` module with `-E 'test(/^<module>::/)'`; then `cargo clippy -p <crate> --all-targets -- -D warnings` and `cargo fmt` |
| A `pub` item of `ariadne-core`, `ariadne-api`, `ariadne-store`, `ariadne-client` or `ariadne-console` | The row above, and the tests of each crate that uses the item, with `-p` |
| `Cargo.toml`, `Cargo.lock`, `.cargo/`, `.config/nextest.toml` or `crates/ariadne-daemon/tests/it/common/` | `cargo nextest run --workspace`: the only changes that need the whole suite on a task branch |
| Files under `ui/` or `ui/dashboard/` | `npx vitest run <paths>`, `npx biome check <paths>` and `npm run typecheck`, from that package ([`ui/AGENTS.md`](ui/AGENTS.md)) |
| `.githooks/` or `scripts/` | The matching `scripts/tests/` cases and `shellcheck` ([`scripts/AGENTS.md`](scripts/AGENTS.md)) |
| Files under `openspec/` | `scripts/openspec.sh validate --all --strict` |
| Only docs or specs | No test run; every test a spec cites exists ([`specs/AGENTS.md`](specs/AGENTS.md)) |

A test the change did not touch that fails: run it alone once. If it passes,
name it in the report with the revision and both outcomes, as
[Intermittent tests](#intermittent-tests) asks, and carry on. Never rerun a
suite to make it pass.

## Intermittent tests

Add a flaky marker only after the same test fails and succeeds on one
unchanged revision. Record the revision, both commands, and their outcomes in
the task report. Investigate the cause first and fix it when possible. Use a
marker only while the cause remains unresolved. A marked test gets at most
three attempts. Its final failure still fails the suite and names the test in
CI. Do not skip a test or use a suite-wide retry setting.

## Commit messages

This is the one place the commit types are written down: `README.md` and
[`.github/RELEASING.md`](.github/RELEASING.md) point here rather than repeat
the list.

Write every commit subject as a [Conventional
Commit](https://www.conventionalcommits.org): `type(scope): subject`, with a
lowercase type and an imperative subject ("add", not "added"/"adds").

Allowed types, and what each one does to a release:

| Type | Effect on the version | Release notes |
| --- | --- | --- |
| `feat` | minor bump (1.0.0 → 1.1.0) | ✨ Features |
| `fix` | patch bump (1.0.0 → 1.0.1) | 🐛 Bug fixes |
| `perf` | patch bump (1.0.0 → 1.0.1) | ⚡ Performance |
| `revert` | patch bump (1.0.0 → 1.0.1) | ⏪ Reverts |
| `docs`, `refactor`, `test`, `chore`, `style`, `build`, `ci` | ride along in a release triggered by another type and never trigger one | Do not appear in release notes |

The `changelog-sections` setting in `release-please-config.json` sets these
release-note sections. Release-please puts automatic breaking changes first.

Mark a breaking change with `!` before the colon (`feat!: …`) or a
`BREAKING CHANGE:` footer; that is a major bump.

The scope is optional but encouraged, and it is one of the repository's area
names: `api`, `bench`, `cli`, `client`, `codex`, `console`, `core`, `daemon`,
`docs`, `doctor`, `forge`, `install`, `mcp`, `opencode`, `prompts`, `scripts`,
`specs`, `stats`, `store`, `ui`, `workflows`. A spec's `areas:` field under
`specs/` uses the same names.

Dependency maintenance also accepts `chore(deps): subject`, including
Dependabot updates. The `deps` scope is reserved for `chore`.

Release notes and version bumps are generated from commit messages by
release-please, so write subjects a user can read in a changelog: say what
changed for them, not which file you edited. Anything that is not a
conventional commit is silently ignored — it neither appears in the notes nor
moves the version.

## History

Only main requires linear history. Land each task or PR as one squashed Conventional Commit.
Direct pushes to main are permitted. Never force-push main or rewrite its existing history.
Merge main into Ariadne PR branches. Push normally. Never rebase published Ariadne PR commits.
Actual merge commits receive a commit-message exception. Authored commits retain the types and scopes above.
The reusable `scripts/check-commit-subject.sh SUBJECT` validator has no merge exception.
Before a GitHub squash merge, require every GitHub CI check on the current PR head to pass.
Use a validated Conventional Commit PR title as the squash subject.

The full release loop is in [`.github/RELEASING.md`](.github/RELEASING.md).
