# Rules of install-service-and-release

Each row maps a rule of `specs/016-install-service-and-release.md` to the requirements of
`openspec/specs/install-service-and-release/spec.md` that hold it. The main requirement of
the rule comes first. A requirement that two rules state is in the row of each
one.

| Old rule | Requirements |
| --- | --- |
| Scope | SSH worker setup |
| 1 | Installed binaries<br>User service of the daemon<br>Installed completions<br>Installed desktop app<br>WebKitGTK check<br>App skipped without WebKitGTK<br>Install hints without WebKitGTK<br>Reason of the app skip<br>Linux desktop archive<br>Verification of the desktop archive<br>Place of the Linux desktop binary<br>Linux source build of the app<br>GNOME registration<br>Window class of the GNOME entry<br>UI packages of a source build<br>Failed dashboard install<br>Source tree with no dashboard |
| 2 | Rerun of the installer<br>Install record<br>Unsafe value in the installer<br>Unsafe record in the uninstaller |
| 3 | Recorded build<br>Release repository of a release build<br>Source build method<br>Version of worker setup<br>Build of a named commit<br>Packed commit of worker setup<br>Source of the binaries<br>Directory of a local build<br>Signature of macOS assets<br>Provenance of release assets<br>Verification of downloads<br>GitHub CLI version of the default flow<br>Pinned workflow and tag<br>Quarantine attribute |
| 4 | Numbered step output<br>Log of noisy subcommands<br>Verbose install |
| 5 | Automated releases<br>Release pull request<br>Merge of the release pull request<br>Asset workflow on the tag<br>Builds before the signing certificate<br>Use of the signing certificate<br>Signed release programs<br>Removal of the temporary keychain |
| 6 | Conventional commits only<br>Place of the commit types<br>Breaking changes first<br>Release note sections<br>Hidden commit types |
| 7 | Major version on a breaking change<br>Release 1.0.0<br>No minor bump before major |
| 8 | Linear history of main<br>One squashed commit for each landing<br>Direct pushes to main<br>No rewrite of main<br>Merge of main into published branches<br>Dependency commit subjects<br>Deps scope for chore only<br>Empty subject<br>Merge commits in the commit hook<br>No exemption of titles<br>Full checks of a main push<br>Outgoing commit of a main push<br>Tracked changes before checks<br>Cleanup of untracked paths<br>Nested repositories<br>Removal of nested repositories by hand<br>No reset of tracked files<br>Change during checks<br>Manual pre-push run<br>Checks of other branch pushes<br>CI before a squash merge<br>Versioned GitHub settings<br>Squash merging on GitHub<br>Ruleset of main<br>Apply of GitHub settings<br>Verify of GitHub settings<br>PR title workflow<br>Trigger of the PR title workflow<br>Permissions of the PR title workflow<br>Release pull request |
| 9 | Squashed init migration<br>Refusal of an unknown database<br>Database of the earlier chain<br>New migration for each schema change<br>No edit of a shipped migration |
| 10 | Doctor on a refused database |
| 11 | Open-file limit of the daemon<br>Open-file limit of the services |
| 12 | Process type of the launchd service<br>No priority setting of systemd<br>Kill mode of the systemd unit |
| 13 | Signing identity script<br>Trust of the signing identity<br>Kept key and certificate<br>Second run of the certificate script<br>Forced replacement of the identity<br>Invalid identity<br>Secrets of the release workflow<br>Signed source build<br>Unsigned source build |
| 14 | Body of the published release<br>Notes job<br>Generated release body<br>Line ends of the release body<br>Body with one marker<br>Write of the release body<br>Rerun of the release notes<br>Triggers of the notes job |
| 15 | Wait for the old daemon<br>Timeout of the wait<br>Retry of the launchd bootstrap |
| 16 | Accepted pidfile value<br>Invalid pidfile in the scripts<br>Invalid pidfile in the CLI |
| 17 (first) | Validation of manifest paths<br>Expected locations of manifest paths<br>macOS desktop target<br>Removal of the legacy app bundle<br>Linux desktop target<br>Install with a different prefix<br>Guard of purge<br>Uninstall log name |
| 18 | Migration guard script<br>Base of the migration comparison<br>Shipped migration paths<br>New migration files<br>Runs of the migration guard |
| 17 (second) | Dependabot entries<br>Dependabot groups<br>Dependabot security updates<br>Dependabot commit prefix<br>Dependabot proposals only<br>Audit failures of CI |
| 19 | Cargo caches of CI<br>Writers of the Cargo caches<br>sccache of the Rust job<br>Access of the sccache backend<br>Report of sccache<br>Cache of the Tauri job<br>npm cache of the UI job<br>No skipped step on a cache hit |
| 20 | Maintenance lifecycle of portable workers<br>Supervision of installed services<br>Lifecycle of directly launched workers |
| 21 | Second daemon on one home<br>Check before the databases<br>Listeners on shutdown<br>Event streams on shutdown<br>Drain of open requests<br>Pid in health<br>Removal of the socket file<br>Removal of the pidfile<br>Files of a later daemon |
| 25 | OpenSpec validation<br>Pushes that validate the OpenSpec tree<br>Tree of a push<br>Tree of a manual validation<br>OpenSpec validation in CI<br>Pinned OpenSpec CLI<br>Telemetry of the OpenSpec CLI<br>OpenSpec skills of a new checkout<br>Skill folders of the agents<br>No OpenSpec command files<br>Names of the generated skills<br>Generated skills ignored by git<br>No generation for a current checkout<br>No link to an absent skill<br>Paths that a generation replaces<br>Linked skill folder<br>Deadline of a generation<br>Checkout after a failed generation<br>Message of a failed generation<br>Checkout that runs the hook<br>Generation by hand |
| 22 | Update check report<br>Results of an update check<br>Default installation of an update<br>Host of an update check<br>Update check on an explicit endpoint |
| 23 | Update install<br>Tag of an update<br>Paths of the local updater<br>Release repository of an older record<br>Source and unmanaged installations |
| 24 | Staging before replacement<br>Verification of staged archives<br>Failure of an asset<br>Admission during an update<br>End of update maintenance<br>Failure before the restart<br>Failure after the restart<br>Repair after a failed restart<br>Updates of SSH hosts<br>Updates from the desktop app |
| Graphical session access | No graphical operations without access<br>Graphical access on Linux<br>Graphical access on macOS<br>Indicators of graphical access<br>GUI data that a skip keeps<br>Reason of a GUI skip<br>Other conditions of the app |
| Explicit worker updates | Explicit worker updates<br>Drain of a worker update<br>Service definitions of a worker update<br>Maintenance through a restart<br>Checkpoints of a worker update<br>Report of the maintenance protocol<br>Unsupported replacement<br>Scheduling after a failed update |
| Worker program installation | Runtimes of a set-up worker<br>No ACP agent package in setup<br>User-owned installations of setup<br>Administrator prerequisites<br>Repository population of setup |
| Known gap | Failure on an unsupported system |
