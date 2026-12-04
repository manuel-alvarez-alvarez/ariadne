//! Posts of worker agents to the source orchestrator (039).
//!
//! The worker sends each one as a `source_post` frame on the event stream
//! that this daemon holds open on it. The follower puts it into the live
//! orchestrator session of the source goal, at once, or drops it.

use ariadne_api::messages::{
    RemotePostRequest, SourcePostDto, WatchdogPostDto, WatchdogQuestionDto,
};
use ariadne_api::tasks::TaskDto;
use ariadne_client::ClientError;
use ariadne_core::Seat;
use ariadne_store::{AgentSession, SessionFilter, SourceTaskReference};
use axum::http::Method;
use tracing::warn;

use super::Follower;
use crate::agents::prompts;
use crate::http::agent_sender;

impl Follower<'_> {
    pub(super) async fn on_post(&self, post: SourcePostDto) -> Result<(), ClientError> {
        if !self.current() {
            return Ok(());
        }
        let Some((reference, title)) = self.task_of(&post.task_id).await? else {
            return Ok(());
        };
        let Some(orchestrator) = self.live_orchestrator(&reference).await? else {
            warn!(host = self.host, task = %reference.id, "the orchestrator has no live session for a post");
            self.tell_dropped(
                &reference.id,
                &post,
                "The orchestrator has no live session.",
            )
            .await;
            return Ok(());
        };
        let (from, answer) = agent_sender(&post.column, &reference.id, &title);
        let text = prompts::post_briefing(&from, post.body.trim(), &answer);
        if let Err(error) = self.ctx.launcher.acp.send_post(&orchestrator.id, text) {
            warn!(host = self.host, task = %reference.id, %error, "cannot hand a post to the orchestrator");
        }
        Ok(())
    }

    /// The text of the watchdog of the host for the orchestrator (042 rule
    /// 86). A frame for a goal with no live orchestrator is dropped, and
    /// nothing tells the worker (rule 90).
    pub(super) async fn on_watchdog_post(&self, post: WatchdogPostDto) -> Result<(), ClientError> {
        if !self.current() {
            return Ok(());
        }
        let Some((reference, title)) = self.task_of(&post.task_id).await? else {
            return Ok(());
        };
        let Some(orchestrator) = self.live_orchestrator(&reference).await? else {
            warn!(host = self.host, task = %reference.id, "the orchestrator has no live session for a watchdog text");
            return Ok(());
        };
        let text =
            prompts::watchdog_post_briefing(self.host, &reference.id, &title, post.body.trim());
        if let Err(error) = self.ctx.launcher.acp.send_post(&orchestrator.id, text) {
            warn!(host = self.host, task = %reference.id, %error, "cannot hand a watchdog text to the orchestrator");
        }
        Ok(())
    }

    /// A question that the watchdog of the host routed to the orchestrator
    /// (042 rule 87).
    pub(super) async fn on_watchdog_question(
        &self,
        question: WatchdogQuestionDto,
    ) -> Result<(), ClientError> {
        if !self.current() {
            return Ok(());
        }
        let Some((reference, title)) = self.task_of(&question.task_id).await? else {
            return Ok(());
        };
        let Some(orchestrator) = self.live_orchestrator(&reference).await? else {
            warn!(host = self.host, task = %reference.id, "the orchestrator has no live session for a watchdog question");
            return Ok(());
        };
        let text = prompts::watchdog_question_briefing(&prompts::WatchdogQuestion {
            host: self.host,
            task_id: &reference.id,
            title: &title,
            column: &question.column,
            session_id: &format!("far~{}~{}", reference.id, question.session_id),
            question_id: &question.question_id,
            message: &question.message,
            schema: &question.schema.to_string(),
        });
        if let Err(error) = self.ctx.launcher.acp.send_post(&orchestrator.id, text) {
            warn!(host = self.host, task = %reference.id, %error, "cannot hand a watchdog question to the orchestrator");
        }
        Ok(())
    }

    /// The task of a frame and its title as the source goal knows it (037
    /// rule 105), where the worker that holds the stream owns the task.
    async fn task_of(
        &self,
        task_id: &str,
    ) -> Result<Option<(SourceTaskReference, String)>, ClientError> {
        let unreadable = |error: ariadne_store::StoreError| ClientError::Unreachable {
            endpoint: "the local store".into(),
            source: Box::new(error),
        };
        let Some(reference) = self
            .ctx
            .store
            .source_task_reference(task_id)
            .await
            .map_err(unreadable)?
        else {
            warn!(
                host = self.host,
                task = task_id,
                "a frame names no task of this source"
            );
            return Ok(None);
        };
        // The worker that holds the stream, by its persistent ID, must own the
        // task. A host name may point to a replacement daemon, or share a
        // worker with an alias.
        // A link stream read the ID once for this `ready` (041, rule 1).
        let worker_id = match &self.worker_id {
            Some(id) => id.clone(),
            None => {
                let Some(protocol) = self
                    .fenced(
                        self.client
                            .get_json::<ariadne_api::tasks::RemoteTaskProtocol>(
                                "/v1/remote-tasks/protocol",
                            ),
                    )
                    .await
                else {
                    return Ok(None);
                };
                protocol?.daemon_id
            }
        };
        if worker_id != reference.worker_id {
            warn!(
                host = self.host,
                task = task_id,
                "a frame names a task of another worker"
            );
            return Ok(None);
        }
        let title = serde_json::from_str::<TaskDto>(&reference.cache)
            .map(|task| task.title)
            .unwrap_or_default();
        Ok(Some((reference, title)))
    }

    async fn live_orchestrator(
        &self,
        reference: &SourceTaskReference,
    ) -> Result<Option<AgentSession>, ClientError> {
        Ok(self
            .ctx
            .store
            .list_sessions(SessionFilter {
                goal_id: Some(reference.goal_id.clone()),
                live_only: true,
                ..Default::default()
            })
            .await
            .map_err(|error| ClientError::Unreachable {
                endpoint: "the local store".into(),
                source: Box::new(error),
            })?
            .into_iter()
            .find(|s| s.seat() == Some(Seat::Orchestrator)))
    }

    /// Tell the worker agent of the sender that the source dropped its post.
    /// The source sends the notice once and holds none: a refusal of the
    /// worker drops it.
    async fn tell_dropped(&self, task_id: &str, post: &SourcePostDto, reason: &str) {
        let daemon_id = match self.ctx.store.daemon_id().await {
            Ok(id) => id,
            Err(error) => {
                warn!(host = self.host, %error, "cannot read the daemon id for a notice");
                return;
            }
        };
        let request = RemotePostRequest {
            source_daemon_id: daemon_id,
            to: post.column.clone(),
            body: post.body.clone(),
            dropped: Some(reason.to_string()),
        };
        let sent = self
            .fenced(self.client.send_no_content(
                Method::POST,
                &format!("/v1/remote-tasks/{task_id}/posts"),
                Some(&request),
            ))
            .await;
        if let Some(Err(error)) = sent {
            warn!(host = self.host, task = task_id, %error, "the worker refused a notice of a dropped post");
        }
    }
}
