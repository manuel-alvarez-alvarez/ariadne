//! The host of each task that names none (hosts): chosen when the task can
//! start, never before.
//!
//! The scheduler asks for a host once such a task is `ready`. One worker
//! answers, one task at a time, so each choice counts the tasks placed before
//! it. A task that no host can take now waits with the reason, and the worker
//! looks again when a host is free, and on each pass of the scheduler.

use std::collections::BTreeSet;
use std::sync::Mutex;

use ariadne_api::hosts::HostStatus;
use ariadne_api::stream::DomainEvent;
use ariadne_api::tasks::LOCAL_HOST;
use ariadne_core::TaskStatus;
use ariadne_store::{MoveSnapshot, StoreError, Task};
use tokio::sync::{Notify, broadcast::error::RecvError};
use tokio::task::JoinHandle;
use tracing::{info, warn};

use super::AppState;
use super::placement::{Needs, Refusal, fans_out, named_base, place_task, reasons};
use crate::scheduler::stacked_upstreams;

/// The tasks that can start and have no host yet, by id. The ids sort by
/// their creation, so the oldest task gets its host first.
#[derive(Debug, Default)]
pub struct Placements {
    waiting: Mutex<BTreeSet<String>>,
    wake: Notify,
}

impl Placements {
    /// Ask for the host of task `id`.
    pub(crate) fn ask(&self, id: &str) {
        self.keep(id.to_string());
        self.wake.notify_one();
    }

    /// Keep task `id` for the next look at the hosts.
    fn keep(&self, id: String) {
        self.waiting.lock().unwrap().insert(id);
    }

    fn take(&self) -> BTreeSet<String> {
        std::mem::take(&mut *self.waiting.lock().unwrap())
    }
}

/// The worker that places the tasks of this daemon. It stops with its handle.
#[must_use = "the worker stops when its handle is dropped"]
pub struct Placer(JoinHandle<()>);

impl Drop for Placer {
    fn drop(&mut self) {
        self.0.abort();
    }
}

impl Placer {
    /// Stop the worker: the daemon is stopping. A send to a far host that
    /// this ends is given up at the next start.
    pub async fn shutdown(mut self) {
        self.0.abort();
        let _ = (&mut self.0).await;
    }
}

/// Start the worker of `state`, until [`Placer::shutdown`].
pub fn start(state: &AppState) -> Placer {
    let state = state.clone();
    let mut events = state.events.subscribe();
    Placer(tokio::spawn(async move {
        loop {
            tokio::select! {
                _ = state.launcher.placements.wake.notified() => {}
                event = events.recv() => match event {
                    Ok(event) => match event.event {
                        DomainEvent::HostUpdated(host)
                            if host.status == HostStatus::Ready && !host.held => {}
                        _ => continue,
                    },
                    Err(RecvError::Lagged(_)) => {}
                    Err(RecvError::Closed) => return,
                },
            }
            for id in state.launcher.placements.take() {
                match place(&state, &id).await {
                    Ok(Placed::Done) => {}
                    Ok(Placed::Waits) => state.launcher.placements.keep(id),
                    Err(error) => {
                        warn!(task = %id, %error, "cannot choose the host of a task");
                        state.launcher.placements.keep(id);
                    }
                }
            }
        }
    }))
}

enum Placed {
    /// The task has its host, or needs none now.
    Done,
    /// No host can take the task now.
    Waits,
}

