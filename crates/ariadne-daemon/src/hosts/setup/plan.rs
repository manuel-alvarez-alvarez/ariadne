//! Plain titles and manual work for setup items. Review and progress share them,
//! so a step that waits for the user says what its plan item says.
use super::*;
use crate::acp_index::{IndexAgent, platform_key};
use ariadne_api::agents::AgentInstallKind;
use ariadne_api::hosts::{ManualAction, SetupGroup, SignIn};

const GITHUB_LOGIN: &str = "gh auth login --hostname github.com";

/// Install the current Node.js LTS into `~/.local`, as setup does, without its checksum check.
const NODE_INSTALL: &str = r#"v=$(curl -fsSL https://nodejs.org/dist/index.json | grep -m1 '"lts":"' | sed 's/.*"version":"\(v[0-9.]*\)".*/\1/'); os=$(uname -s | tr A-Z a-z); arch=$(uname -m | sed 's/x86_64/x64/;s/aarch64/arm64/'); mkdir -p ~/.local && curl -fsSL "https://nodejs.org/dist/$v/node-$v-$os-$arch.tar.gz" | tar -xz -C ~/.local --strip-components=1"#;

/// Install uv into `~/.local/bin` with the official standalone installer.
const UV_INSTALL: &str =
    "curl -LsSf https://astral.sh/uv/install.sh | UV_UNMANAGED_INSTALL=\"$HOME/.local/bin\" sh";

/// An agent of this daemon that a worker can be prepared for (agent-install,
/// "Agents of an inspection").
#[derive(Clone, Serialize, Deserialize)]
pub(super) struct SourceAgent {
    pub(super) id: String,
    pub(super) name: String,
    pub(super) origin: Origin,
}

/// Where the program of an agent on the worker comes from.
#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Origin {
    /// A command from this daemon's configuration. Nobody can infer its installer.
    Custom,
    /// The sync installs it with this kind.
    Installed(AgentInstallKind),
    /// The registry has no kind for the platform of the worker.
    NoKind,
}

impl SourceAgent {
    pub(super) fn kind(&self) -> Option<AgentInstallKind> {
        match self.origin {
            Origin::Installed(kind) => Some(kind),
            Origin::Custom | Origin::NoKind => None,
        }
    }
}

/// The agent `id` of `agents`, or `None` for one that this daemon does not have.
pub(super) fn find<'a>(agents: &'a [SourceAgent], id: &str) -> Option<&'a SourceAgent> {
    agents.iter().find(|agent| agent.id == id)
}

/// The index key of a worker with the platform `target`.
pub(super) fn worker_platform(target: &str, musl: bool) -> Option<String> {
    let arch = target.split('-').next().unwrap_or_default();
    let os = if target.ends_with("apple-darwin") {
        "macos"
    } else {
        "linux"
    };
    platform_key(os, arch, musl)
}

/// Prints `musl` on a worker that [`crate::acp_index::is_musl`] would call one.
pub(super) const MUSL_PROBE: &str = "for arch in x86_64 aarch64; do if [ -e \"/lib/ld-musl-$arch.so.1\" ]; then echo musl; fi; done\n";

impl Hosts {
    /// The agents that are installed on this daemon, then its custom entries.
    /// `platform` is the index key of the worker.
    pub(super) async fn source_agents(&self, platform: &str) -> Result<Vec<SourceAgent>, String> {
        let custom = &self.0.cfg.acp_agents;
        let records = self
            .0
            .store
            .installed_agents()
            .await
            .map_err(|_| "cannot read the installed agents of this machine")?;
        let mut agents: Vec<_> = records
            .into_iter()
            .filter(|record| !custom.iter().any(|entry| entry.id == record.id))
            .map(|record| {
                let entry = serde_json::from_str(&record.entry).unwrap_or_default();
                let entry = IndexAgent::read(&entry).ok();
                let kind = entry
                    .as_ref()
                    .and_then(|entry| entry.distribution(platform));
                SourceAgent {
                    name: entry.map_or_else(|| record.id.clone(), |entry| entry.name),
                    id: record.id,
                    origin: kind.map_or(Origin::NoKind, |kind| Origin::Installed(kind.kind())),
                }
            })
            .collect();
        agents.extend(custom.iter().map(|entry| SourceAgent {
            id: entry.id.clone(),
            name: entry.id.clone(),
            origin: Origin::Custom,
        }));
        Ok(agents)
    }
}

/// The provider CLI that an agent needs on its machine.
pub(super) fn provider_cli(id: &str) -> Option<&'static str> {
    match id {
        "codex-acp" => Some("@openai/codex"),
        "claude-acp" => Some("@anthropic-ai/claude-code"),
        _ => None,
    }
}

