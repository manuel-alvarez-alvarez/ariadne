//! Incident detection and closure for the scheduler rules gated by spec 042.
use crate::attention;
use ariadne_core::{AttentionReason, GoalStatus, Seat, SessionStatus, TaskStatus};
use ariadne_store::{AgentSession, SessionFilter, Task};
use std::collections::HashMap;

impl super::Scheduler {
    pub(super) async fn watchdog_failure_sweep(&self) -> ariadne_store::Result<()> {
        if !self.store.watchdog_setting().await?.enabled {
            return Ok(());
        }
        self.close_scheduler_incidents(None).await?;
        for session in self
            .store
            .list_sessions(SessionFilter {
                attention_only: true,
                ..Default::default()
            })
            .await?
        {
            self.observe_session_failure(&session).await?;
        }
        for task in self
            .store
            .list_tasks(ariadne_store::TaskFilter {
                status: Some(TaskStatus::Failed),
                ..Default::default()
            })
            .await?
        {
            self.observe_task_failure(&task).await?;
        }
        Ok(())
    }

    /// Record `task_held_wait` for each task that has waited on a held host
    /// for longer than the setting's limit, and close the incident of each
    /// task that no longer waits on that host: it started, moved or ended,
    /// or the hold lifted (042 rule 91).
    ///
    /// Only the daemon that holds a task's worker reference records it: its
    /// own tasks and its far tasks. A worker's copy of another daemon's task
    /// is that daemon's incident, as only that daemon moves the task.
    pub(super) async fn held_wait_sweep(
        &mut self,
        now: std::time::Instant,
    ) -> ariadne_store::Result<()> {
        let setting = self.store.watchdog_setting().await?;
        if !setting.enabled {
            self.held_waits.clear();
            return Ok(());
        }
        let limit = std::time::Duration::from_secs(setting.held_wait_secs.max(0) as u64);
        let mut waiting = HashMap::new();
        for status in [
            TaskStatus::Pending,
            TaskStatus::Ready,
            TaskStatus::InProgress,
        ] {
            for task in self
                .store
                .list_tasks(ariadne_store::TaskFilter {
                    status: Some(status),
                    ..Default::default()
                })
                .await?
            {
                if let Some((host, reason)) = self.held_wait(&task).await? {
                    waiting.insert(task.id.clone(), (task, host, reason));
                }
            }
        }
        self.held_waits.retain(|id, (host, _)| {
            waiting
                .get(id)
                .is_some_and(|(_, waits_on, _)| waits_on == host)
        });
        for incident in self
            .store
            .watchdog_incidents(None, Some("task_held_wait"), i64::MAX)
            .await?
        {
            let id = incident.subject["id"].as_str().unwrap_or_default();
            let still = waiting
                .get(id)
                .is_some_and(|(_, host, _)| incident.evidence["host"] == host.as_str());
            if !still {
                self.store
                    .close_watchdog_incidents(&incident.fold_key, "cause_ended", None)
                    .await?;
            }
        }
        for (id, (task, host, reason)) in waiting {
            let since = self
                .held_waits
                .entry(id.clone())
                .or_insert_with(|| (host.clone(), now))
                .1;
            let waited = now.saturating_duration_since(since);
            if waited < limit {
                continue;
            }
            self.store
                .observe_watchdog_incident(
                    "task_held_wait",
                    &serde_json::json!({"type":"task","id":id,"label":task.title}),
                    &format!("task_held_wait:{id}"),
                    &serde_json::json!({
                        "host": host,
                        "reason": reason,
                        "status": task.status,
                        "waited_secs": waited.as_secs(),
                    }),
                )
                .await?;
        }
        Ok(())
    }

