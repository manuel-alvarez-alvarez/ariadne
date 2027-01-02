//! `ariadne events` — everything the daemon does, one line at a time.
//!
//! Two sources behind one vocabulary. The recorded half is `GET /v1/events`:
//! the agent events the runtime recorded, which is the only history there is —
//! the most recent [`SNAPSHOT`] of them, printed oldest first. The
//! live half is `GET /v1/events/stream`, the daemon's domain events — every
//! goal, task, session and review as it changes, with the agent
//! events among them. So `ariadne events` prints what has just happened and
//! `ariadne events -f` goes on printing what happens next, in the same shape
//! and the same direction: `time · kind · subject · detail`.
//!
//! An agent event is spelled by its own kind (`stop`, `post_tool_use`) whether
//! it arrives from the history or from the stream, so `--kind stop` means one
//! thing in both halves and the two halves read as one list.

use anyhow::Result;
use serde::Serialize;
use std::collections::HashMap;

use ariadne_api::Page;
use ariadne_api::events::{AgentEventDto, AgentEventSummaryDto, EventListQuery, EventOrder};
use ariadne_api::explanations::{ExplanationStatus, ExplanationSubjectKind};
use ariadne_api::sessions::SessionDto;
use ariadne_api::stream::{
    DeletedDto, DomainEvent, EventStreamQuery, TaskBranchDto, TaskUpdatedDto,
};
use ariadne_api::tasks::TaskDto;
use ariadne_client::{Client, SseEvent};
use ariadne_core::models::agent_of;

use super::attention::reason_label;
use super::follow::{self, Next};
use super::query_path;
use crate::output::{Format, empty_state, local_time, note, style, view};

/// How many recorded events the snapshot asks for, newest first. The daemon
/// caps a page at 200, and a tail wants the recent past rather than all of
/// it — the oldest page of a database months old holds nothing a reader is
/// looking for.
const SNAPSHOT: i64 = 200;

/// How much of a message body or a title one line carries. A line of a stream
/// has no column to be cut to, but a paragraph pasted into a task description
/// would still be a screenful.
const DETAIL: usize = 100;

/// What `ariadne events` was asked for.
pub(crate) struct Filters {
    pub goal: Option<String>,
    pub task: Option<String>,
    /// A task and each subtask below it.
    pub tree: Option<String>,
    pub session: Option<String>,
    pub kinds: Vec<String>,
}

impl Filters {
    /// Whether anything was asked for at all — which is what tells an empty
    /// system from a filter nothing matched.
    fn narrowed(&self) -> bool {
        self.goal.is_some()
            || self.task.is_some()
            || self.tree.is_some()
            || self.session.is_some()
            || !self.kinds.is_empty()
    }

    /// Whether a line passes the filters this command applies itself.
    ///
    /// `goal`, `task` and `tree` are parameters of both halves and are left
    /// to the daemon, which narrows each of them at its source.
    fn keeps(&self, line: &Line) -> bool {
        let kind = self.kinds.is_empty() || self.kinds.contains(&line.kind);
        let session = self
            .session
            .as_ref()
            .is_none_or(|s| line.session.as_deref() == Some(s));
        kind && session
    }
}

/// One event as a line, whichever half of the list it came from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
struct Line {
    /// RFC 3339, as the daemon spells it.
    at: String,
    /// The event kind, in the daemon's own vocabulary.
    kind: String,
    /// What the event is about: the id of the entity it happened to.
    subject: String,
    /// The rest of it in a phrase, or empty where the kind and subject are the
    /// whole story (a deletion).
    detail: String,
    /// The session behind the event, where there is one — what `--session`
    /// narrows to, and never printed on its own.
    #[serde(skip_serializing_if = "Option::is_none")]
    session: Option<String>,
    /// The lifecycle status `detail` ends in `[brackets]` with, for `render`
    /// to paint — set only where `detail` was built from one (`task_line`,
    /// the goal arm of [`domain_line`], `session_line`), and skipped from
    /// json since `detail` already spells the same word.
    #[serde(skip)]
    status: Option<String>,
}

impl Line {
    /// `time · kind · subject · detail`, in local time, with an empty detail
    /// leaving no dangling separator behind it.
    ///
    /// `color` off is the plain line this command has always printed — the
    /// shape every fixture below still pins byte for byte. `color` on paints
    /// three of the four parts: the time dims to context, the kind turns
    /// bold in `TITLE`'s style (a kind is what the row is about, the same job
    /// a table's title column does — `HEADING` is for the section breaks a
    /// stream running past never has), and where `detail` ends in the
    /// lifecycle status the daemon just set, that word picks up its colour
    /// and its glyph together — never the glyph alone, since the plain line
    /// has never carried one and still must not.
    fn render(&self, color: bool) -> String {
        let mut out = format!(
            "{} · {} · {}",
            style::paint(color, style::META, &local_time(&self.at)),
            style::paint(color, style::TITLE, &self.kind),
            self.subject
        );
        if !self.detail.is_empty() {
            out.push_str(" · ");
            out.push_str(&self.painted_detail(color));
        }
        out
    }