/// The provider CLI's command on the PATH.
pub(super) fn provider_command(id: &str) -> Option<&'static str> {
    match id {
        "codex-acp" => Some("codex"),
        "claude-acp" => Some("claude"),
        _ => None,
    }
}

/// An npm or uv package without its version: `@scope/name@1` and `name==1` give the name.
pub(super) fn package_name(package: &str) -> &str {
    let name = package.split("==").next().unwrap_or(package);
    match name.get(1..).and_then(|rest| rest.find('@')) {
        Some(at) => &name[..at + 1],
        None => name,
    }
}

/// A read-only probe that prints `package:<name>` for each provider CLI that
/// setup would find and reuse: its command runs on the PATH, or its package is
/// in the `.local` prefix. It prints no package manager output.
pub(super) fn packages_script() -> String {
    let providers = ["codex-acp", "claude-acp"]
        .into_iter()
        .filter_map(|id| {
            Some(quote(&format!(
                "{}:{}",
                provider_cli(id)?,
                provider_command(id)?
            )))
        })
        .collect::<Vec<_>>()
        .join(" ");
    // npm prints `path:name@version` lines. Any version of a provider CLI counts.
    format!(
        r#"runs() {{ command -v "$1" >/dev/null 2>&1 && "$1" --version </dev/null >/dev/null 2>&1; }}
for pair in {providers}; do
    if runs "${{pair#*:}}"; then printf 'package:%s
' "${{pair%%:*}}"; fi
done
if command -v npm >/dev/null 2>&1; then
    listing="$(npm list --global --prefix "$HOME/.local" --depth=0 --parseable --long 2>/dev/null || true)
"
    for pair in {providers}; do name=${{pair%%:*}}; case "$listing" in *":$name@"*) printf 'package:%s
' "$name";; esac; done
fi
"#
    )
}

pub(super) fn agent_name<'a>(agents: &'a [SourceAgent], id: &'a str) -> &'a str {
    find(agents, id).map_or(id, |agent| &agent.name)
}

/// The sign-in an agent uses, as an ID of [`sign_ins`].
pub(super) fn agent_sign_in(id: &str) -> Option<&'static str> {
    match id {
        "codex-acp" => Some("codex"),
        "claude-acp" => Some("claude"),
        "opencode" => Some("opencode"),
        _ => None,
    }
}

/// Every credential reference that a setup request accepts (hosts, "Credential
/// references").
pub(super) fn sign_ins() -> Vec<SignIn> {
    [
        ("codex", "Codex", true, Some("codex login")),
        ("github", "GitHub", true, Some(GITHUB_LOGIN)),
        ("claude", "Claude", false, Some("claude auth login")),
        ("opencode", "OpenCode", false, Some("opencode auth login")),
        ("ssh", "SSH keys", false, None),
    ]
    .into_iter()
    .map(|(id, name, copy_supported, command)| SignIn {
        id: id.into(),
        name: name.into(),
        copy_supported,
        command: command.map(String::from),
    })
    .collect()
}

fn sign_in(id: &str) -> Option<SignIn> {
    sign_ins().into_iter().find(|s| s.id == id)
}

fn manual(reason: impl Into<String>, command: Option<&str>) -> Option<ManualAction> {
    Some(ManualAction {
        reason: reason.into(),
        command: command.map(String::from),
    })
}

/// The step that does one plan item, or the item itself, in plain words.
pub(super) fn title(agents: &[SourceAgent], id: &str) -> String {
    let (kind, rest) = id.split_once(':').unwrap_or((id, ""));
    match (kind, rest) {
        ("probe", _) => "Check the new machine".into(),
        ("worker-capability", _) => "Check that the installed Ariadne can update".into(),
        ("validate", _) => "Check the Ariadne programs".into(),
        ("transfer", _) => "Copy the Ariadne programs".into(),
        ("replacement-capability", _) => "Check that the new Ariadne programs can update".into(),
        ("maintenance", _) => "Wait for running work to finish".into(),
        ("install", _) => "Install the Ariadne programs".into(),
        ("prerequisite", "compiler") => "Check for a C compiler, a linker and the C headers".into(),
        ("prerequisite", "curl") => "Check for curl".into(),
        ("source", _) => "Copy the Ariadne source".into(),
        ("rust", _) => "Install Rust".into(),
        ("build", _) => "Build the Ariadne programs".into(),
        ("prerequisite", "git") => "Check for Git".into(),
        ("tool", "git") => "Install Git".into(),
        ("tool", "github") => "Install GitHub CLI".into(),
        ("tool", agent) => format!("Prepare {}", agent_name(agents, agent)),
        ("credential", id) => format!(
            "Copy the {} sign-in",
            sign_in(id).map_or(id.to_owned(), |s| s.name)
        ),
        ("authentication", "github") => "Check the GitHub sign-in".into(),
        ("authentication", agent) => format!("Check the {} sign-in", agent_name(agents, agent)),
        ("clone", repository) => format!("Clone repository {repository}"),
        ("repository", repository) => format!("Register repository {repository}"),
        ("service", _) => "Start the Ariadne service".into(),
        ("health", _) => "Check that the Ariadne service answers".into(),
        ("register", _) => "Connect this daemon to the new machine".into(),
        ("resume", _) => "Let the new machine take work again".into(),
        _ => id.into(),
    }
}

