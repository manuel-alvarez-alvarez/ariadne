# scripts/AGENTS.md

Conventions for changing the installer. Commit-message and history rules live
in the root [`AGENTS.md`](../AGENTS.md). The required behavior is in the
[`install-service-and-release`](../openspec/specs/install-service-and-release/spec.md)
capability.

## What is here

- `install.sh` / `uninstall.sh` — the installer and uninstaller: binaries, the
  daemon service, shell completions and the desktop app. What each installs,
  and its flags, are in its own `usage()`, which is what `--help` prints —
  read the file rather than this one for the current flag list. On Darwin, a
  `--build-from-source` run also signs what it builds with the
  `make-signing-cert.sh` identity, when one is in the login keychain.
- `make-signing-cert.sh` — creates the self-signed "Ariadne Code Signing"
  identity `install.sh` signs local macOS builds with and the release
  workflow signs release assets with: the same certificate, read on each
  side from the same three repository secrets, `APPLE_CERTIFICATE`,
  `APPLE_CERTIFICATE_PASSWORD` and `APPLE_SIGNING_IDENTITY`. A second run
  re-exports a valid identity rather than replacing it; `--force` replaces
  it regardless. Prints the three `gh secret set` commands by default, or
  runs them with `--set-secrets`. Darwin only.
- `lib.sh` — the numbered-step output both scripts share: a plan built from
  the flags, then each step reporting ✓ / ↷ / ✗, with noisy subcommands
  captured to a log and shown only on failure. Sourced, never executed.
- `check-unused-rust` — lists every `pub` item of a library crate that no
  other file names; see [`crates/AGENTS.md`](../crates/AGENTS.md).
- `check-feat-change.sh` — run as `scripts/check-feat-change.sh TITLE` by the
  `OpenSpec change` workflow, with one `status<TAB>path` line for each file of
  the pull request on standard input. It refuses a `feat` title when no added,
  renamed, copied or modified file is under `openspec/changes/`.
- `check-migrations.sh` — guards `crates/ariadne-store/migrations/` and
  `crates/ariadne-store/telemetry-migrations/` against an edit, a deletion
  or a type change (such as a symlink swap) of a migration already on
  `main`, and checks that a new one is a correctly numbered regular file,
  each directory numbered from its own 0001; see
  [`crates/AGENTS.md`](../crates/AGENTS.md).
- `github-settings.sh` — `apply` or `verify` the GitHub settings kept under
  `.github/settings/`, as `.github/AGENTS.md` describes. Tested by
  `bash scripts/tests/github-settings.sh`, which runs against a stand-in `gh`.
- `openspec.sh` — runs the OpenSpec CLI through `npx`, at the one version that
  its `OPENSPEC_VERSION` pins and with the telemetry off. A host needs Node and
  no global install. Call the CLI only through it. The validator command is
  `scripts/openspec.sh validate --all --strict`: the pre-push hook runs it for a
  push that changes `openspec/` or this script, for each main push and with
  `--all`, and CI runs it on each pull request and each push to `main`. For a
  push, the hook validates the tree of the outgoing commit; by hand, it
  validates the working copy.
- `openspec-tools.sh` — writes the OpenSpec skills of Claude, Codex and
  Antigravity into the checkout through `openspec.sh`. `.githooks/post-checkout`
  runs it with `--if-stale` under a 30 s deadline; run it by hand with no
  argument. It replaces a path only while it holds what the script wrote there, and writes
  through no link. It generates into
  a temporary project and moves only the skills, so the CLI changes no tracked
  file and writes nothing to the home folder. The version of the last
  generation, and what each of its paths holds, are in the file `openspec-tools` of the git directory of the
  worktree. A new generated path needs a line in `.gitignore`.
  `git worktree add` runs the hook of its source checkout. It generates only
  from a source checkout that is not bare and holds the hook. In each other
  case, run this script by hand in the new worktree.
