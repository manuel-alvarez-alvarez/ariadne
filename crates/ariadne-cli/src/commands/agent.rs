//! `ariadne agent ...`

use std::io::{IsTerminal, Write};
use std::time::Duration;

use anyhow::{Context, Result, bail};
use clap::Subcommand;
use serde::Serialize;

use ariadne_api::agents::{
    AcpAgentDto, AcpAgentStatus, AgentConfigDto, AgentOperationDto, AgentOperationPhase,
    AgentOperationState,
};
use ariadne_client::Client;

use crate::output::listing::Listing;
use crate::output::{
    Column, Format, UNCAPPED, col, empty_state, ok_id_line, print, print_list, view, warn,
};

/// Columns of `agent ls`: the agent, the version that Ariadne installed, the
/// version that an upgrade installs, and its flags.
const LS: &[Column] = &[
    col("agent", UNCAPPED).title(),
    col("version", UNCAPPED),
    col("upgrade", UNCAPPED),
    col("flags", 44),
    col("defaults", 44).rank(1),
];

/// Columns of `agent ls --available`: what `agent install` takes.
const AVAILABLE: &[Column] = &[
    col("agent", UNCAPPED).id(),
    col("name", 44).title(),
    col("kind", UNCAPPED),
    col("version", UNCAPPED),
];

/// Columns of `agent refresh`: the registry's current discovery result.
const REFRESH: &[Column] = &[
    col("agent", UNCAPPED).id(),
    col("status", UNCAPPED).check(),
    col("command", 44).title().rank(1),
    col("reason", 44).rank(0),
];

/// What an empty flag list looks like in a table: a cell nobody can mistake
/// for a flag.
const EMPTY: &str = "-";

/// How long `install` and `upgrade` wait between two looks at an operation.
const FOLLOW: Duration = Duration::from_millis(250);

/// One row of `agent ls`.
#[derive(Serialize)]
struct Row {
    #[serde(flatten)]
    config: AgentConfigDto,
    version: Option<String>,
    upgrade_version: Option<String>,
}

/// `ariadne agent ...` — how each registry agent is launched.
///
/// The flags belong to the agent, not to the persona: every session that runs
/// on it is spawned and resumed with them, behind its registry command, and
/// an edit lands on the next launch.
#[derive(Subcommand)]
pub(crate) enum AgentCommand {
    /// List the installed and configured agents, their versions and flags
    Ls {
        /// List the agents of the ACP registry that are not installed
        #[arg(long)]
        available: bool,
    },
    /// Install an agent of the ACP registry
    ///
    /// Ariadne installs the version of the registry under its own home, and
    /// follows the install to its end. A failure prints its cause.
    Install {
        /// The agent's registry id, as `ariadne agent ls --available` lists it
        #[arg(add = clap_complete::engine::ArgValueCandidates::new(crate::complete::available_agents))]
        agent: String,
    },
    /// Upgrade an installed agent to the version of the ACP registry
    ///
    /// The old version stays until the new one passes its probe. A running
    /// session keeps the version that it started with.
    Upgrade {
        /// The agent's registry id, as `ariadne agent ls` lists it
        #[arg(add = clap_complete::engine::ArgValueCandidates::new(crate::complete::outdated_agents))]
        agent: String,
    },
    /// Remove an installed agent and its files
    ///
    /// Its flags, pins and model settings stay. The daemon refuses while a
    /// live session runs the agent.
    Uninstall {
        /// The agent's registry id, as `ariadne agent ls` lists it
        #[arg(add = clap_complete::engine::ArgValueCandidates::new(crate::complete::installed_agents))]
        agent: String,
    },
    /// Reprobe every agent and list its current status
    ///
    /// The daemon downloads the ACP registry first, so `ariadne agent ls`
    /// then shows each agent that has an upgrade. Nothing is installed.
    Refresh,
    /// Replace an agent's flags
    ///
    /// The list is replaced whole: `--flag` names every flag the agent is to
    /// be launched with, `--clear-flags` launches it with none, and `--reset`
    /// puts back what Ariadne ships for that agent. Exactly one of the three.
    Update {
        /// The agent's registry id, as `ariadne agent ls` lists it
        #[arg(add = clap_complete::engine::ArgValueCandidates::new(crate::complete::agent_ids))]
        agent: String,
        /// One flag to launch this agent with, repeatable
        ///
        /// Flags start with a dash, so a value clap could read as a flag of
        /// its own is taken as it is typed: `--flag --verbose`.
        #[arg(
            long = "flag",
            value_name = "FLAG",
            allow_hyphen_values = true,
            required_unless_present_any = ["reset", "clear_flags"],
            conflicts_with_all = ["reset", "clear_flags"],
        )]
        flags: Vec<String>,
        /// Launch this agent with no extra flags at all
        #[arg(long, conflicts_with = "reset")]
        clear_flags: bool,
        /// Put the flag list back to what Ariadne ships for this agent
        #[arg(long)]
        reset: bool,
    },
}