/// The work by hand that an item needs when Ariadne cannot do it. `os` is the
/// first part of `uname -s` on the worker, where known. No value depends on
/// command output or on a credential.
pub(super) fn manual_for(
    agents: &[SourceAgent],
    id: &str,
    os: Option<&str>,
) -> Option<ManualAction> {
    let (kind, rest) = id.split_once(':').unwrap_or((id, ""));
    match (kind, rest) {
        ("validate" | "install", _) => manual(
            "The selected Ariadne programs are missing on this machine or do not run on the new machine. Select programs built for the new machine, then review again.",
            None,
        ),
        ("service", _) if os == Some("Darwin") => manual(
            "The new machine has no launchd session for this account. Sign in to this account on the new machine once, then resume setup.",
            None,
        ),
        ("service", _) => manual(
            "The new machine has no systemd user service that keeps running after you sign out. Ask an administrator to turn on lingering for this account, then resume setup.",
            Some("sudo loginctl enable-linger \"$USER\""),
        ),
        ("prerequisite" | "tool", "git") => manual(
            "Git is not on the new machine. Ariadne installs Git only with a user-owned Homebrew, when the request selects tools. Install Git on the new machine, then resume setup.",
            (os == Some("Darwin")).then_some("xcode-select --install"),
        ),
        ("tool", "github") => manual(
            "GitHub CLI is not on the new machine, and Ariadne can install it only with a user-owned Homebrew. Install GitHub CLI on the new machine, then resume setup.",
            None,
        ),
        ("tool", agent) => {
            let name = agent_name(agents, agent);
            let node = |needs: String| {
                manual(
                    format!(
                        "{needs} The new machine has no Node.js and npm, and Ariadne could not install them in ~/.local. That install needs access to nodejs.org, curl and tar. Install Node.js on the new machine, then resume setup."
                    ),
                    Some(NODE_INSTALL),
                )
            };
            match find(agents, agent).map(|agent| agent.origin) {
                None => manual(
                    format!(
                        "{name} is not installed on this machine, so no host gets it. Install {name} on this machine first, then resume setup."
                    ),
                    None,
                ),
                Some(Origin::Custom) => manual(
                    format!(
                        "This daemon runs {name} with a command from its own configuration. Ariadne cannot install that command. Install it on the new machine."
                    ),
                    None,
                ),
                Some(Origin::NoKind) => manual(
                    format!(
                        "The agent registry has no build of {name} for the new machine. Ariadne cannot install it there."
                    ),
                    None,
                ),
                Some(Origin::Installed(AgentInstallKind::Npx)) => {
                    node(format!("{name} needs Node.js."))
                }
                Some(Origin::Installed(AgentInstallKind::Uvx)) => manual(
                    format!(
                        "{name} needs uv. The new machine has no uv, and Ariadne could not install it in ~/.local. That install needs access to astral.sh and curl. Install uv on the new machine, then resume setup."
                    ),
                    Some(UV_INSTALL),
                ),
                Some(Origin::Installed(AgentInstallKind::Binary)) => {
                    let provider = provider_cli(agent)?;
                    node(format!(
                        "{name} needs the provider CLI {provider}, which Ariadne installs with npm."
                    ))
                }
            }
        }
        ("credential", "codex") => manual(
            "This machine has no Codex sign-in file to copy. Sign in to Codex on the new machine.",
            Some("codex login"),
        ),
        ("credential", "github") => manual(
            "GitHub CLI is not signed in on this machine, so there is no sign-in to copy. Sign in to GitHub on the new machine.",
            Some(GITHUB_LOGIN),
        ),
        ("credential", other) => {
            let service = sign_in(other)?;
            manual(
                format!(
                    "Ariadne cannot copy the {} sign-in. Sign in on the new machine.",
                    service.name
                ),
                service.command.as_deref(),
            )
        }
        ("authentication", "github") => manual(
            "GitHub CLI is not signed in on the new machine. Sign in to GitHub on the new machine.",
            Some(GITHUB_LOGIN),
        ),
        ("authentication", "codex-acp") => manual(
            "Codex is not signed in on the new machine. Sign in to Codex on the new machine.",
            Some("codex login"),
        ),
        ("authentication", "claude-acp") => manual(
            "Claude is not signed in on the new machine. Sign in to Claude on the new machine.",
            Some("claude auth login"),
        ),
        ("authentication", agent) => {
            let command = agent_sign_in(agent)
                .and_then(sign_in)
                .and_then(|s| s.command);
            manual(
                format!(
                    "Ariadne cannot check the sign-in of {}. Sign in on the new machine.",
                    agent_name(agents, agent)
                ),
                command.as_deref(),
            )
        }
        _ => None,
    }
}

