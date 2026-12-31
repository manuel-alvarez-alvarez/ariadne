---
id: install-service-and-release
status: current
updated: 2026-12-31
areas: [cli, daemon, install, scripts, store, workflows]
commits: [affda30b, 7ac6b2e3, 60905e41, b0ab8333, 1bbd6251, d5d971a5, 03f9c8b7]
tests:
  - crates/ariadne-cli/tests/update.rs
  - crates/ariadne-daemon/tests/it/portable_config.rs
  - crates/ariadne-daemon/tests/it/shutdown.rs
  - crates/ariadne-daemon/tests/it/tunnel.rs
  - crates/ariadne-daemon/src/resource.rs
  - crates/ariadne-store/tests/store.rs
  - crates/ariadne-daemon/tests/it/agents.rs
  - crates/ariadne-cli/src/commands/daemon.rs
  - scripts/install.sh
  - scripts/lib.sh
  - scripts/uninstall.sh
  - scripts/tests/install-linux.sh
  - scripts/tests/install-sign-macos.sh
  - scripts/tests/install-service-macos.sh
  - scripts/tests/make-signing-cert-scenarios.sh
  - scripts/tests/release-please-config.sh
  - scripts/tests/release-notes.sh
  - scripts/tests/githooks.sh
  - scripts/tests/github-settings.sh
  - scripts/tests/check-migrations.sh
  - .github/workflows/ci.yml
  - .github/workflows/release-please.yml
  - .github/workflows/release.yml
  - .github/workflows/pr-title.yml
  - .github/dependabot.yml
---

# Install, service and release

How Ariadne gets onto a machine, how it runs there, and how a version comes to
exist. Also the one rule that decides whether an existing database survives an
upgrade.

## Scope

In: the installer and what it installs, the user service, release
verification, the release-please loop, CI build caches, and the database
migration policy. SSH worker setup follows spec 037, rules 43–50.

Out: what the daemon does once running (009, 012).

## Behavior

