//! Where the daemon lives: home directory and socket resolution.
//!
//! The CLI, the MCP server and `ariadned` itself must land on the same socket
//! for a given environment, so the ordering lives here and nowhere else:
//! `--home` > `ARIADNE_HOME` > `~/.ariadne` for the home, then that home's
//! `config.toml` `socket_path` > `<home>/ariadne.sock` for the socket. Explicit
//! endpoint overrides sit in front of all of it — see
//! [`Client::resolve`](crate::Client::resolve).

use std::net::SocketAddr;
use std::path::{Path, PathBuf};

use serde::Deserialize;

/// A forced session location. Omission enables automatic discovery.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SessionPlace {
    None,
    Tmux,
    Herdr,
}
impl SessionPlace {
    /// Stable configuration and storage name.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Tmux => "tmux",
            Self::Herdr => "herdr",
        }
    }
}

/// One additional ACP agent command configured by the user.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AcpAgentConfig {
    /// Stable id used by the registry and model ids.
    pub id: String,
    /// Program followed by its arguments.
    pub command: Vec<String>,
    /// Optional icon URL for the agent.
    #[serde(default)]
    pub icon: Option<String>,
}

/// One `[hosts.<name>]` table: another machine's daemon this one lists (hosts).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HostConfig {
    /// `ssh://[user@]host[:port]`, `http://host:port`, or an absolute socket
    /// path.
    pub endpoint: String,
    /// Where the far daemon listens, for an `ssh://` endpoint only: an
    /// absolute socket path or a loopback `host:port`.
    pub remote: Option<String>,
}

/// The `[hosts]` table, in the order the file wrote it. A map would sort the
/// names, and the order of the list is the file's.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Hosts(pub Vec<(String, HostConfig)>);

impl<'de> Deserialize<'de> for Hosts {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct InOrder;
        impl<'de> serde::de::Visitor<'de> for InOrder {
            type Value = Hosts;

            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("a table of hosts")
            }

            fn visit_map<A: serde::de::MapAccess<'de>>(
                self,
                mut map: A,
            ) -> Result<Hosts, A::Error> {
                let mut hosts = Vec::new();
                while let Some(entry) = map.next_entry::<String, HostConfig>()? {
                    hosts.push(entry);
                }
                Ok(Hosts(hosts))
            }
        }
        deserializer.deserialize_map(InOrder)
    }
}

/// Read daemon configuration and refuse the retired host table before decoding its rows.
pub fn parse_daemon_config(home: &Path) -> Result<Option<FileConfig>, ConfigError> {
    let path = config_file(home);
    if path.exists() {
        let raw = std::fs::read_to_string(&path).map_err(|source| ConfigError::Read {
            path: path.clone(),
            source,
        })?;
        let value: toml::Value =
            toml::from_str(&raw).map_err(|source| ConfigError::Parse { path, source })?;
        if value.get("hosts").is_some() {
            return Err(ConfigError::HostsRetired);
        }
    }
    parse_config(home)
}

/// Environment variable moving the whole ariadne home directory.
const HOME_ENV: &str = "ARIADNE_HOME";

/// The `config.toml` fields the endpoint depends on. Unknown keys are ignored
/// here: a socket has to be named even for a config that will not parse, so
/// that whoever reports the breakage can still say which daemon it is about.
#[derive(Debug, Default, Deserialize)]
struct SocketOnly {
    socket_path: Option<PathBuf>,
}

