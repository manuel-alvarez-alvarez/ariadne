# Install, service and release Specification

## Purpose

How Ariadne gets onto a machine, how it runs there, and how a version comes to
exist. Also the one rule that decides whether an existing database survives an
upgrade.

In scope:

- the installer and what it installs
- the user service
- release verification
- the release-please loop
- CI build caches
- the database migration policy

Out of scope:

- what the daemon does once it runs (`scheduler-attention-and-watchdogs`,
  `http-api-event-stream-and-usage`)

Known gaps:

- The final squash of the migrations invalidates existing databases. Delete the
  named database to recreate it. No in-place repair is implemented. Every later
  schema change adds a migration.
- No script test covers the failure of the installer on an unsupported OS (see
  "Failure on an unsupported system"). It is proven only by the commits that
  fixed it: `fix(scripts): keep --purge unprompted and fail late on an
  unsupported OS` and `fix(scripts): show the log tail when an unsupported OS
  fails the service step`.

## Requirements

### Requirement: SSH worker setup
SSH worker setup SHALL follow "Content of a skill push", "Escaping symbolic
link", "Start of a worker setup", "Fields of a setup request", "Archive of a
source build", "Probe before a transfer", "Install place of the binaries",
"Progress states" and "Storage of setup operations" in `hosts`.

#### Scenario: A new SSH worker
- **WHEN** a user sets up a worker over SSH
- **THEN** the setup behaves as those rules say

### Requirement: Installed binaries
`scripts/install.sh` SHALL install the binaries.

#### Scenario: An install
- **WHEN** a user runs the installer
- **THEN** the binaries are installed

### Requirement: User service of the daemon
`scripts/install.sh` SHALL register the daemon as a user service: launchd on
macOS, `systemd --user` on Linux.

#### Scenario: A Linux install
- **WHEN** the installer runs on Linux
- **THEN** the daemon is a `systemd --user` service

### Requirement: Installed completions
`scripts/install.sh` SHALL install the bash and zsh completions.

#### Scenario: An install
- **WHEN** a user runs the installer
- **THEN** bash and zsh complete `ariadne`

### Requirement: Installed desktop app
`scripts/install.sh` SHALL install the Ariadne Desktop app.

#### Scenario: An install with the app
- **WHEN** a user runs the installer
- **THEN** the desktop app is installed

### Requirement: WebKitGTK check
On Linux, the installer SHALL check for `libwebkit2gtk-4.1.so.0` when the app is
requested.

#### Scenario: A requested app on Linux
- **WHEN** the app is requested on Linux
- **THEN** the installer looks for the library

### Requirement: App skipped without WebKitGTK
With `libwebkit2gtk-4.1.so.0` missing, the installer SHALL skip only the app and
the GNOME registration.

#### Scenario: No WebKitGTK
- **WHEN** a release or a source install finds no WebKitGTK
- **THEN** the rest installs, and the app and GNOME registration do not

### Requirement: Install hints without WebKitGTK
With WebKitGTK missing, the installer SHALL give apt, dnf and pacman install
hints.

#### Scenario: No WebKitGTK
- **WHEN** the library is missing
- **THEN** the hints for the three package managers print

### Requirement: Reason of the app skip
With WebKitGTK missing, the installer SHALL include the reason of the skip in the
summary.

#### Scenario: A skipped app
- **WHEN** the app is skipped
- **THEN** the summary says why

### Requirement: Linux desktop archive
Linux releases SHALL supply `ariadne-desktop-<target>.tar.gz`, whose root contains
`ariadne-desktop` and `icon.png`.

#### Scenario: A release
- **WHEN** a Linux release is published
- **THEN** it has the archive with the two files

### Requirement: Verification of the desktop archive
The desktop archive SHALL be verified before extraction.

#### Scenario: A failed attestation
- **WHEN** the attestation of the archive is refused
- **THEN** nothing is extracted

### Requirement: Place of the Linux desktop binary
The installer SHALL install the desktop binary as `$PREFIX/ariadne-desktop`, mode
755.

#### Scenario: A Linux release install
- **WHEN** a Linux release install runs
- **THEN** the binary is at `$PREFIX/ariadne-desktop` with mode 755

#### Scenario: Uninstall
- **WHEN** a user uninstalls
- **THEN** the desktop files are removed

#### Scenario: No UI
- **WHEN** a user installs with `--no-ui`
- **THEN** no desktop app is installed

### Requirement: Linux source build of the app
A Linux source build SHALL disable bundling and install the plain binary.

#### Scenario: A source install
- **WHEN** a user installs from source on Linux
- **THEN** the plain desktop binary and its icon are installed

### Requirement: GNOME registration
On Linux the installer SHALL also register the installed app with GNOME: a
`~/.local/share/applications/dev.ariadne.ui.desktop` entry and an icon under
`~/.local/share/icons/hicolor`, taken from the `icon.png` of the tarball or, for a
source build, from `ui/src-tauri/icons/`.

#### Scenario: A release install
- **WHEN** the app is installed from a release
- **THEN** the entry and the icon of the tarball are there

### Requirement: Window class of the GNOME entry
The GNOME entry SHALL name the window that it belongs to (`StartupWMClass`, the
own basename of the installed app) (`desktop-app`). Without it the icon is right
in the app grid and generic in the dash: the grid reads the entry, the dash has
only the window.

#### Scenario: A running app
- **WHEN** the installed app runs
- **THEN** the dash shows its icon

### Requirement: UI packages of a source build
A source build SHALL install the packages of `ui/` and then of `ui/dashboard/`,
each with `npm ci` and a fall back to `npm install`, before `npm run tauri build`,
since the build compiles the dashboard.

#### Scenario: A tree with a dashboard
- **WHEN** the tree has `ui/dashboard/package.json`
- **THEN** its packages install after those of `ui/` and before the Tauri build

### Requirement: Failed dashboard install
When both commands fail in `ui/dashboard/`, the install SHALL stop and name it
with `--no-ui`.

#### Scenario: A failed dashboard
- **WHEN** `npm ci` and `npm install` fail there
- **THEN** the install stops and names `ui/dashboard` and `--no-ui`

### Requirement: Source tree with no dashboard
Without `ui/dashboard/package.json`, the dashboard step SHALL be skipped.

#### Scenario: No dashboard
- **WHEN** the file is absent
- **THEN** the step is skipped

### Requirement: Rerun of the installer
The installer SHALL be idempotent: safe to run again after an upgrade or a config
change, every step replacing what a previous run installed.

#### Scenario: A second run
- **WHEN** a user runs the installer again
- **THEN** each step replaces what the first run installed

### Requirement: Install record
What was installed where SHALL be recorded in `~/.ariadne/install.env`, which
`uninstall.sh` reads as a fixed list of inert `KEY=value` lines.

#### Scenario: An uninstall
- **WHEN** `uninstall.sh` runs
- **THEN** it reads the record, and runs none of it

### Requirement: Unsafe value in the installer
The installer SHALL refuse a manifest value that contains a quote, dollar sign,
backtick or newline.

#### Scenario: Shell syntax in a value
- **WHEN** a value has one of these characters
- **THEN** the installer refuses it

### Requirement: Unsafe record in the uninstaller
The uninstaller SHALL refuse malformed lines, duplicate or unknown keys, and unsafe
values before it removes anything.

#### Scenario: Shell syntax in the manifest
- **WHEN** the manifest has shell syntax
- **THEN** the uninstaller stops before it removes a file

#### Scenario: An unknown key
- **WHEN** the manifest has an unknown key
- **THEN** the uninstaller stops before it removes a file

### Requirement: Recorded build
The daemon SHALL record its build method, commit and uncommitted status at build
time.

#### Scenario: A built daemon
- **WHEN** a client reads the daemon
- **THEN** it knows how and from what commit it was built

