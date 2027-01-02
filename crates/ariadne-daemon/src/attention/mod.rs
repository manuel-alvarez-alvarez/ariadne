//! Whether a session is still the agent the work is waiting on.
//!
//! Attention on a session means "a human must act", and that is only true
//! while the work the session was started for is still its own to do. Both
//! detectors ask the same question: the sweep that flags a vanished agent,
//! and the event ingestion that flags a permission request. The agent of a
//! column the task has moved past is an agent nobody is waiting on, whatever
//! it asks.

pub(crate) mod agent_requests;
pub(crate) mod approvals;
pub(crate) mod goal_done;
pub(crate) mod planning;
pub(crate) mod pull_requests;
pub(crate) mod questions;
pub(crate) mod recovery;

use ariadne_api::attention::{AttentionListDto, AttentionSubjectDto, AttentionSubjectKind};
use ariadne_core::{GoalStatus, Seat, TaskStatus};
use ariadne_store::{AgentSession, Result, Store, Task};

use crate::launcher::Launcher;

pub(crate) use recovery::last_session_error;

/// The whole "Needs attention" list `GET /v1/attention` answers: every item
/// every registered producer currently finds.
///
/// Registering a producer is adding a call here and extending it, the one
/// extension point this route gives a later task: [`recovery`],
/// [`agent_requests`] (a live session's own flag), [`approvals`], [`questions`], [`planning`], [`goal_done`] and
/// [`pull_requests`] are complete (needs-attention). A producer whose read
/// fails costs the list its `complete` flag rather than its other producers'
/// items, so a partial read never answers as if nothing were wrong.
pub(crate) async fn collect_raw(store: &Store, launcher: &Launcher) -> AttentionListDto {
    let mut items = Vec::new();
    let mut complete = true;
    match recovery::items(store, launcher).await {
        Ok(found) => items.extend(found),
        Err(error) => {
            tracing::warn!(%error, "the recovery attention producer could not read its evidence");
            complete = false;
        }
    }
    match agent_requests::items(store).await {
        Ok(found) => items.extend(found),
        Err(error) => {
            tracing::warn!(%error, "the session attention producer could not read its evidence");
            complete = false;
        }
    }
    match approvals::items(store).await {
        Ok(found) => items.extend(found),
        Err(error) => {
            tracing::warn!(%error, "the approval attention producer could not read its evidence");
            complete = false;
        }
    }
    match planning::items(store).await {
        Ok(found) => items.extend(found),
        Err(error) => {
            tracing::warn!(%error, "the planning attention producer could not read its evidence");
            complete = false;
        }
    }
    match goal_done::items(store, launcher).await {
        Ok(found) => items.extend(found),
        Err(error) => {
            tracing::warn!(%error, "the goal-done attention producer could not read its evidence");
            complete = false;
        }
    }
    match questions::items(store, launcher).await {
        Ok(found) => items.extend(found),
        Err(error) => {
            tracing::warn!(%error, "the question attention producer could not read its evidence");
            complete = false;
        }
    }
    match pull_requests::items(store, &launcher.live).await {
        Ok(found) => items.extend(found),
        Err(error) => {
            tracing::warn!(%error, "the pull-request attention producer could not read its evidence");
            complete = false;
        }
    }
    match store.attention_source_versions().await {
        Ok(versions) => {
            for item in &mut items {
                let mut members: Vec<_> = item
                    .affected
                    .iter()
                    .map(|subject| {
                        let kind =
                            serde_json::to_value(subject.kind).expect("subject kind serializes");
                        let kind = kind.as_str().expect("subject kind is a string");
                        let version = if item.id == format!("question:{}", item.occurrence) {
                            // A question has its own immutable request id. Other session
                            // flags cannot turn it into a new question.
                            0
                        } else {
                            let source = match &item.target {
                                ariadne_api::attention::AttentionTarget::PullRequest { .. } => {
                                    // Each cause has its own revision. A keeper failure
                                    // cannot revive a dismissed reviewer item.
                                    ("pull_request_cause".to_string(), item.id.clone())
                                }
                                _ => (kind.to_string(), subject.id.clone()),
                            };
                            versions.get(&source).copied().unwrap_or(0)
                        };
                        (kind.to_string(), subject.id.clone(), version)
                    })
                    .collect();
                members.sort();
                item.occurrence = serde_json::to_string(&(item.occurrence.clone(), members))
                    .expect("occurrence serializes");
            }
        }
        Err(error) => {
            tracing::warn!(%error, "could not read attention source versions");
            for item in &mut items {
                item.occurrence.clear();
            }
            complete = false;
        }
    }
    AttentionListDto { items, complete }
}

