//! CLI command implementations.

pub(crate) mod agent;
pub(crate) mod ai_gateway;
pub(crate) mod attach;
pub(crate) mod attention;
pub(crate) mod completions;
pub(crate) mod console;
pub(crate) mod daemon;
pub(crate) mod dashboard;
pub(crate) mod doctor;
pub(crate) mod events;
#[cfg(test)]
pub(crate) mod fixtures;
pub(crate) mod follow;
pub(crate) mod forge;
pub(crate) mod goal;
pub(crate) mod issue;
pub(crate) mod mcp;
pub(crate) mod models;
pub(crate) mod permissions;
pub(crate) mod pr;
pub(crate) mod query;
pub(crate) mod repo;
pub(crate) mod resolve;
pub(crate) mod session;
pub(crate) mod skill;
pub(crate) mod task;
pub(crate) mod transcript;
pub(crate) mod workflow;

use std::io::{IsTerminal, Write};
use std::path::PathBuf;

use anyhow::{Context, Result};
use serde_json::json;

use ariadne_client::{Client, endpoint};
use ariadne_core::models::ModelRef;
use ariadne_core::probe;

use crate::cli::Command;
use crate::output::listing::Listing;
use crate::output::{Format, print, print_kv, short_id, warn};

/// Whether `command` is a list that redraws until it is stopped.
pub(crate) fn watches(command: &Command) -> bool {
    matches!(
        command,
        Command::Attention { watch: true, .. }
            | Command::Goal {
                command: goal::GoalCommand::Ls { watch: true, .. },
            }
            | Command::Pr {
                command: pr::PrCommand::Ls { watch: true, .. },
            }
            | Command::Session {
                command: session::SessionCommand::Ls { watch: true, .. },
            }
            | Command::Task {
                command: task::TaskCommand::Ls { watch: true, .. },
            }
    )
}

/// The list `command` reads, as one host answers it, for `--host all` to draw
/// one list of every host. `None` for a command that is no such list: a
/// watched list redraws, and is not merged here.
pub(crate) async fn listing(
    client: &Client,
    command: &Command,
    format: Format,
) -> Option<Result<Listing>> {
    use permissions::{LearnedPermissionsCommand, PermissionsCommand};
    Some(match command {
        Command::Agent {
            command: agent::AgentCommand::Ls { available },
        } => match available {
            true => agent::available(client).await,
            false => agent::ls(client).await,
        },
        Command::AiGateway {
            command: ai_gateway::AiGatewayCommand::Ls,
        } => ai_gateway::ls(client).await,
        Command::Attention {
            command: None,
            watch: _,
        } => attention::list(client).await,
        Command::Dashboard {
            command: dashboard::DashboardCommand::Ls,
        } => dashboard::ls(client).await,
        Command::Goal {
            command:
                goal::GoalCommand::Ls {
                    statuses,
                    all,
                    watch: _,
                },
        } => goal::list(client, statuses, *all).await,
        Command::Issue {
            command: issue::IssueCommand::Ls { repo, all },
        } => issue::ls(client, repo, *all).await,
        Command::Models {
            command: models::ModelsCommand::Ls { agent },
        } => models::ls(client, agent.as_deref()).await,
        Command::Permissions {
            command: PermissionsCommand::Learned(LearnedPermissionsCommand::List { repo }),
        } => permissions::learned_list(client, repo.as_deref()).await,
        Command::Pr {
            command:
                pr::PrCommand::Ls {
                    repo,
                    mine,
                    review_requests,
                    watch: _,
                },
        } => pr::ls(client, repo.clone(), *mine, *review_requests).await,
        Command::Pr {
            command: pr::PrCommand::Search { repo, query },
        } => pr::search(client, repo, query).await,
        Command::Repo {
            command: repo::RepoCommand::Ls,
        } => repo::ls(client).await,
        Command::Session {
            command: command @ session::SessionCommand::Ls { .. },
        } => session::list(client, command, format).await,
        Command::Skill {
            command: skill::SkillCommand::Ls,
        } => skill::ls(client).await,
        Command::Task {
            command:
                task::TaskCommand::Ls {
                    goal,
                    no_goal,
                    statuses,
                    all,
                    step,
                    tree,
                    parent,
                    top,
                    watch: _,
                },
        } => {
            let scope = task::Scope {
                goal: goal.clone(),
                no_goal: *no_goal,
                tree: tree.clone(),
                parent: parent.clone(),
                top: *top,
            };
            task::list(client, scope, statuses, *all, step.as_deref()).await
        }
        Command::Workflow {
            command: workflow::WorkflowCommand::Ls,
        } => workflow::ls(client).await,
        _ => return None,
    })
}

