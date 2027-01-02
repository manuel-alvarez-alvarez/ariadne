//! The branch of a parent on this daemon, whose subtasks run on other hosts
//! (hosts).
//!
//! The remote of the repository carries the branch between the hosts. The
//! daemon of the parent pushes it before it starts a far subtask, and takes the
//! squash of a far subtask from it into the worktree of the parent. Only then
//! is that subtask `finished` here.

use std::collections::HashMap;
use std::path::Path;
use std::sync::LazyLock;

use ariadne_api::stream::DomainEvent;
use ariadne_core::TaskStatus;
use ariadne_store::{Repository, Store, StoreError, Task};
use tokio::sync::broadcast::{self, error::RecvError};
use tokio::time::{Instant, sleep_until};
use tracing::{info, warn};

use super::Ctx;
use crate::bus::BusEvent;
use crate::keyed_lock::KeyedLocks;
use crate::launcher::Launcher;

/// One push or merge at a time for each parent, by its id.
static PARENTS: LazyLock<KeyedLocks<String>> = LazyLock::new(KeyedLocks::default);

/// How often a push starts again where a squash reached the remote first.
const PUSH_RACES: usize = 3;

fn remote_of(repo: &Repository) -> &str {
    repo.forge.as_ref().map_or("origin", |f| f.remote.as_str())
}

/// Push the branch of `parent`, so the remote holds each commit of the local
/// one (hosts, "Push of the branch of a parent"). A squash that the remote has
/// and the local branch lacks is taken first. The push is never forced, and a
/// parent with no branch gets none. An error names the branch and holds the
/// words of git.
pub(crate) async fn push(launcher: &Launcher, store: &Store, parent: &Task) -> Result<(), String> {
    if parent.branch.is_empty() {
        return Ok(());
    }
    let _parent = PARENTS.lock(parent.id.clone()).await;
    let repo = repository(store, parent).await?;
    send(launcher, parent, &repo).await
}

/// Take what the remote branch of `parent` has into the local one, in the
/// worktree of `parent`, and push a merge that this made (hosts, "Squash of a
/// far subtask in the worktree of its parent"). An error names what blocks it.
async fn take(launcher: &Launcher, store: &Store, parent: &Task) -> Result<(), String> {
    if parent.branch.is_empty() {
        return Ok(());
    }
    let _parent = PARENTS.lock(parent.id.clone()).await;
    let repo = repository(store, parent).await?;
    fetch_and_merge(launcher, parent, &repo).await?;
    send(launcher, parent, &repo).await
}

async fn repository(store: &Store, parent: &Task) -> Result<Repository, String> {
    store
        .get_repository(&parent.repo_id)
        .await
        .map_err(|error| error.to_string())
}

async fn send(launcher: &Launcher, parent: &Task, repo: &Repository) -> Result<(), String> {
    let (git, path) = (&launcher.git, Path::new(&repo.path));
    let (remote, branch) = (remote_of(repo), parent.branch.as_str());
    let failed = |error: anyhow::Error| {
        format!("the branch {branch} of the parent task cannot be pushed to {remote}: {error:#}")
    };
    let mut races = 0;
    loop {
        let local = git.branch_tip(path, branch).await.map_err(failed)?;
        let theirs = git
            .remote_branch_tip(path, remote, branch)
            .await
            .map_err(failed)?;
        if let Some(theirs) = &theirs {
            if *theirs == local {
                return Ok(());
            }
            // A commit that this checkout does not have is no ancestor.
            if !git.is_ancestor(path, theirs, &local).await.unwrap_or(false) {
                fetch_and_merge(launcher, parent, repo).await?;
            }
        }
        let Err(error) = git.push_branch(path, remote, branch).await else {
            return Ok(());
        };
        // A squash can reach the remote between the look and the push.
        races += 1;
        let moved = git.remote_branch_tip(path, remote, branch).await;
        if races == PUSH_RACES || moved.map_err(failed)? == theirs {
            return Err(failed(error));
        }
    }
}