/// Give task `id` the best host that is free, or keep why it waits.
async fn place(state: &AppState, id: &str) -> Result<Placed, StoreError> {
    // An update of this daemon admits no new work.
    if !state.launcher.cfg.portable.allows_task(id) {
        return Ok(Placed::Waits);
    }
    let _placing = state.placement.clone().lock_owned().await;
    let task = match state.store.get_task(id).await {
        Err(StoreError::NotFound { .. }) => return Ok(Placed::Done),
        task => task?,
    };
    // The scheduler asks again for a task that is ready later.
    if task.status() != TaskStatus::Ready || !state.store.task_unplaced(id).await? {
        return Ok(Placed::Done);
    }
    if state.store.task_is_draft(id).await? {
        return Ok(Placed::Done);
    }
    let repo = state.store.get_repository(&task.repo_id).await?;
    let models: Vec<String> = state
        .store
        .list_task_agents(id)
        .await?
        .into_iter()
        .map(|agent| agent.model)
        .collect();
    // A task that starts on the branches of its upstreams starts where those
    // branches are (goal-and-task-lifecycle, "Start on the upstream branches").
    let (upstreams, mut exclude) = if state.store.task_dependencies_merged(id).await? {
        (Vec::new(), Vec::new())
    } else if let Some(upstreams) = stacked_upstreams(&state.store, &task).await? {
        let hosts = state.hosts.list().into_iter().map(|host| host.name);
        (upstreams, hosts.filter(|host| host != LOCAL_HOST).collect())
    } else {
        // An upstream ended or went back since the task was ready: the task
        // cannot start now, and the scheduler takes it from here.
        state.notify_scheduler(id);
        return Ok(Placed::Done);
    };
    let base = named_base(&state.store, &task).await?;
    let needs = Needs {
        repo: &repo,
        models: &models,
        title_source: task.title_source.as_deref(),
        named_base: base.as_deref(),
        local_only: fans_out(&state.store, &task).await?,
        issue: task.issue_url.is_some(),
    };
    let parent = state.store.parent_of(&task).await?;
    let mut refused = Vec::new();
    loop {
        let host = match place_task(state, needs, &exclude).await? {
            Ok(host) => host,
            Err(refusals) => {
                refused.extend(refusals);
                let reason = format!(
                    "Waiting: no host is free for this task. {}",
                    reasons(refused)
                );
                state.store.set_task_wait(id, Some(&reason)).await?;
                return Ok(Placed::Waits);
            }
        };
        // A far subtask starts at the branch of its parent on the remote. With
        // no push of it, no far host can take the subtask (hosts, "Failed push
        // for a subtask with no named host").
        if host != LOCAL_HOST
            && let Some(parent) = &parent
            && let Err(reason) =
                crate::far::parent::push(&state.launcher, &state.store, parent).await
        {
            warn!(task = %id, %host, %reason, "no far host can take the subtask");
            let hosts = state.hosts.list().into_iter().map(|host| host.name);
            for host in hosts.filter(|host| host != LOCAL_HOST && !exclude.contains(host)) {
                refused.push(Refusal {
                    host,
                    reason: reason.clone(),
                });
            }
            exclude.extend(refused.iter().map(|refusal| refusal.host.clone()));
            continue;
        }
        let error = match give(state, &task, &upstreams, &host).await {
            Ok(()) => {
                info!(task = %id, %host, "the task has its host");
                state.store.set_task_wait(id, None).await?;
                state.notify_scheduler(id);
                return Ok(Placed::Done);
            }
            Err(error) => error,
        };
        // An edit or a cancel came first: look at the task afresh.
        match state.store.get_task(id).await {
            Err(StoreError::NotFound { .. }) => return Ok(Placed::Done),
            Err(error) => return Err(error),
            Ok(now) if now.status != task.status || now.updated_at != task.updated_at => {
                state.launcher.placements.ask(id);
                return Ok(Placed::Done);
            }
            // So did the move of an upstream.
            Ok(now)
                if !upstreams.is_empty()
                    && stacked_upstreams(&state.store, &now).await?.is_none() =>
            {
                state.launcher.placements.ask(id);
                return Ok(Placed::Done);
            }
            Ok(_) => {}
        }
        warn!(task = %id, %host, %error, "the host did not take the task");
        exclude.push(host.clone());
        refused.push(Refusal {
            host,
            reason: error,
        });
    }
}

/// Record `host` as the host of `task`, which starts on the branches of
/// `upstreams`, or why it did not take the task. A task with upstreams goes to
/// no other host than this one.
async fn give(state: &AppState, task: &Task, upstreams: &[Task], host: &str) -> Result<(), String> {
    if host == LOCAL_HOST {
        let snapshot = MoveSnapshot::of(task);
        let store = &state.store;
        return match store.place_task_here(&task.id, &snapshot, upstreams).await {
            Ok(_) => Ok(()),
            Err(error) => Err(error.to_string()),
        };
    }
    // The send runs to its end in a task of its own, as a move does: a stop
    // of the worker cannot cut it between its writes.
    let (state, task, host) = (state.clone(), task.clone(), host.to_string());
    let sent = async move { super::moves::send_unplaced(&state, &task, &host).await };
    match tokio::spawn(sent).await {
        Ok(Ok(())) => Ok(()),
        Ok(Err(error)) => Err(error.body.error.message),
        Err(error) => Err(error.to_string()),
    }
}