/// `ariadne version` — client version always, daemon version when reachable.
///
/// A daemon that did not answer is not a failure of `version` itself, so it
/// stays on stdout — but it is still a line a person reads, so no "client
/// error (Connect)" in it.
pub(crate) async fn version(client: &Client, format: Format) -> Result<()> {
    let daemon = client.version().await;
    let client_version = env!("CARGO_PKG_VERSION");
    // Two builds talking to each other is where the odd 404 and the missing
    // field come from, so it is said out loud rather than left to be noticed.
    let mismatch = daemon
        .as_ref()
        .ok()
        .map(|v| v.version.as_str())
        .filter(|version| *version != client_version);
    let payload = json!({
        "client": {"name": "ariadne", "version": client_version},
        "daemon": match &daemon {
            Ok(v) => json!({"name": v.name, "version": v.version}),
            Err(e) => json!({"error": e.human()}),
        },
        "endpoint": client.endpoint(),
        "mismatch": mismatch.is_some(),
    });
    print(format, &payload, || {
        print_kv(&[
            ("client", format!("ariadne {client_version}")),
            (
                "daemon",
                match &daemon {
                    Ok(v) => format!("{} {}", v.name, v.version),
                    Err(e) => e.human(),
                },
            ),
            // The endpoint has been in `--format json` all along: which
            // daemon answered is half of what the two versions mean.
            ("endpoint", client.endpoint().to_string()),
        ]);
        if let Some(version) = mismatch {
            warn(&version_mismatch(client_version, version));
        }
    })
}

/// What a client and a daemon of different builds are told to do about it.
fn version_mismatch(client: &str, daemon: &str) -> String {
    format!(
        "warning: this client is {client} and the daemon is {daemon} — restart it \
         with: ariadne daemon stop && ariadne daemon start"
    )
}

/// What an irreversible command is about to act on: the kind of thing, the
/// title a person recognises it by, and the id that pins it down.
///
/// Both halves of [`confirm`] need it — the question a person answers and the
/// refusal a script gets — and neither may name something other than what is
/// about to go.
pub(crate) struct Subject {
    kind: &'static str,
    title: String,
    id: String,
}

impl Subject {
    pub(crate) fn new(kind: &'static str, title: impl Into<String>, id: impl Into<String>) -> Self {
        Self {
            kind,
            title: title.into(),
            id: id.into(),
        }
    }

    /// How a question names it: the title, and the short id every table and
    /// the whole UI show — which is what the reader has in front of them.
    pub(crate) fn named(&self) -> String {
        format!("\"{}\" ({})", self.title, short_id(&self.id))
    }
}

/// Ask before something irreversible, and take silence for "no".
///
/// `yes` (`-y`) answers for the caller. A stdin that is not a terminal has
/// nobody to ask, and used to be taken for a yes: `echo | ariadne goal rm
/// <id>` and a cron line deleted without ever saying `--yes`. It is refused
/// instead, the way docker and gh refuse it — the caller writes `--yes` when
/// that is what they meant. Declining is an error too, so `ariadne goal
/// cancel x && deploy` does not run the second half.
pub(crate) fn confirm(verb: &str, subject: &Subject, question: &str, yes: bool) -> Result<()> {
    if yes {
        return Ok(());
    }
    if !std::io::stdin().is_terminal() {
        // The full id, not the short one the question shows: this line is
        // read out of a log, where the id is what identifies the thing.
        return Err(crate::error::Failure::usage(format!(
            "refusing to {verb} {} \"{}\" ({}) without --yes: stdin is not a terminal",
            subject.kind, subject.title, subject.id
        ))
        .err());
    }
    // The prompt is not output: it belongs on stderr with the other notes.
    eprint!("{question} [y/N] ");
    std::io::stderr().flush().ok();
    let mut answer = String::new();
    std::io::stdin()
        .read_line(&mut answer)
        .context("reading your answer")?;
    match answer.trim().to_ascii_lowercase().as_str() {
        "y" | "yes" => Ok(()),
        _ => Err(crate::error::Failure::usage("aborted").err()),
    }
}