/// The work by hand for a missing build prerequisite of a source build, with
/// the command for the worker's OS and system package manager, where known.
pub(super) fn build_manual(
    id: &str,
    os: Option<&str>,
    manager: Option<&str>,
) -> Option<ManualAction> {
    let compiler = match id {
        "prerequisite:compiler" => true,
        "prerequisite:curl" => false,
        _ => return None,
    };
    let command = if os == Some("Darwin") {
        compiler.then(|| "xcode-select --install".to_owned())
    } else {
        let (install, tools) = match manager {
            Some("apt-get") => ("sudo apt-get install -y", "build-essential"),
            Some("dnf") => ("sudo dnf install -y", "gcc glibc-devel"),
            Some("yum") => ("sudo yum install -y", "gcc glibc-devel"),
            Some("zypper") => ("sudo zypper install -y", "gcc glibc-devel"),
            Some("pacman") => ("sudo pacman -S --needed --noconfirm", "base-devel"),
            Some("apk") => ("sudo apk add", "build-base"),
            _ => ("", ""),
        };
        (!install.is_empty())
            .then(|| format!("{install} {}", if compiler { tools } else { "curl" }))
    };
    let reason = match (compiler, os) {
        (true, Some("Darwin")) => {
            "The new machine cannot compile and link a C program. The Ariadne build needs a C compiler, a linker and the C library headers. Install the Xcode Command Line Tools on the new machine, then resume setup."
        }
        (true, _) => {
            "The new machine cannot compile and link a C program. The Ariadne build needs a C compiler, a linker and the C library headers. Ask an administrator to install them, then resume setup."
        }
        (false, _) => {
            "The new machine has no Rust and no curl to install Rust with rustup. Ask an administrator to install curl, then resume setup."
        }
    };
    manual(reason, command.as_deref())
}

impl Record {
    /// Progress with a title for each step, and the work by hand for each step
    /// that failed where only the user can continue.
    pub(super) fn view(&self, cfg: &Config) -> SetupDto {
        let mut progress = self.progress.clone();
        let os = self.target.as_deref().map(|t| {
            if t.ends_with("apple-darwin") {
                "Darwin"
            } else {
                "Linux"
            }
        });
        let local = matches!(self.request.source, BinarySource::Local { .. });
        // A source build refuses in `validate` only when the checkout or the commit is missing.
        let build =
            matches!(self.request.source, BinarySource::Daemon) && cfg.build.repository.is_none();
        for step in &mut progress.steps {
            // A repository step names its repository where setup has looked it up.
            let named = step.name.split_once(':').and_then(|(kind, id)| {
                matches!(kind, "clone" | "repository")
                    .then(|| self.repository_names.get(id))
                    .flatten()
                    .map(|name| format!("{kind}:{name}"))
            });
            step.title = title(&self.agents, named.as_deref().unwrap_or(&step.name));
            step.manual = step
                .error
                .as_ref()
                .filter(|_| step.name != "validate" || local)
                .and_then(|_| {
                    manual_for(&self.agents, &step.name, os)
                        .or_else(|| build_manual(&step.name, os, self.manager.as_deref()))
                });
            if step.name == "validate" && build {
                step.manual = step.error.clone().map(|reason| ManualAction {
                    reason,
                    command: None,
                });
            }
            step.group = Some(if step.skipped {
                SetupGroup::Skipped
            } else if step.manual.is_some() {
                SetupGroup::Manual
            } else if step.complete && self.present.contains(&step.name) {
                SetupGroup::AlreadyPresent
            } else {
                SetupGroup::AriadneInstalls
            });
        }
        progress
    }
}
