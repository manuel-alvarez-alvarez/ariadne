//! A task that waits for the user to approve its step (workflows, "Wait for the
//! approval").
use ariadne_api::attention::{
    AttentionCause, AttentionItemDto, AttentionProducer, AttentionSubjectDto, AttentionSubjectKind,
    AttentionTarget,
};
use ariadne_core::TaskStatus;
use ariadne_store::{Result, Store, TaskFilter};

use crate::http::convert::task_dtos_of;

/// One item for each task of this daemon that waits for its approval, until the
/// answer. It is read from the task and the move that started the wait alone.
/// The source of a far task raises its item, from the last report of the
/// worker, and the worker raises none (hosts, "Attention item of a far
/// approval").
pub(crate) async fn items(store: &Store) -> Result<Vec<AttentionItemDto>> {
    let mut waiting = store
        .list_tasks(TaskFilter {
            goal_id: None,
            status: Some(TaskStatus::InProgress),
        })
        .await?;
    waiting.retain(|task| task.waits_for_approval());
    let mut items = Vec::new();
    for (row, task) in waiting
        .iter()
        .zip(task_dtos_of(store, waiting.clone()).await?)
    {
        // A task that runs here for another daemon, or a subtask of one: its
        // source raises it.
        let top = store.top_task_id(&task.id).await?;
        if task.host == ariadne_api::tasks::LOCAL_HOST
            && store.remote_task_context(&top).await?.is_some()
        {
            continue;
        }
        let steps = store.task_steps(row).await?;
        let step = task.step.unwrap_or_default();
        let title = task
            .steps
            .iter()
            .find(|s| s.id == step)
            .map(|s| s.title.as_str())
            .or_else(|| {
                steps
                    .iter()
                    .find(|s| s.id == step)
                    .map(|s| s.title.as_str())
            })
            .unwrap_or(&step);
        let report = task.reason.unwrap_or_default();
        items.push(AttentionItemDto {
            id: format!("approval:{}", task.id),
            occurrence: task.updated_at.clone(),
            producer: AttentionProducer::Approval,
            reason: AttentionCause::Unknown,
            summary: report
                .lines()
                .map(str::trim)
                .find(|line| !line.is_empty())
                .unwrap_or("The agent gave no report.")
                .into(),
            required_action: format!("Approve the step {title}, or send it back with a note."),
            since: task.updated_at,
            affected: vec![AttentionSubjectDto {
                kind: AttentionSubjectKind::Task,
                id: task.id.clone(),
                label: task.title,
                task_id: None,
                goal_id: None,
            }],
            target: AttentionTarget::Task { task_id: task.id },
        });
    }
    Ok(items)
}