1. `scripts/install.sh` installs the binaries, registers the daemon as a user
   service (launchd on macOS, `systemd --user` on Linux), installs bash and zsh
   completions, and installs the Ariadne Desktop app. On Linux, the installer
   checks for `libwebkit2gtk-4.1.so.0` when the app is requested. If missing,
   it skips only the app and GNOME registration, gives apt, dnf and pacman
   install hints, and includes the reason in the summary. Linux releases
   supply `ariadne-desktop-<target>.tar.gz`, verified before extraction.
   Its root contains `ariadne-desktop` and `icon.png`. The installer installs
   the binary as `$PREFIX/ariadne-desktop`, mode 755. Linux source builds
   disable bundling and install the plain binary. On Linux it also registers
   the installed app with GNOME: a
   `~/.local/share/applications/dev.ariadne.ui.desktop` entry and an icon
   under `~/.local/share/icons/hicolor`, taken from the tarball's `icon.png`
   or, for a source build, from
   `ui/src-tauri/icons/`. The entry names the window it belongs to
   (`StartupWMClass`, the installed app's own basename), without which the
   icon is right in the app grid and generic in the dash — the grid reads the
   entry, the dash has only the window (015). A source build installs the
   packages of `ui/` and then of `ui/dashboard/`, each with `npm ci` and
   falling back to `npm install`, before `npm run tauri build`, since the
   build compiles the dashboard. When both commands fail in `ui/dashboard/`,
   the install stops and names it with `--no-ui`. Without
   `ui/dashboard/package.json`, the step is skipped.
2. It is idempotent: safe to re-run after an upgrade or a config change, every
   step replacing what a previous run installed. What was installed where is
   recorded in `~/.ariadne/install.env`, which `uninstall.sh` reads as a fixed
   list of inert `KEY=value` lines. The installer refuses a manifest value
   containing a quote, dollar sign, backtick or newline; the uninstaller
   refuses malformed lines, duplicate or unknown keys, and unsafe values
   before it removes anything.
3. The daemon records its build method, commit, and uncommitted status at build time.
   Release workflow builds set `ARIADNE_RELEASE_REPOSITORY` to the release repository.
   All other builds record their source checkout path and use the source build method.
   Worker setup defaults to this daemon's version (037, rule 46).
   A build with `ARIADNE_SOURCE_COMMIT` records that commit, no uncommitted edits, and its own tree as the checkout.
   Worker setup sets it when it builds a packed commit, which has no Git directory (037, rule 46a).
   `hosts.rs::daemon_version_installs_the_recorded_release_of_a_release_daemon` and
   `hosts.rs::a_source_build_daemon_builds_its_commit_on_the_new_machine` prove both methods.
   Binaries come from a GitHub release by default, and from a local build with
   `--build-from-source`. A local build is taken from the directory cargo
   wrote it to, `CARGO_TARGET_DIR` included: a checkout that builds elsewhere
   would otherwise install whatever stale binaries `target/release` still
   holds. macOS release assets are signed with the self-signed `Ariadne Code
   Signing` certificate and all release assets carry a build provenance
   attestation, so every downloaded file is checked with
   `gh attestation verify` before anything is installed — which makes GitHub
   CLI 2.102.0 or later a hard requirement of the default flow — and every
   verification pins `$RELEASE_REPO/.github/workflows/release.yml` and
   `refs/tags/$RESOLVED_TAG`. An attestation from another workflow or source
   ref cannot pass. The macOS quarantine attribute is cleared from what is
   installed.
4. Output is a numbered step list; noisy subcommands go to
   `~/.ariadne/install.log` and are shown only when a step fails. `--verbose`
   streams them instead.
5. Releases are automated end to end: release-please keeps one open
   `chore: release X.Y.Z` pull request holding the version bump and the
   changelog entry, and merging it tags the version and publishes the release.
   The asset workflow runs on the **tag**, which is what makes the provenance
   attestation name the tag as the origin of the assets. On macOS, `npm ci`,
   the frontend build and the Tauri shell's own Rust compile all run before
   the release signing certificate is imported into a temporary keychain, so
   no install script and no `build.rs` ever runs with that keychain unlocked.
   The certificate is imported only to bundle and sign the app that is
   already built, and the workflow signs and verifies the desktop app and
   both command-line binaries, then deletes that keychain right away —
   whether the job succeeds or fails — rather than at the end of the job.
6. Only conventional commits are seen by release-please; anything else is
   silently ignored, neither moving the version nor appearing in the notes.
   The allowed types live in `AGENTS.md` and nowhere else.
   Release-please puts automatic breaking changes first.
   Its `changelog-sections` setting in `release-please-config.json` then adds
   ✨ Features, 🐛 Bug fixes, ⚡ Performance, and ⏪ Reverts. It hides `docs`,
   `refactor`, `test`, `chore`, `style`, `build`, and `ci` from the notes.
7. `feat!:` bumps the major version. The release after this change is 1.0.0,
   set by a `Release-As: 1.0.0` footer on the landed commit; the config has no
   `bump-minor-pre-major`.
8. Only main requires linear history. Each task or PR lands as one squashed Conventional Commit.
   Direct pushes are permitted. Never force-push main or rewrite existing main history.
   Merge main into published PR branches and push normally.
   The validator accepts `chore(deps)` dependency updates, including breaking-change subjects.
   It reserves `deps` for `chore` and rejects an empty subject.
   The commit hook exempts actual merges. The reusable subject validator never exempts titles.
   Main pushes run the full host-platform check set in the pushing worktree.
   HEAD must equal the outgoing commit. Otherwise, check out the commit that you push.
   Commit or stash tracked changes before checks.
   The hook removes untracked paths with `git clean -fd`, prints them, and keeps ignored artifacts.
   It names each remaining untracked nested repository and refuses the push before checks.
   Move or remove each named directory by hand. The hook never forces deletion of nested repositories.
   It never resets tracked files.
   It refuses the push if HEAD or tracked files change during checks.
   Manual pre-push runs with terminal input start scoped checks without waiting for input.
   Other branch pushes retain scoped checks. Require GitHub CI before GitHub squash merges.
   GitHub settings are versioned in `.github/settings/`. Only squash merging
   is on, with the PR title as the squash subject, and merged remote branches
   are deleted. The `main` ruleset forbids deletion, non-fast-forward updates
   and merge commits, has no bypass, and requires no PR or status check.
   `scripts/github-settings.sh apply` writes only managed fields. `verify`
   reads and reports differences. The `PR title` workflow validates every
   title, edits included, with `scripts/check-commit-subject.sh`.
   It uses `pull_request_target`, so a conflicted pull request and a CI skip annotation do not suppress it. It runs with read-only contents permission, checks out only
   the base SHA, and disables credential persistence.
   Release-please titles its PR `chore: release X.Y.Z`.
9. The schema is one squashed init migration, `0001`. A database whose
   `_sqlx_migrations` records a version or a checksum this release does not
   ship is refused at open, with a sentence naming the file to delete: shipped
   migrations never change, so such a database is recreated rather than
   edited. The migrations that had accumulated earlier were folded into
   `0001` in one final squash; a database written on that chain is refused
   the same way, and that loss is accepted. From then on every schema change
   adds a new migration file. No shipped migration, in either migrations
   directory, is ever edited or deleted, and the guard has no exception.
10. `ariadne doctor` is the only thing still running when that happens, so it
    is what explains it (014).
11. At startup, the daemon raises its soft open-file limit towards the hard
    limit, capped at 4096, and logs the old and new values. The cap matters on
    macOS, where `setrlimit` refuses a value above `OPEN_MAX` when launchd
    reports an unlimited hard limit. The installed launchd and systemd
    services set the same soft limit, so reinstalling also protects an older
    daemon binary.
12. The launchd service is installed with `ProcessType` `Interactive`. A
    job without one is throttled to the utility level, which every agent the
    daemon starts inherits and cannot leave, so its builds and tests run on
    the efficiency cores. The systemd service needs no setting: a user
    service runs at the same weight as the user's own session.
    The systemd unit uses `KillMode=process` so a daemon stop leaves tmux relays running (021, rule 18).
13. `scripts/make-signing-cert.sh` creates the self-signed "Ariadne Code
    Signing" identity, Darwin only: a key and a code-signing certificate made
    with `openssl`, imported into the login keychain with `security import`
    and trusted for code signing with `security add-trusted-cert` - which
    macOS gates behind its own one-time authentication prompt, approved by
    hand. The key and certificate are also kept at
    `~/.ariadne/signing-cert`. Idempotent: a second run, finding a valid
    identity already there, exports it again rather than replacing it, so a
    lost `.p12` or forgotten password is not a reason to change the
    signature every build after carries; `--force` replaces it regardless,
    and a certificate present but not a valid identity is replaced even
    without `--force`. It prints the three `gh secret set` commands the
    release workflow's secrets are read from, or runs them with
    `--set-secrets`. On macOS, `install.sh --build-from-source` signs
    `ariadne`, `ariadned` and the Ariadne Desktop app with that identity when
    it is in the login keychain, and still produces a complete, unsigned
    build when it is not.
14. The Release page release-please publishes carries only the changelog
    entry, with no install steps and no asset list. Once every target in
    `release.yml`'s `build` job has staged and uploaded its
    `checksums-<target>.txt`, a `notes` job downloads every one of them,
    reads the release's current body, and runs `scripts/release-notes.sh
    TAG BODY_FILE CHECKSUMS_FILE...` to print a new body: an install section
    naming `scripts/install.sh --version <tag>`, a table with one row per
    line of every checksums file (the asset name as a download link, its
    target, and its SHA-256 digest), and a compare link to the previous tag
    when one is known from `BODY_FILE` or from `git`, in that order, all
    wrapped in a pair of HTML comment markers, followed by the
    release-please notes `BODY_FILE` already held, unchanged. `BODY_FILE` is
    read as `\r\n` or `\n`, since a body edited in the GitHub web UI comes
    back with `\r\n`; a body that holds one marker but not the other is
    refused rather than guessed at. The job writes the result back with `gh
    release edit --notes-file`. A re-run - by hand, or because a tag already
    carries the markers - replaces only what is between them, so the header
    and the table never stack a second time; the script is idempotent,
    giving the same body when run twice on its own output. Runs under both
    `release: published` and `workflow_dispatch`, same as the `build` job it
    depends on.
15. `ui_stop_daemon` waits for launchd to drop a label it just told to
    bootout, and for a pid-file daemon it just killed to exit — each up to
    ~30s, going on regardless so a wait that times out never fails the
    install: `launchctl bootout` and a plain `kill` both return before the
    old process is actually gone. `install.sh` retries a `launchctl
    bootstrap` that loses that race, up to 5 times, and calls `ui_die` only
    once the last try has also failed.
16. A pidfile is accepted only when it holds decimal digits for a value above
    one, in both `scripts/lib.sh` and `ariadne daemon stop`. Invalid text is
    ignored by the scripts and rejected by the CLI before either can construct
    a `kill` command, so `-1` can never become a process-group signal.
17. Before an uninstall starts, it validates every manifest path against the
    installer-defined location. A prefix must match `--prefix`; completions,
    service files, and GNOME files must match the current user locations. On
    macOS the desktop target must be a directory named `Ariadne.app` under
    `/Applications` or `$HOME/Applications`, or one of the fixed legacy
    `Ariadne Desktop.app` locations there. Once the replacement app is in
    place, the installer removes a legacy bundle before it replaces the
    manifest. On Linux the desktop target must be the desktop binary under the
    expected prefix. An install with a different prefix stops before it writes
    files, so it cannot leave stale binaries at the old prefix; uninstall the
    old prefix first. `--purge` refuses an empty, root, home,
    or relative `ARIADNE_HOME`. The uninstaller creates its log with `mktemp`
    rather than a predictable filename.
18. `scripts/check-migrations.sh` enforces rule 9's last sentence by machine
    rather than by convention alone. It compares
    `crates/ariadne-store/migrations/` on the latest commit of `main`
    directly against HEAD, never their merge-base, so a branch that forked
    before a migration landed still sees it as shipped rather than as a
    fresh addition it is free to overwrite. A path already on `main` must
    stay at the identical git mode and blob — catching an edit and a type
    change (a symlink swapped in for the file) alike — and a new path must
    be a regular file named `NNNN_description.sql`, with a version number
    greater than every migration `main` already ships and than every other
    new one in the same change. Pull-request CI and the pre-push hook run
    the identical command.
17. `.github/dependabot.yml` checks five entries weekly: `cargo` at the
    repository root, `cargo` in `ui/src-tauri`, `npm` in `ui/`, a second
    `npm` in `ui/dashboard/` (so the two packages open separate pull
    requests), and `github-actions` at the root. Each entry groups its own
    minor and patch bumps into one pull request and its own major bumps
    into a second. Security updates are not grouped: each
    advisory opens its own pull request. Every commit it writes carries the
    `chore(deps)` prefix, which rule 6 above already hides from the release
    notes and keeps from moving the version, so a dependency bump alone
    never triggers a release. Dependabot only proposes a bump; `ci.yml`'s
    `cargo audit` and `npm run check:audit` are still what fail a build on
    an advisory, unchanged by this rule.
19. CI caches Cargo downloads and dependency artifacts separately for the
    Rust workspace and the Tauri workspace on each OS. Only `main` saves
    these caches; pull requests restore them. The Rust job additionally
    uses `sccache` with the GitHub Actions backend and incremental
    compilation disabled, reusing unchanged workspace library compilations.
    Its backend is read-write on `main` and read-only on pull requests;
    the last step of the job reports hits and misses. Tauri uses only the Cargo cache.
    The UI caches npm downloads against `ui/package-lock.json` and always
    runs `npm ci`. A cache hit never skips a build, test, lint or audit step.

20. Portable worker configuration uses the maintenance lifecycle in spec 037, rules 64–69.
    Installed services retain supervision across process replacement.
    Directly launched workers use the same lifecycle without requiring service installation.
21. A daemon refuses to start while another daemon answers on its home's socket.
    It checks before it opens either database, so it never migrates one under the daemon that runs.
    On SIGTERM or SIGINT it closes its listeners and ends every open `text/event-stream` response.
    Other open requests then have `shutdown_drain` (10 seconds) to finish; a connection still open after that is dropped.
    `GET /v1/health` carries the answering process's `pid`.
    On exit the daemon removes the socket file only while it is still the file it bound, and the pidfile only while it still holds its own pid.
    A daemon started after this one closed its listeners keeps both files.
25. `scripts/openspec.sh validate --all --strict` validates the tree under `openspec/`.
    The pre-push hook runs it for a push that changes that tree or the script, for each main push and with `--all`.
    A path that moves out of that tree counts as a change. For a push, the hook validates the tree of the outgoing
    commit. By hand, it validates the working copy.
    CI runs it on each pull request and on each push to `main`.
    The script pins the version of the OpenSpec CLI and runs it through `npx`, so a host needs Node and no global install.
    It turns the telemetry of the CLI off on each call.

    The `post-checkout` hook writes the OpenSpec skills of Claude, Codex and Antigravity into the checkout, so a new
    worktree has them with no other command. Codex and Antigravity read `.agents/skills`; Claude reads links in
    `.claude/skills`. The pinned CLI writes no command files. Each name is `openspec` or starts with `openspec-`,
    so none takes the name of a skill that Ariadne ships. Git ignores them, and no tracked path changes.
    A checkout that has the files of the pinned version starts no generation, nor does a checkout of single files.
    Claude gets no link to a skill that is not there.
    Generation replaces a path only while it holds what an earlier generation wrote there: a tracked path, in
    any case of its name, and a path of the user's or of Ariadne's, stay as they are, also when they took the
    place of a generated one. Where `.agents`, `.claude` or their `skills` folder is a link, nothing is written.
    The hook stops a generation and every process under it after 30 s (`OPENSPEC_TOOLS_TIMEOUT`, in seconds),
    with KILL for a process that ignores TERM.
    A failed generation does not fail the checkout: the hook prints one line that names `scripts/openspec-tools.sh`,
    which generates the files by hand. `git worktree add` runs the hook of the checkout that it starts from,
    so that checkout must hold the hook and must not be bare. In each other case, run the script by hand.

### Verified release updates

22. `ariadne update check` reports the selected installation, installed version,
    release repository, and latest stable tag. It distinguishes current versions,
    missing releases, missing assets, and check errors. The local installation
    is the default. `--host NAME` selects a host on the controller. An explicit
    endpoint alone permits a version check and gives manual upgrade guidance.
23. `ariadne update install` installs a newer stable release on the supported
    macOS and Linux targets. `--tag` requires the tag found by the check.
    The local updater uses the prefix and app path in `install.env`. Older
    installer records can use the release repository recorded by the build.
    Source and unmanaged installations use their original installation method.
24. The local updater stages the CLI, daemon, and recorded Desktop app before
    replacement. GitHub CLI verifies each selected archive against the repository,
    release workflow, and tag. An asset failure leaves the installed files and
    admission unchanged. The daemon holds admission until active work drains.
    The updater releases maintenance after the restarted daemon passes health
    and version checks. Before restart begins, a failure triggers an attempt to
    restore the previous files and resume scheduling. Once restart begins, a
    failure retains the replacement programs and leaves admission closed because
    the daemon may have migrated the database. Repair the daemon with the new
    release, check its health, then run `ariadne daemon maintenance --active false`.
    Named SSH hosts use the worker flow in spec 037. Desktop uses spec 015.

## Acceptance criteria

- Rules 22–23: `update.rs::check_identifies_the_local_installation_without_a_daemon`,
  `::check_distinguishes_release_results`, and
  `::direct_endpoint_has_release_information_and_manual_upgrade_guidance`.
  `scripts/tests/install-linux.sh release` and `source` prove the repository record.
- Rule 24: `update.rs::verification_failure_preserves_the_install_and_admission`
  and `::install_waits_for_drain_and_checks_the_restarted_release`.

- Rule 21: a start beside a daemon that answers exits with an error and creates neither database:
  `shutdown.rs::a_start_beside_a_running_daemon_opens_no_database`.
  SIGTERM ends an open event stream, and the daemon stops while the client still listens:
  `tunnel.rs::shutdown_closes_the_tunnel_and_the_listener_and_ends_an_open_event_stream`.
  A request that never finishes holds the drain only for its bound:
  `shutdown.rs::a_request_that_never_finishes_does_not_hold_the_drain_past_its_bound`.
  A stopping daemon leaves the socket and pidfile of the daemon that bound the path after it,
  and `GET /v1/health` gives that daemon's pid:
  `shutdown.rs::a_stopping_daemon_leaves_the_socket_and_pid_file_of_the_one_after_it`.
- The Linux service preserves relay processes on daemon stop:
  `scripts/tests/install-linux.sh service` checks `KillMode=process` in the installed unit.

- Both Rust matrix legs configure `sccache` before any build, with
  incremental compilation disabled and cache writes restricted to `main`.
  Both Cargo cache steps save only on `main`, retain separate OS/workspace
  keys, and restore on pull requests. The UI retains its lockfile-keyed npm
  cache and unconditional install; all checks run regardless of cache hits
  (`.github/workflows/ci.yml`).
- Linux release and source installs use the plain desktop binary and its icon.
  Missing WebKitGTK skips only the app and GNOME registration. Extraction
  requires attestation verification, and uninstall removes the desktop files
  (`scripts/tests/install-linux.sh`: `release`, `source`, `missing`,
  `source-missing`, `rejected`, `no-ui`).
- Release assets must be attested by the release workflow at the resolved tag;
  an unavailable verification constraint, a vulnerable GitHub CLI, another
  workflow, or another tag stops the installer before it installs a file.
  Manifest shell syntax and unknown keys stop the uninstaller before it
  removes a file. Manifest paths outside their installer-defined locations,
  unsafe app and purge roots are refused, invalid pidfiles signal nothing,
  and the uninstall log has an unpredictable name
  (`scripts/tests/install-linux.sh`: `workflow-rejected`, `tag-rejected`,
  `gh-missing-attestation-flags`, `gh-outdated-attestation-verifier`,
  `manifest-shell`, `manifest-unexpected`, `manifest-paths`, `app-path`, `purge-home`,
  `purge-root`, `pid-invalid`, `uninstall-log`; `scripts/tests/install-sign-macos.sh`:
  `app-path`, `legacy-app-path`, `prefix-change`, `manifest-unsafe`; `daemon.rs::a_pidfile_only_accepts_digits_above_one`).
- A database from before the squash says which file to delete
  (`store.rs::a_database_from_before_the_squash_says_which_file_to_delete`).
- The shipped skills are seeded into a fresh database, each on the text
  Ariadne ships, and a reopen reseeds no row the database already holds (017)
  (`store.rs::a_fresh_database_is_seeded_with_every_shipped_skill_on_its_own_text`,
  `::a_reopen_reseeds_no_row_the_database_already_holds`). No agent flags
  are seeded: an agent nobody set flags for is listed and launched with none
  (007, `agents.rs::every_registry_agent_is_listed_with_its_flags_and_its_defaults`).
- A source build installs the binaries cargo wrote, under `CARGO_TARGET_DIR`
  as much as under `target/`
  (`scripts/tests/install-linux.sh`: `source`, which exports
  `CARGO_TARGET_DIR` and has its fake `cargo` write there).
- Daemon startup raises a low soft open-file limit
  (`resource.rs::daemon_start_raises_its_soft_open_file_limit`), and both
  installed service definitions set the same limit
  (`resource.rs::installer_services_raise_the_open_file_limit`).
- The launchd service runs as interactive work
  (`resource.rs::the_launchd_service_runs_as_interactive_work`).
- `scripts/make-signing-cert.sh` creates the self-signed "Ariadne Code
  Signing" identity. A second run, finding a valid one, exports it again
  rather than replacing it; `--force` replaces it regardless, and a
  certificate present but not a valid identity is replaced even without
  `--force`. It prints or, with `--set-secrets`, sets the three repository
  secrets the release workflow reads the same certificate from
  (`scripts/tests/make-signing-cert-scenarios.sh`: `create`, `idempotent`,
  `replace`, `repair-invalid`, `export`, `secrets`). Proven for real on a
  machine, not only against the stub: `security find-identity -v -p
  codesigning` lists the identity after a run.
- On Darwin, `install.sh --build-from-source` signs `ariadne` and `ariadned`
  with that identity when it is in the login keychain, and skips with a step
  note - never failing the install - when it is not
  (`scripts/tests/install-sign-macos.sh`: `present`, `missing`).
- A source build installs `ui/dashboard` after `ui/` and before
  `npm run tauri build`, skips it without `ui/dashboard/package.json`, and
  stops naming `ui/dashboard` and `--no-ui` when both installs fail
  (`scripts/tests/install-sign-macos.sh`: `dashboard-present`,
  `dashboard-absent`, `dashboard-failed`).
- An upgrade whose old launchd job is slow to drop, and whose first
  `launchctl bootstrap` loses the race against it, still ends with the
  service registered: `ui_stop_daemon` waits out the slow `print`, and
  `install.sh` retries the failed `bootstrap`, rather than either one
  calling `ui_die` (`scripts/tests/install-service-macos.sh`).
- In the `build` job of `.github/workflows/release.yml`, `npm ci`, the
  `Compile Ariadne Desktop` step (or, on Linux, `Build Ariadne Desktop (no
  bundle)`) and `Build ariadne and ariadned` all run before `Import the
  macOS signing certificate`; `Delete the temporary macOS signing keychain`
  runs right after `Verify the signed macOS assets`, before staging,
  attesting or uploading any asset (`.github/workflows/release.yml`).
- `.github/dependabot.yml` defines exactly five `updates` entries —
  `cargo` at `/`, `cargo` at `/ui/src-tauri`, `npm` at `/ui`, `npm` at
  `/ui/dashboard`, and `github-actions` at `/` — each with one `directory`
  (not `directories`), each weekly, each with one `groups` entry covering
  `minor` and `patch` update types and one covering `major`, none with
  `applies-to`, and each with a `commit-message.prefix` of `chore(deps)`
  (`.github/dependabot.yml`).
- `release-please-config.json` defines ✨ Features, 🐛 Bug fixes, ⚡
  Performance, and ⏪ Reverts in that order. It hides the other allowed
  commit types from release notes. The pre-commit hook runs its section test
  when the config changes (`scripts/tests/release-please-config.sh`,
  `scripts/tests/githooks.sh`: `release-please-config-commit`).
- A push that changes `openspec/` or `scripts/openspec.sh` and no other area runs
  the OpenSpec validator and no other check, also when a file moves out of
  `openspec/`. A failed validation fails the hook. The hook reads the outgoing
  commit and not the working copy. The script calls `npx` with the pinned
  version and the telemetry off (`scripts/tests/githooks.sh`: `openspec-push`,
  `openspec-pin-push`, `openspec-move-push`, `openspec-fail`,
  `openspec-outgoing`, `openspec-refs`, `openspec-attributes`,
  `openspec-mode`, `openspec-delete`, `openspec-link`, `openspec-telemetry`). A main push and `--all` run the
  validator too (`main-push`, `all`).
- `git worktree add` leaves the OpenSpec skills of the three agents in the new
  worktree with a clean `git status`, and the CLI runs with the telemetry off.
  A commit from before the hook gets no file and no message
  (`scripts/tests/githooks.sh`: `tools-worktree`). A current checkout starts no
  generation; a lost file or a new pin does (`tools-current`). A failure prints
  one line and the checkout succeeds (`tools-fail`). A tracked skill and a
  skill of another name stay as they are (`tools-tracked`). A tracked link in
  the way leaves its target unchanged (`tools-linked`), and a skill that no
  generation wrote stays (`tools-foreign`), also one that took the place of a
  generated one (`tools-replaced`). A branch that tracks a generated path keeps
  its text (`tools-newly-tracked`), stays current under a name in another case, and gets
  the skill back later (`tools-case-variant`). A checkout of one file runs
  nothing (`tools-file-checkout`). A child that ignores TERM does not outlive
  the hook (`tools-stubborn`). A generation that hangs ends at the
  deadline with every process under it (`tools-deadline`).
- `scripts/github-settings.sh verify` reports drift and writes nothing;
  `apply` writes only the managed fields and the `main` ruleset, and creates
  the ruleset when missing (`scripts/tests/github-settings.sh`).
- `.github/workflows/pr-title.yml` runs on `edited` as well as `opened`, and
  validates the title from the base checkout. `release-please-config.json`
  sets `pull-request-title-pattern` to `chore: release${component} ${version}`
  (`scripts/tests/release-please-config.sh`).
- `scripts/release-notes.sh` turns a plain changelog body into one with an
  install section and an asset table ahead of it, and a re-run on a body
  that already carries the markers replaces the generated part without
  stacking a second header; an asset table built from checksums files of two
  different targets lists every line of both under their own target; a
  re-run on a body with `\r\n` line ends, as the GitHub web UI writes one,
  still finds the markers and keeps the release-please notes
  (`scripts/tests/release-notes.sh`: `first`, `rerun`, `two-targets`,
  `crlf`).
- A migration already on `main` cannot be edited, deleted or retyped (for
  instance replaced by a symlink), and a new one must be a regular file
  numbered higher than every migration already there — including one that
  landed through a squash after the checking branch forked, and one that
  collides with a same-numbered migration shipped under a different name
  (`scripts/tests/check-migrations.sh`: `reject-edit`, `reject-delete`,
  `accept-add`, `reject-low-number`, `reject-bad-name`,
  `reject-symlink-replace`, `reject-new-symlink`,
  `reject-landed-after-squash`, `reject-version-collision`). The guard has
  no exception: an edit or a deletion of a shipped migration fails in both
  directories (`reject-edit`, `reject-delete`, `telemetry-reject-edit`,
  `telemetry-reject-delete`).

## Known gap

This final squash invalidates existing databases. Delete the named database to recreate it.
No in-place repair is implemented. Every later schema change adds a migration.

The installer fails late and unprompted on an unsupported OS, showing the log
tail. No script test covers that path; it is proven only by the commits that
fixed it (`fix(scripts): keep --purge unprompted and fail late on an
unsupported OS`, `fix(scripts): show the log tail when an unsupported OS
fails the service step`).

## Sources

`scripts/install.sh`, `scripts/lib.sh`, `scripts/uninstall.sh`,
`scripts/make-signing-cert.sh`, `scripts/release-notes.sh`,
`scripts/check-migrations.sh`, `scripts/tests/check-migrations.sh`,
`scripts/openspec.sh`,
`scripts/tests/release-please-config.sh`,
`scripts/github-settings.sh`, `scripts/tests/github-settings.sh`,
`.github/settings/`, `.github/workflows/pr-title.yml`,
`.github/workflows/release.yml`, `.github/RELEASING.md`,
`.github/workflows/ci.yml`,
`.github/dependabot.yml`,
`crates/ariadne-store/src/lib.rs`,
`crates/ariadne-store/migrations/0001_init.sql`,
`crates/ariadne-daemon/src/resource.rs`, `crates/ariadne-daemon/src/main.rs`,
`crates/ariadne-cli/src/commands/daemon.rs`.

Local landing acceptance: `scripts/tests/githooks.sh main-push` proves full checks in the pushing worktree, no second checkout, and failure rejection.
`main-clean` proves untracked cleanup and ignored artifact retention.
`main-nested` proves nested repository retention, named refusal, and no check execution.
`main-dirty` and `main-staged` prove tracked change retention and refusal.
`main-not-head` proves outgoing commit validation.
`main-rewrite` proves history rewrite refusal.
`main-moved` and `main-changed` prove checks cannot accept a changed worktree.
`subject-validator` proves shared subject rules, including dependency updates through the validator and commit hook. `merge-message` proves the merge exception.
`main-merge` rejects main merge commits. Scoped push cases prove task-branch behavior.

### Graphical session access

Release installs and source builds skip all GUI operations without graphical
access. Linux accepts a nonempty DISPLAY or WAYLAND_DISPLAY, including forwarding.
Darwin requires the current user to own /dev/console and no SSH_CONNECTION,
SSH_CLIENT, or SSH_TTY indicator. Detection uses session indicators only.
A skip preserves the existing GUI, desktop registration, and validated manifest
records. The installer reports its reason in the step output and summary.
The --no-ui option and WebKitGTK requirement still apply.

Acceptance: `scripts/tests/install-linux.sh headless` and `source-headless`
prove that the CLI installs without GUI downloads, extraction, or npm operations.


### Explicit worker updates

Explicit program updates use spec 037, rules 70–74.
They drain admitted work, preserve user service definitions, and retain maintenance through service restart.
Updates share setup verification and durable installation checkpoints.
Staged daemon binaries report their maintenance protocol with --maintenance-protocol before configuration loading.
Unsupported replacements never replace installed binaries.
Failures restore scheduling when the existing worker passes its health check.
Acceptance: hosts.rs::updates_wait_for_idle_and_retry_without_replacing_installed_binaries.

### Worker program installation

SSH worker setup follows spec 037, rules 53–55 for the runtimes and provider CLIs of the selected agents, and for credentials.
It installs no ACP agent package (043, rule 61).
It uses user-owned installations and reports administrator prerequisites without privileged commands.
Selected repository population follows spec 037 and uses the resulting worker Git authentication.
Acceptance: `hosts.rs::setup_reports_custom_tools_without_executing_install_commands` and
`hosts.rs::selected_credentials_cross_ssh_without_entering_progress_and_retry_skips_the_copy`.

`hand-run-terminal` proves manual scoped checks start with terminal input and need no input from the user.
