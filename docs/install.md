# Installing Ariadne

Install Ariadne, then make at least one ACP agent available. The installer
adds the CLI, daemon service, desktop app, and shell-completion registrations
for existing Bash or Zsh startup files. Re-run it to upgrade; it is
idempotent. See [Shell completion](shell-completion.md) to register another
shell or a shell whose startup file does not exist yet.

```sh
scripts/install.sh                         # latest release
scripts/install.sh --version v0.2.0        # one release
scripts/install.sh --build-from-source     # build this checkout
scripts/install.sh --prefix /usr/local/bin # choose the binary directory
scripts/install.sh --no-ui                 # CLI and daemon, without the app
scripts/uninstall.sh                       # keep ~/.ariadne data
scripts/uninstall.sh --purge               # remove the data too
```

Run `scripts/install.sh --help` for the complete flag list.

## Connect an agent

Every agent runs through the [Agent Client Protocol][ACP] (ACP). Ariadne
ships a snapshot of the ACP registry, the index of the agents that speak the
protocol. Ariadne installs an agent of it when you ask, and only then:

```sh
ariadne daemon start
ariadne agent ls --available       # the agents that you can install
ariadne agent install claude-acp   # download it, and check that it answers
ariadne models ls                  # the models that it offers
```

`claude-acp`, `codex-acp` and `opencode` are the ids of Claude Code, Codex and
OpenCode. The id is also the half of a `<agent-id>:<model-id>` pin before the
`:`. Use the pin that `ariadne models ls` prints in `--model`. There is no
default agent or model.

The install puts the version that the registry names into
`~/.ariadne/agents/<id>/<version>/`, and changes no other program of your
machine. An agent comes in one of three kinds, and Ariadne picks the first one
that the registry has for your machine:

