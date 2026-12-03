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
    if store.watchdog_setting().await?.enabled {
        let sessions: Vec<_> = store
            .list_sessions(ariadne_store::SessionFilter::default())
            .await?
            .into_iter()
            .filter(|s| s.seat() == Some(ariadne_core::Seat::Watchdog))
            .collect();
        if let Some(session) = sessions.last() {
            let events = store.list_session_events(&session.id).await?;
            let terminal = crate::watchdog::stopped(session, &events);
            let exhausted =
                session.attention_reason() == Some(ariadne_core::AttentionReason::Exhausted);
            let stalled =
                session.attention_reason() == Some(ariadne_core::AttentionReason::Stalled);
            if terminal || exhausted || stalled {
                let failure = events.iter().rev().find(|e| {
                    matches!(
                        e.kind.as_str(),
                        "watchdog.given_up" | "watchdog_policy_violation"
                    )
                });
                let summary = if terminal {
                    let p: serde_json::Value = failure
                        .and_then(|e| serde_json::from_str(&e.payload).ok())
                        .unwrap_or_default();
                    p["reason"].as_str().map(str::to_owned).unwrap_or_else(|| {
                        format!(
                            "The watchdog agent {} used forbidden tool {}.",
                            p["agent"].as_str().unwrap_or(&session.model),
                            p["tool"].as_str().unwrap_or("unknown")
                        )
                    })
                } else if stalled {
                    "The watchdog stopped reporting during its turn.".into()
                } else {
                    format!(
                        "The watchdog model {} is exhausted. No supported model remains or automatic switching is disabled.",
                        session.model
                    )
                };
                items.push(AttentionItemDto {
                    id: "watchdog:session".into(),
                    occurrence: session
                        .launch_id
                        .clone()
                        .unwrap_or_else(|| session.id.clone()),
                    producer: AttentionProducer::Watchdog,
                    reason: AttentionCause::Unknown,
                    summary,
                    required_action: "Open the watchdog console and resume the session.".into(),
                    since: failure
                        .map(|e| e.created_at.clone())
                        .or_else(|| session.attention_since.clone())
                        .unwrap_or_else(|| session.created_at.clone()),
                    affected: vec![AttentionSubjectDto {
                        kind: AttentionSubjectKind::Session,
                        id: session.id.clone(),
                        label: session.model.clone(),
                    }],
                    target: AttentionTarget::Console {
                        session_id: session.id.clone(),
                    },
                });
            }
            // A fresh session on the requested pin clears each older switch notice.
            let requested = store.watchdog_setting().await?.model;
            let reset = requested.as_deref() == Some(session.model.as_str())
                && !events.iter().any(|e| e.kind == "watchdog.switched");
            if !reset {
                for row in sessions {
                    if let Some(event) = store
                        .list_session_events(&row.id)
                        .await?
                        .into_iter()
                        .rev()
                        .find(|e| e.kind == "watchdog.switched")
                    {
                        let p: serde_json::Value =
                            serde_json::from_str(&event.payload).unwrap_or_default();
                        items.push(AttentionItemDto {
                            id: format!("watchdog:switched:{}", row.id),
                            occurrence: event.id,
                            producer: AttentionProducer::Watchdog,
                            reason: AttentionCause::Unknown,
                            summary: format!(
                                "The watchdog switched from {} to {}.",
                                p["old_model"].as_str().unwrap_or_default(),
                                p["new_model"].as_str().unwrap_or_default()
                            ),
                            required_action: "Read the watchdog model change.".into(),
                            since: event.created_at,
                            affected: vec![],
                            target: AttentionTarget::Console {
                                session_id: row.id.clone(),
                            },
                        });
                    }
                }
            }
        }
    }
    Ok(items)
}