    /// The host `task` waits on while that host is held, and the wait.
    async fn held_wait(&self, task: &Task) -> ariadne_store::Result<Option<(String, String)>> {
        if self.store.remote_task_context(&task.id).await?.is_some() {
            return Ok(None);
        }
        let (host, reason) = match self.store.source_task_reference(&task.id).await? {
            Some(reference) => {
                let cache: serde_json::Value =
                    serde_json::from_str(&reference.cache).unwrap_or_default();
                let reason = cache["reason"].as_str().map(str::to_owned);
                (reference.host, reason)
            }
            // A far task of a linked goal waits on its host's own rules.
            None if task.is_far() => return Ok(None),
            None => (
                ariadne_api::tasks::LOCAL_HOST.to_string(),
                self.store.task_wait(task),
            ),
        };
        Ok(reason
            .filter(|reason| crate::host_load::is_waiting_reason(reason))
            .map(|reason| (host, reason)))
    }

    pub(super) async fn observe_session_failure(
        &self,
        session: &AgentSession,
    ) -> ariadne_store::Result<()> {
        if !self.store.watchdog_setting().await?.enabled {
            return Ok(());
        }
        if session.seat() == Some(Seat::Watchdog) {
            return Ok(());
        }
        let kind = match session.attention_reason() {
            Some(AttentionReason::AgentError) if session.status().is_live() => "session_error",
            Some(AttentionReason::Exhausted) => "session_exhausted",
            _ => return Ok(()),
        };
        if !attention::work_is_active_checked(&self.store, session).await? {
            return Ok(());
        }
        if kind == "session_exhausted"
            && self.store.switched_successor(&session.id).await?.is_some()
        {
            return Ok(());
        }
        let events = self.store.list_session_events(&session.id).await?;
        let error_event = events.iter().rfind(|event| event.kind == "session.error");
        if kind == "session_error"
            && error_event.is_some_and(|error| {
                events.iter().any(|event| {
                    event.id > error.id
                        && !matches!(
                            event.kind.as_str(),
                            "session_end"
                                | "session.error"
                                | "session.diagnosis"
                                | "tool_call_update"
                                | "tool_call_abandoned"
                        )
                })
            })
        {
            return Ok(());
        }
        let error = error_event
            .and_then(|event| serde_json::from_str::<serde_json::Value>(&event.payload).ok());
        self.store.observe_watchdog_incident(kind,
                &serde_json::json!({"type":"session","id":session.id,"label":session.model}),
                &format!("{kind}:{}",session.id),
                &serde_json::json!({"model":session.model,"error":error,"launch_id":session.launch_id,
                    "last_activity_at":session.last_activity_at})).await?;
        Ok(())
    }

    pub(super) async fn observe_task_failure(&self, task: &Task) -> ariadne_store::Result<()> {
        if task.status() == TaskStatus::Failed && !task.is_far() {
            self.store
                .observe_watchdog_incident(
                    "task_failed",
                    &serde_json::json!({"type":"task","id":task.id,"label":task.title}),
                    &format!("task_failed:{}", task.id),
                    &serde_json::json!({"reason":self.store.ended_reason(task).await?}),
                )
                .await?;
        }
        Ok(())
    }

    /// Recheck the quiet guards when a cause changes without agent activity.
    pub(super) async fn quiet_incident_exempt(
        &self,
        session: &AgentSession,
    ) -> ariadne_store::Result<bool> {
        if !matches!(
            session.status(),
            SessionStatus::Idle | SessionStatus::Running
        ) || matches!(
            session.attention_reason(),
            Some(
                AttentionReason::WaitingPermission
                    | AttentionReason::WaitingInput
                    | AttentionReason::AgentError
            )
        ) || self.launcher.acp.question_open(&session.id)
            || self.launcher.cfg.load.held_reason().is_some()
            || !attention::work_is_active_checked(&self.store, session).await?
        {
            return Ok(true);
        }
        match session.seat() {
            Some(Seat::Orchestrator) => {
                let goal = self
                    .store
                    .get_goal(session.goal_id.as_deref().unwrap_or_default())
                    .await?;
                Ok(goal.status() != GoalStatus::Planning
                    || session.status() != SessionStatus::Running)
            }
            Some(Seat::Reviewer | Seat::Keeper) => Ok(session.status() != SessionStatus::Running),
            Some(Seat::Agent)
                if session.status() == SessionStatus::Idle && session.pull_request_id.is_none() =>
            {
                let task = self
                    .store
                    .get_task(session.task_id.as_deref().unwrap_or_default())
                    .await?;
                Ok(task.step.is_some() && task.pr_url.is_some())
            }
            _ => Ok(false),
        }
    }

