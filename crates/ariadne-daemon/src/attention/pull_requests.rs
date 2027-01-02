//! The pull-request producer: a request's next step.
//!
//! Two items, each raised from the forge's own evidence of the last fetch
//! (pull-requests) rather than a guess: a review request nobody is assigned to,
//! and a review thread its keeping agent escalated that no human has settled
//! yet. A request that is ready to merge raises none: `ready_evidence` serves
//! draft promotion alone. A request automatic recovery has given up starting a
//! reviewer for (`PullRequestRow::reviewer_given_up_at`) is `recovery`'s own
//! item (scheduler-attention-and-watchdogs, needs-attention); this producer
//! never raises a second one for it, since both would carry the same underlying
//! request.

use ariadne_api::attention::{
    AttentionCause, AttentionItemDto, AttentionProducer, AttentionSubjectDto, AttentionSubjectKind,
    AttentionTarget,
};
use ariadne_store::{PullRequest, PullRequestFilter, Result, Store};

use crate::forge::live;
use crate::forge::live::LivePulls;

/// Every item this producer currently finds, each read off the last fetch
/// of a request Ariadne already keeps a row for: `live::of_row` answers
/// `None` where no fetch has read the row yet, which is missing evidence
/// rather than a blocker either item raises on.
pub(crate) async fn items(store: &Store, cache: &LivePulls) -> Result<Vec<AttentionItemDto>> {
    let mut items = Vec::new();
    for row in store
        .list_pull_requests(PullRequestFilter::default())
        .await?
    {
        let Some(pull) = live::of_row(store, cache, row).await? else {
            continue;
        };
        let integration = store.forge_integration(&pull.repository_id).await?;
        let repo = integration
            .as_ref()
            .map(|i| format!("{}/{}", i.owner, i.name))
            .unwrap_or_else(|| pull.repository_id.clone());
        let review = if pull.state == "open" && !pull.draft && pull.role == "reviewer" {
            review_start_item(&pull, &repo)
        } else {
            None
        };
        let id = format!("pull_request:review_start:{}", pull.id);
        let state = if review.is_some() { "active" } else { "" };
        let version = store.observe_attention(&id, state).await?;
        if let Some(mut item) = review {
            item.occurrence = version.to_string();
            items.push(item);
        }
        if pull.state == "open" {
            items.extend(escalated_items(store, cache, &pull, &repo).await?);
        }
    }
    Ok(items)
}

/// One item per thread the request's keeping agent escalated (pull-requests),
/// while no human has settled it on the forge: the thread is still unresolved,
/// and no comment is later than the newest the thread held at its latest
/// escalation (`escalated_after`). Two escalated comments of one thread are
/// still one item: the thread's latest escalation (`escalated_at`, which the
/// store keeps strictly increasing within a request) names it. The item's id is
/// `pull_request:escalated:<request>:<comment>` of that escalation, and its
/// attention source revision is that id's, which a write of the mark's
/// `escalated_at` moves (migration 0010): a dismissal of one thread hides no
/// other, and a later escalation in a dismissed thread brings it back. A
/// comment the last read no longer holds raises nothing, as missing evidence.
async fn escalated_items(
    store: &Store,
    cache: &LivePulls,
    pull: &PullRequest,
    repo: &str,
) -> Result<Vec<AttentionItemDto>> {
    let marks = store.pull_request_comment_marks(&pull.id).await?;
    if marks.iter().all(|m| m.escalated_at.is_none()) {
        return Ok(Vec::new());
    }
    // In the forge's order (`live::comments`, by time and then id), so a
    // thread's first comment comes first and the item order is stable.
    let comments = live::comments_of(store, cache, pull).await?;
    let mut threads: Vec<&str> = Vec::new();
    for comment in &comments {
        if !threads.contains(&comment.thread_id.as_str()) {
            threads.push(&comment.thread_id);
        }
    }
    let mut items = Vec::new();
    for thread_id in threads {
        let thread: Vec<_> = comments
            .iter()
            .filter(|c| c.thread_id == thread_id)
            .collect();
        let escalated: Vec<_> = thread
            .iter()
            .filter_map(|c| {
                let mark = marks.iter().find(|m| m.forge_id == c.forge_id)?;
                Some((*c, mark, mark.escalated_at.as_deref()?))
            })
            .collect();
        let Some(&(_, mark, escalated_at)) = escalated.iter().max_by_key(|(_, _, at)| *at) else {
            continue;
        };
        let newest = mark.escalated_after.as_deref().unwrap_or_default();
        let settled = thread.iter().any(|c| c.resolved)
            || thread.iter().any(|c| c.created_at.as_str() > newest);
        if settled {
            continue;
        }
        let opening = thread[0];
        let place = match opening.path.as_deref() {
            Some(path) => format!("on {path}"),
            None => "in the conversation".into(),
        };
        let first_line = opening.body.lines().next().unwrap_or_default().trim();
        let reason = mark.escalation_reason.as_deref().unwrap_or_default();
        items.push(AttentionItemDto {
            occurrence: escalated_at.to_string(),
            id: format!("pull_request:escalated:{}:{}", pull.id, mark.forge_id),
            producer: AttentionProducer::PullRequest,
            reason: AttentionCause::Unknown,
            summary: format!(
                "{}: the agent escalated the thread {place} that starts \"{first_line}\". {reason}",
                label(pull, repo)
            )
            .trim_end()
            .to_string(),
            required_action: "Answer or resolve the thread on the forge.".into(),
            since: escalated_at.to_string(),
            affected: vec![subject(pull, repo)],
            target: AttentionTarget::PullRequest {
                pull_request_id: pull.id.clone(),
            },
        });
    }
    Ok(items)
}

