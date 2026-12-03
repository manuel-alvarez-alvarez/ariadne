//! Incidents that need user action (042).
use ariadne_api::attention::*;
use ariadne_store::{Result, Store};
pub(crate) async fn items(store: &Store) -> Result<Vec<AttentionItemDto>> {
    store.backstop_watchdog_incidents().await?;
    let mut items = Vec::new();
    for row in store
        .watchdog_incidents(Some("with_user"), None, i64::MAX)
        .await?
    {
        if matches!(
            row.kind.as_str(),
            "question" | "permission" | "session_error"
        ) {
            continue;
        }
        let id = row.subject["id"].as_str().unwrap_or_default().to_owned();
        let label = row.subject["label"].as_str().unwrap_or_default().to_owned();
        let kind = row.subject["type"].as_str().unwrap_or_default();
        let target = match kind {
            "session" => AttentionTarget::Console {
                session_id: id.clone(),
            },
            "task" => AttentionTarget::Task {
                task_id: id.clone(),
            },
            "goal" => AttentionTarget::Goal {
                goal_id: id.clone(),
            },
            "pull_request" => AttentionTarget::PullRequest {
                pull_request_id: id.clone(),
            },
            _ => AttentionTarget::Watchdog {
                incident_id: row.id.clone(),
            },
        };
        let subject_kind = match kind {
            "session" => Some(AttentionSubjectKind::Session),
            "task" => Some(AttentionSubjectKind::Task),
            "goal" => Some(AttentionSubjectKind::Goal),
            "pull_request" => Some(AttentionSubjectKind::PullRequest),
            "repository" => Some(AttentionSubjectKind::Repository),
            _ => None,
        };
        items.push(AttentionItemDto {
            id: format!("watchdog:{}", row.id),
            occurrence: row.id.clone(),
            producer: AttentionProducer::Watchdog,
            reason: AttentionCause::Unknown,
            summary: row.summary.unwrap_or_else(|| {
                format!(
                    "The watchdog did not handle {} for {} in the limit.",
                    row.kind, label
                )
            }),
            required_action: row.required_action.unwrap_or_else(|| {
                "Read the incident on the Watchdog page and act on its subject.".into()
            }),
            since: row.with_user_at.unwrap_or(row.deadline_at),
            affected: subject_kind
                .map(|kind| vec![AttentionSubjectDto { kind, id, label }])
                .unwrap_or_default(),
            target,
        });
    }
    Ok(items)
}