/// A flag list as a table shows it: the flags as they are launched, or
/// [`EMPTY`] when there are none.
fn flags_cell(flags: &[String]) -> String {
    match flags.is_empty() {
        true => EMPTY.to_string(),
        false => flags.join(" "),
    }
}

/// The flags Ariadne ships for `agent`, as the daemon reports them: what
/// `--reset` writes back, so a default that changes there changes here too.
async fn default_flags(client: &Client, agent: &str) -> Result<Vec<String>> {
    client
        .list_agent_configs()
        .await?
        .into_iter()
        .find(|c| c.agent_id == agent)
        .map(|c| c.default_flags)
        .with_context(|| format!("the daemon knows no agent {agent}"))
}

pub(crate) async fn run(client: &Client, cmd: AgentCommand, format: Format) -> Result<()> {
    match cmd {
        AgentCommand::Ls { available: false } => ls(client).await?.print(format)?,
        AgentCommand::Ls { available: true } => available(client).await?.print(format)?,
        AgentCommand::Install { agent } => {
            let started = client.install_agent(&agent).await?;
            finish(client, started, "installed", format).await?;
        }
        AgentCommand::Upgrade { agent } => {
            let started = client.upgrade_agent(&agent).await?;
            finish(client, started, "upgraded", format).await?;
        }
        AgentCommand::Uninstall { agent } => {
            let removed = client.uninstall_agent(&agent).await?;
            confirm(format, &removed, "uninstalled")?;
        }
        AgentCommand::Refresh => refresh(client, format).await?,
        AgentCommand::Update {
            agent,
            flags,
            clear_flags: _,
            reset,
        } => {
            let extra_flags = match reset {
                true => default_flags(client, &agent).await?,
                // `--clear-flags` is the empty list, which is exactly what
                // `flags` already is: clap has seen to it that one of the two
                // was given, and that neither came with the other.
                false => flags,
            };
            let config = client.update_agent_config(&agent, extra_flags).await?;
            print(format, &config, || {
                outln!(
                    "{}",
                    ok_id_line(view().color, view().quiet, "updated", &config.agent_id)
                );
            })?;
        }
    }
    Ok(())
}

/// Follow the operation of `started` to its end, then say how it ended. A
/// failure is an error with the cause that the daemon gives.
async fn finish(client: &Client, started: AcpAgentDto, verb: &str, format: Format) -> Result<()> {
    let version = started.operation.as_ref().map(|op| op.version.clone());
    let mut agent = started;
    let mut progress = Progress::default();
    let failed = loop {
        match &agent.operation {
            None => break None,
            Some(op) if op.state == AgentOperationState::Failed => {
                break Some(op.error.clone().unwrap_or_else(|| "unknown cause".into()));
            }
            Some(op) => progress.show(&agent.id, op),
        }
        tokio::time::sleep(FOLLOW).await;
        let id = agent.id;
        agent = client
            .list_acp_agents()
            .await?
            .into_iter()
            .find(|agent| agent.id == id)
            .with_context(|| format!("the daemon lists no agent {id}"))?;
    };
    progress.clear();
    if let Some(cause) = failed {
        bail!("{} was not {verb}: {cause}", agent.id);
    }
    // A daemon that restarted meanwhile forgot the operation, not its result.
    let installed = agent.install.as_ref().map(|install| &install.version);
    if version.is_some() && installed != version.as_ref() {
        bail!(
            "{} was not {verb}: the daemon stopped during the operation",
            agent.id
        );
    }
    confirm(format, &agent, verb)?;
    if let Some(reason) = &agent.rejection_reason {
        warn(&format!("{} cannot run a session yet: {reason}", agent.id));
    }
    Ok(())
}