    /// `detail`, with its `[status]` painted where there is one to paint and
    /// `color` says to. A word `style::status` does not recognise — an
    /// unfamiliar status, a transition's `from → to` — comes back unstyled
    /// and glyph-less, so it is written back exactly as it sat in `detail`.
    ///
    /// The bracket painted is the *last* one that matches, never the first: a
    /// goal or task title is free text a person wrote, and `titled` appends
    /// `[state]` after it rather than escaping what is already there, so a
    /// title that happens to end in the same words in brackets — `Investigate
    /// [in_progress]`, status `in_progress` — must not have its own bracket
    /// mistaken for the one the daemon actually set.
    fn painted_detail(&self, color: bool) -> String {
        let Some(word) = &self.status else {
            return self.detail.clone();
        };
        if !color {
            return self.detail.clone();
        }
        let bracket = format!("[{word}]");
        let Some(at) = self.detail.rfind(&bracket) else {
            return self.detail.clone();
        };
        let (style, glyph) = style::status(word);
        let glyphed = match glyph {
            Some(glyph) => format!("{glyph} {word}"),
            None => word.clone(),
        };
        let painted = style::paint(true, style, &glyphed);
        format!(
            "{}[{painted}]{}",
            &self.detail[..at],
            &self.detail[at + bracket.len()..]
        )
    }
}

pub(crate) async fn run(
    client: &Client,
    filters: Filters,
    follow_it: bool,
    format: Format,
) -> Result<()> {
    let recorded = snapshot(client, &filters).await?;
    let color = view().color;
    match format {
        Format::Json => {
            for line in &recorded {
                print_jsonl(line)?;
            }
        }
        Format::Table => {
            for line in &recorded {
                println!("{}", line.render(color));
            }
            // An empty list under a filter is not an empty system, and saying
            // so would send the reader looking for events that are right
            // there. Nothing at all is said when a follow is about to start:
            // the list is not over, it has not begun.
            if recorded.is_empty() && !follow_it {
                let empty = match filters.narrowed() {
                    true => empty_state(
                        "No recorded events match that filter.",
                        Some("ariadne events"),
                    ),
                    false => empty_state("No events are recorded yet.", None),
                };
                note(&empty);
            }
        }
    }
    if !follow_it {
        return Ok(());
    }

    let path = stream_path(&filters)?;
    follow::frames_reconnecting(client, &path, |frame| {
        for line in frame_lines(&frame) {
            if !filters.keeps(&line) {
                continue;
            }
            match format {
                Format::Json => print_jsonl(&line)?,
                Format::Table => println!("{}", line.render(color)),
            }
        }
        Ok(Next::Go)
    })
    .await
}

/// The stream that `-f` follows, which the daemon narrows as it narrows the
/// snapshot.
fn stream_path(filters: &Filters) -> Result<String> {
    query_path(
        "/v1/events/stream",
        &EventStreamQuery {
            goal: filters.goal.clone(),
            task: filters.task.clone(),
            tree: filters.tree.clone(),
            source: None,
            ..Default::default()
        },
    )
}

/// One line of JSON per event, which is what `--format json` means for
/// something that never ends: a pretty document could only be printed once the
/// last event had arrived, and there is no last event.
fn print_jsonl(line: &Line) -> Result<()> {
    println!("{}", serde_json::to_string(line)?);
    Ok(())
}

/// `GET /v1/events`' two query structs as the one query string it takes.
#[derive(Serialize)]
struct SnapshotQuery {
    #[serde(flatten)]
    filters: EventListQuery,
    #[serde(flatten)]
    page: Page,
}

/// The one page the snapshot reads: the newest [`SNAPSHOT`] recorded events,
/// narrowed by the daemon — the goal among them, which it reaches through an
/// event's session or its task.
fn snapshot_path(filters: &Filters) -> Result<String> {
    query_path(
        "/v1/events",
        &SnapshotQuery {
            filters: EventListQuery {
                session: filters.session.clone(),
                task: filters.task.clone(),
                tree: filters.tree.clone(),
                goal: filters.goal.clone(),
                before: None,
                order: Some(EventOrder::Desc),
            },
            page: Page {
                after: None,
                limit: Some(SNAPSHOT),
            },
        },
    )
}

/// A descending page as the lines it is printed as: turned back into the
/// order time runs in, since the tail that follows it runs that way too and
/// the two halves are one list.
fn snapshot_lines(events: &[AgentEventDto], filters: &Filters) -> Vec<Line> {
    let mut open = HashMap::new();
    events
        .iter()
        .rev()
        .map(|event| {
            let opener = (event.kind == "post_tool_use")
                .then(|| open.remove(&call_id(event)))
                .flatten();
            let line = agent_line(event, opener);
            if event.kind == "pre_tool_use" {
                open.insert(call_id(event), event);
            }
            line
        })
        .filter(|line| filters.keeps(line))
        .collect()
}

/// The recorded events, filtered as asked. The listing answers each with its
/// payload, which supplies a tool call's detail and pairs its result to it.
async fn snapshot(client: &Client, filters: &Filters) -> Result<Vec<Line>> {
    let events: Vec<AgentEventDto> = client.get_json(&snapshot_path(filters)?).await?;
    Ok(snapshot_lines(&events, filters))
}

/// The lines one stream frame is worth: one for a domain event, none for the
/// control frames, which describe the stream rather than the daemon's work.
fn frame_lines(frame: &SseEvent) -> Vec<Line> {
    match frame.event.as_str() {
        // The heartbeat only says the daemon is still there, which a tail can
        // see for itself.
        "heartbeat" => vec![],
        // Events were dropped for this connection and it is about to close;
        // `frames_reconnecting` picks the stream up again.
        "resync" => {
            note("the daemon dropped events for this connection — some are missing");
            vec![]
        }
        _ => domain_event(frame)
            .as_ref()
            .map(domain_line)
            .into_iter()
            .collect(),
    }
}

/// A frame put back together as the tagged union the wire splits in two: the
/// kind is the SSE event name, the payload is the bare DTO.
///
/// A frame this build cannot read — a kind added to the daemon since — is
/// dropped rather than printed half-understood: `--format json` promises
/// objects of one shape, and a tail that guessed would be inventing lines.
fn domain_event(frame: &SseEvent) -> Option<DomainEvent> {
    let data: serde_json::Value = serde_json::from_str(&frame.data).ok()?;
    serde_json::from_value(serde_json::json!({"event": frame.event, "data": data})).ok()
}