### Requirement: Release repository of a release build
Release workflow builds SHALL set `ARIADNE_RELEASE_REPOSITORY` to the release
repository.

#### Scenario: A release install
- **WHEN** the daemon of a release runs
- **THEN** it records the release repository

### Requirement: Source build method
All other builds SHALL record their source checkout path and use the source build
method.

#### Scenario: A source build daemon on a new machine
- **WHEN** a source build daemon sets up a worker
- **THEN** the worker builds its commit

### Requirement: Version of worker setup
Worker setup SHALL default to the version of this daemon (`hosts`, "Default
source of a setup").

#### Scenario: A release daemon
- **WHEN** a release daemon sets up a worker
- **THEN** it installs the recorded release

### Requirement: Build of a named commit
A build with `ARIADNE_SOURCE_COMMIT` SHALL record that commit, no uncommitted
edits, and its own tree as the checkout.

#### Scenario: A build with the variable
- **WHEN** a build sets `ARIADNE_SOURCE_COMMIT`
- **THEN** it records that commit and no uncommitted edits

### Requirement: Packed commit of worker setup
Worker setup SHALL set `ARIADNE_SOURCE_COMMIT` when it builds a packed commit,
which has no Git directory (`hosts`, "Build directory and commit of a source
build").

#### Scenario: A packed commit
- **WHEN** worker setup builds a packed commit
- **THEN** it sets the variable

### Requirement: Source of the binaries
Binaries SHALL come from a GitHub release by default, and from a local build with
`--build-from-source`.

#### Scenario: A default install
- **WHEN** a user installs with no flag
- **THEN** the binaries come from a release

### Requirement: Directory of a local build
A local build SHALL be taken from the directory that cargo wrote it to,
`CARGO_TARGET_DIR` included: a checkout that builds elsewhere would otherwise
install the stale binaries that `target/release` still holds.

#### Scenario: A custom target directory
- **WHEN** `CARGO_TARGET_DIR` is set
- **THEN** the installer takes the binaries from it

### Requirement: Signature of macOS assets
macOS release assets SHALL be signed with the self-signed `Ariadne Code Signing`
certificate.

#### Scenario: A macOS release
- **WHEN** the release workflow builds for macOS
- **THEN** its assets are signed with that certificate

### Requirement: Provenance of release assets
All release assets SHALL carry a build provenance attestation.

#### Scenario: A release
- **WHEN** a release is published
- **THEN** each asset has an attestation

### Requirement: Verification of downloads
Every downloaded file SHALL be checked with `gh attestation verify` before anything
is installed.

#### Scenario: A vulnerable or missing verifier
- **WHEN** a verification constraint is not available, or the GitHub CLI is
  vulnerable
- **THEN** the installer stops before it installs a file

### Requirement: GitHub CLI version of the default flow
GitHub CLI 2.102.0 or later is a hard requirement, and the default flow SHALL
require it.

#### Scenario: An older GitHub CLI
- **WHEN** `gh` is older
- **THEN** the default install stops

### Requirement: Pinned workflow and tag
Every verification SHALL pin `$RELEASE_REPO/.github/workflows/release.yml` and
`refs/tags/$RESOLVED_TAG`. An attestation from another workflow or source ref
cannot pass.

#### Scenario: Another workflow
- **WHEN** an attestation comes from another workflow
- **THEN** the installer stops

#### Scenario: Another tag
- **WHEN** an attestation names another tag
- **THEN** the installer stops

### Requirement: Quarantine attribute
The macOS quarantine attribute SHALL be cleared from what is installed.

#### Scenario: A macOS install
- **WHEN** an asset is installed on macOS
- **THEN** it has no quarantine attribute

### Requirement: Numbered step output
The output of the installer SHALL be a numbered step list.

#### Scenario: A run
- **WHEN** the installer runs
- **THEN** it prints numbered steps

### Requirement: Log of noisy subcommands
Noisy subcommands SHALL write to `~/.ariadne/install.log`, shown only when a step
fails.

#### Scenario: A failed step
- **WHEN** a step fails
- **THEN** the log is shown

### Requirement: Verbose install
`--verbose` SHALL stream the noisy subcommands instead.

#### Scenario: Verbose
- **WHEN** a user gives `--verbose`
- **THEN** their output streams

### Requirement: Automated releases
Releases SHALL be automated end to end.

#### Scenario: A release
- **WHEN** a release is due
- **THEN** no hand step builds it

### Requirement: Release pull request
release-please SHALL keep one open `chore: release X.Y.Z` pull request that holds
the version bump and the changelog entry.

#### Scenario: The title pattern
- **WHEN** `release-please-config.json` is read
- **THEN** `pull-request-title-pattern` is `chore: release${component} ${version}`

### Requirement: Merge of the release pull request
A merge of the release pull request SHALL tag the version and publish the release.

#### Scenario: A merge
- **WHEN** the release pull request is merged
- **THEN** the version is tagged and the release published

### Requirement: Asset workflow on the tag
The asset workflow SHALL run on the **tag**, which makes the provenance attestation
name the tag as the origin of the assets.

#### Scenario: A new tag
- **WHEN** a release is tagged
- **THEN** the asset workflow runs on the tag

### Requirement: Builds before the signing certificate
On macOS, `npm ci`, the frontend build and the own Rust compile of the Tauri shell
SHALL all run before the release signing certificate is imported into a temporary
keychain, so that no install script and no `build.rs` ever runs with that keychain
unlocked.

#### Scenario: The build job
- **WHEN** the `build` job of `release.yml` is read
- **THEN** `npm ci`, the desktop compile and the build of `ariadne` and
  `ariadned` run before the certificate import

### Requirement: Use of the signing certificate
The certificate SHALL be imported only to bundle and sign the app that is already
built.

#### Scenario: The import
- **WHEN** the certificate is imported
- **THEN** only bundling and signing follow

### Requirement: Signed release programs
The workflow SHALL sign and verify the desktop app and both command-line binaries.

#### Scenario: A macOS release
- **WHEN** the workflow signs
- **THEN** it verifies the app and the two binaries

### Requirement: Removal of the temporary keychain
The workflow SHALL delete the temporary keychain right after signing and
verification, whether the job succeeds or fails, rather than at the end of the job.

#### Scenario: The order of the steps
- **WHEN** the `build` job is read
- **THEN** the keychain deletion runs right after the verification, before
  staging, attesting or uploading any asset

### Requirement: Conventional commits only
release-please SHALL see only conventional commits; anything else is silently
ignored, and neither moves the version nor appears in the notes.

#### Scenario: Another commit
- **WHEN** a commit is not conventional
- **THEN** it is not in the notes and moves no version

### Requirement: Place of the commit types
The allowed commit types SHALL live in `AGENTS.md` and nowhere else.

#### Scenario: Another document
- **WHEN** another document needs the list
- **THEN** it points to `AGENTS.md`

### Requirement: Breaking changes first
Release-please SHALL put automatic breaking changes first.

#### Scenario: A breaking change
- **WHEN** a release has a breaking change
- **THEN** it is first in the notes

### Requirement: Release note sections
The `changelog-sections` setting in `release-please-config.json` SHALL then add ✨
Features, 🐛 Bug fixes, ⚡ Performance and ⏪ Reverts.

#### Scenario: The order of the sections
- **WHEN** the config is read
- **THEN** the four sections are in that order

#### Scenario: A commit of the config
- **WHEN** a commit changes the config
- **THEN** the pre-commit hook runs its section test

### Requirement: Hidden commit types
The setting SHALL hide `docs`, `refactor`, `test`, `chore`, `style`, `build` and
`ci` from the notes.

#### Scenario: A docs commit
- **WHEN** a release has a `docs` commit
- **THEN** the notes do not have it

### Requirement: Major version on a breaking change
`feat!:` SHALL bump the major version.

#### Scenario: A breaking feature
- **WHEN** a `feat!:` commit lands
- **THEN** the next release is a new major version

### Requirement: Release 1.0.0
The release after this change SHALL be 1.0.0, set by a `Release-As: 1.0.0` footer
on the landed commit.

#### Scenario: The footer
- **WHEN** the landed commit has the footer
- **THEN** the next release is 1.0.0

### Requirement: No minor bump before major
The release config SHALL NOT have `bump-minor-pre-major`.

#### Scenario: The config
- **WHEN** the config is read
- **THEN** it has no `bump-minor-pre-major`

### Requirement: Linear history of main
Only main SHALL require linear history.

#### Scenario: A merge commit on main
- **WHEN** a main push has a merge commit
- **THEN** it is rejected

### Requirement: One squashed commit for each landing
Each task or PR SHALL land as one squashed Conventional Commit.

#### Scenario: A landed task
- **WHEN** a task lands
- **THEN** main gets one conventional commit

### Requirement: Direct pushes to main
A user MAY push directly to main, and SHALL NOT be required to use a pull request.

#### Scenario: A direct push
- **WHEN** a user pushes to main
- **THEN** the push is no error

### Requirement: No rewrite of main
Nobody SHALL force-push main or rewrite existing main history.

#### Scenario: A rewrite
- **WHEN** a push rewrites main
- **THEN** it is refused

### Requirement: Merge of main into published branches
Main SHALL be merged into published PR branches, and they are pushed normally.

#### Scenario: A published branch behind main
- **WHEN** a PR branch needs main
- **THEN** main is merged into it and pushed normally

### Requirement: Dependency commit subjects
The subject validator SHALL accept `chore(deps)` dependency updates,
breaking-change subjects included.

#### Scenario: A dependency update
- **WHEN** the validator or the commit hook gets a `chore(deps)` subject
- **THEN** it accepts it

### Requirement: Deps scope for chore only
The subject validator SHALL reserve `deps` for `chore`.

#### Scenario: Another type
- **WHEN** a subject is `fix(deps): x`
- **THEN** it is rejected

### Requirement: Empty subject
The subject validator SHALL reject an empty subject.

#### Scenario: No subject
- **WHEN** the subject is empty
- **THEN** it is rejected

### Requirement: Merge commits in the commit hook
The commit hook SHALL exempt actual merges.

#### Scenario: A merge
- **WHEN** a user commits a merge
- **THEN** the hook accepts its message

### Requirement: No exemption of titles
The reusable subject validator SHALL never exempt titles.

#### Scenario: A merge title
- **WHEN** a title looks like a merge message
- **THEN** the validator checks it all the same

### Requirement: Full checks of a main push
A main push SHALL run the full host-platform check set in the pushing worktree.

#### Scenario: A main push
- **WHEN** a user pushes main
- **THEN** the full checks run there, with no second checkout, and a failure
  rejects the push

### Requirement: Outgoing commit of a main push
For a main push, HEAD MUST equal the outgoing commit; otherwise, check out the
commit that you push.

#### Scenario: Another commit
- **WHEN** HEAD is not the outgoing commit
- **THEN** the push is refused

### Requirement: Tracked changes before checks
Tracked changes MUST be committed or stashed before the checks of a main push.

#### Scenario: A dirty or staged tree
- **WHEN** a tracked file has a change or a staged change
- **THEN** the change is kept and the push is refused

### Requirement: Cleanup of untracked paths
The hook SHALL remove untracked paths with `git clean -fd`, print them, and keep
ignored artifacts.

#### Scenario: An untracked file
- **WHEN** a main push finds an untracked file and ignored artifacts
- **THEN** it removes the file, prints it and keeps the artifacts

### Requirement: Nested repositories
The hook SHALL name each remaining untracked nested repository and refuse the push
before the checks.

#### Scenario: A nested repository
- **WHEN** an untracked nested repository stays
- **THEN** the hook names it, runs no check, and refuses

### Requirement: Removal of nested repositories by hand
Each named directory SHALL be moved or removed by hand: the hook never forces
deletion of nested repositories.

#### Scenario: A refused push
- **WHEN** the hook names a nested repository
- **THEN** it stays where it is

### Requirement: No reset of tracked files
The hook SHALL never reset tracked files.

#### Scenario: A tracked change
- **WHEN** a tracked file has a change
- **THEN** the hook leaves it

### Requirement: Change during checks
The hook SHALL refuse the push if HEAD or tracked files change during the checks.

#### Scenario: A moved HEAD
- **WHEN** HEAD moves during the checks
- **THEN** the push is refused

#### Scenario: A changed file
- **WHEN** a tracked file changes during the checks
- **THEN** the push is refused

### Requirement: Manual pre-push run
A manual pre-push run with terminal input SHALL start scoped checks without a wait
for input.

#### Scenario: A run in a terminal
- **WHEN** a user runs the hook by hand
- **THEN** the checks start at once

### Requirement: Checks of other branch pushes
Other branch pushes SHALL keep scoped checks.

#### Scenario: A task branch
- **WHEN** a user pushes a task branch
- **THEN** only the scoped checks run

### Requirement: CI before a squash merge
GitHub CI MUST pass before a GitHub squash merge.

#### Scenario: A pull request
- **WHEN** a pull request is merged with GitHub
- **THEN** its CI passed first

### Requirement: Versioned GitHub settings
GitHub settings SHALL be versioned in `.github/settings/`.

#### Scenario: A settings change
- **WHEN** a managed setting changes
- **THEN** the change is in `.github/settings/`

### Requirement: Squash merging on GitHub
On GitHub only squash merging SHALL be on, with the PR title as the squash subject,
and merged remote branches are deleted.

#### Scenario: A merged pull request
- **WHEN** a pull request merges
- **THEN** it is squashed with its title, and its branch is deleted

### Requirement: Ruleset of main
The `main` ruleset SHALL forbid deletion, non-fast-forward updates and merge
commits, have no bypass, and require no PR or status check.

#### Scenario: The ruleset
- **WHEN** the ruleset is read
- **THEN** it forbids those three and has no bypass

### Requirement: Apply of GitHub settings
`scripts/github-settings.sh apply` SHALL write only managed fields.

#### Scenario: An apply
- **WHEN** a user applies
- **THEN** only the managed fields and the `main` ruleset are written, and a
  missing ruleset is created

### Requirement: Verify of GitHub settings
`scripts/github-settings.sh verify` SHALL read and report differences.

#### Scenario: A drift
- **WHEN** a setting drifted
- **THEN** `verify` reports it and writes nothing

### Requirement: PR title workflow
The `PR title` workflow SHALL validate every title, edits included, with
`scripts/check-commit-subject.sh`.

#### Scenario: An edited title
- **WHEN** a title is edited or a pull request opened
- **THEN** the workflow validates it

### Requirement: Trigger of the PR title workflow
The `PR title` workflow SHALL use `pull_request_target`, so that a conflicted pull
request and a CI skip annotation do not suppress it.

#### Scenario: A conflicted pull request
- **WHEN** a pull request has a conflict
- **THEN** its title is still validated

### Requirement: Permissions of the PR title workflow
The `PR title` workflow SHALL run with read-only contents permission, check out
only the base SHA, and disable credential persistence.

#### Scenario: The checkout
- **WHEN** the workflow runs
- **THEN** it validates from the base checkout

### Requirement: Squashed init migration
The schema SHALL be one squashed init migration, `0001`.

#### Scenario: A fresh database
- **WHEN** a fresh database is created
- **THEN** it is seeded with every shipped skill on its own text
  (`skills-and-staffed-agents`)

#### Scenario: A reopen
- **WHEN** the database is opened again
- **THEN** no row that it holds is seeded again

#### Scenario: Agent flags
- **WHEN** nobody set flags for an agent
- **THEN** it is listed and launched with none (`agent-launch`)

### Requirement: Refusal of an unknown database
A database whose migration history records a version or a checksum that this
release does not ship SHALL be refused at open, with a sentence that names the file
to delete: shipped migrations never change, so such a database is recreated rather
than edited.

#### Scenario: A database from before the squash
- **WHEN** such a database is opened
- **THEN** the refusal names the file to delete

### Requirement: Database of the earlier chain
The migrations that had accumulated earlier were folded into `0001` in one final
squash; a database written on that chain SHALL be refused the same way, and that
loss is accepted.

#### Scenario: A database of the old chain
- **WHEN** it is opened
- **THEN** it is refused

### Requirement: New migration for each schema change
From then on every schema change SHALL add a new migration file.

#### Scenario: A schema change
- **WHEN** the schema changes
- **THEN** a new file holds the change

### Requirement: No edit of a shipped migration
No shipped migration, in either migrations directory, SHALL ever be edited or
deleted, and the guard has no exception.

#### Scenario: An edit or a deletion
- **WHEN** a change edits or deletes a shipped migration of either directory
- **THEN** the guard fails

### Requirement: Doctor on a refused database
`ariadne doctor` is the only thing still running when a database is refused, and
it SHALL explain the refusal (`command-line-interface`).

#### Scenario: A refused database
- **WHEN** the daemon does not start on its database
- **THEN** `doctor` says why

### Requirement: Open-file limit of the daemon
At startup, the daemon SHALL raise its soft open-file limit towards the hard limit,
capped at 4096, and log the old and new values. The cap matters on macOS, where
`setrlimit` refuses a value above `OPEN_MAX` when launchd reports an unlimited hard
limit.

#### Scenario: A low soft limit
- **WHEN** the daemon starts with a low soft limit
- **THEN** it raises the limit

### Requirement: Open-file limit of the services
The installed launchd and systemd services SHALL set the same soft limit, so that a
reinstall also protects an older daemon binary.

#### Scenario: The two definitions
- **WHEN** the installed definitions are read
- **THEN** both set the limit

### Requirement: Process type of the launchd service
The launchd service SHALL be installed with `ProcessType` `Interactive`. A job
without one is throttled to the utility level, which every agent that the daemon
starts inherits and cannot leave, so its builds and tests run on the efficiency
cores.

#### Scenario: The launchd service
- **WHEN** the service is installed
- **THEN** it runs as interactive work

### Requirement: No priority setting of systemd
The systemd service SHALL need no priority setting: a user service runs at the same
weight as the user's own session.

#### Scenario: A Linux service
- **WHEN** the systemd service runs
- **THEN** it has the weight of the user's session

### Requirement: Kill mode of the systemd unit
The systemd unit SHALL use `KillMode=process`, so that a daemon stop leaves tmux
relays running (`acp-runtime`, "Daemon stop with a relay").

#### Scenario: A daemon stop
- **WHEN** the Linux service stops the daemon
- **THEN** the relay processes stay

### Requirement: Signing identity script
`scripts/make-signing-cert.sh` SHALL create the self-signed "Ariadne Code Signing"
identity, on Darwin only: a key and a code-signing certificate made with `openssl`,
imported into the login keychain with `security import`.

#### Scenario: A first run
- **WHEN** no identity is there
- **THEN** the script creates it

### Requirement: Trust of the signing identity
The script SHALL trust the certificate for code signing with
`security add-trusted-cert`, which macOS gates behind its own one-time
authentication prompt, approved by hand.

#### Scenario: A real machine
- **WHEN** the script ran on a Mac
- **THEN** `security find-identity -v -p codesigning` lists the identity

### Requirement: Kept key and certificate
The key and certificate SHALL also be kept at `~/.ariadne/signing-cert`.

#### Scenario: A run
- **WHEN** the script creates the identity
- **THEN** the files are there

### Requirement: Second run of the certificate script
A second run that finds a valid identity SHALL export it again rather than replace
it, so that a lost `.p12` or a forgotten password is not a reason to change the
signature that every later build carries.

#### Scenario: A valid identity
- **WHEN** a second run finds it
- **THEN** it exports it again

### Requirement: Forced replacement of the identity
`--force` SHALL replace the identity regardless.

#### Scenario: A forced run
- **WHEN** a user gives `--force` with a valid identity
- **THEN** it is replaced

### Requirement: Invalid identity
A certificate that is present but not a valid identity SHALL be replaced even
without `--force`.

#### Scenario: An invalid identity
- **WHEN** the certificate is no valid identity
- **THEN** it is replaced

### Requirement: Secrets of the release workflow
The script SHALL print the three `gh secret set` commands that the secrets of the
release workflow are read from, or run them with `--set-secrets`.

#### Scenario: Without the flag
- **WHEN** a user runs the script
- **THEN** the three commands print

#### Scenario: With the flag
- **WHEN** a user gives `--set-secrets`
- **THEN** the three secrets are set

### Requirement: Signed source build
On macOS, `install.sh --build-from-source` SHALL sign `ariadne`, `ariadned` and the
Ariadne Desktop app with that identity when it is in the login keychain.

#### Scenario: A present identity
- **WHEN** the identity is in the keychain
- **THEN** the binaries are signed with it

### Requirement: Unsigned source build
`install.sh --build-from-source` SHALL still produce a complete, unsigned build
when the identity is not in the keychain.

#### Scenario: A missing identity
- **WHEN** the identity is missing
- **THEN** the install skips signing with a step note and does not fail

### Requirement: Body of the published release
The Release page that release-please publishes carries only the changelog entry,
and it SHALL NOT have install steps or an asset list.

#### Scenario: A fresh release
- **WHEN** release-please publishes
- **THEN** the body has the changelog entry only

### Requirement: Notes job
Once every target in the `build` job of `release.yml` has staged and uploaded its
`checksums-<target>.txt`, a `notes` job SHALL download every one of them, read the
current body of the release, and run
`scripts/release-notes.sh TAG BODY_FILE CHECKSUMS_FILE...` to print a new body.

#### Scenario: All targets done
- **WHEN** every target uploaded its checksums
- **THEN** the job prints a new body

### Requirement: Generated release body
The new body SHALL hold these parts in this order, wrapped in a pair of HTML
comment markers, followed by the release-please notes that `BODY_FILE` already held,
unchanged:

```
an install section naming `scripts/install.sh --version <tag>`
a table with one row for each line of every checksums file: the asset name as a
  download link, its target, and its SHA-256 digest
a compare link to the previous tag, when one is known from `BODY_FILE` or from
  `git`, in that order
```

#### Scenario: Two previous tags
- **GIVEN** `BODY_FILE` and `git` give different previous tags
- **WHEN** the script builds the compare link
- **THEN** it uses the tag of `BODY_FILE`

#### Scenario: A plain body
- **WHEN** the script gets a plain changelog body
- **THEN** the install section and the table come before it

#### Scenario: Two targets
- **WHEN** the checksums files are of two targets
- **THEN** the table lists every line of both under their own target

### Requirement: Line ends of the release body
`BODY_FILE` SHALL be read as `\r\n` or `\n`, since a body edited in the GitHub web
UI comes back with `\r\n`.

#### Scenario: A body with CRLF
- **WHEN** a re-run gets a body with `\r\n`
- **THEN** it finds the markers and keeps the release-please notes

### Requirement: Body with one marker
A body that holds one marker but not the other SHALL be refused rather than guessed
at.

#### Scenario: One marker
- **WHEN** a body has the start marker alone
- **THEN** the script refuses it

### Requirement: Write of the release body
The `notes` job SHALL write the result back with `gh release edit --notes-file`.

#### Scenario: A new body
- **WHEN** the script printed the body
- **THEN** the job writes it to the release

### Requirement: Rerun of the release notes
A re-run, by hand or because a tag already carries the markers, SHALL replace only
what is between them, so that the header and the table never stack a second time:
the script gives the same body when run twice on its own output.

#### Scenario: A second run
- **WHEN** the script runs on its own output
- **THEN** the body does not change and has one header

### Requirement: Triggers of the notes job
The `notes` job SHALL run under both `release: published` and `workflow_dispatch`,
the same as the `build` job that it depends on.

#### Scenario: A manual run
- **WHEN** the workflow is dispatched
- **THEN** the job runs after `build`

### Requirement: Wait for the old daemon
The stop of the daemon in the install scripts SHALL wait for launchd to drop a
label that it just told to bootout, and for a pid-file daemon that it just killed to exit, each up to about 30
seconds: `launchctl bootout` and a plain `kill` both return before the old process
is gone.

#### Scenario: A slow old job
- **WHEN** the old launchd job is slow to drop
- **THEN** the stop waits for it

### Requirement: Timeout of the wait
A wait of that stop that times out SHALL go on regardless, so that it never
fails the install.

#### Scenario: A timed-out wait
- **WHEN** the wait times out
- **THEN** the install goes on

### Requirement: Retry of the launchd bootstrap
`install.sh` SHALL retry a `launchctl bootstrap` that loses that race, up to 5
times, and fail the install only once the last try has also failed.

#### Scenario: A first bootstrap that loses the race
- **WHEN** the first `bootstrap` fails
- **THEN** the retry registers the service

### Requirement: Accepted pidfile value
A pidfile SHALL be accepted only when it holds decimal digits for a value above
one, both in the install scripts and in `ariadne daemon stop`.

#### Scenario: The value one
- **WHEN** a pidfile holds 1, `-1` or text
- **THEN** it is not accepted, and nothing is signalled

### Requirement: Invalid pidfile in the scripts
The scripts SHALL ignore invalid pidfile text before they can construct a `kill`
command.

#### Scenario: Invalid text in an uninstall
- **WHEN** the pidfile has invalid text
- **THEN** no `kill` is built

### Requirement: Invalid pidfile in the CLI
`ariadne daemon stop` SHALL reject invalid pidfile text before it can construct a
`kill` command, so that `-1` can never become a process-group signal.

#### Scenario: A negative value
- **WHEN** the pidfile holds `-1`
- **THEN** the CLI rejects it

### Requirement: Validation of manifest paths
Before an uninstall starts, the uninstaller SHALL validate every manifest path
against the location that the installer defines.

#### Scenario: A path outside its location
- **WHEN** a manifest path is outside it
- **THEN** it is refused

### Requirement: Expected locations of manifest paths
A prefix MUST match `--prefix`; completions, service files and GNOME files MUST
match the current user locations.

#### Scenario: Another prefix
- **WHEN** the prefix of the manifest does not match `--prefix`
- **THEN** the uninstall is refused

### Requirement: macOS desktop target
On macOS the desktop target MUST be a directory named `Ariadne.app` under
`/Applications` or `$HOME/Applications`, or one of the fixed legacy
`Ariadne Desktop.app` locations there.

#### Scenario: An unsafe app path
- **WHEN** the app path is another place
- **THEN** it is refused

#### Scenario: A legacy app path
- **WHEN** the path is a fixed legacy location
- **THEN** it is accepted

### Requirement: Removal of the legacy app bundle
Once the replacement app is in place, the installer SHALL remove a legacy bundle
before it replaces the manifest.

#### Scenario: An upgrade from the legacy name
- **WHEN** a legacy bundle is installed
- **THEN** it is removed after the new app is there

### Requirement: Linux desktop target
On Linux the desktop target MUST be the desktop binary under the expected prefix.

#### Scenario: Another target
- **WHEN** the target is another file
- **THEN** it is refused

### Requirement: Install with a different prefix
An install with a different prefix SHALL stop before it writes files, so that it
cannot leave stale binaries at the old prefix; the old prefix is uninstalled first.

#### Scenario: A new prefix
- **WHEN** an install names another prefix than the record
- **THEN** it stops before it writes

### Requirement: Guard of purge
`--purge` SHALL refuse an empty, root, home or relative `ARIADNE_HOME`.

#### Scenario: Home or root
- **WHEN** `ARIADNE_HOME` is the home directory or `/`
- **THEN** the purge is refused

### Requirement: Uninstall log name
The uninstaller SHALL create its log with `mktemp` rather than with a predictable
filename.

#### Scenario: A log
- **WHEN** an uninstall runs
- **THEN** its log has an unpredictable name

### Requirement: Migration guard script
`scripts/check-migrations.sh` SHALL enforce the rule of the shipped migrations
(see "No edit of a shipped migration") by machine rather than by convention
alone.

#### Scenario: An added migration
- **WHEN** a change adds a new migration
- **THEN** the guard accepts it

### Requirement: Base of the migration comparison
The guard SHALL compare `crates/ariadne-store/migrations/` on the latest commit of
`main` directly against HEAD, never their merge-base, so that a branch that forked
before a migration landed still sees it as shipped rather than as a fresh addition
that it is free to overwrite.

#### Scenario: A migration landed after the fork
- **WHEN** a migration landed through a squash after the branch forked
- **THEN** the guard sees it as shipped

### Requirement: Shipped migration paths
A path already on `main` MUST stay at the identical git mode and blob, which catches
an edit and a type change, such as a symlink swapped in for the file, alike.

#### Scenario: A symlink in place of a file
- **WHEN** a shipped migration is replaced by a symlink
- **THEN** the guard rejects it

### Requirement: New migration files
A new migration path MUST be a regular file named `NNNN_description.sql`, with a
version number greater than every migration that `main` already ships and than every
other new one in the same change.

#### Scenario: A low number
- **WHEN** a new file has a number that is not above the shipped ones
- **THEN** the guard rejects it

#### Scenario: A bad name or a new symlink
- **WHEN** a new path has a bad name or is a symlink
- **THEN** the guard rejects it

#### Scenario: A version collision
- **WHEN** a new number collides with a shipped one under another name
- **THEN** the guard rejects it

### Requirement: Runs of the migration guard
Pull-request CI and the pre-push hook SHALL run the identical guard command.

#### Scenario: A pull request and a push
- **WHEN** either checks migrations
- **THEN** both run the same command

### Requirement: Dependabot entries
`.github/dependabot.yml` SHALL check five entries weekly: `cargo` at the repository
root, `cargo` in `ui/src-tauri`, `npm` in `ui/`, a second `npm` in `ui/dashboard/`
(so the two packages open separate pull requests), and `github-actions` at the root.

#### Scenario: The file
- **WHEN** the file is read
- **THEN** it has exactly five `updates` entries, each with one `directory` and a
  weekly schedule

### Requirement: Dependabot groups
Each Dependabot entry SHALL group its own minor and patch bumps into one pull
request and its own major bumps into a second.

#### Scenario: The groups
- **WHEN** an entry is read
- **THEN** it has one group for `minor` and `patch` and one for `major`, and none
  has `applies-to`

### Requirement: Dependabot security updates
Security updates SHALL NOT be grouped: each advisory opens its own pull request.

#### Scenario: An advisory
- **WHEN** an advisory arrives
- **THEN** it opens its own pull request

### Requirement: Dependabot commit prefix
Every commit that Dependabot writes SHALL carry the `chore(deps)` prefix, which
the release notes already hide and which moves no version (see "Hidden commit
types"), so that a dependency bump alone never triggers a release.

#### Scenario: A bump alone
- **WHEN** only dependency bumps land
- **THEN** no release is triggered

### Requirement: Dependabot proposals only
Dependabot SHALL only propose a bump.

#### Scenario: A new version
- **WHEN** a dependency has a new version
- **THEN** Dependabot opens a pull request and merges nothing

### Requirement: Audit failures of CI
`cargo audit` and `npm run check:audit` in `ci.yml` SHALL still fail a build on an
advisory.

#### Scenario: An advisory
- **WHEN** a dependency has an advisory
- **THEN** the build fails

### Requirement: Cargo caches of CI
CI SHALL cache Cargo downloads and dependency artifacts separately for the Rust
workspace and the Tauri workspace on each OS.

#### Scenario: The cache keys
- **WHEN** the cache steps are read
- **THEN** they keep separate OS and workspace keys

### Requirement: Writers of the Cargo caches
Only `main` SHALL save these caches; pull requests restore them.

#### Scenario: A pull request
- **WHEN** CI runs for a pull request
- **THEN** it restores the caches and saves none

### Requirement: sccache of the Rust job
The Rust job SHALL additionally use `sccache` with the GitHub Actions backend and
incremental compilation disabled, to reuse unchanged workspace library
compilations.

#### Scenario: Both matrix legs
- **WHEN** the Rust job runs
- **THEN** each leg configures `sccache` before any build, with incremental
  compilation disabled

### Requirement: Access of the sccache backend
The `sccache` backend SHALL be read-write on `main` and read-only on pull requests.

#### Scenario: A pull request
- **WHEN** the job runs for a pull request
- **THEN** it writes nothing to the cache

### Requirement: Report of sccache
The last step of the Rust job SHALL report the hits and misses.

#### Scenario: The end of the job
- **WHEN** the job ends
- **THEN** it prints hits and misses

### Requirement: Cache of the Tauri job
Tauri SHALL use only the Cargo cache.

#### Scenario: The Tauri job
- **WHEN** it runs
- **THEN** it uses no `sccache`

### Requirement: npm cache of the UI job
The UI SHALL cache npm downloads against `ui/package-lock.json` and always run
`npm ci`.

#### Scenario: A cache hit
- **WHEN** the npm cache hits
- **THEN** `npm ci` still runs

### Requirement: No skipped step on a cache hit
A cache hit SHALL never skip a build, test, lint or audit step.

#### Scenario: A full cache hit
- **WHEN** every cache hits
- **THEN** all checks run

### Requirement: Maintenance lifecycle of portable workers
Portable worker configuration SHALL use the maintenance lifecycle of "Portable
settings push", "Skipped custom agents apart from registry agents", "File of
accepted settings", "Snapshot of admitted tasks", "Pending restart state" and
"Detection of configuration changes" in `hosts`.

#### Scenario: A changed worker configuration
- **WHEN** a worker takes a new configuration
- **THEN** it follows that lifecycle

### Requirement: Supervision of installed services
Installed services SHALL keep supervision across process replacement.

#### Scenario: A replaced process
- **WHEN** the process of a service is replaced
- **THEN** the service manager still supervises it

### Requirement: Lifecycle of directly launched workers
Directly launched workers SHALL use the same lifecycle without a service
installation.

#### Scenario: A worker with no service
- **WHEN** a directly launched worker takes a new configuration
- **THEN** it follows the same lifecycle

### Requirement: Second daemon on one home
A daemon SHALL refuse to start while another daemon answers on the socket of its
home.

#### Scenario: A start beside a daemon
- **WHEN** a daemon answers on the socket
- **THEN** the second start exits with an error

### Requirement: Check before the databases
The daemon SHALL check for another daemon before it opens either database, so that
it never migrates one under the daemon that runs.

#### Scenario: A refused start
- **WHEN** the start is refused
- **THEN** it creates neither database

### Requirement: Listeners on shutdown
On SIGTERM or SIGINT the daemon SHALL close its listeners.

#### Scenario: A SIGTERM
- **WHEN** the daemon gets SIGTERM
- **THEN** its listeners close

### Requirement: Event streams on shutdown
On SIGTERM or SIGINT the daemon SHALL end every open `text/event-stream` response.

#### Scenario: A client that still listens
- **WHEN** SIGTERM arrives with an open event stream
- **THEN** the stream ends and the daemon stops

### Requirement: Drain of open requests
On shutdown other open requests then have 10 seconds to finish, and the daemon
SHALL drop a connection that is still open after that.

#### Scenario: A request that never finishes
- **WHEN** a request never finishes
- **THEN** it holds the drain only for its bound

### Requirement: Pid in health
`GET /v1/health` SHALL carry the `pid` of the process that answers.

#### Scenario: A later daemon
- **WHEN** a later daemon answers health
- **THEN** it gives its own pid

### Requirement: Removal of the socket file
On exit the daemon SHALL remove the socket file only while it is still the file
that it bound.

#### Scenario: A socket of a later daemon
- **WHEN** a later daemon bound the path
- **THEN** the stopping daemon leaves it

### Requirement: Removal of the pidfile
On exit the daemon SHALL remove the pidfile only while it still holds its own pid.

#### Scenario: A pidfile of a later daemon
- **WHEN** the pidfile holds another pid
- **THEN** the daemon leaves it

### Requirement: Files of a later daemon
A daemon that started after this one closed its listeners SHALL keep both files.

#### Scenario: A quick restart
- **WHEN** a new daemon starts while the old one drains
- **THEN** its socket and pidfile stay

### Requirement: OpenSpec validation
`scripts/openspec.sh validate --all --strict` SHALL validate the tree under
`openspec/`.

#### Scenario: A failed validation in a push
- **WHEN** the validation fails
- **THEN** the hook fails

### Requirement: Pushes that validate the OpenSpec tree
The pre-push hook SHALL run the validator for a push that changes that tree or the
script, for each main push and with `--all`. A path that moves out of that tree
counts as a change.

#### Scenario: An OpenSpec change alone
- **WHEN** a push changes `openspec/` or `scripts/openspec.sh` and no other area
- **THEN** the hook runs the validator and no other check

#### Scenario: A moved file
- **WHEN** a file moves out of `openspec/`
- **THEN** the validator runs

#### Scenario: A main push and all
- **WHEN** main is pushed or `--all` is given
- **THEN** the validator runs

### Requirement: Tree of a push
For a push, the hook SHALL validate the tree of the outgoing commit.

#### Scenario: A different working copy
- **WHEN** the working copy differs from the outgoing commit
- **THEN** the hook reads the commit

### Requirement: Tree of a manual validation
Run by hand, the pre-push hook SHALL validate the working copy.

#### Scenario: A hand run
- **WHEN** a user runs the pre-push hook by hand
- **THEN** it validates the working copy

### Requirement: OpenSpec validation in CI
CI SHALL run the validator on each pull request and on each push to `main`.

#### Scenario: A pull request
- **WHEN** CI runs for a pull request
- **THEN** it validates the tree

### Requirement: Pinned OpenSpec CLI
The script SHALL pin the version of the OpenSpec CLI and run it through `npx`, so
that a host needs Node and no global install.

#### Scenario: A call
- **WHEN** the script runs
- **THEN** `npx` gets the pinned version

### Requirement: Telemetry of the OpenSpec CLI
The script SHALL turn the telemetry of the CLI off on each call.

#### Scenario: A call
- **WHEN** the script runs
- **THEN** the telemetry is off

### Requirement: OpenSpec skills of a new checkout
The `post-checkout` hook SHALL write the OpenSpec skills of Claude, Codex and
Antigravity into the checkout, so that a new worktree has them with no other
command.

#### Scenario: A new worktree
- **WHEN** a user runs `git worktree add`
- **THEN** the new worktree has the OpenSpec skills of the three agents, its
  `git status` is clean, and the CLI runs with the telemetry off

#### Scenario: A commit from before the hook
- **WHEN** a worktree is added at a commit from before the hook
- **THEN** it gets no file and no message

### Requirement: Skill folders of the agents
Codex and Antigravity SHALL read the skills from `.agents/skills`, and Claude
SHALL read links in `.claude/skills`.

#### Scenario: A generation
- **WHEN** the skills are generated
- **THEN** they are in `.agents/skills`, and `.claude/skills` links to them

### Requirement: No OpenSpec command files
The pinned CLI SHALL write no command files.

#### Scenario: A generation
- **WHEN** the skills are generated
- **THEN** no command file is written

### Requirement: Names of the generated skills
Each name SHALL be `openspec` or start with `openspec-`, so that none takes the
name of a skill that Ariadne ships.

#### Scenario: The names
- **WHEN** the generated skills are listed
- **THEN** each is `openspec` or starts with `openspec-`

### Requirement: Generated skills ignored by git
Git SHALL ignore the generated skills, and no tracked path changes.

#### Scenario: A clean status
- **WHEN** the skills are generated
- **THEN** `git status` is clean

### Requirement: No generation for a current checkout
A checkout that has the files of the pinned version SHALL start no generation,
nor does a checkout of single files.

#### Scenario: A current checkout
- **WHEN** a current checkout is checked out again
- **THEN** no generation starts

#### Scenario: A lost file or a new pin
- **WHEN** a generated file is lost or the pinned version changes
- **THEN** a generation starts

#### Scenario: A checkout of one file
- **WHEN** a user checks out one file
- **THEN** nothing runs

### Requirement: No link to an absent skill
Claude SHALL get no link to a skill that is not there.

#### Scenario: An absent skill
- **WHEN** a skill is not there
- **THEN** `.claude/skills` gets no link to it

### Requirement: Paths that a generation replaces
Generation SHALL replace a path only while it holds what an earlier generation
wrote there: a tracked path, in any case of its name, and a path of the user's or
of Ariadne's, stay as they are, also when they took the place of a generated one.

#### Scenario: Skills of other owners
- **WHEN** a tracked skill, a skill of another name or a skill that no generation
  wrote is there, also one that took the place of a generated one
- **THEN** it stays as it is

#### Scenario: A branch that tracks a generated path
- **WHEN** a branch tracks a generated path, also under a name in another case
- **THEN** its text stays, the checkout stays current, and the skill comes back
  later

### Requirement: Linked skill folder
Where `.agents`, `.claude` or their `skills` folder is a link, nothing SHALL be
written.

#### Scenario: A tracked link
- **WHEN** a tracked link is in the way
- **THEN** its target does not change

### Requirement: Deadline of a generation
The hook SHALL stop a generation and every process under it after 30 s
(`OPENSPEC_TOOLS_TIMEOUT`, in seconds), with KILL for a process that ignores TERM.

#### Scenario: A generation that hangs
- **WHEN** a generation hangs
- **THEN** it ends at the deadline with every process under it

#### Scenario: A child that ignores TERM
- **WHEN** a child of the generation ignores TERM
- **THEN** it does not outlive the hook

### Requirement: Checkout after a failed generation
A failed generation SHALL NOT fail the checkout.

#### Scenario: A failure
- **WHEN** a generation fails
- **THEN** the checkout succeeds

### Requirement: Message of a failed generation
On a failed generation the hook SHALL print one line that names
`scripts/openspec-tools.sh`, which generates the files by hand.

#### Scenario: A failure
- **WHEN** a generation fails
- **THEN** one line names the script

### Requirement: Checkout that runs the hook
`git worktree add` runs the hook of the checkout that it starts from, so that
checkout MUST hold the hook and MUST NOT be bare.

#### Scenario: A new worktree
- **WHEN** `git worktree add` starts from a checkout with the hook that is not bare
- **THEN** that hook runs

### Requirement: Generation by hand
In each other case, the script SHALL be run by hand.

#### Scenario: A checkout without the hook
- **WHEN** the starting checkout is bare or does not hold the hook
- **THEN** a run of the script by hand generates the files

### Requirement: Update check report
`ariadne update check` SHALL report the selected installation, the installed
version, the release repository and the latest stable tag.

#### Scenario: No daemon
- **WHEN** a user checks with no daemon running
- **THEN** it identifies the local installation

#### Scenario: The repository record
- **WHEN** a release or a source install recorded its repository
- **THEN** the check names it

### Requirement: Results of an update check
`update check` SHALL distinguish current versions, missing releases, missing assets
and check errors.

#### Scenario: Each result
- **WHEN** the releases are in each of these states
- **THEN** the check says which

### Requirement: Default installation of an update
The local installation SHALL be the default of the update commands.

#### Scenario: No host
- **WHEN** a user gives no `--host`
- **THEN** the local installation is checked

### Requirement: Host of an update check
`--host NAME` SHALL select a host on the controller.

#### Scenario: A named host
- **WHEN** a user gives `--host`
- **THEN** that host is checked

### Requirement: Update check on an explicit endpoint
An explicit endpoint alone SHALL permit a version check and give manual upgrade
guidance.

#### Scenario: A direct endpoint
- **WHEN** a user checks an endpoint
- **THEN** it has release information and manual upgrade guidance

### Requirement: Update install
`ariadne update install` SHALL install a newer stable release on the supported
macOS and Linux targets.

#### Scenario: A newer release
- **WHEN** a newer stable release exists
- **THEN** the command installs it

### Requirement: Tag of an update
`--tag` SHALL require the tag that the check found.

#### Scenario: Another tag
- **WHEN** `--tag` names another tag than the check found
- **THEN** the install is refused

### Requirement: Paths of the local updater
The local updater SHALL use the prefix and app path of `install.env`.

#### Scenario: A custom prefix
- **WHEN** the record has a custom prefix
- **THEN** the update goes there

### Requirement: Release repository of an older record
For an older installer record, the updater SHALL be able to use the release
repository that the build recorded.

#### Scenario: A record with no repository
- **WHEN** an older record has no repository
- **THEN** the updater uses the repository of the build

### Requirement: Source and unmanaged installations
Source and unmanaged installations SHALL use their original installation method.

#### Scenario: A source installation
- **WHEN** a user updates it
- **THEN** it uses the source method

### Requirement: Staging before replacement
The local updater SHALL stage the CLI, the daemon and the recorded desktop app
before replacement.

#### Scenario: An update
- **WHEN** an update runs
- **THEN** all are staged before any file is replaced

### Requirement: Verification of staged archives
GitHub CLI SHALL verify each selected archive against the repository, the release
workflow and the tag.

#### Scenario: A failed verification
- **WHEN** a verification fails
- **THEN** the installation and admission stay

### Requirement: Failure of an asset
An asset failure SHALL leave the installed files and admission unchanged.

#### Scenario: A missing asset
- **WHEN** an asset fails
- **THEN** nothing changes

### Requirement: Admission during an update
The daemon SHALL hold admission until active work drains.

#### Scenario: Active work
- **WHEN** work is active during an update
- **THEN** the update waits for the drain

### Requirement: End of update maintenance
The updater SHALL release maintenance after the restarted daemon passes health and
version checks.

#### Scenario: A good restart
- **WHEN** the new daemon passes both checks
- **THEN** maintenance is released

### Requirement: Failure before the restart
Before the restart begins, a failure SHALL trigger an attempt to restore the
previous files and resume scheduling.

#### Scenario: A failed replacement
- **WHEN** a step fails before the restart
- **THEN** the previous files are restored and scheduling resumes

### Requirement: Failure after the restart
Once the restart begins, a failure SHALL keep the replacement programs and leave
admission closed, because the daemon may have migrated the database.

#### Scenario: A failed new daemon
- **WHEN** the new daemon fails its check
- **THEN** the new programs stay and admission stays closed

### Requirement: Repair after a failed restart
After such a failure, the daemon SHALL be repaired with the new release, its health
checked, and then `ariadne daemon maintenance --active false` run.

#### Scenario: A repaired daemon
- **WHEN** the repaired daemon is healthy
- **THEN** the user releases maintenance by that command

### Requirement: Updates of SSH hosts
Named SSH hosts SHALL use the worker flow of `hosts`.

#### Scenario: A named host
- **WHEN** a user updates a named SSH host
- **THEN** the worker flow runs

### Requirement: Updates from the desktop app
The desktop app SHALL use `desktop-app` for its updates.

#### Scenario: An update in the app
- **WHEN** a user updates from the desktop app
- **THEN** it follows that spec

### Requirement: No graphical operations without access
Release installs and source builds SHALL skip all GUI operations without graphical
access.

#### Scenario: A headless release install
- **WHEN** a release install has no graphical access
- **THEN** the CLI installs with no GUI download or extraction

#### Scenario: A headless source install
- **WHEN** a source install has no graphical access
- **THEN** the CLI installs with no npm operation

### Requirement: Graphical access on Linux
Linux SHALL accept a nonempty `DISPLAY` or `WAYLAND_DISPLAY` as graphical access,
forwarding included.

#### Scenario: A forwarded display
- **WHEN** `DISPLAY` is set by forwarding
- **THEN** the GUI installs

### Requirement: Graphical access on macOS
Darwin SHALL require the current user to own `/dev/console` and no
`SSH_CONNECTION`, `SSH_CLIENT` or `SSH_TTY` indicator.

#### Scenario: An SSH session
- **WHEN** an install runs over SSH on a Mac
- **THEN** it has no graphical access

### Requirement: Indicators of graphical access
The detection of graphical access SHALL use session indicators only.

#### Scenario: A detection
- **WHEN** the installer looks for graphical access
- **THEN** it reads the session indicators

### Requirement: GUI data that a skip keeps
A skip of the GUI SHALL keep the existing GUI, the desktop registration and the
validated manifest records.

#### Scenario: A headless upgrade
- **WHEN** a machine with the app is upgraded without graphical access
- **THEN** the app, its registration and its records stay

### Requirement: Reason of a GUI skip
The installer SHALL report the reason of a GUI skip in the step output and the
summary.

#### Scenario: A skip
- **WHEN** the GUI is skipped
- **THEN** both say why

### Requirement: Other conditions of the app
The `--no-ui` option and the WebKitGTK requirement SHALL still apply.

#### Scenario: No UI with a display
- **WHEN** a user gives `--no-ui` with a display
- **THEN** no app is installed

### Requirement: Explicit worker updates
Explicit program updates of a worker SHALL use "Update route", "Reuse of setup
parts in updates", "Upgrade only in an explicit update", "Release after a
successful update" and "Update commands" in `hosts`.

#### Scenario: A worker update
- **WHEN** a user updates a worker
- **THEN** it follows those rules

### Requirement: Drain of a worker update
A worker update SHALL drain admitted work.

#### Scenario: A busy worker
- **WHEN** an update starts on a busy worker
- **THEN** it waits for idle

#### Scenario: A retry
- **WHEN** an update is retried
- **THEN** it replaces no installed binary before the worker is idle

### Requirement: Service definitions of a worker update
A worker update SHALL preserve the user service definitions.

#### Scenario: A custom service
- **WHEN** a worker is updated
- **THEN** its service definition stays

### Requirement: Maintenance through a restart
A worker update SHALL keep maintenance through the service restart.

#### Scenario: A restart
- **WHEN** the service restarts during the update
- **THEN** maintenance stays on

### Requirement: Checkpoints of a worker update
Updates SHALL share the setup verification and the durable installation
checkpoints.

#### Scenario: An interrupted update
- **WHEN** an update is interrupted
- **THEN** it continues from its checkpoints

### Requirement: Report of the maintenance protocol
A staged daemon binary SHALL report its maintenance protocol with
`--maintenance-protocol` before it loads its configuration.

#### Scenario: A staged binary
- **WHEN** the updater asks a staged daemon
- **THEN** it answers before it reads the configuration

### Requirement: Unsupported replacement
An unsupported replacement SHALL never replace installed binaries.

#### Scenario: An unsupported protocol
- **WHEN** the staged binary is unsupported
- **THEN** the installed binaries stay

### Requirement: Scheduling after a failed update
A failure of a worker update SHALL restore scheduling when the existing worker
passes its health check.

#### Scenario: A healthy old worker
- **WHEN** an update fails and the old worker is healthy
- **THEN** scheduling resumes

### Requirement: Runtimes of a set-up worker
SSH worker setup SHALL follow "Tools that selections install", "Credential
references" and "GitHub authentication of selected tooling" in `hosts` for the
runtimes and provider CLIs of the selected agents, and for credentials.

#### Scenario: Selected credentials
- **WHEN** selected credentials cross SSH
- **THEN** they do not enter the progress, and a retry skips the copy

### Requirement: No ACP agent package in setup
SSH worker setup SHALL NOT install an ACP agent package (`agent-install`, "No
ACP agent package in setup").

#### Scenario: A set-up worker
- **WHEN** setup runs
- **THEN** it installs no ACP agent package

### Requirement: User-owned installations of setup
Worker setup SHALL use user-owned installations.

#### Scenario: A tool install
- **WHEN** setup installs a program
- **THEN** the user owns it

### Requirement: Administrator prerequisites
Worker setup SHALL report administrator prerequisites without privileged commands.

#### Scenario: A custom tool
- **WHEN** a tool needs an administrator
- **THEN** setup reports it and runs no install command

### Requirement: Repository population of setup
The population of the selected repositories SHALL follow `hosts` and use the Git
authentication of the worker.

#### Scenario: A selected repository
- **WHEN** setup populates it
- **THEN** it uses the Git authentication of the worker

### Requirement: Failure on an unsupported system
On an unsupported OS, the installer SHALL fail late and unprompted, and show the
log tail.

#### Scenario: An unsupported OS
- **WHEN** the installer runs on another OS
- **THEN** it fails at the service step with no prompt and shows the log tail

### Requirement: OpenSpec change of a feat pull request
CI SHALL fail one check for a pull request whose title has the type `feat`, with
or without a scope or `!`, and which adds, renames, copies or edits no file under
`openspec/changes/`, the archive included. The failure SHALL name the fix.

#### Scenario: A feat with no change
- **WHEN** a `feat` pull request touches no file under `openspec/changes/`
- **THEN** the check fails and says to commit the change folder

#### Scenario: A feat that edits a change
- **WHEN** a `feat` pull request only edits `openspec/changes/<name>/tasks.md`
- **THEN** the check passes

#### Scenario: A feat that only deletes
- **WHEN** a `feat` pull request only deletes files under `openspec/changes/`
- **THEN** the check fails

#### Scenario: A feat with an archived change
- **WHEN** a `feat` pull request adds a file under `openspec/changes/archive/`
- **THEN** the check passes

#### Scenario: Another type
- **WHEN** a pull request has another type, such as `chore` or `fix`
- **THEN** the check passes

### Requirement: Runs of the feat change check
The check of a `feat` pull request SHALL run again after a push and after a title
edit.

#### Scenario: A title edit
- **WHEN** a title changes from `fix` to `feat`
- **THEN** the check runs again

### Requirement: Safety of the feat change check
The check of a `feat` pull request SHALL NOT run code of the pull request with a
token that can write.

#### Scenario: A pull request that edits the check
- **WHEN** a pull request changes the check script
- **THEN** the check runs the script of the base branch, with a read-only token

### Requirement: No Node from the installer
The installer SHALL install no Node, and SHALL NOT fail on a host that has none.
Only the pinned OpenSpec needs it (`specification-tools`, "Pinned OpenSpec"),
and `ariadne doctor` reports a host without it (`specification-tools`, "Node
check of doctor").

#### Scenario: A host with no Node
- **WHEN** the installer runs on a host with no `node`
- **THEN** it ends as on a host with one, and it installs no `node`