fn confirm(format: Format, agent: &AcpAgentDto, verb: &str) -> Result<()> {
    print(format, agent, || {
        let line = ok_id_line(view().color, view().quiet, verb, &agent.id);
        match &agent.install {
            Some(install) if !view().quiet => outln!("{line} {}", install.version),
            _ => outln!("{line}"),
        }
    })
}

/// The one line of a running operation, on a terminal only.
#[derive(Default)]
struct Progress {
    shown: bool,
}

impl Progress {
    fn show(&mut self, id: &str, operation: &AgentOperationDto) {
        let mut out = std::io::stderr();
        if out.is_terminal() {
            self.shown = true;
            let _ = write!(out, "\r\x1b[K{id}: {}", progress_text(operation));
            let _ = out.flush();
        }
    }

    fn clear(&mut self) {
        if std::mem::take(&mut self.shown) {
            let _ = write!(std::io::stderr(), "\r\x1b[K");
        }
    }
}

fn progress_text(operation: &AgentOperationDto) -> String {
    let megabytes = |bytes: u64| format!("{:.1} MB", bytes as f64 / 1_000_000.0);
    match (
        operation.phase,
        operation.received_bytes,
        operation.total_bytes,
    ) {
        (AgentOperationPhase::Downloading, Some(received), Some(total)) => {
            format!(
                "downloading {} of {}",
                megabytes(received),
                megabytes(total)
            )
        }
        (AgentOperationPhase::Downloading, Some(received), None) => {
            format!("downloading {}", megabytes(received))
        }
        (AgentOperationPhase::Downloading, None, _) => "downloading".into(),
        (AgentOperationPhase::Installing, ..) => "installing".into(),
        (AgentOperationPhase::Probing, ..) => "probing".into(),
    }
}

/// `agent ls`, as one host answers it.
pub(crate) async fn ls(client: &Client) -> Result<Listing> {
    let agents = client.list_acp_agents().await?;
    let rows: Vec<Row> = client
        .list_agent_configs()
        .await?
        .into_iter()
        .map(|config| {
            let agent = agents.iter().find(|agent| agent.id == config.agent_id);
            Row {
                version: agent
                    .and_then(|agent| agent.install.as_ref())
                    .map(|install| install.version.clone()),
                upgrade_version: agent.and_then(|agent| agent.upgrade_version.clone()),
                config,
            }
        })
        .collect();
    Listing::of(
        &rows,
        LS,
        |row| {
            vec![
                row.config.agent_id.clone(),
                cell(row.version.as_deref()),
                cell(row.upgrade_version.as_deref()),
                flags_cell(&row.config.extra_flags),
                flags_cell(&row.config.default_flags),
            ]
        },
        empty_state(
            "No agents are installed.",
            Some("ariadne agent ls --available"),
        ),
    )
}

/// `agent ls --available`, as one host answers it.
pub(crate) async fn available(client: &Client) -> Result<Listing> {
    let mut agents = client.list_acp_agents().await?;
    agents.retain(|agent| agent.status == AcpAgentStatus::NotInstalled);
    Listing::of(
        &agents,
        AVAILABLE,
        |agent| {
            vec![
                agent.id.clone(),
                agent.name.clone(),
                cell(agent.kind.map(|kind| kind.as_str())),
                cell(agent.index_version.as_deref()),
            ]
        },
        empty_state(
            "Every agent of the ACP registry is installed.",
            Some("ariadne agent ls"),
        ),
    )
}