/// One recorded agent event as a line, with the opener of a completed tool
/// call where that opener is on the page.
fn agent_line(e: &AgentEventDto, opener: Option<&AgentEventDto>) -> Line {
    Line {
        at: e.created_at.clone(),
        kind: e.kind.clone(),
        subject: e
            .session_id
            .clone()
            .or_else(|| e.task_id.clone())
            .unwrap_or_else(|| "-".into()),
        detail: agent_detail(e, opener),
        session: e.session_id.clone(),
        status: None,
    }
}

/// An agent event in the domain stream omits its payload, so its daemon
/// summary remains its only detail.
fn agent_summary_line(e: &AgentEventSummaryDto) -> Line {
    Line {
        at: e.created_at.clone(),
        kind: e.kind.clone(),
        subject: e
            .session_id
            .clone()
            .or_else(|| e.task_id.clone())
            .unwrap_or_else(|| "-".into()),
        detail: e.summary.clone(),
        session: e.session_id.clone(),
        status: None,
    }
}

/// The tool call tells a reader more than an empty summary can. A result gets
/// its input from the opener, since the daemon removes it from the result.
fn agent_detail(event: &AgentEventDto, opener: Option<&AgentEventDto>) -> String {
    if event.kind == "post_tool_use" {
        return opener
            .and_then(|opener| tool_detail(&opener.payload))
            .or_else(|| tool_detail(&event.payload))
            .unwrap_or_else(|| {
                let call_id = call_id(event);
                if event.summary != call_id {
                    event.summary.clone()
                } else {
                    String::new()
                }
            });
    }

    if event.summary.is_empty() || event.summary == "…" {
        return tool_detail(&event.payload).unwrap_or_else(|| event.summary.clone());
    }
    event.summary.clone()
}

/// The same tool name and first-argument order as the desktop activity feed.
fn tool_detail(payload: &serde_json::Value) -> Option<String> {
    let record = payload.as_object()?;
    let call_id = tool_call_id(payload);
    let acp = record.get("acp").and_then(serde_json::Value::as_object);
    let tool = string_field(record, "tool_name")
        .or_else(|| string_field(record, "command"))
        .filter(|name| Some(*name) != call_id)
        .or_else(|| {
            acp.and_then(|acp| {
                acp.get("_meta")
                    .and_then(serde_json::Value::as_object)
                    .and_then(|meta| meta.get("claudeCode"))
                    .and_then(serde_json::Value::as_object)
                    .and_then(|claude| string_field(claude, "toolName"))
            })
        })
        .or_else(|| acp.and_then(|acp| string_field(acp, "title")))
        .or_else(|| acp.and_then(|acp| string_field(acp, "kind")))
        .filter(|name| Some(*name) != call_id)?;
    let argument = first_argument(record).or_else(|| {
        acp.and_then(|acp| acp.get("rawInput"))
            .and_then(first_argument_value)
    });
    Some(match argument {
        Some(argument) => format!("{tool} {argument}"),
        None => tool.to_owned(),
    })
}

/// The stable identity of an ACP call, with the tool name for older events
/// that do not carry one.
fn call_id(event: &AgentEventDto) -> String {
    tool_call_id(&event.payload)
        .or_else(|| {
            event
                .payload
                .get("tool_name")
                .and_then(serde_json::Value::as_str)
        })
        .unwrap_or_default()
        .to_owned()
}

fn tool_call_id(payload: &serde_json::Value) -> Option<&str> {
    payload
        .pointer("/acp/toolCallId")
        .and_then(serde_json::Value::as_str)
        .or_else(|| {
            payload
                .get("tool_call_id")
                .and_then(serde_json::Value::as_str)
        })
}

fn string_field<'a>(
    record: &'a serde_json::Map<String, serde_json::Value>,
    key: &str,
) -> Option<&'a str> {
    record.get(key).and_then(serde_json::Value::as_str)
}

fn first_argument(record: &serde_json::Map<String, serde_json::Value>) -> Option<&str> {
    ["file_path", "path", "pattern"]
        .into_iter()
        .find_map(|key| string_field(record, key))
        .or_else(|| record.get("tool_input").and_then(first_argument_value))
}

fn first_argument_value(value: &serde_json::Value) -> Option<&str> {
    value.as_str().or_else(|| {
        let record = value.as_object()?;
        ["file_path", "path", "pattern"]
            .into_iter()
            .find_map(|key| string_field(record, key))
            .or_else(|| record.values().find_map(serde_json::Value::as_str))
    })
}

/// How the wire spells one value of an enum.
fn word(value: &impl serde::Serialize) -> String {
    let word = serde_json::to_value(value).unwrap_or_default();
    word.as_str().unwrap_or_default().to_string()
}

