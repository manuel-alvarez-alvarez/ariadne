//! The question producer: one item for each question an agent asks with ACP
//! `elicitation/create` (021) and waits on. The item goes with the question.

use ariadne_api::attention::{
    AttentionCause, AttentionItemDto, AttentionProducer, AttentionSubjectDto, AttentionSubjectKind,
    AttentionTarget,
};
use ariadne_store::{Result, Store};

use crate::launcher::Launcher;

/// The longest summary an item takes from the agent's message.
const SUMMARY_MAX_CHARS: usize = 200;

pub(crate) async fn items(store: &Store, launcher: &Launcher) -> Result<Vec<AttentionItemDto>> {
    let _gate_order = store.lock_watchdog_setting().await;
    let mut items = Vec::new();
    let enabled = store.watchdog_setting().await?.enabled;
    let open = launcher.acp.all_open_questions().await;
    for row in store
        .watchdog_incidents(None, Some("question"), i64::MAX)
        .await?
    {
        if !open.iter().any(|q| row.evidence["question_id"] == q.id) {
            let id = row.subject["id"].as_str().unwrap_or_default();
            // A relay can restore the same question after a daemon restart.
            if launcher.acp.is_running(id) {
                let events = store.list_session_events(id).await?;
                if let Some(event) = events
                    .iter()
                    .rev()
                    .filter(|e| e.kind == "question.resolved")
                    .filter_map(|e| serde_json::from_str::<serde_json::Value>(&e.payload).ok())
                    .find(|e| e["question_id"] == row.evidence["question_id"])
                {
                    let by = event["closed_by"].as_str().unwrap_or("session");
                    let closed = store
                        .close_watchdog_incidents(
                            &row.fold_key,
                            if by == "session" {
                                "cause_ended"
                            } else {
                                "answered"
                            },
                            if by == "session" { None } else { Some(by) },
                        )
                        .await;
                    written(closed);
                }
            } else if !store.get_session(id).await?.status().is_live() {
                written(
                    store
                        .close_watchdog_incidents(&row.fold_key, "cause_ended", None)
                        .await,
                );
            }
        }
    }
    for question in open {
        let session = store.get_session(&question.session_id).await?;
        if !session.status().is_live() || !super::work_is_active_checked(store, &session).await? {
            continue;
        }
        if enabled && guarded(store, &session).await? {
            let key = format!("question:{}", question.id);
            let existing = store
                .watchdog_incidents(None, Some("question"), i64::MAX)
                .await?
                .into_iter()
                .find(|row| row.fold_key == key);
            let row = match existing {
                Some(row) => Some(row),
                None => {
                    let column = match &session.task_agent_id {
                        Some(id) => Some(store.get_task_agent(id).await?.step),
                        None => None,
                    };
                    let observed = store.observe_watchdog_incident("question",
                        &serde_json::json!({"type":"session", "id":session.id, "label":session.model}),
                        &key, &serde_json::json!({"question_id":question.id, "seat":session.seat,
                            "task_id":session.task_id, "column":column,
                            "message":crate::agents::prompts::fence(&question.message),
                            "schema":crate::agents::prompts::fence(&question.schema.to_string())})).await;
                    // A failed write leaves the question with the user.
                    observed.unwrap_or_else(|error| {
                        written::<()>(Err(error));
                        None
                    })
                }
            };
            if row.is_some_and(|row| matches!(row.state.as_str(), "open" | "told")) {
                continue;
            }
        }
        let message = question.message.lines().next().unwrap_or_default().trim();
        let summary = match message.chars().count() {
            0 => "The agent asks you a question.".to_string(),
            n if n > SUMMARY_MAX_CHARS => {
                format!(
                    "{}…",
                    message.chars().take(SUMMARY_MAX_CHARS).collect::<String>()
                )
            }
            _ => message.to_string(),
        };
        items.push(AttentionItemDto {
            occurrence: question.id.clone(),
            id: format!("question:{}", question.id),
            producer: AttentionProducer::AgentRequest,
            reason: AttentionCause::Unknown,
            summary,
            required_action: "Answer the question in the agent's console.".into(),
            since: question.created_at,
            affected: vec![AttentionSubjectDto {
                kind: AttentionSubjectKind::Session,
                id: session.id.clone(),
                label: session.model.clone(),
            }],
            target: AttentionTarget::Console {
                session_id: session.id,
            },
        });
    }
    Ok(items)
}

/// A failed incident write is not a failed read of the producer's
/// evidence: the store raises `watchdog:incident_code` for it, and no
/// incident records it (042 rule 69).
fn written<T>(result: Result<T>) {
    if let Err(error) = result {
        tracing::warn!(target: "ariadne_daemon::watchdog", %error, "cannot record the question incident");
    }
}

async fn guarded(store: &Store, session: &ariadne_store::AgentSession) -> Result<bool> {
    use ariadne_core::{GoalStatus, Seat};
    Ok(match session.seat() {
        Some(Seat::Agent | Seat::Reviewer | Seat::Keeper) => true,
        Some(Seat::Orchestrator) => match &session.goal_id {
            Some(id) => store.get_goal(id).await?.status() == GoalStatus::Active,
            None => false,
        },
        _ => false,
    })
}