async fn fetch_and_merge(
    launcher: &Launcher,
    parent: &Task,
    repo: &Repository,
) -> Result<(), String> {
    let (git, path) = (&launcher.git, Path::new(&repo.path));
    let (remote, branch) = (remote_of(repo), parent.branch.as_str());
    let failed = |error: anyhow::Error| {
        format!("{remote}/{branch} cannot be merged into the branch of the parent task: {error:#}")
    };
    git.fetch_remote_base(path, remote, branch)
        .await
        .map_err(failed)?
        .ok_or_else(|| failed(anyhow::anyhow!("the checkout has no remote {remote}")))?;
    let worktree = launcher
        .parent_worktree(parent, repo)
        .await
        .map_err(failed)?;
    let blocked = git
        .take_remote_branch(&worktree, remote, branch)
        .await
        .map_err(failed)?;
    if blocked.is_empty() {
        return Ok(());
    }
    Err(format!(
        "these files block the merge of {remote}/{branch} into the worktree {}: {}",
        worktree.display(),
        blocked.join(", ")
    ))
}

/// Bring each squash of a far subtask into the worktree of its parent: at once
/// when a worker reports the subtask `finished`, and again after `far_retry`
/// and at the next start of this daemon where that did not go through (hosts,
/// "Retry of a blocked merge"). It needs no host: the squash is on the remote.
pub(super) async fn take_landings(ctx: Ctx, mut events: broadcast::Receiver<BusEvent>) {
    let mut retry: HashMap<String, Instant> = HashMap::new();
    all_held(&ctx, &mut retry).await;
    loop {
        let next = retry.values().min().copied();
        tokio::select! {
            event = events.recv() => match event {
                Ok(event) => {
                    let id = match event.event {
                        DomainEvent::TaskCreated(task) => task.id,
                        DomainEvent::TaskUpdated(update) => update.task.id,
                        _ => continue,
                    };
                    // One that waits for its retry is not hurried by the news
                    // that this loop made of it.
                    if !retry.contains_key(&id) {
                        land(&ctx, &id, &mut retry).await;
                    }
                }
                Err(RecvError::Lagged(_)) => all_held(&ctx, &mut retry).await,
                Err(RecvError::Closed) => return,
            },
            _ = sleep_until(next.unwrap_or_else(Instant::now)), if next.is_some() => {
                let now = Instant::now();
                let due: Vec<String> = retry
                    .iter()
                    .filter(|(_, at)| **at <= now)
                    .map(|(id, _)| id.clone())
                    .collect();
                for id in due {
                    retry.remove(&id);
                    land(&ctx, &id, &mut retry).await;
                }
            }
        }
    }
}

async fn all_held(ctx: &Ctx, retry: &mut HashMap<String, Instant>) {
    match ctx.store.held_far_landings().await {
        Ok(held) => {
            for id in held {
                if !retry.contains_key(&id) {
                    land(ctx, &id, retry).await;
                }
            }
        }
        Err(error) => warn!(%error, "cannot read the far subtasks whose squash is due"),
    }
}

/// Take the squash of far subtask `id`, where it is due.
async fn land(ctx: &Ctx, id: &str, retry: &mut HashMap<String, Instant>) {
    let parent = match due(ctx, id).await {
        Ok(Some(parent)) => parent,
        Ok(None) => return,
        Err(error) => {
            warn!(task = id, %error, "cannot read a far subtask");
            retry.insert(id.to_string(), Instant::now() + ctx.timeouts.far_retry);
            return;
        }
    };
    let taken = take(&ctx.launcher, &ctx.store, &parent).await;
    let recorded = match &taken {
        Ok(()) => {
            info!(task = id, parent = %parent.id, "the parent has the squash of a far subtask");
            ctx.store.take_far_landing(id).await
        }
        Err(reason) => {
            warn!(task = id, parent = %parent.id, %reason, "the squash of a far subtask is not in the worktree of its parent");
            ctx.store.block_far_landing(id, reason).await
        }
    };
    if let Err(error) = &recorded {
        warn!(task = id, %error, "cannot record the squash of a far subtask");
    }
    if taken.is_err() || recorded.is_err() {
        retry.insert(id.to_string(), Instant::now() + ctx.timeouts.far_retry);
    }
    // The end of the subtask can end the step of the parent, and a blocked
    // merge is news for the agent of that step.
    ctx.wake(id);
    ctx.wake(&parent.id);
}

/// The parent that has still to take the squash of far subtask `id`.
async fn due(ctx: &Ctx, id: &str) -> Result<Option<Task>, StoreError> {
    let Some(reference) = ctx.store.source_task_reference(id).await? else {
        return Ok(None);
    };
    if reference.landing_hold.is_none() || reference.cancel_requested != 0 {
        return Ok(None);
    }
    let Some(parent) = &reference.parent_id else {
        return Ok(None);
    };
    let parent = ctx.store.get_task(parent).await?;
    Ok((parent.status() != TaskStatus::Cancelled).then_some(parent))
}