/// The one status `GET /v1/tasks` and `GET /v1/sessions` filter by, when the
/// caller named exactly one: those two endpoints take a single status, so
/// several are narrowed on the answer instead — as `session ls --seat`
/// already is. Asking for the one there is keeps the common filter where it
/// belongs, at the daemon.
pub(crate) fn one_of<T: Copy>(statuses: &[T]) -> Option<T> {
    match statuses {
        [only] => Some(*only),
        _ => None,
    }
}

/// How one staffed agent is named to a reader: an agent has no name of its
/// own, so it is named by the skills it carries.
///
/// An agent on `coding` and `testing` reads as exactly that, which is more
/// than a name would have said. One with no skills is a generic agent with
/// nothing but its task, and says so.
pub(crate) fn agent_label(skills: &[String]) -> String {
    match skills.is_empty() {
        true => "no skills".to_string(),
        false => skills.join(", "),
    }
}

/// A column's capability band, as `workflow check` and `goal inspect` show
/// it: every rank it named, joined, or a dash where it named none.
pub(crate) fn ranks_label(ranks: &[ariadne_core::models::ModelRank]) -> String {
    match ranks.is_empty() {
        true => "-".to_string(),
        false => ranks
            .iter()
            .map(|r| r.as_str())
            .collect::<Vec<_>>()
            .join(", "),
    }
}

/// `skills · model @ effort`: what an agent knows, and what it runs on.
///
/// An effort that was never pinned says nothing at all rather than a word for
/// it: the model is then run at whatever its agent runs it at, and a `@`
/// with a guess after it would read as a choice somebody made.
pub(crate) fn agent_pin_label(skills: &[String], model: &str, effort: Option<&str>) -> String {
    match effort {
        Some(effort) => format!("{} · {model} @ {effort}", agent_label(skills)),
        None => format!("{} · {model}", agent_label(skills)),
    }
}

/// Resolve the ariadne home directory the same way the daemon does.
fn ariadne_home(home_override: Option<PathBuf>) -> PathBuf {
    endpoint::home(home_override).unwrap_or_else(|| PathBuf::from(".ariadne"))
}

/// Find the ariadned binary: next to the current executable, else on PATH.
pub(crate) fn find_ariadned() -> Result<PathBuf> {
    if let Ok(me) = std::env::current_exe()
        && let Some(dir) = me.parent()
    {
        let sibling = dir.join("ariadned");
        if probe::is_executable(&sibling) {
            return Ok(sibling);
        }
    }
    on_path("ariadned").context("ariadned not found next to ariadne or on PATH")
}

/// A runnable binary of that name on *this shell's* `PATH`.
///
/// [`ariadne_core::probe`] takes the `PATH` as a parameter because the
/// daemon's is not this one; everything on this side of the wire means the
/// environment's.
pub(crate) fn on_path(name: &str) -> Option<PathBuf> {
    probe::which(&std::env::var_os("PATH")?, name)
}

/// Append `query` to `base` as a URL-encoded query string. Filters that are
/// `None` are omitted; when nothing remains, `base` is returned untouched
/// (no stray `?`).
pub(crate) fn query_path(base: &str, query: &impl serde::Serialize) -> Result<String> {
    let qs = serde_urlencoded::to_string(query)?;
    Ok(match qs.is_empty() {
        true => base.to_string(),
        false => format!("{base}?{qs}"),
    })
}

/// The word `--effort` writes for "the agent's own", which is also how the
/// daemon reads it: `task update --effort default` runs the model at whatever
/// its agent runs it at. Efforts only — a model is required, so no
/// `--model` takes it.
pub(crate) const DEFAULT: &str = "default";

/// One `--model <agent>:<model>` off the command line, as the daemon spells
/// it back: the registry agent that runs it, and after the `:` one model of
/// it — both required, since a model is required and no agent default stands
/// in for one.
///
/// [`ModelRef`] is where the spelling lives, so a typo is refused here in the
/// same words the daemon would have refused it in — and never leaves the
/// shell. Whether the registry holds the agent is the daemon's to answer.
pub(crate) fn parse_model(s: &str) -> Result<String, String> {
    s.parse::<ModelRef>().map(|m| m.to_string())
}