/// One domain event as a line.
fn domain_line(event: &DomainEvent) -> Line {
    let kind = event.kind().to_string();
    match event {
        DomainEvent::AttentionChanged(_) => Line {
            at: String::new(),
            kind,
            subject: String::new(),
            detail: "attention changed".into(),
            session: None,
            status: None,
        },
        DomainEvent::PullRequestsChanged(p) => Line {
            at: String::new(),
            kind,
            subject: p.repository_id.clone(),
            detail: "pull requests moved".into(),
            session: None,
            status: None,
        },
        DomainEvent::GoalCreated(g) | DomainEvent::GoalUpdated(g) => Line {
            at: g.updated_at.clone(),
            kind,
            subject: g.id.clone(),
            detail: titled(&g.title, g.status.as_str()),
            session: None,
            status: Some(g.status.as_str().to_string()),
        },
        DomainEvent::TaskCreated(t) => task_line(kind, t, t.status.as_str().to_string()),
        DomainEvent::TaskUpdated(TaskUpdatedDto { task, transition }) => task_line(
            kind,
            task,
            match transition {
                Some(t) => format!("{} → {}", t.from_status, t.to_status),
                None => task.status.as_str().to_string(),
            },
        ),
        DomainEvent::TaskBranchUpdated(TaskBranchDto {
            task_id,
            branch,
            head,
            ..
        }) => Line {
            at: now(),
            kind,
            subject: task_id.clone(),
            detail: format!("{branch} @ {}", short(head)),
            session: None,
            status: None,
        },
        DomainEvent::SessionCreated(s) | DomainEvent::SessionUpdated(s) => session_line(kind, s),
        DomainEvent::AgentEvent(e) => agent_summary_line(e),
        DomainEvent::SkillCreated(k) | DomainEvent::SkillUpdated(k) => Line {
            at: now(),
            kind,
            subject: k.name.clone(),
            detail: k.summary.clone(),
            session: None,
            status: None,
        },
        DomainEvent::WorkflowCreated(w) | DomainEvent::WorkflowUpdated(w) => Line {
            at: w.updated_at.clone(),
            kind,
            subject: w.name.clone(),
            detail: format!("{} steps", w.steps.len()),
            session: None,
            status: None,
        },
        DomainEvent::DashboardCreated(d) | DomainEvent::DashboardUpdated(d) => Line {
            at: d.updated_at.clone(),
            kind,
            subject: d.name.clone(),
            detail: "dashboard document changed".into(),
            session: None,
            status: None,
        },
        DomainEvent::RepositoryCreated(r) | DomainEvent::RepositoryUpdated(r) => Line {
            at: now(),
            kind,
            subject: r.id.clone(),
            detail: r.path.clone(),
            session: None,
            status: None,
        },
        DomainEvent::AiPermissionsUpdated(l) => Line {
            at: now(),
            kind,
            subject: "ai permissions".to_string(),
            detail: l.unavailable_reason.clone().unwrap_or_default(),
            session: None,
            status: Some(l.state.as_str().to_string()),
        },
        DomainEvent::ExplanationUpdated(e) => Line {
            at: e.ended_at.clone().unwrap_or_else(|| e.created_at.clone()),
            kind,
            subject: e.id.clone(),
            detail: e.error.clone().unwrap_or_else(|| match e.subject_kind {
                ExplanationSubjectKind::Task => format!("task {}", e.subject_id),
                ExplanationSubjectKind::PullRequest => format!("pull request {}", e.subject_id),
            }),
            session: Some(e.session_id.clone()),
            status: Some(
                match e.status {
                    ExplanationStatus::Running => "running",
                    ExplanationStatus::Done => "done",
                    ExplanationStatus::Failed => "failed",
                }
                .to_string(),
            ),
        },
        DomainEvent::ForgeSettingsUpdated(t) => Line {
            at: t.since.clone(),
            kind,
            subject: "forge tunnel".to_string(),
            detail: super::forge::label(t),
            session: None,
            status: None,
        },
        DomainEvent::FleetUpdated(f) => Line {
            at: String::new(),
            kind,
            subject: f.source.daemon_id.clone(),
            detail: format!("fleet revision {}", f.revision),
            session: None,
            status: None,
        },
        DomainEvent::AcpAgentUpdated(a) => Line {
            at: now(),
            kind,
            subject: a.id.clone(),
            detail: match (&a.operation, &a.install) {
                (Some(op), _) => match &op.error {
                    Some(error) => format!("agent {} failed: {error}", word(&op.action)),
                    None => format!(
                        "agent {} {}: {}",
                        word(&op.action),
                        op.version,
                        word(&op.phase)
                    ),
                },
                (None, Some(install)) => format!("agent {} is installed", install.version),
                (None, None) => "agent is not installed".into(),
            },
            session: None,
            status: None,
        },
        DomainEvent::ModelRankingUpdated(r) => Line {
            at: String::new(),
            kind,
            subject: String::new(),
            detail: format!(
                "{} of {} models ranked, {} failed{}",
                r.ranked,
                r.total,
                r.failed.len(),
                if r.running { ", running" } else { "" }
            ),
            session: None,
            status: None,
        },
        DomainEvent::DecisionModelUpdated(selection) => Line {
            at: String::new(),
            kind,
            subject: selection.gateway.clone().unwrap_or_default(),
            detail: selection
                .model
                .clone()
                .unwrap_or_else(|| "Default decision model cleared".into()),
            session: None,
            status: None,
        },
        DomainEvent::AiGatewayUpdated(g) => Line {
            at: String::new(),
            kind,
            subject: g.name.clone(),
            detail: format!("AI gateway {}", g.base_url),
            session: None,
            status: None,
        },
        DomainEvent::AiGatewayDeleted(g) => Line {
            at: String::new(),
            kind,
            subject: g.name.clone(),
            detail: "AI gateway deleted".into(),
            session: None,
            status: None,
        },
        DomainEvent::HostDeleted(h) => Line {
            at: String::new(),
            kind,
            subject: h.name.clone(),
            detail: "host deleted".into(),
            session: None,
            status: None,
        },
        DomainEvent::HostUpdated(h) => Line {
            at: String::new(),
            kind,
            subject: h.name.clone(),
            detail: format!(
                "host {}",
                serde_json::to_string(&h.status)
                    .unwrap_or_default()
                    .trim_matches('"')
            ),
            session: None,
            status: None,
        },
        DomainEvent::PlanDocumentUpdated(p) => Line {
            at: now(),
            kind,
            subject: p.goal_id.clone(),
            detail: format!(
                "plan document revision {}, {} problem{}",
                p.revision,
                p.problems.len(),
                if p.problems.len() == 1 { "" } else { "s" }
            ),
            session: None,
            status: None,
        },
        DomainEvent::IssuesChanged(i) => Line {
            at: String::new(),
            kind,
            subject: i.repository_id.clone(),
            detail: "the open issues moved".to_string(),
            session: None,
            status: None,
        },
        DomainEvent::LearnedPermissionCreated(p)
        | DomainEvent::LearnedPermissionUpdated(p)
        | DomainEvent::LearnedPermissionDeleted(p) => Line {
            at: p.updated_at.clone(),
            kind,
            subject: p.id.clone(),
            detail: format!("{} {}", p.tool_name, p.selected_option),
            session: None,
            status: None,
        },
        DomainEvent::GoalDeleted(DeletedDto { id })
        | DomainEvent::TaskDeleted(ariadne_api::stream::TaskDeletedDto { id, .. })
        | DomainEvent::SkillDeleted(DeletedDto { id })
        | DomainEvent::WorkflowDeleted(DeletedDto { id })
        | DomainEvent::RepositoryDeleted(DeletedDto { id }) => Line {
            at: now(),
            kind,
            subject: id.clone(),
            detail: String::new(),
            session: None,
            status: None,
        },
        DomainEvent::DashboardDeleted(d) => Line {
            at: d.updated_at.clone(),
            kind,
            subject: d.name.clone(),
            detail: "dashboard deleted".into(),
            session: None,
            status: None,
        },
    }
}

