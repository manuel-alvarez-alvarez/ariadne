//! The automatic retry of a task the daemon failed for a rate limit or a quiet
//! agent, after a capped backoff (009 rule 50).

use ariadne_core::Seat;
use ariadne_store::RetryNotice;
use tracing::{info, warn};

impl super::Scheduler {
    /// Fail a task for a reason a later try may cure, and schedule its next
    /// automatic retry, in one store transaction. With the watchdog on
    /// (042 rule 61) the daemon only fails the task and schedules nothing.
    pub(super) async fn fail_for_retry(&mut self, task_id: &str, reason: &str) {
        let watchdog = self.store.watchdog_setting().await.is_ok_and(|s| s.enabled);
        let delays = (!watchdog).then_some(&self.auto_retry_delays[..]);
        match self
            .store
            .fail_task_for_retry(task_id, reason, delays, chrono::Utc::now())
            .await
        {
            Ok((_, Some(retry))) => {
                info!(task = %task_id, attempt = retry.attempt, due_at = %retry.due_at, "scheduled an automatic retry");
                self.tell_retry_notices().await;
            }
            Ok((_, None)) => {}
            Err(error) => warn!(task = %task_id, %error, "failing the task for a retry failed"),
        }
    }

    /// Run each retry that is due, and tell the orchestrators.
    pub(super) async fn auto_retry_sweep(&mut self) {
        let now = chrono::Utc::now();
        // With the watchdog on, a due retry is detected and not run (042
        // rule 61): the failed task already stands as its `task_failed`
        // incident (042 rule 64).
        let watchdog = self.store.watchdog_setting().await.is_ok_and(|s| s.enabled);
        if let Some(due) = self
            .store
            .due_auto_retries(now)
            .await
            .ok()
            .filter(|_| !watchdog)
        {
            for task_id in due {
                match self
                    .store
                    .run_auto_retry(&task_id, &self.auto_retry_delays, now)
                    .await
                {
                    Ok(Some((task, attempt))) => {
                        info!(task = %task_id, attempt, "ran an automatic retry");
                        self.reconcile(super::Target::Task(&task.id)).await;
                    }
                    Ok(None) => {}
                    Err(error) => {
                        warn!(task = %task_id, %error, "running an automatic retry failed")
                    }
                }
            }
        }
        self.tell_retry_notices().await;
    }

    /// Hand each notice the store holds to the live orchestrator of its
    /// goal, and forget it once handed.
    pub(super) async fn tell_retry_notices(&mut self) {
        let Ok(notices) = self.store.pending_retry_notices().await else {
            return;
        };
        for notice in notices {
            let Ok(orchestrators) = self
                .live_sessions(&notice.goal_id, None, Seat::Orchestrator)
                .await
            else {
                continue;
            };
            let Some(orchestrator) = orchestrators.first() else {
                continue;
            };
            // The store claims the notice as the prompt goes out and forgets
            // it when the turn of the prompt ends (`Delivery::RetryNotice`).
            let sent = self.launcher.acp.send_retry_notice(
                &orchestrator.id,
                notice.id.clone(),
                notice_text(&notice),
            );
            self.handed(orchestrator, sent);
        }
    }
}

fn notice_text(notice: &RetryNotice) -> String {
    let RetryNotice {
        title,
        attempt,
        of_total,
        reason,
        ..
    } = notice;
    let due = notice.due_at.as_deref().unwrap_or_default();
    match notice.kind.as_str() {
        "scheduled" => format!(
            "Task \"{title}\" failed. Reason: {reason}. Ariadne retries it by itself. Retry {attempt} of {of_total} is due at {due}."
        ),
        _ if due.is_empty() => format!(
            "Ariadne started retry {attempt} of {of_total} of task \"{title}\". It failed before. Reason: {reason}. This is the last automatic retry."
        ),
        _ => format!(
            "Ariadne started retry {attempt} of {of_total} of task \"{title}\". It failed before. Reason: {reason}. If it fails again, the next retry is due at {due} or later."
        ),
    }
}

#[cfg(test)]
mod tests {
    use ariadne_store::RetryNotice;
    use ariadne_store::defaults::ste;

    use super::notice_text;

    /// Each notice is Simplified Technical English, with each daemon reason.
    #[test]
    fn retry_notices_are_simplified_technical_english() {
        let reasons = [
            "its agent reported nothing after every relaunch",
            "its session ran out of its model limit and no model is left to switch to",
        ];
        for reason in reasons {
            for (kind, due) in [
                ("scheduled", Some("2030-01-01T00:15:00.000Z")),
                ("started", Some("2030-01-01T00:30:00.000Z")),
                ("started", None),
            ] {
                let text = notice_text(&RetryNotice {
                    id: "n".into(),
                    task_id: "t".into(),
                    goal_id: "g".into(),
                    title: "Build the widget importer".into(),
                    attempt: 1,
                    kind: kind.into(),
                    of_total: 3,
                    due_at: due.map(Into::into),
                    reason: reason.into(),
                });
                for sentence in ste::sentences(&text) {
                    let words = sentence.split_whitespace().count();
                    assert!(words <= ste::MAX_WORDS, "{words} words: {sentence}");
                }
                assert_eq!(ste::banned_word(&text), None, "{text}");
            }
        }
    }
}