/// One `--effort <EFFORT>` off the command line: the reasoning effort the
/// pinned model is run at.
///
/// Which efforts a model takes is the model's own business — `ariadne models
/// ls` lists them, and they differ between agents and between models of one
/// agent — so the only thing settled here is that an effort was written at
/// all. The daemon knows the model this effort will run at, and refuses one
/// that does not belong to it in words this side could not have written.
pub(crate) fn parse_effort(s: &str) -> Result<String, String> {
    match s.trim().is_empty() {
        true => Err(
            "no effort was named — write one of the efforts `ariadne models ls` \
             lists for the model"
                .to_string(),
        ),
        false => Ok(s.to_string()),
    }
}

/// The same, plus the one word an update takes beside an effort: [`DEFAULT`],
/// which runs the model at whatever its agent runs it at.
pub(crate) fn parse_effort_or_default(s: &str) -> Result<String, String> {
    if s == DEFAULT {
        return Ok(DEFAULT.to_string());
    }
    parse_effort(s).map_err(|e| format!("{e}; or \"{DEFAULT}\" to pin no effort at all"))
}

/// One caller-typed value as a single path segment.
///
/// A skill answers to its name, and a name written by a user is free text —
/// a space is not a character a URI may carry, and `ariadne skill inspect "my
/// skill"` used to reach the client with it raw and panic on the URI it could
/// not build.
/// Everything outside the unreserved set (RFC 3986 §2.3) is escaped rather
/// than only what is known to hurt, and `/` with it: the value is one
/// whole segment, so a slash inside it is data, never structure.
pub(crate) fn path_segment(value: &str) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut out = String::with_capacity(value.len());
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                out.push(byte as char);
            }
            _ => {
                out.push('%');
                out.push(HEX[(byte >> 4) as usize] as char);
                out.push(HEX[(byte & 0xf) as usize] as char);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    use ariadne_api::sessions::SessionListQuery;
    use ariadne_api::tasks::TaskListQuery;
    use ariadne_core::{SessionStatus, TaskStatus};

    /// A client and a daemon of different builds is the cause of the odd 404
    /// and the missing field, so the warning names both versions and the two
    /// commands that fix it.
    #[test]
    fn a_version_mismatch_says_which_two_and_what_to_do() {
        let warning = version_mismatch("0.4.0", "0.3.1");
        assert!(warning.contains("0.4.0"), "{warning}");
        assert!(warning.contains("0.3.1"), "{warning}");
        assert!(warning.contains("ariadne daemon stop"), "{warning}");
        assert!(warning.contains("ariadne daemon start"), "{warning}");
    }

    /// `-y` answers for the caller: nothing is read, and nothing blocks.
    #[test]
    fn yes_skips_the_confirmation() {
        let subject = Subject::new("goal", "Ship the board", "01m15hg1d4j6de91a4amkhsfgt");
        assert!(confirm("delete", &subject, "Delete it?", true).is_ok());
    }

    /// Nobody is there to answer in a pipe or a cron line, so the command
    /// refuses rather than acting: exit 2, and a line naming what it did not
    /// touch and the flag that would have let it.
    #[test]
    fn a_pipe_is_refused_rather_than_taken_for_a_yes() {
        let subject = Subject::new("goal", "Ship the board", "01m15hg1d4j6de91a4amkhsfgt");
        // Cargo runs tests with stdin closed, which is the case this is about.
        let err = confirm("delete", &subject, "Delete it?", false).expect_err("a refusal");
        assert_eq!(
            err.to_string(),
            "refusing to delete goal \"Ship the board\" (01m15hg1d4j6de91a4amkhsfgt) \
             without --yes: stdin is not a terminal"
        );
        assert_eq!(crate::error::exit(&err), crate::error::Exit::Usage);
    }

    /// A question names the short id beside the title: the id a table or the
    /// UI put in front of whoever is about to answer it.
    #[test]
    fn a_subject_is_named_by_its_title_and_its_short_id() {
        let subject = Subject::new("goal", "Ship the board", "01m15hg1d4j6de91a4amkhsfgt");
        assert_eq!(subject.named(), "\"Ship the board\" (…amkhsfgt)");
    }

    /// Filters that were not given leave no trace, and the ones that were are
    /// URL-encoded in the daemon's own spelling.
    #[test]
    fn a_query_carries_only_the_filters_that_were_given() {
        assert_eq!(
            query_path("/v1/tasks", &TaskListQuery::default()).unwrap(),
            "/v1/tasks"
        );
        assert_eq!(
            query_path(
                "/v1/tasks",
                &TaskListQuery {
                    goal: Some("a b&c".into()),
                    status: Some(TaskStatus::InProgress),
                    ..TaskListQuery::default()
                }
            )
            .unwrap(),
            "/v1/tasks?goal=a+b%26c&status=in_progress"
        );
        assert_eq!(
            query_path(
                "/v1/sessions",
                &SessionListQuery {
                    status: Some(SessionStatus::Failed),
                    ..SessionListQuery::default()
                }
            )
            .unwrap(),
            "/v1/sessions?status=failed"
        );
    }

    /// What a model may be run at is the model's own business — the daemon
    /// holds the catalogue and refuses what does not belong — so this side
    /// only insists that an effort was written at all.
    #[test]
    fn an_effort_is_only_checked_for_being_one() {
        assert_eq!(parse_effort("high").as_deref(), Ok("high"));
        assert_eq!(
            parse_effort("ultra").as_deref(),
            Ok("ultra"),
            "an effort no claude model takes still travels: the daemon knows \
             which model it is about to run at"
        );
        assert_eq!(
            parse_effort("gpt-5-codex-high").as_deref(),
            Ok("gpt-5-codex-high"),
            "an opencode variant is an effort like any other"
        );
        let err = parse_effort("   ").expect_err("no effort at all");
        assert!(err.contains("no effort was named"), "{err}");
        assert!(err.contains("ariadne models ls"), "{err}");
    }

    /// The one word an update writes beside an effort, and it is the same word
    /// `--model` takes: the pin goes back to whatever the agent runs the
    /// model at.
    #[test]
    fn an_update_takes_default_beside_an_effort() {
        assert_eq!(parse_effort_or_default("default").as_deref(), Ok("default"));
        assert_eq!(parse_effort_or_default("xhigh").as_deref(), Ok("xhigh"));
        let err = parse_effort_or_default("").expect_err("no effort at all");
        assert!(err.contains("no effort was named"), "{err}");
        assert!(err.contains("\"default\""), "{err}");
    }

    /// An agent reads as the two things it is: the skills it carries and the
    /// model it runs on — and, only where one was pinned, how deeply it
    /// reasons there.
    #[test]
    fn an_agent_label_says_the_skills_and_the_pin_beside_them() {
        let skills = ["code-review".to_string(), "security-review".to_string()];
        assert_eq!(
            agent_pin_label(&skills, "codex-acp:gpt-5.6-luna", Some("high")),
            "code-review, security-review · codex-acp:gpt-5.6-luna @ high"
        );
        assert_eq!(
            agent_pin_label(&skills, "codex-acp:gpt-5.6-luna", None),
            "code-review, security-review · codex-acp:gpt-5.6-luna",
            "no effort pinned is the CLI's own, which is not a choice to print"
        );

        // An agent with no skills is legal, and rarely what anybody wanted.
        assert_eq!(agent_label(&[]), "no skills");
    }

    /// Ids pass through untouched; a name — free text, which is what made
    /// this necessary — is escaped whole, so nothing in it reads as structure.
    #[test]
    fn a_path_segment_escapes_everything_that_is_not_unreserved() {
        assert_eq!(
            path_segment("01M0R9EPJK7QYAGYCN31E8EF58"),
            "01M0R9EPJK7QYAGYCN31E8EF58"
        );
        assert_eq!(path_segment("My Reviewer"), "My%20Reviewer");
        assert_eq!(path_segment("../goals/01G"), "..%2Fgoals%2F01G");
        assert_eq!(path_segment("a?b#c"), "a%3Fb%23c");
        assert_eq!(path_segment("Revisor Estrícto"), "Revisor%20Estr%C3%ADcto");
    }
}