| Kind | What Ariadne does | What your machine needs |
| --- | --- | --- |
| `binary` | Downloads the build over HTTPS, and compares its checksum where the registry gives one. | Nothing |
| `npx` | Installs the npm package at its exact version. | Node.js and npm |
| `uvx` | Installs the Python package at its exact version. | [uv](https://docs.astral.sh/uv/) |

A failed install prints its cause and leaves no files. An agent that is
installed and cannot run yet, most often because you are not signed in, stays
installed. `ariadne doctor` shows the reason. Sign in with the agent's own
command, then run `ariadne agent refresh`.

The installer and the installation of an agent never install Node.js. Only the
pinned OpenSpec of the
[specification option](configuration.md#options-of-a-repository) and the
`npx` agents need it. `ariadne doctor` gives a warning where `node` or `npx` is
missing.

An agent that is only on your `PATH` is not used. Install it with Ariadne, or
[add it with a command of your own](#add-an-agent-the-registry-does-not-name).

### Upgrade or remove an agent

```sh
ariadne agent refresh              # read the newest registry
ariadne agent ls                   # `upgrade` shows each newer version
ariadne agent upgrade claude-acp
ariadne agent uninstall claude-acp
```

Nothing upgrades by itself. An upgrade installs the new version beside the old
one, and replaces it only when the new one answers. A running session keeps the
version it started with. Its next launch or resume uses the new one.

An uninstall removes the files of the agent. It keeps your flags, pins and
model settings, and it is refused while a session runs the agent.

The Agents page of the desktop app does the same. **Add agent** installs an
agent. The tab of an agent has **Upgrade**, and **Uninstall** in its **⋮**
menu. **Refresh** reads the newest registry.

With a [default decision model](ai-gateways.md#choose-the-default-decision-model),
a refresh on `local` also ranks each model that has no rank, in the
background. It ranks the
models of `local` and of each ready host as `fast`, `balanced` or `frontier`. Promote a vendor's top model to `flagship`
yourself.
It skips each model that has a rank on `local` or on a host that answers, and
you can change each new rank. A new rank replaces a host's own rank that
`local` could not read.
The AI permission mode does not need to be on.

These three commands run on `local`. Each host then gets [the same
agents](hosts.md#the-agents-of-a-host). The complete rules are in
[`agent-install`](../openspec/specs/agent-install/spec.md).

### Add an agent the registry does not name

Add a `[[acp_agents]]` entry to `~/.ariadne/config.toml`, then restart the
daemon so it discovers the command:

```toml
[[acp_agents]]
id = "my-agent"
command = ["my-agent", "acp"]
# optional: icon URL shown in the desktop app (defaults to the registry icon when reusing a registry id)
# icon = "https://cdn.agentclientprotocol.com/registry/v1/latest/antigravity-acp.svg"
```

```sh
ariadne daemon restart
ariadne doctor
ariadne models ls --agent my-agent
```

The id must be non-empty, unique, and contain no `:`. It becomes the model
prefix, for example `my-agent:my-model`. An entry whose id is one of the
registry replaces that agent, installed or not: the configured command is the one Ariadne starts,
exactly as the list gives it. To pass flags to every session of an agent, use
`ariadne agent update my-agent --flag --my-agent-flag`; `ariadne agent ls`
shows the active flags. The next launch uses the new flags.

### ACP capability contract

An agent must communicate over standard input and output, negotiate ACP
version 1, support `session/new`, and offer at least one `model` session
configuration option. Ariadne rejects an agent that lacks any of those
requirements. Discovery sends no prompt, so probing an agent costs no model
turn.

Every daemon start asks each agent to `initialize`. The models and efforts
come off a `session/new`, which Ariadne opens only when an agent reports a
version it has not read yet, and closes again. The database keeps the result
under that version, so later starts open no session at all. An agent that
reports no version is read on every start. After you configure a new model
without upgrading the agent, for example by pulling a local one, re-read
every catalog with `ariadne agent refresh`.

An agent may omit `thought_level`; Ariadne can run it, but the model has no
selectable effort. `loadSession` enables reviving an ended Ariadne session,
including after the daemon restarts.
`ariadne doctor` names a missing required capability as an error and an absent
optional capability as a limitation.

## Where the binaries come from

By default the binaries and desktop app come from the GitHub release named by
`--version` (the latest release when it is omitted), for the target triple the
machine runs. The downloaded files carry a build provenance attestation. The
installer verifies each file with `gh attestation verify` before installing it.
It requires [GitHub CLI](https://cli.github.com) 2.102.0 or later and `gh auth
login`. Verification pins the checkout's release workflow and the resolved
`refs/tags/<tag>` source ref, so an asset from another workflow or tag is
rejected. A failed verification changes nothing. `--build-from-source`
compiles this checkout instead and needs neither `gh` nor a published release.

On macOS, a `--build-from-source` run signs `ariadne`, `ariadned` and the
desktop app with the self-signed "Ariadne Code Signing" identity, when
`scripts/make-signing-cert.sh` has put one in the login keychain — the same
certificate macOS then keys privacy grants (files, microphone, automation) to
on every build, instead of an ad-hoc signature that changes on every one and
asks again each time. A checkout without that identity still builds, unsigned.
The certificate is self-signed, not notarized, so Gatekeeper still quarantines
a release downloaded over the network; the installer clears that attribute
after verification.

## The desktop app

On Linux, install the WebKitGTK 4.1 runtime before running the installer:

```sh
sudo apt install libwebkit2gtk-4.1-0       # Debian / Ubuntu
sudo dnf install webkit2gtk4.1            # Fedora
sudo pacman -S webkit2gtk-4.1             # Arch Linux
```

The app uses the host's WebKitGTK libraries. If `libwebkit2gtk-4.1.so.0` is
missing, the installer skips the app and GNOME registration. It still
installs the CLI, daemon service, and completions. Install the runtime, then
re-run the installer. This check also applies to `--build-from-source`;
source builds still need the development dependencies.

The app installs to `/Applications/Ariadne.app` on macOS
(`~/Applications` when needed), and to `$PREFIX/ariadne-desktop` on Linux.
Linux releases supply the binary and GNOME icon in
`ariadne-desktop-<target>.tar.gz`. Source builds install the plain binary
without a bundle and take the icon from `ui/src-tauri/icons/`.
Its TCP connection is off by default; set `tcp_listen` in
`~/.ariadne/config.toml` before connecting the app. See
[Configuration](configuration.md).

Desktop Settings shows the saved daemon address and the live connection state. Saving an address starts a connection attempt. If it fails, start the daemon, check `tcp_listen`, and select Retry connection. The connection status opens daemon logs. See "Live connection status in Settings" in [`desktop-app`](../openspec/specs/desktop-app/spec.md).

## What the upgrade from a release with goals changes

The first start of the new daemon converts your data, and you run no command for
it. Back up `~/.ariadne` first: an earlier release cannot open the converted
database. The `ariadne goal` commands are gone. Use `ariadne task`.

**Goals.** Each goal becomes a task with the same id, title, repository, named
base, sessions, events and usage. Its tasks become its
[subtasks](workflows.md#a-step-with-subtasks). They keep their status, branches,
agents and columns, and they end on those columns.

| The goal was | The task is |
| --- | --- |
| active | in progress |
| completed | finished |
| cancelled | cancelled |
| in planning | cancelled, with each of its open tasks |

For a goal in planning, Ariadne also creates a new task on
[`specification`](workflows.md#the-specification-workflow). It has the title,
the repository and the named base of the goal, and its agents take the model and
the effort of the orchestrator of the goal. The new task starts with no approval.

A task that comes from a goal records `plan-build` as its workflow. No workflow
of yours can take that name. A workflow of yours under it gets the name
`plan-build-2`, or the next free number.

A review or a babysit that an earlier release ran as a goal is one task.

**Plan documents.** They are gone. The description of the task of a goal holds
the description of the goal, then the text of its plan document: the approved
revision, else the last one.

**Workflow documents.** Each stored workflow file in the old text form, which
starts with `workflow <name>`, is written again in YAML with the same columns.
One that the old rules refuse stays as it is, and `ariadne workflow ls` marks
it. No task runs on it until you save a YAML document over it. Convert your own
files before you use them with `ariadne workflow create --file`. See
[Workflows](workflows.md#a-document-of-an-earlier-release).

The upgrade removes `develop-review-merge` and `develop-review-pr` where you did
not change them. One that you changed stays as your own workflow.

**Repositories.** Each repository gets the two
[options](configuration.md#options-of-a-repository). The landing is `pr` where
the default workflow was `develop-review-pr`, and `merge` for each other one.
The specification tool is `openspec`. A repository whose default workflow the
upgrade removes gets `specification`.

**Hosts.** Update each host to the same release. An older host gets no new task,
no moved task, no workflow and no repository option from this machine. The work
that it has goes on to its end. See
[Work between two releases](hosts.md#work-between-two-releases).

## Removing Ariadne

The uninstaller reads `~/.ariadne/install.env` as fixed `KEY=value` data; it
does not execute it. It refuses a manifest with an unknown key or a value that
could be shell syntax. Each recorded path must match its installer-defined
location, including the chosen `--prefix`; use the same `--prefix` value when
you uninstall a custom-prefix installation. It removes a macOS app only from
`/Applications` or `~/Applications`, including the legacy `Ariadne
Desktop.app` bundle, and a Linux desktop binary only from its installed
prefix. A later macOS install removes a legacy bundle after its replacement is
in place. To change a prefix, first run `scripts/uninstall.sh --prefix OLD`;
the installer refuses the change until the old installation is removed.
`--purge` refuses an empty home, `/`, or `$HOME`. Its diagnostic log uses a
unique temporary filename and remains available after a purge.

## The daemon service

The installer registers a user service with restart-on-failure. Use
`ariadne daemon start`, `ariadne daemon stop`, or `ariadne daemon restart` to
control it, and `ariadne daemon status` to see its manager. The daemon starts
agents through herdr or tmux relays when available, with direct children as the fallback.
Read their conversations through the console.
Reinstall to update an existing Linux service for relay persistence across daemon stops.
For an existing remote Linux worker, add `KillMode=process` under `[Service]` in its systemd unit.
Run `systemctl --user daemon-reload` on that worker before restarting the daemon.

On macOS the service is registered as interactive work (`ProcessType`
`Interactive` in `~/Library/LaunchAgents/dev.ariadne.daemon.plist`). Without
it, launchd throttles the daemon and every agent it starts, so their builds
and tests run on the efficiency cores at about a third of the speed. A
service installed before this setting existed keeps the throttle until you
re-run the installer.

[ACP]: https://agentclientprotocol.com

The installer skips the desktop app when the session has no graphical access.
This applies to release installs and source builds. On Linux, a nonempty
`DISPLAY` or `WAYLAND_DISPLAY` permits installation, including forwarded displays.
On macOS, the current user must own the graphical console login, and the
session must have no SSH indicators. The installer does not connect to a display.
It reports the skip reason and preserves an existing app and its uninstall records.
CLI, daemon, service, and completion installation still follow their existing flags.

## Release updates

Use the CLI to check this machine or install its latest stable GitHub release.

```sh
ariadne update check
ariadne update install
ariadne update install --tag v1.2.3   # require the tag shown by a check
ariadne --host lab update check
ariadne --host lab update install
```

The check reports the target, installed version, release repository, and latest
stable tag when available. It distinguishes missing assets, no stable release,
and a failed check. Install requires a newer release. Sign in to GitHub CLI on
the machine that checks for releases. For a named SSH install, the controller
daemon also needs signed-in GitHub CLI. Asset verification requires version
2.102.0 or later.

In Ariadne Desktop, open **Settings → Updates**. Select **This machine**,
the connected daemon, or a named host. Check the target and version on the
install button before selecting it. Desktop checks this machine on startup and
every 24 hours while open. It notifies you when a release is available and waits
for you to select Install. After an update of this machine, quit and reopen
Desktop to start the new version.

The updater supports verified macOS and Linux releases on ARM64 and x86-64.
It keeps the recorded binary prefix and updates `ariadne` and `ariadned`
together. On this machine it also updates a recorded Desktop installation in
`/Applications`, `~/Applications`, or the Linux binary prefix. Named SSH hosts
use the saved connection and worker update progress. A direct endpoint supports
checks with `ariadne --endpoint URL update check`. To install, sign in to that
machine and use its original installation method. For a source build, update its
checkout and run `scripts/install.sh --build-from-source`. For an unmanaged
installation, use the method that supplied its binaries.

The updater verifies the selected archives against the release repository,
`.github/workflows/release.yml`, and the selected tag before it replaces any
files. A verification failure leaves the installed files in place. The daemon
stops accepting new work for execution and waits for active work before
restarting. It resumes scheduling after the replacement passes its health
checks. The update preserves configuration, data, and service definitions.

For a failed check, review the reported GitHub error and run the check again.
For a failed named-host installation, run `ariadne host update-status NAME` and
follow the failed step's guidance. If the daemon remains in maintenance, repair
the installation and confirm that the correct daemon is healthy. Then run
`ariadne daemon maintenance --active false` on that machine to resume scheduling.
