//! What is left of an explainer session once its one turn is over
//! (explanations).
//!
//! An explainer runs once. Where its turn ended, or its agent died, with
//! nothing submitted, its explanation fails with the reason; nothing here
//! starts, resumes or switches one.

use tracing::warn;

use ariadne_core::SessionStatus;
use ariadne_store::AgentSession;

use crate::attention;

impl super::Scheduler {
    /// Every explainer with something left to settle: what heals the ones a
    /// stopped daemon, or a deleted request row, left behind.
    pub(super) async fn settle_explainers(&self) {
        let sessions = match self.store.unsettled_explainers().await {
            Ok(sessions) => sessions,
            Err(error) => {
                warn!(%error, "reconcile: listing explainers failed");
                return;
            }
        };
        for session in sessions {
            self.settle_explainer(&session).await;
        }
    }

    /// End an explainer whose turn is over, or whose agent is gone. One
    /// still in its turn is left alone, unless the change it explains is
    /// gone with its explanation.
    pub(super) async fn settle_explainer(&self, session: &AgentSession) {
        if let Err(error) = self.try_settle_explainer(session).await {
            warn!(session = %session.id, %error, "settling the explainer failed");
        }
    }

    async fn try_settle_explainer(&self, session: &AgentSession) -> anyhow::Result<()> {
        let explanation = self.store.explanation_of_session(&session.id).await?;
        let why = match session.status() {
            SessionStatus::Idle => "the turn ended without a submission",
            SessionStatus::Exited | SessionStatus::Failed => {
                "the session ended without a submission"
            }
            // Still at work, and the explanation is there to work on.
            SessionStatus::Starting | SessionStatus::Running if explanation.is_some() => {
                return Ok(());
            }
            SessionStatus::Starting | SessionStatus::Running => "the change is gone",
        };
        if let Some(explanation) = explanation.filter(|explanation| explanation.is_running()) {
            let why = match attention::last_session_error(&self.store, &session.id).await? {
                Some(error) => format!("{why}: {error}"),
                None => why.to_string(),
            };
            self.store.fail_explanation(&explanation.id, &why).await?;
        }
        if session.attention_reason().is_some() {
            self.store.clear_session_attention(&session.id).await?;
        }
        // A submission holds its own kill until the turn is over.
        if self.launcher.acp.is_kill_held(&session.id) {
            return Ok(());
        }
        // A cut worktree goes once its agent is reaped, so that end waits.
        if self.launcher.explanation_cut(session).is_some() {
            self.launcher.end_explainer(session, why).await?;
        } else if session.status().is_live() {
            self.launcher.kill_session(&session.id).await?;
        }
        Ok(())
    }
}