fn task_line(kind: String, t: &TaskDto, state: String) -> Line {
    Line {
        at: t.updated_at.clone(),
        kind,
        subject: t.id.clone(),
        detail: titled(&t.title, &state),
        session: None,
        status: Some(state),
    }
}

fn session_line(kind: String, s: &SessionDto) -> Line {
    let mut detail = format!(
        "{} {} [{}]",
        s.seat.map_or("-", |seat| seat.as_str()),
        agent_of(&s.model),
        s.status.as_str()
    );
    // Why the daemon wants a person for it, when it does: the one thing about
    // a session that is not in its status.
    if let Some(reason) = s.attention_reason {
        detail.push_str(" · ");
        detail.push_str(reason_label(reason));
    }
    Line {
        at: s
            .ended_at
            .clone()
            .or_else(|| s.last_activity_at.clone())
            .unwrap_or_else(|| s.created_at.clone()),
        kind,
        subject: s.id.clone(),
        detail,
        session: Some(s.id.clone()),
        status: Some(s.status.as_str().to_string()),
    }
}

/// `title [state]`: what a goal or a task is called, and where it now stands.
fn titled(title: &str, state: &str) -> String {
    format!("{} [{state}]", brief(title))
}

/// The first line of the head of a commit sha, which is how a commit is
/// named anywhere it is not being fetched.
fn short(sha: &str) -> String {
    sha.chars().take(12).collect()
}

/// Free text as one line of at most [`DETAIL`] characters. Counted in
/// characters, like every other cut in the CLI, so an accent cannot be split
/// in half.
fn brief(text: &str) -> String {
    let flat: String = text
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    if flat.chars().count() <= DETAIL {
        return flat;
    }
    flat.chars().take(DETAIL - 1).chain(['…']).collect()
}

/// When a live event with nothing of its own to go by happened: now.
///
/// Most DTOs carry the stamp of the change that produced them, and those are
/// used. The few that do not — a deletion, a branch that moved — are stamped
/// with their arrival, which for a stream being watched is the same instant.
fn now() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

#[cfg(test)]
mod tests {
    use super::*;

    use ariadne_api::goals::GoalDto;
    use ariadne_api::permissions::{AiPermissionsState, AiPermissionsStatusDto};
    use ariadne_api::tasks::TaskTransitionDto;
    use ariadne_core::{AttentionReason, SessionStatus, TaskStatus};

    use crate::commands::fixtures;

    /// A fixed stamp, so a line reads the same wherever it is rendered from.
    const AT: &str = "2026-08-18T11:00:00Z";

    fn rendered(line: &Line) -> String {
        line.render(false)
            .replace(&local_time(AT), "<time>")
            .replace(&local_time(&line.at), "<time>")
    }

    fn frame(event: &str, data: serde_json::Value) -> SseEvent {
        SseEvent {
            event: event.into(),
            data: data.to_string(),
            id: Some("01FRAME".into()),
        }
    }

    fn goal() -> GoalDto {
        GoalDto {
            issue_url: None,
            updated_at: AT.into(),
            ..fixtures::goal("01GOAL", "Ship the board")
        }
    }

    fn task() -> TaskDto {
        TaskDto {
            issue_url: None,
            title: "Wire the screen".into(),
            status: TaskStatus::InProgress,
            updated_at: AT.into(),
            ..fixtures::task("01TASK", "01GOAL")
        }
    }

    fn session() -> SessionDto {
        SessionDto {
            status: SessionStatus::Running,
            last_activity_at: Some(AT.into()),
            ..fixtures::session("01SESS", "01GOAL", Some("01TASK"))
        }
    }

    fn ai_permissions() -> AiPermissionsStatusDto {
        AiPermissionsStatusDto {
            enabled: true,
            allow_threshold: 0.2,
            deny_threshold: 0.8,
            gateway: Some("omlx".into()),
            model: Some("d3-ultra".into()),
            in_use: None,
            state: AiPermissionsState::Ready,
            unavailable_reason: None,
        }
    }

    /// The shape of every line: when, what kind, what it happened to, and the
    /// one phrase that says the rest.
    #[test]
    fn an_event_reads_as_time_kind_subject_and_detail() {
        assert_eq!(
            rendered(&domain_line(&DomainEvent::GoalCreated(goal()))),
            "<time> · goal_created · 01GOAL · Ship the board [active]"
        );
        assert_eq!(
            rendered(&domain_line(&DomainEvent::TaskCreated(task()))),
            "<time> · task_created · 01TASK · Wire the screen [in_progress]"
        );
    }