/// Whether the work this session was started for is still going.
///
/// A question about the seat and not only about the status: the agent of a
/// column the task is not in costs nobody anything — the current column's
/// agent is the one working, and the others sit idle until the task comes
/// back to them.
pub async fn work_is_active(store: &Store, session: &AgentSession) -> bool {
    match session.seat() {
        None => session.status().is_live(),
        // Only the current column's agent is owed anything (on a parallel
        // step, the agent of each member that still runs), and not even it
        // once it passed its step and the task waits for the user. The agent
        // of a passed fan-out step still answers for its subtasks
        // (http-api-event-stream-and-usage, "Attention on an awaited agent").
        Some(Seat::Agent | Seat::Orchestrator) if session.is_step_agent() => {
            let Some(task) = task_of(store, session).await else {
                return false;
            };
            let Some(id) = &session.task_agent_id else {
                return false;
            };
            task.status() == TaskStatus::InProgress
                && !task.waits_for_approval()
                && store
                    .current_agents(&task)
                    .await
                    .is_ok_and(|agents| agents.iter().any(|a| &a.id == id))
        }
        // The goal is the orchestrator's whole job, and it holds that job
        // for the whole goal: the plan is a hand-off, not an ending. It is
        // the agent the user talks to about work already running, and the
        // one the daemon tells when a task needs a decision, so an agent of
        // its own that vanishes under a goal still going is news.
        Some(Seat::Orchestrator | Seat::Agent) => matches!(
            store
                .get_goal(session.goal_id.as_deref().unwrap_or_default())
                .await
                .map(|g| g.status()),
            Ok(GoalStatus::Planning | GoalStatus::Active)
        ),
        // A pull request session, reviewer's or keeper's, works for its
        // request while Ariadne does (reviewing-a-request,
        // babysitting-a-request-by-hand): what it raises is owed until a human
        // merged or closed the request, which takes the request's row away.
        Some(Seat::Reviewer | Seat::Keeper) => match &session.pull_request_id {
            Some(pull_request_id) => store.get_pull_request(pull_request_id).await.is_ok(),
            None => false,
        },
        // An explainer works until its explanation ends (explanations).
        Some(Seat::Explainer) => store
            .explanation_of_session(&session.id)
            .await
            .is_ok_and(|explanation| explanation.is_some_and(|e| e.is_running())),
    }
}

async fn task_of(store: &Store, session: &AgentSession) -> Option<Task> {
    let task_id = session.task_id.as_deref()?;
    store.get_task(task_id).await.ok()
}

/// [`work_is_active`]'s own question, propagating a store error rather
/// than collapsing it to "not active": the scheduler's sweeps are right to
/// read a failed lookup as "nothing owed, try again next tick"
/// (scheduler-attention-and-watchdogs, "Budget for the agent"), but a producer
/// answering an HTTP read must tell a session that is genuinely not worth a
/// human's time from one its own evidence could not be read for — the first
/// costs nothing to miss, the second must cost the list its `complete` flag
/// instead.
pub(crate) async fn work_is_active_checked(store: &Store, session: &AgentSession) -> Result<bool> {
    Ok(match session.seat() {
        None => session.status().is_live(),
        Some(Seat::Agent | Seat::Orchestrator) if session.is_step_agent() => {
            let Some(task_id) = session.task_id.as_deref() else {
                return Ok(false);
            };
            let task = store.get_task(task_id).await?;
            let Some(id) = &session.task_agent_id else {
                return Ok(false);
            };
            task.status() == TaskStatus::InProgress
                && !task.waits_for_approval()
                && store
                    .current_agents(&task)
                    .await?
                    .iter()
                    .any(|a| &a.id == id)
        }
        Some(Seat::Orchestrator | Seat::Agent) => {
            let goal_id = session.goal_id.as_deref().unwrap_or_default();
            matches!(
                store.get_goal(goal_id).await?.status(),
                GoalStatus::Planning | GoalStatus::Active
            )
        }
        Some(Seat::Reviewer | Seat::Keeper) => match &session.pull_request_id {
            // A gone request is this seat's own legitimate "not active"
            // (the request merged or closed); any other error is the
            // store's to answer for, and propagates.
            Some(pull_request_id) => match store.get_pull_request(pull_request_id).await {
                Ok(_) => true,
                Err(ariadne_store::StoreError::NotFound { .. }) => false,
                Err(error) => return Err(error),
            },
            None => false,
        },
        Some(Seat::Explainer) => store
            .explanation_of_session(&session.id)
            .await?
            .is_some_and(|explanation| explanation.is_running()),
    })
}

pub async fn collect(store: &Store, launcher: &Launcher) -> AttentionListDto {
    let _guard = store.lock_attention().await;
    let mut list = collect_raw(store, launcher).await;
    match store.attention_dismissals().await {
        Ok(dismissed) => {
            list.items.retain(|item| {
                !dismissed
                    .get(&item.id)
                    .is_some_and(|held| dismissal_covers(held, &item.occurrence))
            });
        }
        Err(error) => {
            tracing::warn!(%error, "could not read attention dismissals");
            list.complete = false;
        }
    }
    list
}

/// A dismissal covers the members the user saw, at those source revisions.
/// Removing members leaves that coverage intact. A new member, or a recovered
/// member returning with a new revision, makes the cause visible again.
fn dismissal_covers(dismissed: &str, current: &str) -> bool {
    type Occurrence = (String, Vec<(String, String, i64)>);
    let Ok((held_cause, held_members)) = serde_json::from_str::<Occurrence>(dismissed) else {
        return false;
    };
    let Ok((cause, members)) = serde_json::from_str::<Occurrence>(current) else {
        return false;
    };
    held_cause == cause && members.iter().all(|member| held_members.contains(member))
}

/// Identify the work for an attention item even when its session has no flag.
fn session_subject(session: &AgentSession, label: String) -> AttentionSubjectDto {
    AttentionSubjectDto {
        kind: AttentionSubjectKind::Session,
        id: session.id.clone(),
        label,
        task_id: session.task_id.clone(),
        goal_id: session
            .task_id
            .is_none()
            .then(|| session.goal_id.clone())
            .flatten(),
    }
}