/// Everything `<home>/config.toml` may set, read strictly: an unknown key is
/// an error rather than a silently ignored line.
///
/// It lives here rather than in the daemon because the daemon is not the only
/// one that has to answer for it — `ariadne doctor` reports on a config whose
/// daemon refuses to start because of it.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FileConfig {
    pub socket_path: Option<PathBuf>,
    pub db_path: Option<PathBuf>,
    /// The telemetry database: every log record and metric sample (telemetry).
    pub telemetry_db_path: Option<PathBuf>,
    /// How long a raw metric sample is kept before retention deletes it
    /// (default 30; it is rolled into an hourly bucket well before then).
    pub telemetry_samples_days: Option<i64>,
    /// How long a log record is kept before retention deletes it (default 14).
    pub telemetry_logs_days: Option<i64>,
    /// How long an hourly metric rollup is kept before retention deletes it
    /// (default 365).
    pub telemetry_rollups_days: Option<i64>,
    pub worktree_root: Option<PathBuf>,
    pub run_dir: Option<PathBuf>,
    pub skills_dir: Option<PathBuf>,
    /// e.g. "127.0.0.1:7676" — TCP listener is disabled unless set.
    pub tcp_listen: Option<SocketAddr>,
    /// Extra browser origins allowed to use the loopback TCP listener.
    #[serde(default)]
    pub tcp_allowed_origins: Vec<String>,
    pub webhook_listen: Option<SocketAddr>,
    pub webhook_public_url: Option<String>,
    /// The smee.io server the webhook tunnel listens on.
    pub tunnel_host: Option<String>,
    /// The channel the tunnel listens on, over the stored one.
    pub tunnel_channel: Option<String>,
    /// The localtunnel subdomain the tunnel used to ask for. No longer read:
    /// kept so a `config.toml` that still sets it loads.
    pub tunnel_subdomain: Option<String>,
    /// tracing filter, e.g. "info,ariadne_daemon=debug"
    pub log_filter: Option<String>,
    /// Path to the `ariadne` CLI used for MCP (default: sibling of
    /// ariadned, else "ariadne" on PATH).
    pub cli_bin: Option<String>,
    /// Delete task branches after merge (default true). Only takes effect
    /// when the worktrees are deleted too: a kept author worktree has the
    /// task branch checked out, which pins it.
    pub delete_merged_branches: Option<bool>,
    /// Delete task worktrees after merge (default true). Set to false to keep
    /// them under worktree_root so finished work can be inspected later;
    /// cancelled tasks always keep theirs, salvageable work included.
    pub delete_merged_worktrees: Option<bool>,
    /// Keep the machine awake while agent sessions are live (default true).
    pub prevent_sleep: Option<bool>,
    /// Force a session location instead of automatic discovery.
    pub session_place: Option<SessionPlace>,
    /// Switch a seat to another ranked model after an exhausted prompt.
    pub auto_switch: Option<bool>,
    /// Case-insensitive message fragments that identify exhausted prompts.
    pub exhausted_patterns: Option<Vec<String>>,
    /// Classify a failed ACP session's error with the AI permission model's
    /// gateway model, as an advisory `session.diagnosis` event beside
    /// it (advisory-failure-diagnosis). Off by default, and never changes what
    /// `auto_switch` and `exhausted_patterns` decide.
    pub ai_failure_diagnosis: Option<bool>,
    /// ACP registry index URL, fetched only on an explicit refresh.
    pub acp_registry_url: Option<String>,
    /// The `gh` the GitHub integration runs (forge-integration; default: `gh`
    /// on the daemon's PATH).
    pub gh_bin: Option<String>,
    /// The `ssh` every `ssh://` host's forward runs (hosts; default: `ssh` on
    /// the daemon's PATH).
    pub ssh_bin: Option<String>,
    /// Retired GitLab CLI location (forge-integration). Accepted and ignored,
    /// never read: an old config.toml naming it must still parse, so the daemon
    /// reaches the database's own reset guidance instead of failing on an
    /// unknown key.
    pub glab_bin: Option<String>,
    /// Additional ACP agents appended to the built-in registry.
    #[serde(default)]
    pub acp_agents: Vec<AcpAgentConfig>,
    /// Other machines' daemons, by name (hosts).
    #[serde(default)]
    pub hosts: Hosts,
    /// The warn and hold levels of each host metric (hosts). A metric that is
    /// not given keeps its defaults.
    pub host_limits: Option<ariadne_api::hosts::HostLimitsDto>,
    /// The most agents at work on one host (hosts). 0 is no limit; left out,
    /// it follows the cores of the host.
    pub host_agent_limit: Option<u32>,
}

