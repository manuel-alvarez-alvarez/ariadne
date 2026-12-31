# crates/AGENTS.md

Conventions for changing the Rust workspace under `crates/`. Read this before
editing anything here; commit-message and history rules live in the root
[`AGENTS.md`](../AGENTS.md).

## The crates

```
ariadne-core     id, models, state_machine, workflow, ACP and the binary/path probe
ariadne-api      REST DTOs and errors for agents, goals, tasks, sessions, skills and workflows
ariadne-store    SQLite repositories, migrations, and defaults that seed shipped skills and workflows
ariadne-client   REST and SSE client plus home, socket and TCP endpoint resolution for CLI and daemon
ariadne-console  terminal console: ANSI, markdown, trajectory, theme and the full-screen console; daemon hosts its terminal WebSocket
ariadne-daemon   ariadned: HTTP API, scheduler, ACP, agents, git, forge, webhooks, tunnel, AI permissions, stats and failure diagnosis
ariadne-cli      ariadne commands, output, completion, MCP server, attach console and store-backed doctor
```

The desktop app under `ui/` is not part of this workspace; it has its own
[`ui/AGENTS.md`](../ui/AGENTS.md).

## Checks

The test runner is [cargo-nextest](https://nexte.st), which CI runs with the
`ci` profile in [`../.config/nextest.toml`](../.config/nextest.toml). It
runs every test, the daemon integration tests included, on one thread per
core, and writes JUnit output.
Install it with `cargo install cargo-nextest --locked` or
`cargo binstall cargo-nextest`. [`../.cargo/config.toml`](../.cargo/config.toml)
sets the Git environment for every Cargo process.

`cargo audit` ([cargo-audit](https://github.com/rustsec/rustsec)) scans
`Cargo.lock` against the RustSec advisory database; install it with `cargo
install cargo-audit --locked`. It denies no warning category by default, so
it fails only on an actual vulnerability, never on an unmaintained or yanked
crate alone. [`../.cargo/audit.toml`](../.cargo/audit.toml) documents the
unmaintained `bincode` exception. Yanked crates have no such entry,
since `cargo audit`'s yanked check allows no per-package ignore and does not
deny by default either.

On a task branch, run the checks of the crates you changed, and only those:

```sh
cargo nextest run -p <crate>              # the crate
cargo nextest run -p ariadne-daemon -E 'test(/^<module>::/)' # one `it` module
cargo nextest run -p <crate> -E 'binary(<name>)' # one crate test binary
cargo clippy -p <crate> --all-targets -- -D warnings
cargo fmt
scripts/check-unused-rust                 # a library pub item no other file names
```

To print only the summary and the failures of a run, add the failures-only
flags and keep the tail:

```sh
cargo nextest run --status-level fail --final-status-level fail 2>&1 | tail -n 40
```

For a confirmed intermittent Rust test, import `ariadne_core::flaky_test` and
wrap its test item. Call the macro once per parent module; it puts the item in
a `flaky` module that nextest selects for two retries in both profiles:

```rust
use ariadne_core::flaky_test;

flaky_test! {
    #[test]
    fn reports_the_result() {
        assert!(std::path::Path::new("Cargo.toml").exists());
    }
}
```

The test keeps its original assertion and fails after its third unsuccessful
attempt. Follow the evidence rule in the root [`AGENTS.md`](../AGENTS.md#intermittent-tests)
before using this marker.

`unreachable_pub` is a workspace lint, so a `pub` item that its crate does not
export is a warning. It cannot see a `pub` item of a library crate that no
other crate uses: to rustc, that is the library's interface.
`scripts/check-unused-rust` lists each such item, and fails on one. Remove the
item, or make it private. An item that a derive, serde, utoipa or a public
signature reaches goes in the script's `IGNORED`, with its reason.

`scripts/check-migrations.sh` guards `ariadne-store`'s migration files. A
migration already on `main` is immutable once shipped, with no exception (`install-service-and-release`,
"No edit of a shipped migration"): its
checksum is what `_sqlx_migrations` recorded in every database that has
already run it, and `ariadne-store` refuses to open a database whose
recorded checksum disagrees. The script compares
`crates/ariadne-store/migrations/` on the
latest commit of `main` directly against HEAD — never their merge-base,
which would let a branch that forked before a migration landed see that
migration as absent and accept its own, different copy of it as a fresh
addition. A path already on `main` must still be present on HEAD at the
identical git mode and blob, which catches a content edit and a type change
(a symlink swapped in for the file has a different mode) alike. A new path
must be a regular file named `NNNN_description.sql`, with a version number
greater than every migration `main` already ships (and than every other new
one in the same change) — which also catches two branches racing to ship
the same version number under different names. Run it by hand as
`scripts/check-migrations.sh`; `scripts/tests/check-migrations.sh` proves
each half, including a migration that landed through a squash after the
branch forked, and that any edit or deletion of a shipped migration fails.

The daemon's integration tests are one test binary, `it`: every file under
`crates/ariadne-daemon/tests/it/` is a module that `tests/it/main.rs`
declares, and a new file runs only once it is declared there. Keep one binary
to avoid rebuilding `common` and relinking the daemon for every file.

A test starts an `ariadned` daemon through `tests/it/common/daemon.rs`:
`Daemon::spawn`, or `daemon::command` for a command of its own. Both set
`ARIADNE_PRICE_FETCH=off` and give the daemon a temporary `HOME`, so it
touches no skill of the user who runs the tests ("Shared copy of the
skills" in [`skills-and-staffed-agents`](../openspec/specs/skills-and-staffed-agents/spec.md)). Only the test of
the price fetch uses
`Daemon::spawn_fetching`, with a proxy of its own, so no request leaves the
machine ("Price fetch off in tests" in [`model-prices`](../openspec/specs/model-prices/spec.md)). A `relay` or
`--help` run starts no daemon and needs neither.

A daemon test does not wait on a clock. Wait for the thing itself:

- For something that must happen, poll with `eventually(TIMEOUT, …)`. It
  returns as soon as the check holds, so the long `TIMEOUT` costs nothing.
- For something that must not happen, listen for `QUIET`. Where events come
  in a fixed order, the next expected event proves that nothing came between.
- For a daemon timeout that the test is about, shorten it with
  `harness().timeouts(Timeouts { …: RUNS_OUT, ..Timeouts::default() })`.
  Put every such timeout in `ariadne_daemon::timeouts::Timeouts`, never in a
  constant.
- For a stub that must hold still, use the `wait_for` and `updates_when` keys
  in its JSON turn script in `tests/it/common/acp.rs`.
- For a forge fetch that must be over before the stub forge CLI answers
  differently, wait for `stub.fetches()` in `tests/it/common/forge.rs` to
  count it. A fetch still under way answers the rest of its calls from the
  new script, and a `QUIET` listen only bets that it was over.
- Do not create a new executable for each test: macOS checks each executable
  before it starts, so share one file and link it, as the stub launcher does.

nextest marks a test `SLOW` if it runs past the `slow-timeout` of 10 seconds.
A test in that marker waits on a clock or a scheduler tick. Find the wait and
rework the test to poll the thing itself, with `eventually(TIMEOUT, …)` or
listen to events, so the test returns as soon as its assertion passes. See
the rules above.

nextest also kills a test that runs past 60 seconds (`terminate-after = 6` of
the 10-second period in `../.config/nextest.toml`, both profiles). The killed
test fails the run under its own name, in the run output and the JUnit report,
so a hang stops the job early and says which test hung. The limit is above the
30-second `eventually` TIMEOUT, so a poll that runs out its patience fails on
its own assertion first and never reaches the kill.

## What a reviewer flags

A reviewer fails a Rust change for any of these:

- A `sleep` outside a `QUIET` listen. Ask for `eventually(TIMEOUT, …)` or a
  `QUIET` listen instead.
- A `Duration` constant in a test, not a `Timeouts` field. Ask for the
  timeout in `ariadne_daemon::timeouts::Timeouts`.
- A test nextest marks `SLOW` in the reviewer's run. Ask the author to poll
  the thing itself, per the `SLOW` rule above.
- A test that passed only on a second run. Ask the author to prove it under
  the bounded busy loop in the root [`AGENTS.md`](../AGENTS.md), until it
  holds.
- A wall clock read into an assertion, in any crate. Ask the author to wait
  for the thing itself, never the clock.
- A stub or child process that outlives its test. Ask the author to end it
  when the test ends, even on failure, per
  [Processes you leave behind](../AGENTS.md#processes-you-leave-behind).
- A test that depends on another test, or on thread order. Ask for a test
  that holds with the daemon integration tests on every core at once, as
  the `ci` profile runs them, and that still holds on a four-core runner.

The pre-commit hook (`.githooks/pre-commit`) runs, for what is staged:
`cargo fmt --all -- --check`, then `cargo clippy -p <crate> --all-targets --
-D warnings` for each changed `crates/<crate>/` (a change of the root
`Cargo.toml` or `Cargo.lock` runs clippy on the whole workspace instead), and
`cargo machete .` when a `Cargo.toml` is staged.

The pre-push hook (`.githooks/pre-push`) runs the whole workspace, for a push
that touches `crates/`, except the tests:

```sh
cargo machete .
cargo audit
cargo build --locked --workspace --bins
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all -- --check
scripts/check-unused-rust
scripts/check-migrations.sh
```

`cargo nextest run --workspace --profile ci` and `cargo test --doc
--workspace` run for main pushes, and CI runs both on every pull request. On
a task branch, run the whole suite only for the changes that
[Testing a change](../AGENTS.md#testing-a-change) names.

Run by hand, `.githooks/pre-push` runs the commands of the areas the branch
changed since `origin/main`, the same as its push.

`cargo build --workspace --bins` links every shipped binary.
`ariadne-daemon` sets `test = false` on its `[[bin]]`, so nextest never
builds or links `ariadned`, and `cargo clippy` type-checks it without
linking. This is the only step that catches a link-only error in that
binary before release.

See the root [`AGENTS.md`](../AGENTS.md#checks) for installing the hooks and
running one by hand.

`cargo machete` is [cargo-machete](https://github.com/bnjbvr/cargo-machete)
(`cargo binstall cargo-machete@0.9.2`, the version CI pins). It fails on a
dependency that no source file names, in the workspace and in `ui/src-tauri`.
Remove the dependency. Where a crate is used only through a macro or a
feature, keep it and list it under `[package.metadata.cargo-machete]` with a
comment that says why.

Nothing is `#[ignore]`d: the suite drives real `git` worktrees, which Ariadne
requires anyway, and a stub ACP agent that `tests/it/common/acp.rs` writes in
`python3` and registers as the agent `stub`. Every seat a test starts runs on
that stub, so the suite needs no coding-agent CLI installed. A machine missing
`git`, `python3`, or `tmux` gets failures rather than a quiet pass.
The relay integration tests use a private tmux server per test home.
Install tmux with `brew install tmux` on macOS or `sudo apt-get install tmux` on Ubuntu.

A harness's store and telemetry database both start from templates rather than
fresh migrations: the first harness to build them migrates and seeds a clean
database, a harness database with the default review/babysit model ranks, and a
telemetry database into the machine's temp directory, keyed by the test binary's
own path, size and modified time — not the path alone, which cargo can leave
unchanged across a rebuild whose content differs — and copies them for every
harness after, opening the private copies with `open_prepared` (skipping
redundant migration checksum checks and synchronous fsyncs on copied templates).
Default harnesses whose home and stub are unchanged also seed
their `AgentRegistry` with the default stub's discovery snapshot directly rather
than spawning `python3` to probe it on every test; tests that exercise discovery
call `.discover_agents()` or supply a custom `.home(...)`. `.installed(&stub, ids)`
starts a harness with agents of the index installed, each one running the stub.
Nextest runs every
test in a process of its own, so an exclusive `flock` on a lock file beside
the template, not an in-process cache, keeps every other process racing to
build the same template waiting on the one that gets there first — polled
non-blocking from the async side rather than taken as a real blocking call,
which would park an uncancellable OS thread for as long as the holder keeps
it. A holder that dies mid-build drops the lock with its own process, so
the next waiter rebuilds rather than waiting forever on a claim nothing
will ever finish.

The harness also copies a ready-made private git repository with `main` and
`next`, and a private bare origin with that same history, from the same
publication. It therefore avoids running `git init` and making those commits
for every working tree and forge fixture. Tests outside `Harness` use
`git_repo_copy` or `store_copy` first, which waits for that same publication;
every repository and database copy is still private to its test.

The default integration harness shortens the forge wake debounce and ACP
cancel grace through `Timeouts`: ordinary stub agents answer cancellation
at once, and tests that need either production interval name it themselves.
`eventually` and `eventually_some` poll every 10 ms, so a condition that is
already true does not add a 50 ms interval to every test seam. `QUIET` is
100 ms: twice the branch watch debounce and only for an absence no event can
prove.

`[profile.dev]` in the root `Cargo.toml` keeps line tables for workspace code
and no debug information for dependencies; change it only in a separate branch.

Use `cargo test` only for doctests, because nextest runs normal test binaries
faster; CI runs `cargo test --doc --workspace`.

Main pushes run full checks in the pushing worktree, with HEAD at the outgoing commit.
The hook refuses tracked changes before checks and removes untracked paths with `git clean -fd`.
It prints removed paths and keeps ignored artifacts.
If untracked nested repositories remain, it names each directory and refuses the push.
Move or remove each directory by hand. The hook never forces their deletion.
It refuses the push if HEAD or tracked files change during checks.
This includes `cargo nextest run --workspace --profile ci`, doctests, both `npm test` suites, `npm run test:browser` in `ui/`, and `npm run build`.
Run the frontend build from `ui/`; it also builds the dashboard.
Include audits, lint, unused checks, Rust builds, and Tauri formatting and compilation.
Other branch pushes retain scoped checks. Only those pushes omit the slow test suites.
Require GitHub CI on the current PR head before GitHub squash merges.

For a shipped skill document change, follow "Template of a shipped skill" in [`skills-and-staffed-agents`](../openspec/specs/skills-and-staffed-agents/spec.md).
A shipped skill holds craft only and names no Ariadne word; the test
`skill_tests/template.rs::no_shipped_skill_names_an_ariadne_word` checks every
skill in the catalog. Put an Ariadne tool, call or rule of a skill in its
supplement, `crates/ariadne-store/supplements/<skill>/<seat>.md` ("Supplement of a
skill and a seat" in [`prompts-and-simplified-technical-english`](../openspec/specs/prompts-and-simplified-technical-english/spec.md)). Use the
plain word of its word list in the skill.

Shipped migrations never change, and no squash is permitted. Every schema
change adds a migration.