    #[test]
    fn an_ai_permissions_event_names_its_subject() {
        assert_eq!(
            rendered(&domain_line(&DomainEvent::AiPermissionsUpdated(
                ai_permissions()
            ))),
            "<time> · ai_permissions_updated · ai permissions"
        );
    }

    /// With colour on, the kind turns bold and the lifecycle status inside
    /// the detail's brackets carries its colour and its glyph together; with
    /// colour off nothing changes at all — no escapes, no glyph — which is
    /// the same plain line every other fixture in this module pins.
    #[test]
    fn a_status_detail_is_painted_only_when_colour_is_on() {
        let line = domain_line(&DomainEvent::TaskCreated(task()));
        assert_eq!(
            rendered(&line),
            "<time> · task_created · 01TASK · Wire the screen [in_progress]"
        );
        assert!(!line.render(false).contains('\u{1b}'));

        let painted = line.render(true);
        let (sty, glyph) = style::status("in_progress");
        assert!(
            painted.contains(&style::paint(true, style::TITLE, "task_created")),
            "{painted}"
        );
        assert!(
            painted.contains(&style::paint(
                true,
                sty,
                &format!("{} in_progress", glyph.expect("in_progress has a glyph"))
            )),
            "{painted}"
        );
    }

    /// A title is free text a person wrote, and can end in something that
    /// reads exactly like the status in brackets. The bracket `titled`
    /// actually appended — always the rightmost one — is what gets painted;
    /// the title's own is left exactly as it came, in the plain render and
    /// in the painted one alike.
    #[test]
    fn a_title_that_echoes_the_status_does_not_steal_the_paint() {
        let echoing = TaskDto {
            issue_url: None,
            title: "Investigate [in_progress]".into(),
            ..task()
        };
        let line = domain_line(&DomainEvent::TaskCreated(echoing));
        assert_eq!(
            rendered(&line),
            "<time> · task_created · 01TASK · Investigate [in_progress] [in_progress]"
        );

        let painted = line.render(true);
        let (sty, glyph) = style::status("in_progress");
        let glyphed = style::paint(
            true,
            sty,
            &format!("{} in_progress", glyph.expect("in_progress has a glyph")),
        );
        assert!(painted.ends_with(&format!("[{glyphed}]")), "{painted}");
        assert!(
            painted.contains("Investigate [in_progress] ["),
            "the title's own bracket is untouched: {painted}"
        );
    }

    /// A transition is the interesting half of a task update, so it takes the
    /// place of the status a plain edit would have shown.
    #[test]
    fn a_task_update_says_which_way_it_moved() {
        let moved = DomainEvent::TaskUpdated(TaskUpdatedDto {
            task: task(),
            transition: Some(TaskTransitionDto {
                from_step: None,
                to_step: None,
                id: "01TR".into(),
                from_status: "ready".into(),
                to_status: "in_progress".into(),
                actor: "daemon".into(),
                reason: None,
                created_at: AT.into(),
            }),
        });
        assert_eq!(
            rendered(&domain_line(&moved)),
            "<time> · task_updated · 01TASK · Wire the screen [ready → in_progress]"
        );

        let edited = DomainEvent::TaskUpdated(TaskUpdatedDto {
            task: task(),
            transition: None,
        });
        assert_eq!(
            rendered(&domain_line(&edited)),
            "<time> · task_updated · 01TASK · Wire the screen [in_progress]"
        );
    }

    /// A session line carries what a session is — seat, agent, status — plus
    /// the one thing that is not in its status: whether it wants a person.
    #[test]
    fn a_session_line_carries_its_attention_beside_its_status() {
        assert_eq!(
            rendered(&domain_line(&DomainEvent::SessionUpdated(session()))),
            "<time> · session_updated · 01SESS · agent stub [running]"
        );
        let waiting = SessionDto {
            attention_reason: Some(AttentionReason::WaitingInput),
            ..session()
        };
        assert_eq!(
            rendered(&domain_line(&DomainEvent::SessionUpdated(waiting))),
            "<time> · session_updated · 01SESS · agent stub [running] · waiting for input"
        );
    }

    /// A deletion is its kind and its id; there is nothing left to describe,
    /// and a trailing separator would say there was.
    #[test]
    fn a_line_with_nothing_to_add_ends_at_its_subject() {
        let line = domain_line(&DomainEvent::GoalDeleted(DeletedDto {
            id: "01GOAL".into(),
        }));
        assert_eq!(rendered(&line), "<time> · goal_deleted · 01GOAL");
    }

