//! A completed planning turn leaves a plan to review, or can leave its
//! question in console text.
use ariadne_api::attention::{
    AttentionCause, AttentionItemDto, AttentionProducer, AttentionSubjectDto, AttentionSubjectKind,
    AttentionTarget,
};
use ariadne_core::plan_document::PlanDocumentAuthor;
use ariadne_core::{GoalStatus, Seat, SessionStatus};
use ariadne_store::{Result, SessionFilter, Store};

pub(crate) async fn items(store: &Store) -> Result<Vec<AttentionItemDto>> {
    let mut items = Vec::new();
    for session in store
        .list_sessions(SessionFilter {
            status: Some(SessionStatus::Idle),
            ..Default::default()
        })
        .await?
    {
        if session.seat() != Some(Seat::Orchestrator) || session.status() != SessionStatus::Idle {
            continue;
        }
        let Some(goal_id) = &session.goal_id else {
            continue;
        };
        if store.get_goal(goal_id).await?.status() != GoalStatus::Planning {
            continue;
        }
        let events = store.list_session_events(&session.id).await?;
        let Some(start) = events
            .iter()
            .rposition(|event| event.kind == "user_prompt_submit")
        else {
            continue;
        };
        let turn = &events[start + 1..];
        let Some(stop) = turn.iter().rev().find(|event| event.kind == "stop") else {
            continue;
        };
        let payload: serde_json::Value = serde_json::from_str(&stop.payload).unwrap_or_default();
        if payload["stop_reason"] == "cancelled" {
            continue;
        }
        // The last document of the orchestrator says whether its planning is
        // done. An edit of the user after it does not take that back.
        let plan_ready = store
            .plan_document_by(goal_id, PlanDocumentAuthor::Orchestrator)
            .await?
            .is_some_and(|document| document.problems.is_empty());
        let asked = turn
            .iter()
            .any(|event| event.kind == crate::acp_questions::QUESTION_EVENT);
        let (id, summary, required_action) = if plan_ready {
            (
                "plan_ready",
                "The plan is ready for your review.",
                "Review the plan in the Plan tab of the orchestrator's session, then approve it.",
            )
        } else if asked {
            continue;
        } else {
            (
                "planning_input",
                "The planning orchestrator may have asked in text.",
                "Answer in the orchestrator's console.",
            )
        };
        items.push(AttentionItemDto {
            id: format!("{id}:{}", session.id),
            occurrence: stop.id.clone(),
            producer: AttentionProducer::AgentRequest,
            reason: AttentionCause::Unknown,
            summary: summary.into(),
            required_action: required_action.into(),
            since: stop.created_at.clone(),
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