fn cell(value: Option<&str>) -> String {
    value.unwrap_or(EMPTY).to_string()
}

/// Reprobe the ACP registry, then show exactly the snapshot the daemon
/// answered with. A rejected entry keeps its reason in the table rather than
/// disappearing: installing or correcting its command is what refresh is for.
async fn refresh(client: &Client, format: Format) -> Result<()> {
    let mut agents = client.refresh_acp_agents().await?;
    agents.retain(|agent| agent.status != AcpAgentStatus::NotInstalled);
    print_list(
        format,
        &agents,
        REFRESH,
        refresh_row,
        empty_state(
            "No agents are installed.",
            Some("ariadne agent ls --available"),
        ),
    )
}

fn refresh_row(agent: &AcpAgentDto) -> Vec<String> {
    refresh_row_values(
        &agent.id,
        agent.status,
        &agent.command,
        agent.rejection_reason.as_deref(),
    )
}

fn refresh_row_values(
    id: &str,
    status: AcpAgentStatus,
    command: &[String],
    rejection_reason: Option<&str>,
) -> Vec<String> {
    vec![
        id.into(),
        match status {
            AcpAgentStatus::Ready => "ok",
            AcpAgentStatus::Rejected | AcpAgentStatus::NotInstalled => "warn",
        }
        .into(),
        command.join(" "),
        rejection_reason.unwrap_or(EMPTY).into(),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use axum::extract::State;
    use axum::http::StatusCode;
    use axum::routing::post;
    use axum::{Json, Router};

    use ariadne_api::error::ErrorBody;
    use ariadne_client::ClientError;

    #[test]
    fn a_flag_list_reads_as_a_command_line_and_an_empty_one_as_a_dash() {
        assert_eq!(flags_cell(&[]), EMPTY);
        assert_eq!(
            flags_cell(&["--auto".into(), "--verbose".into()]),
            "--auto --verbose"
        );
    }

    #[test]
    fn the_agent_keeps_the_agent_column_name() {
        let table = crate::output::render_table(
            LS,
            &[vec![String::new(); LS.len()]],
            &crate::output::View::plain(),
        )
        .expect("table");
        let header = table.lines().next().expect("header");
        assert!(header.contains("AGENT"), "{table}");
        assert!(!header.contains("TITLE"), "{table}");
    }

    #[test]
    fn a_rejected_agent_keeps_its_reason_in_the_refresh_row() {
        let reason = "the agent did not answer";
        let row = refresh_row_values(
            "rejected",
            AcpAgentStatus::Rejected,
            &["missing-agent".into(), "acp".into()],
            Some(reason),
        );
        assert_eq!(row, ["rejected", "warn", "missing-agent acp", reason]);
        assert_eq!(REFRESH[1].cell, crate::output::table::Cell::Check);
    }

    #[tokio::test]
    async fn refresh_calls_the_reprobe_endpoint_once() {
        async fn handler(State(calls): State<Arc<AtomicUsize>>) -> Json<Vec<serde_json::Value>> {
            calls.fetch_add(1, Ordering::SeqCst);
            Json(vec![])
        }

        let calls = Arc::new(AtomicUsize::new(0));
        let app = Router::new()
            .route("/v1/acp-agents/refresh", post(handler))
            .with_state(calls.clone());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

        refresh(&Client::tcp(format!("http://{address}")), Format::Json)
            .await
            .unwrap();
        server.abort();

        assert_eq!(calls.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn refresh_keeps_the_daemon_error_message() {
        async fn handler() -> (StatusCode, Json<ErrorBody>) {
            (
                StatusCode::CONFLICT,
                Json(ErrorBody::new("refresh_refused", "the registry is busy")),
            )
        }

        let app = Router::new().route("/v1/acp-agents/refresh", post(handler));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

        let error = refresh(&Client::tcp(format!("http://{address}")), Format::Table)
            .await
            .unwrap_err();
        server.abort();

        assert_eq!(
            error.downcast_ref::<ClientError>().unwrap().human(),
            "the registry is busy"
        );
    }
}
