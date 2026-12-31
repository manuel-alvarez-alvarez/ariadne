//! A goal whose tasks are all done and that the orchestrator left open.
use ariadne_api::attention::{
    AttentionCause, AttentionItemDto, AttentionProducer, AttentionSubjectDto, AttentionSubjectKind,
    AttentionTarget,
};
use ariadne_core::GoalStatus;
use ariadne_store::{Result, Store, TaskFilter};

use crate::launcher::Launcher;
use crate::scheduler::goals::every_task_done;

/// One item for each active goal that the scheduler marked after the third
/// repeat of its done message and one more interval. The item stands only
/// while the goal is active and each of its tasks is finished or cancelled.
pub(crate) async fn items(store: &Store, launcher: &Launcher) -> Result<Vec<AttentionItemDto>> {
    let mut items = Vec::new();
    for (goal_id, since) in launcher.acp.goals_done_open() {
        let Ok(goal) = store.get_goal(&goal_id).await else {
            continue;
        };
        if goal.status() != GoalStatus::Active {
            continue;
        }
        let tasks = store
            .list_tasks(TaskFilter {
                goal_id: Some(goal_id.clone()),
                status: None,
            })
            .await?;
        if !every_task_done(&tasks) {
            continue;
        }
        items.push(AttentionItemDto {
            id: format!("recovery:unknown:goal_done:{goal_id}"),
            occurrence: since.clone(),
            producer: AttentionProducer::Recovery,
            reason: AttentionCause::Unknown,
            summary: "Every task is done and the goal is still open.".into(),
            required_action: "Write to the orchestrator console, or complete the goal.".into(),
            since,
            affected: vec![AttentionSubjectDto {
                kind: AttentionSubjectKind::Goal,
                id: goal_id.clone(),
                label: goal.title.clone(),
                task_id: None,
                goal_id: None,
            }],
            target: AttentionTarget::Goal { goal_id },
        });
    }
    Ok(items)
}