- `install-githooks.sh` — sets `core.hooksPath` to `.githooks` from the
  repository root, so the hooks under `.githooks/` run; a repeat run that
  finds the setting already there changes nothing. See the root
  [`AGENTS.md`](../AGENTS.md#checks).
- `release-notes.sh` — run as `scripts/release-notes.sh TAG BODY_FILE
  CHECKSUMS_FILE...` by `release.yml`'s `notes` job, after every target has
  built. Prints, to stdout, an install section and an asset table (one row
  per line of every checksums file: a download link, the target and the
  SHA-256 digest) and a compare link to the previous tag when one is known
  from `BODY_FILE` or from `git`, wrapped in a pair of HTML comment markers,
  followed by `BODY_FILE`'s own release-please notes unchanged. Idempotent:
  a re-run on its own output replaces only what is between the markers,
  never stacking a second header. Reads `BODY_FILE` as `\r\n` or `\n`, and
  refuses a body that holds one marker but not the other rather than
  guessing at it. owner/repo for the asset links comes from the `origin`
  remote, the same way `install.sh` resolves a release repository
  (including its check that the parsed owner and name are non-empty),
  falling back to `GITHUB_REPOSITORY`.
- `tests/release-please-config.sh` — run as `bash
  scripts/tests/release-please-config.sh`; it builds notes from representative
  `perf:` and `ci:` commits, proving the first reaches ⚡ Performance and the
  second remains hidden.
- `tests/install-command.sh` — the stand-in for every external tool
  (`gh`, `git`, `tar`, `ldconfig`, `systemctl`, `security`, `codesign`,
  `launchctl`, …) the installer boundary tests put on `PATH`, driven by the
  arguments it is called with. Its `launchctl print` keeps the service label
  present for `TEST_PRINT_POLLS` calls (default 2) before reporting it gone,
  and its `launchctl bootstrap` fails the first call with the real
  "Bootstrap failed: 5: Input/output error" before succeeding — a bootout
  that returned before launchd actually dropped the job.
- `tests/install-linux.sh` — a Linux installer scenario, run as `bash
  scripts/tests/install-linux.sh CASE [host|present|missing]` for one of its
  cases: `service` (relay persistence), `missing`, `source-missing`, `release`,
  `source`, `rejected`,
  `workflow-rejected`, `tag-rejected`, `gh-missing-attestation-flags`,
  `gh-outdated-attestation-verifier`, `manifest-shell`,
  `manifest-unexpected`, `manifest-paths`, `app-path`, `purge-home`, `purge-root`,
  `pid-invalid`, `uninstall-log`, `no-ui`, `no-node`. It builds a throwaway `$TEST_ROOT`
  (repo copy, fake `PATH`, fake `HOME`), runs the installer and the
  uninstaller against it, and never touches the caller's own `HOME`.
- `tests/install-sign-macos.sh` — a macOS installer scenario, run as `bash
  scripts/tests/install-sign-macos.sh CASE` for one of its cases: `present`
  or `missing` (an "Ariadne Code Signing" identity is or is not in the login
  keychain) prove `install.sh --build-from-source` signs `ariadne` and
  `ariadned` when the identity is there, and skips with a step note — never
  failing the install — when it is not; `desktop-present` or
  `desktop-missing` prove the identity reaches `npm run tauri build` as
  `APPLE_SIGNING_IDENTITY` the same way, stopping right after — ditto'ing
  the bundle to `/Applications` is a system path no sandboxed test may touch;
  `app-path` proves the uninstaller refuses an app outside the two approved
  application directories; `legacy-app-path` proves a legacy `Ariadne
  Desktop.app` bundle under `~/Applications` is removed during an installer
  migration; `prefix-change` proves an installer refuses a changed prefix;
  `manifest-unsafe` proves the installer refuses a manifest value containing
  shell syntax before writing `install.env`; `dashboard-present`,
  `dashboard-absent` and `dashboard-failed` prove a source build runs
  `npm ci` in `ui/dashboard` between the `ui/` install and `npm run tauri
  build`, skips it without its `package.json`, and stops when both installs
  fail.
- `tests/install-service-macos.sh` — a macOS installer scenario, run as
  `bash scripts/tests/install-service-macos.sh`. The fake `launchctl` above
  keeps the old daemon's label present for a couple of polls after
  `bootout` and fails the first `bootstrap`, proving `install.sh` waits
  `ui_stop_daemon`'s launchd poll out, retries the bootstrap, and still ends
  with the service registered rather than calling `ui_die`.
- `tests/make-signing-cert-command.sh` — the stand-in for `openssl`,
  `security` and `gh` `tests/make-signing-cert-scenarios.sh` puts on `PATH`:
  no real keychain, network or cryptography is used, and a PKCS#12 file is a
  one-line stand-in holding its own password.
- `tests/make-signing-cert-scenarios.sh` — a `make-signing-cert.sh` scenario,
  run as `bash scripts/tests/make-signing-cert-scenarios.sh CASE` for one of
  its cases: `create`, `idempotent`, `replace`, `repair-invalid` (a
  certificate present but not a valid identity is replaced even without
  `--force`), `export` (a quote in the password reaches the `.p12` and the
  printed `gh secret set` command unmangled), `secrets` (`--set-secrets`
  runs the three commands).
- `tests/githooks.sh` — a `.githooks/` scenario, run as `bash
  scripts/tests/githooks.sh CASE` for one of its cases: `install`
  (`install-githooks.sh` sets `core.hooksPath`, and a worktree reads the same
  value), `rust-commit`, `ui-commit`, `tauri-commit`, `docs-commit` (a staged
  file of each area runs that area's pre-commit commands, and no other
  area's), `release-please-config-commit` (a changed config runs the release
  section test), `bad-subject` (`commit-msg` refuses a subject that is not a
  Conventional Commit and accepts one that is), `rust-push`, `ui-push`,
  `tauri-push` (a pushed range touching one area runs that area's pre-push
  commands, and no other area's), `push-isolation` (a linked-worktree commit
  and push leave its HEAD, refs, index and files unchanged while a cargo stand-in uses Git
  in another repository), `hand-run`, `hand-run-untracked` (a hand run with
  no pushed range runs the areas changed since `origin/main`, committed,
  uncommitted and untracked, and no other area's), `hand-run-unchanged` (a
  hand run with nothing changed runs no command and says so),
  `hand-run-terminal` (a hand run with terminal input starts scoped checks without waiting for input),
  `hand-run-without-main` (a hand run without `origin/main` runs every area),
  `all` (`--all` runs every area), `parallel` (the areas run at once: the
  Rust area waits for the ui area to start), `interrupt` (a stopped hook
  stops the area still running), `fail` (a
  stand-in that exits 1 fails the hook and prints the failed command),
  `openspec-push`, `openspec-pin-push`, `openspec-move-push` (a push that only
  changes a spec, only changes `openspec.sh`, or only moves a file from
  `openspec/` to `docs/` runs the OpenSpec validator and no other check),
  `openspec-fail` (a failed validation fails the hook), `openspec-outgoing` (the
  hook validates the outgoing commit and not the working copy, also a spec with
  the `export-ignore` attribute), `openspec-refs` (each distinct outgoing
  commit gets one validation), `openspec-attributes` (an attribute of the
  worktree does not change the text that the hook validates), `openspec-mode`
  (a commit that takes the executable bit off `openspec.sh` fails the hook),
  `openspec-delete` (a commit that removes `openspec/` and keeps `openspec.sh`
  fails the hook), `openspec-link` (a spec that is a link inside `openspec/` gives the linked
  text),
  `openspec-telemetry` (`openspec.sh` calls `npx`
  with the pinned version and the telemetry off), `tools-worktree` (a new
  worktree gets the OpenSpec skills and stays clean; a commit from before the
  hook gets nothing), `tools-current` (current files start no generation; a
  lost file or a new pin does), `tools-fail` (a failed generation prints one
  line and the checkout succeeds), `tools-tracked` (a tracked skill and a skill
  of another name stay as they are), `tools-linked` (a tracked `.agents` or
  `.claude` link gets no write), `tools-foreign` (a skill that no generation
  wrote stays), `tools-replaced` (a link or an edit in the place of a generated
  path stays), `tools-newly-tracked` (a branch that tracks a generated path, as
  a link or in another case, keeps its text), `tools-case-variant` (a tracked
  skill in another case leaves the checkout current and no broken link),
  `tools-file-checkout` (a checkout of one file runs nothing), `tools-deadline` (a hung
  generation and its children stop), `tools-stubborn` (a child that ignores TERM
  is killed).
- `tests/githooks-command.sh` — the stand-in for `cargo`, `npm`, `npx` and
  `shellcheck` the githooks boundary tests put on `PATH`, and for
  `scripts/check-unused-rust` in their repository copy: it logs its own
  invocation and exits 1 only when `TEST_FAIL` names it exactly. With
  `TEST_GIT_PROBE=1`, its cargo clippy and nextest calls use Git in a
  separate repository to prove the hooks clear Git routing variables.
  An `npx … init … PROJECT` call writes the skill layout of the OpenSpec CLI
  into `PROJECT`: `TEST_SKILL` names the skill, and `TEST_INIT_FAIL=1` fails it, and
  `TEST_INIT_HOLD=1` makes it hang on a child, and `TEST_INIT_STUBBORN=1` on one
  that ignores TERM.
  `TEST_SIGNAL=LINE=FILE` makes the command `LINE` create `FILE`,
  `TEST_AWAIT=LINE=FILE` makes it wait up to 20 s for `FILE` and fail
  without it, and `TEST_HOLD=LINE` makes it write its pid to
  `$TEST_ROOT/held` and hold for at most 30 s.
- `tests/check-feat-change.sh` — run as `bash
  scripts/tests/check-feat-change.sh CASE` for one of its cases: `refuse` (each
  form of the `feat` type with no change), `refuse-other-files` (a removed
  change file, or a file outside `openspec/changes/`), `accept-change`,
  `accept-edit` (a ticked `tasks.md`),
  `accept-archive`, `accept-other-types` (the release and Dependabot titles
  included) and `message` (the failure names the fix).
- `tests/check-migrations.sh` — run as `bash scripts/tests/check-migrations.sh
  CASE` for one of its cases: `reject-edit`, `reject-delete` (a migration
  already on `main` is modified or deleted), `accept-add` (a new, correctly
  numbered migration), `reject-low-number` (a new migration numbered no
  higher than one already shipped), `reject-bad-name` (a new file with no
  version prefix), `reject-symlink-replace` (a shipped migration replaced by
  a symlink), `reject-new-symlink` (a new migration that is a symlink),
  `reject-landed-after-squash` (a migration that landed on `main` through a
  squash, after the branch forked, is then edited on the branch),
  `reject-version-collision` (a branch's own new migration collides with a
  different one `main` shipped under the same version number while the
  branch was forked), `unrelated-change` (a change outside the migrations
  directory), `telemetry-reject-edit`, `telemetry-reject-delete`
  and `telemetry-reject-low-number` (the same refusals, against
  `telemetry-migrations/` instead of `migrations/`), and
  `telemetry-accept-add-independent-of-the-other-directory` (a new
  telemetry migration numbered no higher than a version the other
  directory ships is still accepted, since each directory is numbered from
  its own 0001). Builds a throwaway repository with one shipped migration
  in each directory on `main` and drives `check-migrations.sh` against a
  branch built for the case.

## Conventions

- Bash 3.2 (macOS's shipped bash), not 4+: no associative arrays, no
  `readarray`, nothing newer the two scripts and `lib.sh` do not already use.
- Add a step to `install.sh` or `uninstall.sh` in two places, in the same
  order: a `plan_add "title"` where the plan is built, and a `step_begin` /
  `step_ok` pair where the work happens. See `lib.sh`'s own header.
- What a run installed is recorded in `~/.ariadne/install.env`, which
  `uninstall.sh` reads to find what to remove; a step that installs
  something records it there.
- A `pub` item that `check-unused-rust` cannot otherwise see reached (a
  derive, serde, utoipa, or a public signature) goes in its `IGNORED`, with
  the reason, rather than being left to fail the check.

## Checks

```sh
shellcheck scripts/*.sh
shellcheck .githooks/*
```

`tests/install-linux.sh` is not in CI: run it by hand, on Linux, once for each
case above, since it exercises the systemd and GNOME paths `ci.yml` does not
cover. `tests/install-sign-macos.sh`, `tests/install-service-macos.sh` and
`tests/make-signing-cert-scenarios.sh` are the same, on macOS, for each of
their cases. `tests/githooks.sh`, `tests/release-notes.sh`,
`tests/check-feat-change.sh` and `tests/check-migrations.sh` are the same, for each of their cases, on any OS.
`tests/install-command.sh`, `tests/make-signing-cert-command.sh` and
`tests/githooks-command.sh` need no direct invocation; the scenario scripts
put them on `PATH` for the tools they stand in for.

Main pushes run full checks in the pushing worktree, with HEAD at the outgoing commit.
The hook refuses tracked changes before checks and removes untracked paths with `git clean -fd`.
It prints removed paths and keeps ignored artifacts.
If untracked nested repositories remain, it names each directory and refuses the push.
Move or remove each directory by hand. The hook never forces their deletion.
It refuses the push if HEAD or tracked files change during checks.
This includes `cargo nextest run --workspace --profile ci`, doctests, both `npm test` suites, `npm run test:browser` in `ui/`, and `npm run build`.
Run the frontend build from `ui/`; it also builds the dashboard, so the hook
runs `npm ci` in `ui/dashboard` first when `ui/dashboard/node_modules` is missing.
Include audits, lint, unused checks, Rust builds, Tauri formatting and compilation, and the OpenSpec validator.
Other branch pushes retain scoped checks. Only those pushes omit the slow test suites.
Require GitHub CI on the current PR head before GitHub squash merges.

A worktree that the old main-push hook built can hold stale test binaries.
The old hook built in a temporary checkout and deleted it, so the binaries
kept that deleted path in `CARGO_MANIFEST_DIR`. Cargo treats them as fresh.
The two `ariadne-store` migration tests then fail with `No such file or
directory`. The hook neither detects this nor rebuilds. Run `cargo clean -p
ariadne-store`, then push again. The cause is in
[the hook report](../bench/build-test-latency/main-push-worktree.md#existing-worktrees-with-stale-manifest-paths).

Run `bash scripts/tests/githooks.sh CASE` for the landing boundary cases:
`main-push`, `main-merge`, `merge-message`, and `subject-validator`.
`main-push` checks the pushing worktree, that the dashboard `npm ci` runs
before `npm run build`, and a failed test command.
Use `scripts/check-commit-subject.sh SUBJECT` for authored subjects and future PR titles.

Run `main-clean`, `main-dirty`, `main-staged`, `main-not-head`, `main-rewrite`,
`main-moved`, and `main-changed` for cleanup and main-push refusal boundaries.
Run `full` to prove manual full checks retain dirty and untracked files.

Run `main-nested` to prove nested repositories survive cleanup and prevent checks.