/// Why `<home>/config.toml` could not be read as configuration.
#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    #[error(
        "[hosts] is no longer accepted in config.toml; add each host again on the Hosts screen of the app or with ariadne host add"
    )]
    HostsRetired,
    #[error(
        "python_bin and nvidia_smi_bin are no longer accepted in config.toml; the AI permission model now runs on an AI gateway: remove both keys, add the gateway with ariadne ai-gateway add, and select it with ariadne permissions ai set"
    )]
    ModelInstallRetired,
    #[error("reading {path}: {source}")]
    Read {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("parsing {path}: {source}")]
    Parse {
        path: PathBuf,
        #[source]
        source: toml::de::Error,
    },
}

/// The config file of a home directory.
pub fn config_file(home: &Path) -> PathBuf {
    home.join("config.toml")
}

/// The keys of the model install that Ariadne no longer has
/// (the-ai-permission-mode).
const MODEL_INSTALL_KEYS: [&str; 2] = ["python_bin", "nvidia_smi_bin"];

/// Read `<home>/config.toml` the way the daemon reads it. `Ok(None)` means
/// there is no config file at all, which is the ordinary case. A key of the
/// retired model install is refused by its own message, before the strict
/// reading refuses it as an unknown one.
pub fn parse_config(home: &Path) -> Result<Option<FileConfig>, ConfigError> {
    let path = config_file(home);
    if !path.exists() {
        return Ok(None);
    }
    let raw = std::fs::read_to_string(&path).map_err(|source| ConfigError::Read {
        path: path.clone(),
        source,
    })?;
    let retired = toml::from_str::<toml::Table>(&raw).is_ok_and(|table| {
        MODEL_INSTALL_KEYS
            .iter()
            .any(|key| table.contains_key(*key))
    });
    if retired {
        return Err(ConfigError::ModelInstallRetired);
    }
    toml::from_str(&raw)
        .map(Some)
        .map_err(|source| ConfigError::Parse { path, source })
}

/// Ariadne home: `--home` > `ARIADNE_HOME` > `~/.ariadne`. `None` only when
/// no override was given and the user's home directory is unknown.
pub fn home(home_override: Option<PathBuf>) -> Option<PathBuf> {
    resolve_home(
        home_override,
        std::env::var_os(HOME_ENV).map(PathBuf::from),
        dirs::home_dir(),
    )
}

fn resolve_home(
    home_override: Option<PathBuf>,
    env_home: Option<PathBuf>,
    user_home: Option<PathBuf>,
) -> Option<PathBuf> {
    home_override
        .or(env_home)
        .or_else(|| user_home.map(|h| h.join(".ariadne")))
}

/// Socket of a home whose `config.toml` says nothing about it.
pub fn default_socket_path(home: &Path) -> PathBuf {
    home.join("ariadne.sock")
}

/// Socket the daemon of this home listens on: `config.toml` `socket_path`,
/// else `<home>/ariadne.sock`. A missing or unparseable config.toml resolves
/// to the default — reporting a broken config is the daemon's job.
pub fn socket_path(home: &Path) -> PathBuf {
    file_config(home)
        .socket_path
        .unwrap_or_else(|| default_socket_path(home))
}

/// Pidfile the daemon of this home writes.
pub fn pid_file(home: &Path) -> PathBuf {
    home.join("ariadned.pid")
}