/// What to call the request where there is room for one word more than its
/// id (`AttentionSubjectDto::label`): its repository, so a client that
/// shows only the label still names where the request is.
fn label(pull: &PullRequest, repo: &str) -> String {
    format!("{repo}#{} {}", pull.number, pull.title)
}

fn subject(pull: &PullRequest, repo: &str) -> AttentionSubjectDto {
    AttentionSubjectDto {
        kind: AttentionSubjectKind::PullRequest,
        id: pull.id.clone(),
        label: label(pull, repo),
        task_id: None,
        goal_id: None,
    }
}

/// A request that asks for my review, out of draft and open, with no
/// asked review of its own: nothing starts a session for it on its own
/// (reviewing-a-request's `wants_session`), so a human has to start one by
/// hand. A request automatic recovery gave up starting is left to `recovery`'s
/// own item, which already names the same request and the same fix — raising a
/// second here would be two items for one blocker.
fn review_start_item(pull: &PullRequest, repo: &str) -> Option<AttentionItemDto> {
    if !pull.review_requested || pull.review_asked || pull.reviewer_given_up_at.is_some() {
        return None;
    }
    Some(AttentionItemDto {
        occurrence: String::new(),
        id: format!("pull_request:review_start:{}", pull.id),
        producer: AttentionProducer::PullRequest,
        reason: AttentionCause::Configuration,
        summary: format!(
            "{} asks for your review, and no agent is assigned to it.",
            label(pull, repo)
        ),
        required_action: "Start a review yourself, on a model you pick.".into(),
        since: pull.created_at.clone(),
        affected: vec![subject(pull, repo)],
        target: AttentionTarget::PullRequest {
            pull_request_id: pull.id.clone(),
        },
    })
}

