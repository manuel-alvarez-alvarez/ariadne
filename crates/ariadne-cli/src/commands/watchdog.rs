//! Watchdog commands (042).
use crate::output::{self, Format, UNCAPPED, col};
use anyhow::{Result, bail};
use ariadne_api::watchdog::*;
use ariadne_client::Client;
use clap::Subcommand;
#[derive(Subcommand)]
pub(crate) enum WatchdogCommand {
    Show,
    #[command(group(clap::ArgGroup::new("setting").required(true).multiple(true).args(["on","off","model","effort","held_wait_secs"])))]
    Set {
        #[arg(long, conflicts_with = "off")]
        on: bool,
        #[arg(long)]
        off: bool,
        #[arg(long)]
        model: Option<String>,
        #[arg(long)]
        effort: Option<String>,
        /// Seconds a task may wait on a held host before the watchdog hears
        /// of it, from 60 to 86400.
        #[arg(long)]
        held_wait_secs: Option<i64>,
    },
    Incidents {
        #[arg(long)]
        all: bool,
        #[arg(long)]
        kind: Option<String>,
        #[arg(long, conflicts_with = "all")]
        state: Option<String>,
    },
    Incident {
        id: String,
    },
    Notes {
        #[command(subcommand)]
        command: Option<NotesCommand>,
    },
    Mutes,
    Unmute {
        id: String,
    },
    Attach,
}
#[derive(Subcommand)]
pub(crate) enum NotesCommand {
    Set {
        #[arg(long)]
        file: std::path::PathBuf,
    },
}
fn set_body(
    on: bool,
    off: bool,
    model: Option<String>,
    effort: Option<String>,
    held_wait_secs: Option<i64>,
) -> UpdateWatchdogRequest {
    UpdateWatchdogRequest {
        enabled: if on {
            Some(true)
        } else if off {
            Some(false)
        } else {
            None
        },
        model,
        effort: effort.map(Some),
        held_wait_secs,
    }
}
pub(crate) async fn run(client: &Client, command: WatchdogCommand, format: Format) -> Result<()> {
    match command {
        WatchdogCommand::Show => {
            let row: WatchdogDto = client.get_json("/v1/watchdog").await?;
            print_record(format, &row)?;
        }
        WatchdogCommand::Set {
            on,
            off,
            model,
            effort,
            held_wait_secs,
        } => {
            let row: WatchdogDto = client
                .put_json(
                    "/v1/watchdog",
                    &set_body(on, off, model, effort, held_wait_secs),
                )
                .await?;
            print_record(format, &row)?;
        }
        WatchdogCommand::Incidents { all, kind, state } => {
            let mut path = String::from("/v1/watchdog/incidents?");
            if all {
                path.push_str("state=all&");
            }
            if let Some(state) = state {
                path.push_str(&format!("state={}&", super::path_segment(&state)));
            }
            if let Some(kind) = kind {
                path.push_str(&format!("kind={}", super::path_segment(&kind)));
            }
            let rows: IncidentsResponse = client.get_json(&path).await?;
            output::print_list(
                format,
                &rows.incidents,
                &[
                    col("id", UNCAPPED),
                    col("kind", UNCAPPED),
                    col("subject", 40),
                    col("count", UNCAPPED),
                    col("state", UNCAPPED),
                    col("disposition", UNCAPPED),
                    col("age", UNCAPPED),
                ],
                |r| {
                    vec![
                        r.id.clone(),
                        r.kind.clone(),
                        r.subject["label"].as_str().unwrap_or("-").into(),
                        r.count.to_string(),
                        r.state.clone(),
                        r.disposition.clone().unwrap_or_else(|| "-".into()),
                        output::age(&r.first_seen_at, chrono::Utc::now()),
                    ]
                },
                "",
            )?;
        }
        WatchdogCommand::Incident { id } => {
            let row: IncidentDetailDto = client
                .get_json(&format!(
                    "/v1/watchdog/incidents/{}",
                    super::path_segment(&id)
                ))
                .await?;
            print_record(format, &row)?;
        }
        WatchdogCommand::Notes { command: None } => {
            let row: NotesDto = client.get_json("/v1/watchdog/notes").await?;
            output::print(format, &row, || print!("{}", row.body))?;
        }
        WatchdogCommand::Notes {
            command: Some(NotesCommand::Set { file }),
        } => {
            let _: NotesDto = client
                .put_json(
                    "/v1/watchdog/notes",
                    &WriteNotesRequest {
                        body: std::fs::read_to_string(file)?,
                    },
                )
                .await?;
        }
        WatchdogCommand::Mutes => {
            let rows: MutesResponse = client.get_json("/v1/watchdog/mutes").await?;
            output::print_list(
                format,
                &rows.mutes,
                &[
                    col("id", UNCAPPED),
                    col("location", UNCAPPED),
                    col("reason", UNCAPPED),
                ],
                |r| vec![r.id.clone(), r.location.clone(), r.reason.clone()],
                "",
            )?;
        }
        WatchdogCommand::Unmute { id } => {
            client
                .send_no_content::<()>(
                    http::Method::DELETE,
                    &format!("/v1/watchdog/mutes/{}", super::path_segment(&id)),
                    None,
                )
                .await?;
        }
        WatchdogCommand::Attach => {
            let row: WatchdogDto = client.get_json("/v1/watchdog").await?;
            let Some(id) = row.session_id else {
                bail!("The watchdog has no session. State: {}", row.state);
            };
            super::attach::attach(client, &id, None).await?;
        }
    }
    Ok(())
}
fn print_record<T: serde::Serialize>(format: Format, row: &T) -> Result<()> {
    output::print(format, row, || {
        let value = serde_json::to_value(row).expect("record serializes");
        if let Some(object) = value.as_object() {
            for (key, value) in object {
                println!(
                    "{key}: {}",
                    value
                        .as_str()
                        .map(str::to_owned)
                        .unwrap_or_else(|| value.to_string())
                );
            }
        }
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn each_watchdog_command_has_its_kind() {
        use crate::hosts::Kind;
        use clap::FromArgMatches;
        for (args, path, expected) in [
            (vec!["show"], "show", Kind::ReadEach),
            (vec!["set", "--on"], "set", Kind::HostOwned),
            (vec!["incidents"], "incidents", Kind::List),
            (vec!["incident", "id"], "incident", Kind::ReadOne),
            (vec!["notes"], "notes", Kind::ReadEach),
            (
                vec!["notes", "set", "--file", "notes"],
                "notes set",
                Kind::HostOwned,
            ),
            (vec!["mutes"], "mutes", Kind::List),
            (vec!["unmute", "id"], "unmute", Kind::HostOwned),
            (vec!["attach"], "attach", Kind::Write),
        ] {
            let matches = crate::cli::command()
                .try_get_matches_from(["ariadne", "watchdog"].into_iter().chain(args))
                .unwrap();
            let cli = crate::cli::Cli::from_arg_matches(&matches).unwrap();
            assert_eq!(
                crate::hosts::kind(&format!("watchdog {path}"), &cli.command),
                expected
            );
        }
    }
    #[test]
    fn set_sends_only_the_flags_it_is_given() {
        assert_eq!(
            serde_json::to_value(set_body(true, false, None, None, None)).unwrap(),
            serde_json::json!({"enabled":true})
        );
        assert_eq!(
            serde_json::to_value(set_body(
                false,
                false,
                Some("codex-acp:model".into()),
                None,
                None
            ))
            .unwrap(),
            serde_json::json!({"model":"codex-acp:model"})
        );
        assert_eq!(
            serde_json::to_value(set_body(false, false, None, None, Some(900))).unwrap(),
            serde_json::json!({"held_wait_secs":900})
        );
    }
}