fn file_config(home: &Path) -> SocketOnly {
    std::fs::read_to_string(config_file(home))
        .ok()
        .and_then(|raw| toml::from_str(&raw).ok())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_config(home: &Path, body: &str) {
        std::fs::write(home.join("config.toml"), body).unwrap();
    }

    #[test]
    fn explicit_home_wins() {
        let root = resolve_home(
            Some("/flag".into()),
            Some("/env".into()),
            Some("/users/me".into()),
        );
        assert_eq!(root, Some(PathBuf::from("/flag")));
    }

    #[test]
    fn env_home_beats_user_home() {
        let root = resolve_home(None, Some("/env".into()), Some("/users/me".into()));
        assert_eq!(root, Some(PathBuf::from("/env")));
    }

    #[test]
    fn user_home_falls_back_to_dot_ariadne() {
        let root = resolve_home(None, None, Some("/users/me".into()));
        assert_eq!(root, Some(PathBuf::from("/users/me/.ariadne")));
    }

    #[test]
    fn no_home_at_all_is_unresolved() {
        assert_eq!(resolve_home(None, None, None), None);
    }

    #[test]
    fn socket_defaults_inside_the_home() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(socket_path(dir.path()), dir.path().join("ariadne.sock"));
    }

    #[test]
    fn config_socket_path_overrides_the_default() {
        let dir = tempfile::tempdir().unwrap();
        write_config(dir.path(), "socket_path = \"/scratch/custom.sock\"\n");
        assert_eq!(
            socket_path(dir.path()),
            PathBuf::from("/scratch/custom.sock")
        );
    }

    #[test]
    fn other_config_keys_do_not_hide_the_socket() {
        let dir = tempfile::tempdir().unwrap();
        write_config(
            dir.path(),
            "tcp_listen = \"127.0.0.1:7676\"\nsocket_path = \"/scratch/custom.sock\"\n",
        );
        assert_eq!(
            socket_path(dir.path()),
            PathBuf::from("/scratch/custom.sock")
        );
    }

    #[test]
    fn broken_config_falls_back_to_the_default() {
        let dir = tempfile::tempdir().unwrap();
        write_config(dir.path(), "socket_path = [not toml\n");
        assert_eq!(socket_path(dir.path()), dir.path().join("ariadne.sock"));
    }

    /// No config file is not a failure: it is how most homes are set up.
    #[test]
    fn a_home_without_a_config_parses_to_nothing() {
        let dir = tempfile::tempdir().unwrap();
        assert!(parse_config(dir.path()).unwrap().is_none());
    }

    #[test]
    fn a_config_parses_into_its_fields() {
        let dir = tempfile::tempdir().unwrap();
        write_config(
            dir.path(),
            "db_path = \"/scratch/ariadne.db\"\nprevent_sleep = false\nacp_registry_url = \"http://127.0.0.1/index.json\"\n",
        );
        let config = parse_config(dir.path()).unwrap().expect("a config");
        assert_eq!(config.db_path, Some(PathBuf::from("/scratch/ariadne.db")));
        assert_eq!(config.prevent_sleep, Some(false));
        assert_eq!(
            config.acp_registry_url.as_deref(),
            Some("http://127.0.0.1/index.json")
        );
        assert_eq!(config.socket_path, None);
    }

    #[test]
    fn configured_acp_agents_keep_their_stable_id_and_argv() {
        let dir = tempfile::tempdir().unwrap();
        write_config(
            dir.path(),
            "[[acp_agents]]\nid = \"my-agent\"\ncommand = [\"my-agent\", \"acp\"]\n",
        );
        let config = parse_config(dir.path()).unwrap().expect("a config");
        assert_eq!(config.acp_agents.len(), 1);
        assert_eq!(config.acp_agents[0].id, "my-agent");
        assert_eq!(config.acp_agents[0].command, ["my-agent", "acp"]);
    }

    #[test]
    fn configured_acp_agents_keep_their_optional_icon() {
        let dir = tempfile::tempdir().unwrap();
        write_config(
            dir.path(),
            "[[acp_agents]]\nid = \"plain\"\ncommand = [\"plain\", \"acp\"]\n\
             [[acp_agents]]\nid = \"agy\"\ncommand = [\"agy\", \"acp\"]\n\
             icon = \"https://cdn.agentclientprotocol.com/registry/v1/latest/antigravity-acp.svg\"\n",
        );
        let config = parse_config(dir.path()).unwrap().expect("a config");
        assert_eq!(config.acp_agents.len(), 2);
        assert_eq!(config.acp_agents[0].icon, None);
        assert_eq!(
            config.acp_agents[1].icon.as_deref(),
            Some("https://cdn.agentclientprotocol.com/registry/v1/latest/antigravity-acp.svg")
        );
    }

    /// A config.toml set up before `forge-integration` dropped GitLab must
    /// still parse, so the daemon reaches the database's reset guidance instead
    /// of dying on a key this crate no longer acts on.
    #[test]
    fn a_retired_glab_bin_key_still_parses() {
        let dir = tempfile::tempdir().unwrap();
        write_config(dir.path(), "glab_bin = \"/opt/bin/glab\"\n");
        assert!(parse_config(dir.path()).unwrap().is_some());
    }

    /// Either key of the retired model install stops the reading with one
    /// message that names both, and what takes their place.
    #[test]
    fn a_key_of_the_retired_model_install_is_refused_by_name() {
        for line in [
            "python_bin = \"/opt/bin/python3\"\n",
            "nvidia_smi_bin = \"/opt/bin/nvidia-smi\"\n",
        ] {
            let dir = tempfile::tempdir().unwrap();
            write_config(dir.path(), line);
            for read in [parse_config(dir.path()), parse_daemon_config(dir.path())] {
                let err = read.expect_err("a retired key").to_string();
                for part in ["python_bin", "nvidia_smi_bin", "AI gateway"] {
                    assert!(err.contains(part), "{err}");
                }
            }
        }
    }

    /// A misspelled key is the whole point of parsing strictly: it would
    /// otherwise be a setting the user believes is in force and is not.
    #[test]
    fn an_unknown_key_is_an_error_naming_the_file() {
        let dir = tempfile::tempdir().unwrap();
        write_config(dir.path(), "prevent_slep = false\n");
        let err = parse_config(dir.path())
            .expect_err("unknown key")
            .to_string();
        assert!(err.contains("config.toml"), "{err}");
        assert!(err.contains("prevent_slep"), "{err}");
    }

    #[test]
    fn hosts_keep_the_order_of_the_file() {
        let dir = tempfile::tempdir().unwrap();
        write_config(
            dir.path(),
            "[hosts.zeta]\nendpoint = \"http://10.0.0.2:7676\"\n\n[hosts.alpha]\nendpoint = \"ssh://me@box\"\nremote = \"/run/ariadne.sock\"\n",
        );
        let config = parse_config(dir.path()).unwrap().expect("a config");
        let names: Vec<_> = config.hosts.0.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(names, ["zeta", "alpha"]);
        assert_eq!(
            config.hosts.0[1].1.remote.as_deref(),
            Some("/run/ariadne.sock")
        );
        assert_eq!(config.hosts.0[0].1.remote, None);
    }

    #[test]
    fn an_unknown_key_in_a_host_is_refused_by_name() {
        let dir = tempfile::tempdir().unwrap();
        write_config(
            dir.path(),
            "[hosts.box]\nendpoint = \"ssh://box\"\nremot = \"/x\"\n",
        );
        let err = parse_config(dir.path())
            .expect_err("unknown key")
            .to_string();
        assert!(err.contains("remot"), "{err}");
    }

    #[test]
    fn a_host_without_an_endpoint_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        write_config(dir.path(), "[hosts.box]\nremote = \"/x\"\n");
        let err = parse_config(dir.path())
            .expect_err("no endpoint")
            .to_string();
        assert!(err.contains("endpoint"), "{err}");
    }

    #[test]
    fn a_syntax_error_is_reported_rather_than_ignored() {
        let dir = tempfile::tempdir().unwrap();
        write_config(dir.path(), "socket_path = [not toml\n");
        assert!(matches!(
            parse_config(dir.path()),
            Err(ConfigError::Parse { .. })
        ));
    }
}