    pub(super) async fn close_scheduler_incidents(
        &self,
        subject: Option<&str>,
    ) -> ariadne_store::Result<()> {
        for incident in self.store.watchdog_incidents(None, None, i64::MAX).await? {
            let Some(id) = incident.subject["id"].as_str() else {
                continue;
            };
            if subject.is_some_and(|subject| subject != id) {
                continue;
            }
            macro_rules! subject_or_close {
                ($result:expr) => {
                    match $result {
                        Ok(row) => row,
                        Err(ariadne_store::StoreError::NotFound { .. }) => {
                            self.store
                                .close_watchdog_incidents(&incident.fold_key, "cause_ended", None)
                                .await?;
                            continue;
                        }
                        Err(error) => return Err(error),
                    }
                };
            }
            let evidence: serde_json::Value = incident.evidence.clone();
            let ended = match incident.kind.as_str() {
                "task_failed" => {
                    subject_or_close!(self.store.get_task(id).await).status() != TaskStatus::Failed
                }
                "launch_failed" => {
                    let task = subject_or_close!(self.store.get_task(id).await);
                    task.status().is_terminal()
                        || self
                            .store
                            .list_sessions(SessionFilter {
                                task_id: Some(id.into()),
                                live_only: true,
                                ..Default::default()
                            })
                            .await?
                            .iter()
                            .any(|s| {
                                s.heard_from()
                                    && s.last_activity_at
                                        .as_deref()
                                        .is_some_and(|at| at > incident.first_seen_at.as_str())
                            })
                }
                "session_quiet"
                | "session_error"
                | "session_exhausted"
                | "session_disconnected" => {
                    let session = subject_or_close!(self.store.get_session(id).await);
                    let active = attention::work_is_active_checked(&self.store, &session).await?;
                    match incident.kind.as_str() {
                        "session_disconnected" => {
                            !active
                                || self
                                    .store
                                    .list_sessions(SessionFilter {
                                        goal_id: session.goal_id.clone(),
                                        task_id: session.task_id.clone(),
                                        live_only: true,
                                        ..Default::default()
                                    })
                                    .await?
                                    .iter()
                                    .any(|s| {
                                        s.status().is_live()
                                            && self.launcher.acp.is_running(&s.id)
                                            && s.seat == session.seat
                                            && s.task_id == session.task_id
                                            && s.goal_id == session.goal_id
                                            && s.pull_request_id == session.pull_request_id
                                            && s.task_agent_id == session.task_agent_id
                                    })
                        }
                        "session_exhausted" => {
                            !active
                                || session.attention_reason() != Some(AttentionReason::Exhausted)
                                || serde_json::json!(session.model) != evidence["model"]
                                || self.store.switched_successor(&session.id).await?.is_some()
                        }
                        "session_error" => {
                            !active
                                || !session.status().is_live()
                                || session.attention_reason() != Some(AttentionReason::AgentError)
                        }
                        _ => {
                            self.quiet_incident_exempt(&session).await?
                                || serde_json::json!(session.last_activity_at)
                                    != evidence["last_activity_at"]
                                || serde_json::json!(session.launched_at) != evidence["launched_at"]
                        }
                    }
                }
                _ => false,
            };
            if !ended && incident.kind == "session_disconnected" && incident.state == "with_user" {
                self.store
                    .set_session_attention(id, AttentionReason::Disconnected)
                    .await?;
            }
            if ended {
                self.store
                    .close_watchdog_incidents(&incident.fold_key, "cause_ended", None)
                    .await?;
            }
        }
        Ok(())
    }
}