    /// A recorded agent event, which the listing answers with its payload,
    /// and the same event arriving live, which the stream answers without
    /// one, read identically — kind, session and the daemon's own summary of
    /// the payload — so the history and the tail are one list and `--kind
    /// stop` means one thing in both.
    #[test]
    fn an_agent_event_reads_the_same_recorded_as_it_does_live() {
        let listed = r#"[{
            "id": "01EV", "session_id": "01SESS", "task_id": "01TASK",
            "kind": "stop", "payload": {"cwd": "/tmp/wt"},
            "summary": "ran cargo nextest run", "created_at": "2026-08-18T11:00:00Z"
        }]"#;
        let listed: Vec<AgentEventDto> = serde_json::from_str(listed).unwrap();
        let none = Filters {
            goal: None,
            task: None,
            tree: None,
            session: None,
            kinds: vec![],
        };
        let recorded = snapshot_lines(&listed, &none);

        let live = frame_lines(&frame(
            "agent_event",
            serde_json::json!({
                "id": "01EV", "session_id": "01SESS", "task_id": "01TASK",
                "kind": "stop", "summary": "ran cargo nextest run",
                "created_at": AT,
            }),
        ));

        let expected = "<time> · stop · 01SESS · ran cargo nextest run";
        assert_eq!(
            recorded.iter().map(rendered).collect::<Vec<_>>(),
            [expected]
        );
        assert_eq!(live.iter().map(rendered).collect::<Vec<_>>(), [expected]);
    }

    #[test]
    fn a_tool_call_without_a_summary_names_its_first_argument() {
        let event: AgentEventDto = serde_json::from_value(serde_json::json!({
            "id": "01EV", "session_id": "01SESS", "task_id": "01TASK",
            "kind": "pre_tool_use", "summary": "", "created_at": AT,
            "payload": {"tool_name": "Read", "tool_input": {"path": "/tmp/x.png"}},
        }))
        .unwrap();

        assert_eq!(
            rendered(&agent_line(&event, None)),
            "<time> · pre_tool_use · 01SESS · Read /tmp/x.png"
        );
    }

    #[test]
    fn a_tool_result_uses_its_openers_name_and_first_argument() {
        let events: Vec<AgentEventDto> = serde_json::from_value(serde_json::json!([
            {
                "id": "01POST", "session_id": "01SESS", "task_id": "01TASK",
                "kind": "post_tool_use", "summary": "toolu_01Tyb", "created_at": AT,
                "payload": {"tool_name": "toolu_01Tyb",
                    "acp": {"toolCallId": "toolu_01Tyb", "status": "completed"}},
            },
            {
                "id": "01PRE", "session_id": "01SESS", "task_id": "01TASK",
                "kind": "pre_tool_use", "summary": "…", "created_at": AT,
                "payload": {"tool_name": "Bash", "tool_input": {"command": "git status"},
                    "acp": {"toolCallId": "toolu_01Tyb", "status": "pending"}},
            },
        ]))
        .unwrap();
        let filters = Filters {
            goal: None,
            task: None,
            tree: None,
            session: None,
            kinds: vec![],
        };

        assert_eq!(
            snapshot_lines(&events, &filters)
                .iter()
                .map(rendered)
                .collect::<Vec<_>>(),
            [
                "<time> · pre_tool_use · 01SESS · Bash git status",
                "<time> · post_tool_use · 01SESS · Bash git status",
            ]
        );
    }

    #[test]
    fn an_unpaired_tool_result_never_prints_its_call_id() {
        let event: AgentEventDto = serde_json::from_value(serde_json::json!({
            "id": "01POST", "session_id": "01SESS", "task_id": "01TASK",
            "kind": "post_tool_use", "summary": "call_01Tyb", "created_at": AT,
            "payload": {"tool_name": "call_01Tyb",
                "acp": {"toolCallId": "call_01Tyb", "kind": "execute", "status": "completed"}},
        }))
        .unwrap();

        let line = rendered(&agent_line(&event, None));
        assert_eq!(line, "<time> · post_tool_use · 01SESS · execute");
        assert!(!line.contains("call_01Tyb"), "{line}");
    }

    #[test]
    fn an_agent_event_keeps_its_summary() {
        let event: AgentEventDto = serde_json::from_value(serde_json::json!({
            "id": "01EV", "session_id": "01SESS", "task_id": "01TASK",
            "kind": "pre_tool_use", "summary": "read the image", "created_at": AT,
            "payload": {"tool_name": "Read", "tool_input": {"path": "/tmp/x.png"}},
        }))
        .unwrap();

        assert_eq!(
            rendered(&agent_line(&event, None)),
            "<time> · pre_tool_use · 01SESS · read the image"
        );
    }

    /// A paragraph pasted into a description is still one line, cut in
    /// characters and marked as cut.
    #[test]
    fn free_text_is_flattened_to_one_line_and_cut() {
        assert_eq!(brief("two\nlines"), "two lines");
        let long = "á".repeat(DETAIL + 10);
        let cut = brief(&long);
        assert_eq!(cut.chars().count(), DETAIL);
        assert!(cut.ends_with('…'), "{cut}");
    }

    /// The wire splits the union in two; a frame is only a line once both
    /// halves are put back together, and a kind this build does not know is
    /// dropped rather than half-read.
    #[test]
    fn a_frame_becomes_the_event_its_two_halves_describe() {
        let created = frame("goal_created", serde_json::to_value(goal()).unwrap());
        assert_eq!(
            frame_lines(&created)
                .iter()
                .map(rendered)
                .collect::<Vec<_>>(),
            ["<time> · goal_created · 01GOAL · Ship the board [active]"]
        );
        assert!(frame_lines(&frame("goal_reticulated", serde_json::json!({}))).is_empty());
    }

    #[test]
    fn a_deleted_host_frame_names_the_removed_host() {
        let deleted = frame(
            "host_deleted",
            serde_json::json!({
                "name":"box", "kind":"direct", "endpoint":"http://box:7676",
                "status":"ready", "error":null, "remote":null, "color":"teal",
                "sync":{"state":"in_sync","error":null,"missing_repositories":[],"skipped_permissions":0}
            }),
        );
        let lines = frame_lines(&deleted);
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].kind, "host_deleted");
        assert_eq!(lines[0].subject, "box");
        assert_eq!(lines[0].detail, "host deleted");
    }

    #[test]
    fn an_ai_gateway_frame_names_the_gateway() {
        let gateway = serde_json::json!({
            "name": "omlx", "base_url": "http://127.0.0.1:8000/v1", "api_key_set": true,
            "created_at": "", "updated_at": ""
        });
        for (kind, detail) in [
            ("ai_gateway_updated", "AI gateway http://127.0.0.1:8000/v1"),
            ("ai_gateway_deleted", "AI gateway deleted"),
        ] {
            let lines = frame_lines(&frame(kind, gateway.clone()));
            assert_eq!(lines.len(), 1);
            assert_eq!(lines[0].kind, kind);
            assert_eq!(lines[0].subject, "omlx");
            assert_eq!(lines[0].detail, detail);
        }
    }

    /// The control frames describe the connection, not the daemon's work: a
    /// heartbeat is not an event, and neither is being told to resync.
    #[test]
    fn the_control_frames_are_not_events() {
        let beat = frame("heartbeat", serde_json::json!({"version": "0.4.0"}));
        assert!(frame_lines(&beat).is_empty());
        assert!(frame_lines(&frame("resync", serde_json::json!({"missed": 3}))).is_empty());
    }

    fn line(kind: &str, session: Option<&str>) -> Line {
        Line {
            at: AT.into(),
            kind: kind.into(),
            subject: "01X".into(),
            detail: String::new(),
            session: session.map(str::to_owned),
            status: None,
        }
    }

    /// `--kind` is a list of alternatives and `--session` narrows to one
    /// agent; an event with no session at all is not that agent's.
    #[test]
    fn the_filters_this_command_applies_itself_narrow_and_never_widen() {
        let all = Filters {
            goal: None,
            task: None,
            tree: None,
            session: None,
            kinds: vec![],
        };
        assert!(all.keeps(&line("stop", None)));

        let kinds = Filters {
            kinds: vec!["stop".into(), "task_updated".into()],
            ..all
        };
        assert!(kinds.keeps(&line("stop", None)));
        assert!(kinds.keeps(&line("task_updated", None)));
        assert!(!kinds.keeps(&line("session_updated", None)));

        let session = Filters {
            goal: None,
            task: None,
            tree: None,
            session: Some("01SESS".into()),
            kinds: vec![],
        };
        assert!(session.keeps(&line("stop", Some("01SESS"))));
        assert!(!session.keeps(&line("stop", Some("01OTHER"))));
        assert!(!session.keeps(&line("goal_created", None)));
    }

    /// One recorded event, dated as the daemon dates it.
    fn recorded(id: &str, at: &str) -> AgentEventDto {
        AgentEventDto {
            id: id.into(),
            session_id: Some("01SESS".into()),
            task_id: Some("01TASK".into()),
            kind: "stop".into(),
            payload: serde_json::json!({"cwd": "/tmp/wt"}),
            summary: "ran cargo nextest run".into(),
            created_at: at.into(),
        }
    }

    /// The snapshot is one page read from the end of the listing: the newest
    /// 200 events, with the goal narrowed by the daemon rather than here. The
    /// page arrives newest first and is printed oldest first, which is the
    /// direction `-f` goes on in.
    #[test]
    fn the_snapshot_asks_for_the_newest_page_and_prints_it_oldest_first() {
        let filters = Filters {
            goal: Some("01GOAL".into()),
            task: None,
            tree: None,
            session: None,
            kinds: vec![],
        };
        assert_eq!(
            snapshot_path(&filters).unwrap(),
            "/v1/events?goal=01GOAL&order=desc&limit=200"
        );

        let page = [
            recorded("01EV2", "2026-08-18T11:00:02Z"),
            recorded("01EV1", "2026-08-18T11:00:01Z"),
        ];
        assert_eq!(
            snapshot_lines(&page, &filters)
                .iter()
                .map(|line| line.at.clone())
                .collect::<Vec<_>>(),
            ["2026-08-18T11:00:01Z", "2026-08-18T11:00:02Z"]
        );
    }

    /// A tree narrows both halves at the daemon: the snapshot and the stream
    /// that `-f` follows.
    #[test]
    fn a_tree_goes_to_the_snapshot_and_to_the_stream() {
        let filters = Filters {
            goal: None,
            task: None,
            tree: Some("01TASK".into()),
            session: None,
            kinds: vec![],
        };
        assert!(filters.narrowed());
        assert_eq!(
            snapshot_path(&filters).unwrap(),
            "/v1/events?tree=01TASK&order=desc&limit=200"
        );
        assert_eq!(
            stream_path(&filters).unwrap(),
            "/v1/events/stream?tree=01TASK"
        );
    }

    /// An empty answer means one thing when nothing was asked for and another
    /// when something was: "no events yet" under a filter would send a reader
    /// looking for events that are right there.
    #[test]
    fn a_filter_is_what_tells_an_empty_answer_from_an_empty_system() {
        let none = Filters {
            goal: None,
            task: None,
            tree: None,
            session: None,
            kinds: vec![],
        };
        assert!(!none.narrowed());
        let by_kind = Filters {
            kinds: vec!["stop".into()],
            ..none
        };
        assert!(by_kind.narrowed());
        let by_goal = Filters {
            goal: Some("01GOAL".into()),
            ..by_kind
        };
        assert!(by_goal.narrowed());
    }

    /// `--format json` is one object per line — a stream has no last event to
    /// close a document after — and the object is the four fields of the line,
    /// with the session behind it where there is one.
    #[test]
    fn json_output_is_one_object_per_event() {
        let goal = serde_json::to_string(&domain_line(&DomainEvent::GoalCreated(goal()))).unwrap();
        assert!(!goal.contains('\n'), "{goal}");
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&goal).unwrap(),
            serde_json::json!({
                "at": AT,
                "kind": "goal_created",
                "subject": "01GOAL",
                "detail": "Ship the board [active]",
            })
        );
        let live = domain_line(&DomainEvent::SessionUpdated(session()));
        assert_eq!(
            serde_json::to_value(live).unwrap()["session"],
            serde_json::json!("01SESS")
        );
    }
}
