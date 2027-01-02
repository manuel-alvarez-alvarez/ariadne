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
- [`openspec/`](openspec/specs) — what each subsystem does, as it stands: one
  capability in each folder of `openspec/specs/`, and one open change in each
  folder of `openspec/changes/`. It has no `AGENTS.md`. Its conventions are in
  [The work loop](#the-work-loop) and
  [Writing OpenSpec text](#writing-openspec-text) below, and in
  [`openspec/config.yaml`](openspec/config.yaml). Read the capability of the
  area you are changing.
- [`scripts/AGENTS.md`](scripts/AGENTS.md) — the installer and uninstaller,
  their shared step output, and the tests that drive them.
- [`ui/AGENTS.md`](ui/AGENTS.md) — Ariadne Desktop under `ui/`: its layout, how
  it calls the daemon, the npm commands that check it, and a table of the files
  beside the code that hold the rules of each area. Read the one you need.

Before changing anything, read the surrounding code and match its style,
naming and tooling.

## The work loop

[OpenSpec](https://github.com/Fission-AI/OpenSpec) is the one source of what
Ariadne does. `openspec/specs/` says what the system does now. An open change
in `openspec/changes/` says what it will do, before the code exists. Never edit
a requirement in `openspec/specs/` by hand to change a behavior: the archive
writes it.

Each behavior change goes through this loop. A refactor, a page edit, or a fix
that makes the code do what its capability already says changes no requirement,
and needs no change folder.
CI refuses a `feat` pull request that adds or edits no file under
`openspec/changes/`
([`.github/AGENTS.md`](.github/AGENTS.md)).

Three generated skills run the loop, and the steps below give the same work as
commands. The pinned CLI writes no command files, so these are skills:

- `/openspec-propose` does steps 1 to 3.
- `/openspec-apply-change` does step 5.
- `/openspec-archive-change` does step 6. Archive with the command of step 6,
  so that the CLI writes the delta.

Where your agent has no such skill, use the steps alone, or generate the skills
with `scripts/openspec-tools.sh` (see [Checks](#checks)). The skills name the CLI
`openspec`. Call it only as `scripts/openspec.sh`. Run each command from the
root of the worktree. `<name>` is the change, in kebab case, such as
`add-host-notes`.

1. Read what exists. The first command lists the capabilities, the second
   shows one, and the third lists the open changes:

   ```sh
   scripts/openspec.sh list --specs
   scripts/openspec.sh show <capability> --type spec
   scripts/openspec.sh list
   ```

2. Create the change folder, `openspec/changes/<name>/`:

   ```sh
   scripts/openspec.sh new change <name>
   ```

3. Write its artifacts in this order. Before each one, print its instructions:

   ```sh
   scripts/openspec.sh instructions <artifact> --change <name>
   ```

   | Artifact | File | What it holds |
   | --- | --- | --- |
   | `proposal` | `proposal.md` | Why the change is needed, what changes, and the capabilities it touches |
   | `specs` | `specs/<capability>/spec.md` | The delta: the requirements that the change adds, modifies, removes or renames |
   | `design` | `design.md` | How to build it. Write it only where [`openspec/config.yaml`](openspec/config.yaml) asks for a design |
   | `tasks` | `tasks.md` | The checklist of the work, with the test or command that proves each item |

   `scripts/openspec.sh status --change <name>` shows what is left. It still
   lists `design` where the change needs none.

4. Validate the change, and correct what the command refuses:

   ```sh
   scripts/openspec.sh validate <name> --strict
   ```

5. Apply the change. Print the open items, write the code and its tests, and
   set each finished item to `- [x]` in `tasks.md` in the same commit:

   ```sh
   scripts/openspec.sh instructions apply --change <name>
   ```

   Where the work shows that the plan is wrong, correct the artifacts first.
   Then validate again.

6. Archive the change when each item of `tasks.md` is `- [x]`. Read the list
   first, because `--yes` archives a change with open items too:

   ```sh
   scripts/openspec.sh archive <name> --yes
   scripts/openspec.sh validate --all --strict
   ```

   The archive writes the delta into `openspec/specs/` and moves the folder to
   `openspec/changes/archive/<date>-<name>/`. Commit both. It does not change
   the `## Purpose` of a capability that exists: edit that text by hand, in the
   same commit, where the scope or a known gap changed.

### The loop in an Ariadne goal

A goal with more than one task shares one change folder:

1. The first task writes the change: steps 1 to 4. It lands the change folder
   and no code.
2. Each later task depends on the first one and applies its part of `tasks.md`:
   step 5. It names the change in its brief, and it does not archive.
3. The last task depends on every other task and archives the change: step 6.
   It can also apply the last items.

A task that works alone does all six steps in one pull request.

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

[`openspec/config.yaml`](openspec/config.yaml) has the rules for each artifact,
and the `instructions` command prints them. These rules apply too:

- Give each subsystem one capability, in a folder with a kebab-case name.
- Say what is in scope and what is out of scope in the `## Purpose` of a
  capability. Name there each known gap that is unbuilt on purpose.
- State a behavior in exactly one capability. Where another one needs it, cite
  it and do not say it again.
- Cite a requirement by its title: `(see "Far session IDs")` in the same
  capability, and `` (`hosts`, "Far session IDs") `` from any other file. Cite a
  whole capability by its name. Never cite a number.
- When you rename or remove a requirement, change each text that cites it in
  the same pull request.
- Land the delta and its code in the same pull request or the same goal. A
  capability that disagrees with its tests is a bug in one of the two.
- Name the tests in `tasks.md`, and not in a capability. Each test that a
  finished item names exists in the tree.
- To remove a whole capability, remove each of its requirements in a change
  with `retire_capabilities: true` in its `.openspec.yaml`. The archived change
  then says what replaced it.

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
| Only docs | No test run; every relative link resolves ([`docs/AGENTS.md`](docs/AGENTS.md)) |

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
`specs`, `stats`, `store`, `ui`, `workflows`. The scope of a commit that changes
only `openspec/` is `specs`.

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