/// Current forge evidence for draft promotion (pull-requests, "Draft marked
/// ready from evidence").
pub(crate) async fn ready_evidence(
    store: &Store,
    cache: &LivePulls,
    pull: &PullRequest,
    integration_enabled: bool,
) -> Result<bool> {
    if !integration_enabled || pull.checks != "success" || pull.mergeable != "clean" {
        return Ok(false);
    }
    let cached = cache.get(&pull.id);
    if !cached.as_ref().is_some_and(|cached| cached.evidence_ok) {
        return Ok(false);
    }
    let details_head_sha = cached.and_then(|cached| cached.details).map(|d| d.head_sha);
    if details_head_sha.as_deref() != Some(pull.head_sha.as_str()) {
        return Ok(false);
    }
    let comments = live::comments_of(store, cache, pull).await?;
    let login = live::login_of(store, &pull.repository_id).await?;
    let actionable: Vec<_> = comments
        .iter()
        .filter(|c| !live::is_review_summary(c, &login))
        .cloned()
        .collect();
    Ok(live::waiting_threads(
        &actionable,
        live::comment_role(&pull.role, pull.babysit_asked),
        &login,
    )
    .is_empty())
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use ariadne_core::ForgeKind;
    use ariadne_store::{
        NewPullRequest, NewPullRequestComment, NewRepository, PullRequestRow, SetForgeIntegration,
    };

    use super::*;
    use crate::forge::live::{Details, Live};
    use crate::forge::pulls::{CONVERSATION, ForgePullRequest};

    /// A store with one kept draft of the login's own, and no read of it.
    async fn kept_draft() -> (Store, tempfile::TempDir, PullRequestRow) {
        let (store, dir) = crate::test_store::open().await;
        let repo = store
            .create_repository(NewRepository {
                auto_merge: None,
                landing: None,
                specification: None,
                default_workflow: None,
                path: dir.path().display().to_string(),
                base_branch: "main".into(),
                description: None,
                permission_mode: None,
            })
            .await
            .unwrap();
        store
            .set_forge_integration(SetForgeIntegration {
                repository_id: repo.id.clone(),
                kind: ForgeKind::Github,
                host: "github.com".into(),
                owner: "acme".into(),
                name: "widgets".into(),
                remote: "origin".into(),
                enabled: true,
                login: Some("me".into()),
                webhook_enabled: false,
                poll_interval_minutes: None,
            })
            .await
            .unwrap();
        let (row, _) = store
            .upsert_pull_request(NewPullRequest {
                repository_id: repo.id,
                number: 1,
                url: "https://github.com/acme/widgets/pull/1".into(),
                role: "author".into(),
                origin_task_id: None,
            })
            .await
            .unwrap();
        (store, dir, row)
    }

    /// A read that passes every guard: each test breaks one part of it.
    fn ready_live() -> Live {
        Live::new(
            ForgePullRequest {
                number: 1,
                url: "https://github.com/acme/widgets/pull/1".into(),
                title: "Fix widgets".into(),
                body: String::new(),
                author_login: "me".into(),
                state: "open".into(),
                draft: true,
                head_branch: "fix".into(),
                head_sha: "abc".into(),
                head_repo: None,
                base_branch: "main".into(),
                checks: "success".into(),
                review_decision: "none".into(),
                mergeable: "clean".into(),
                opened_at: "2026-10-01T00:00:00Z".into(),
                updated_at: "2026-10-01T00:00:00Z".into(),
                merge_sha: None,
            },
            false,
            Some(Details {
                comments: Vec::new(),
                failed_checks: Vec::new(),
                behind_base: false,
                head_sha: "abc".into(),
                resolved_threads: HashMap::new(),
            }),
            true,
        )
    }

    fn conversation_comment(id: &str, author: &str, from_review: bool) -> NewPullRequestComment {
        NewPullRequestComment {
            forge_id: id.into(),
            thread_id: CONVERSATION.into(),
            kind: "issue_comment".into(),
            author_login: author.into(),
            author_is_bot: false,
            body: format!("comment {id}"),
            path: None,
            line: None,
            side: None,
            outdated: false,
            in_reply_to: None,
            created_at: format!("2026-10-01T00:00:0{id}Z"),
            resolved: false,
            from_review,
        }
    }

    /// What `ready_evidence` answers for `ready_live` after `change`.
    async fn ready_after(change: impl FnOnce(&mut Live)) -> bool {
        let (store, _dir, row) = kept_draft().await;
        let cache = LivePulls::default();
        let mut read = ready_live();
        change(&mut read);
        cache.set(&row.id, read);
        let pull = live::of_row(&store, &cache, row).await.unwrap().unwrap();
        ready_evidence(&store, &cache, &pull, true).await.unwrap()
    }

    #[tokio::test]
    async fn only_successful_checks_are_ready() {
        assert!(ready_after(|_| {}).await);
        for checks in ["pending", "failure", "none"] {
            assert!(
                !ready_after(|read| read.pull.checks = checks.into()).await,
                "{checks}"
            );
        }
    }

    #[tokio::test]
    async fn only_a_clean_mergeability_is_ready() {
        for mergeable in ["blocked", "behind", "dirty", "unknown"] {
            assert!(
                !ready_after(|read| read.pull.mergeable = mergeable.into()).await,
                "{mergeable}"
            );
        }
    }

    #[tokio::test]
    async fn a_failed_refresh_is_not_ready() {
        assert!(!ready_after(|read| read.evidence_ok = false).await);
    }

    #[tokio::test]
    async fn details_of_another_head_or_none_are_not_ready() {
        assert!(!ready_after(|read| read.pull.head_sha = "def".into()).await);
        assert!(!ready_after(|read| read.details = None).await);
    }

    /// The review's own summary asks for no answer, and answers no comment
    /// of the other side either.
    #[tokio::test]
    async fn a_review_summary_neither_blocks_nor_answers() {
        let with = |comments| |read: &mut Live| read.details.as_mut().unwrap().comments = comments;
        let summary = conversation_comment("2", "me", true);
        assert!(ready_after(with(vec![summary.clone()])).await);
        let open = conversation_comment("1", "alice", false);
        assert!(!ready_after(with(vec![open, summary])).await);
    }

    #[tokio::test]
    async fn a_disabled_integration_is_not_ready() {
        let (store, _dir, row) = kept_draft().await;
        let cache = LivePulls::default();
        cache.set(&row.id, ready_live());
        let pull = live::of_row(&store, &cache, row).await.unwrap().unwrap();
        assert!(!ready_evidence(&store, &cache, &pull, false).await.unwrap());
    }
}
