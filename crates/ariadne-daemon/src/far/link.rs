//! The link of a host that lists `link-stream-v1` (041, part A).
//!
//! The worker follows one filtered stream that resumes from its cursor, and
//! reads the open tasks of the host in one batched request where the stream
//! cannot resume. It writes each task from its frame and reads nothing for
//! one. A local event reaches it only for its own tasks and goals, and it
//! sends a request only where an action is due.

use std::collections::HashMap;

use ariadne_api::goals::GoalDto;
use ariadne_api::hosts::HostDto;
use ariadne_api::sessions::SessionDto;
use ariadne_api::stream::{DomainEvent, HeartbeatDto, LinkDto, TaskBranchDto, TaskUpdatedDto};
use ariadne_api::tasks::{READ_BATCH, ReadRemoteTasksRequest, ReadRemoteTasksResponse, TaskDto};
use ariadne_client::{ClientError, SseEvent, SseStream};
use ariadne_core::{GoalStatus, TaskStatus};
use ariadne_store::{SourceTaskReference, Task};
use axum::http::StatusCode;
use tokio::sync::{mpsc, watch};
use tokio::time::{Instant, sleep_until};
use tracing::{info, warn};

use super::{Follower, Kick, Link, Lost, Unsent, local_store};
use crate::bus::BusEvent;
use crate::hosts::LinkGuard;
use crate::link::parse;

/// What a request that was not answered is tried again for (rule 21).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum Target {
    Task(String),
    Goal(String),
    All,
}

impl From<Kick> for Target {
    fn from(kick: Kick) -> Self {
        match kick {
            Kick::All => Self::All,
            Kick::Task(id) => Self::Task(id),
            Kick::Goal(id) => Self::Goal(id),
        }
    }
}

/// Whether an action reached the host.
enum Acted {
    Done,
    /// The host did not answer: try again after `far_retry`.
    Again,
    /// The host left this `ready`.
    Left,
}

impl Follower<'_> {
    /// Follow the link stream of the host until it ends or the host leaves
    /// this `ready`.
    pub(super) async fn follow_link(
        &self,
        ready: &mut watch::Receiver<Link>,
        kicks: &mut mpsc::UnboundedReceiver<Kick>,
    ) -> Lost {
        let daemon_id = match self.ctx.store.daemon_id().await {
            Ok(id) => id,
            Err(error) => {
                warn!(host = self.host, %error, "cannot read the daemon ID of this daemon");
                return Lost::Stream;
            }
        };
        let mut path = format!("/v1/events/stream?source={daemon_id}&link=v1");
        if let Some(cursor) = self.cursor() {
            path.push_str(&format!("&after={cursor}"));
        }
        let mut stream = match self.fenced(self.client.stream(&path)).await {
            None => return Lost::Left,
            Some(Ok(stream)) => stream,
            Some(Err(error)) => {
                warn!(host = self.host, %error, "cannot open the link stream of the host");
                return Lost::Stream;
            }
        };
        // From here, the frames answer for the host (rules 13 and 14).
        let Some(guard) = self.ctx.hosts.open_link(self.host) else {
            return Lost::Closed;
        };
        if let Err(lost) = self.open(&mut stream, &guard).await {
            return lost;
        }
        // Rule 21: one pass over the host on each open.
        let mut retry: HashMap<Target, Instant> = HashMap::new();
        if let Some(lost) = self.run(Target::All, &mut retry).await {
            return lost;
        }
        loop {
            let next = retry.values().min().copied();
            tokio::select! {
                changed = ready.changed() => {
                    if changed.is_err() {
                        return Lost::Closed;
                    }
                    if ready.borrow_and_update().epoch != self.epoch {
                        return Lost::Left;
                    }
                }
                kick = kicks.recv() => {
                    let Some(kick) = kick else { return Lost::Closed };
                    let mut due = vec![Target::from(kick)];
                    while let Ok(kick) = kicks.try_recv() {
                        let target = Target::from(kick);
                        if !due.contains(&target) {
                            due.push(target);
                        }
                    }
                    for target in due {
                        if let Some(lost) = self.run(target, &mut retry).await {
                            return lost;
                        }
                    }
                }
                _ = sleep_until(next.unwrap_or_else(Instant::now)), if next.is_some() => {
                    let now = Instant::now();
                    let due: Vec<Target> = retry
                        .iter()
                        .filter(|(_, at)| **at <= now)
                        .map(|(target, _)| target.clone())
                        .collect();
                    for target in due {
                        retry.remove(&target);
                        if let Some(lost) = self.run(target, &mut retry).await {
                            return lost;
                        }
                    }
                }
                frame = stream.next() => match frame {
                    Some(Ok(frame)) => {
                        guard.beat();
                        if let Err(lost) = self.on_link_frame(frame, &guard).await {
                            return lost;
                        }
                    }
                    Some(Err(error)) => {
                        warn!(host = self.host, %error, "the link stream of the host broke");
                        return Lost::Stream;
                    }
                    None => return Lost::Stream,
                },
            }
        }
    }

    /// The frames up to `link`: the opening `heartbeat`, the replay, then
    /// `link` itself, which ends the replay or starts the batched read
    /// (rules 8, 10 and 11).
    async fn open(&self, stream: &mut SseStream, guard: &LinkGuard) -> Result<(), Lost> {
        loop {
            let frame = match stream.next().await {
                Some(Ok(frame)) => frame,
                Some(Err(error)) => {
                    warn!(host = self.host, %error, "the link stream of the host broke");
                    return Err(Lost::Stream);
                }
                None => return Err(Lost::Stream),
            };
            guard.beat();
            if frame.event != "link" {
                // A replayed frame moves no cursor: a drop before `link`
                // leaves the cursor where it was (rule 11).
                self.apply(&frame, guard).await?;
                continue;
            }
            let link: LinkDto = serde_json::from_str(&frame.data).map_err(|error| {
                warn!(host = self.host, %error, "the host sent a link frame this daemon cannot read");
                Lost::Stream
            })?;
            if !link.resumed {
                match self.read_open_tasks().await {
                    Ok(true) => {}
                    Ok(false) => return Err(Lost::Left),
                    Err(error) => {
                        warn!(host = self.host, %error, "cannot read the far tasks of the host");
                        return Err(Lost::Stream);
                    }
                }
            }
            if !self.current() {
                return Err(Lost::Left);
            }
            self.ctx.unreachable(self.host, false).await;
            self.advance(&link.cursor, true);
            return Ok(());
        }
    }

    /// Apply one frame after `link`, and move the cursor past it.
    async fn on_link_frame(&self, frame: SseEvent, guard: &LinkGuard) -> Result<(), Lost> {
        self.apply(&frame, guard).await?;
        if frame.event == "heartbeat" {
            if let Ok(beat) = serde_json::from_str::<HeartbeatDto>(&frame.data)
                && let Some(cursor) = beat.cursor
            {
                self.advance(&cursor, false);
            }
        } else if let Some(id) = frame.id.as_deref().filter(|id| !id.is_empty()) {
            self.advance(id, false);
        }
        Ok(())
    }

    /// Write what one frame says. No frame causes a read (rule 6).
    async fn apply(&self, frame: &SseEvent, guard: &LinkGuard) -> Result<(), Lost> {
        let applied = match frame.event.as_str() {
            "task_created" => match serde_json::from_str::<TaskDto>(&frame.data) {
                Ok(task) => self.write_task(&task).await,
                Err(error) => Err(error.into()),
            },
            "task_updated" => match serde_json::from_str::<TaskUpdatedDto>(&frame.data) {
                Ok(update) => self.write_task(&update.task).await,
                Err(error) => Err(error.into()),
            },
            "session_created" | "session_updated" => self.relay_session(frame).await,
            "task_branch_updated" => match serde_json::from_str::<TaskBranchDto>(&frame.data) {
                Ok(branch) => self.relay_branch(branch).await,
                Err(error) => Err(error.into()),
            },
            "host_updated" => {
                if let Ok(host) = serde_json::from_str::<HostDto>(&frame.data)
                    && host.name == ariadne_api::tasks::LOCAL_HOST
                {
                    guard.load(&host);
                }
                Ok(())
            }
            "source_post" => match serde_json::from_str(&frame.data) {
                Ok(post) => self.on_post(post).await,
                Err(error) => Err(error.into()),
            },
            // The stream lost frames and closes: open it again from the
            // cursor (012 rule 5, 041 rule 7).
            "resync" => return Err(Lost::Resync),
            _ => Ok(()),
        };
        applied.map_err(|error| {
            warn!(host = self.host, %error, "cannot apply a frame of the link stream");
            Lost::Stream
        })
    }

    /// Write a task of the host from its frame or from the batched read.
    async fn write_task(&self, far: &TaskDto) -> Result<(), ClientError> {
        if let Some(reference) = self
            .ctx
            .store
            .source_task_reference(&far.id)
            .await
            .map_err(local_store)?
        {
            if reference.host == self.host {
                self.mirror(&reference.id, far).await;
            }
            return Ok(());
        }
        match self.ctx.store.far_task_by_far_id(self.host, &far.id).await {
            Ok(Some(task)) => self.mirror(&task.id, far).await,
            Ok(None) => {}
            Err(error) => warn!(host = self.host, %error, "cannot find a far task"),
        }
        Ok(())
    }

    async fn relay_session(&self, frame: &SseEvent) -> Result<(), ClientError> {
        let mut session: SessionDto = serde_json::from_str(&frame.data)?;
        let Some(task_id) = session.task_id.clone() else {
            return Ok(());
        };
        let Some(reference) = self
            .ctx
            .store
            .source_task_reference(&task_id)
            .await
            .map_err(local_store)?
            .filter(|reference| reference.host == self.host)
        else {
            return Ok(());
        };
        if !self.current() {
            return Ok(());
        }
        session.id = format!("far~{task_id}~{}", session.id);
        session.switched_from = session
            .switched_from
            .map(|id| format!("far~{task_id}~{id}"));
        let event = if frame.event == "session_created" {
            DomainEvent::SessionCreated(session)
        } else {
            DomainEvent::SessionUpdated(session)
        };
        self.ctx.events.publish(BusEvent {
            goal_id: (!reference.goal_id.is_empty()).then_some(reference.goal_id),
            task_id: Some(reference.id),
            recorded: None,
            event,
        });
        Ok(())
    }

    async fn relay_branch(&self, branch: TaskBranchDto) -> Result<(), ClientError> {
        if let Some(reference) = self
            .ctx
            .store
            .source_task_reference(&branch.task_id)
            .await
            .map_err(local_store)?
            && reference.host == self.host
            && self.current()
        {
            self.ctx.events.publish(BusEvent {
                goal_id: (!reference.goal_id.is_empty()).then_some(reference.goal_id),
                task_id: Some(reference.id),
                recorded: None,
                event: DomainEvent::TaskBranchUpdated(branch),
            });
        }
        Ok(())
    }

    /// Read each far task and source reference of the host whose state is
    /// not final here, 500 ids for each request (rule 10). `false` where the
    /// host left this `ready`.
    async fn read_open_tasks(&self) -> Result<bool, ClientError> {
        let store = &self.ctx.store;
        let mut ids: Vec<String> = Vec::new();
        for task in store
            .list_sent_far_tasks(self.host)
            .await
            .map_err(local_store)?
        {
            let Some(far_id) = task.far_task_id.clone() else {
                continue;
            };
            let goal = store
                .get_goal(task.goal_id.as_deref().unwrap_or_default())
                .await;
            if goal.is_ok_and(|goal| ariadne_store::is_final(&task, &goal)) {
                continue;
            }
            ids.push(far_id);
        }
        for reference in store
            .source_task_references(self.host)
            .await
            .map_err(local_store)?
        {
            if reference.request.is_some() || cached(&reference).is_some_and(final_status) {
                continue;
            }
            ids.push(reference.id);
        }
        for batch in ids.chunks(READ_BATCH) {
            let request = ReadRemoteTasksRequest {
                ids: batch.to_vec(),
            };
            let Some(read) = self
                .fenced(
                    self.client
                        .post_json::<ReadRemoteTasksResponse, _>("/v1/remote-tasks/read", &request),
                )
                .await
            else {
                return Ok(false);
            };
            let read = read?;
            for missing in &read.missing {
                warn!(host = self.host, far_task = %missing, "the host has no such task any more");
            }
            for task in &read.tasks {
                self.write_task(task).await?;
            }
        }
        Ok(self.current())
    }

    /// The cursor of this host.
    fn cursor(&self) -> Option<String> {
        self.ctx.cursors.lock().unwrap().get(self.host).cloned()
    }

    /// Move the cursor of this host to `to`, where it is further (rule 11).
    /// The `link` frame may also move it to another boot.
    fn advance(&self, to: &str, link: bool) {
        let Some((boot, seq)) = parse(to) else {
            return;
        };
        let mut cursors = self.ctx.cursors.lock().unwrap();
        let further = match cursors.get(self.host).and_then(|at| parse(at)) {
            None => true,
            Some((at_boot, at_seq)) if at_boot == boot => seq > at_seq,
            Some(_) => link,
        };
        if further {
            cursors.insert(self.host.to_string(), to.to_string());
        }
    }

    /// Do what is due for `target`, and keep it for a try after `far_retry`
    /// where the host did not answer. `Some` where the follower must stop.
    async fn run(&self, target: Target, retry: &mut HashMap<Target, Instant>) -> Option<Lost> {
        let acted = match &target {
            Target::All => self.pass().await,
            Target::Task(id) => self.act_on_task(id).await,
            Target::Goal(id) => self.act_on_goal(id).await,
        };
        match acted {
            Acted::Done => None,
            Acted::Again => {
                retry.insert(target, Instant::now() + self.ctx.timeouts.far_retry);
                None
            }
            Acted::Left => Some(Lost::Left),
        }
    }

    /// One pass over every far task and source reference of the host (rule
    /// 21).
    async fn pass(&self) -> Acted {
        let store = &self.ctx.store;
        let (tasks, references, sent) = match (
            store.list_far_tasks(self.host).await,
            store.source_task_references(self.host).await,
            store.list_sent_far_tasks(self.host).await,
        ) {
            (Ok(tasks), Ok(references), Ok(sent)) => (tasks, references, sent),
            _ => return Acted::Again,
        };
        let mut acted = Acted::Done;
        for task in tasks {
            acted = worse(acted, self.act_on_far_task(&task).await);
        }
        for reference in references {
            acted = worse(acted, self.act_on_reference(&reference).await);
        }
        let mut goals: Vec<String> = sent.into_iter().filter_map(|task| task.goal_id).collect();
        goals.sort();
        goals.dedup();
        for goal in goals {
            acted = worse(acted, self.end_linked_goals(&goal).await);
        }
        acted
    }

    /// A local task changed: act on it where it is on this host, and on
    /// each task of this host that depends on it (rule 15).
    async fn act_on_task(&self, id: &str) -> Acted {
        let store = &self.ctx.store;
        let mut acted = Acted::Done;
        match store.source_task_reference(id).await {
            Ok(Some(reference)) if reference.host == self.host => {
                acted = worse(acted, self.act_on_reference(&reference).await);
            }
            Ok(Some(_)) => {}
            Ok(None) => match store.get_task(id).await {
                Ok(task) if task.host.as_deref() == Some(self.host) => {
                    acted = worse(acted, self.act_on_far_task(&task).await);
                }
                Ok(_) | Err(ariadne_store::StoreError::NotFound { .. }) => {}
                Err(_) => return Acted::Again,
            },
            Err(_) => return Acted::Again,
        }
        let Ok(dependents) = store.far_dependents(id).await else {
            return Acted::Again;
        };
        for (dependent, host) in dependents {
            if host != self.host {
                continue;
            }
            let next = match store.source_task_reference(&dependent).await {
                Ok(Some(reference)) => self.act_on_reference(&reference).await,
                Ok(None) => match store.get_task(&dependent).await {
                    Ok(task) => self.act_on_far_task(&task).await,
                    Err(_) => Acted::Again,
                },
                Err(_) => Acted::Again,
            };
            acted = worse(acted, next);
        }
        acted
    }

    /// A local goal changed: act on its far tasks and source references on
    /// this host, and end its linked goal there where it ended here.
    async fn act_on_goal(&self, id: &str) -> Acted {
        let store = &self.ctx.store;
        let tasks: Vec<Task> = match store.list_far_tasks(self.host).await {
            Ok(open) => open
                .into_iter()
                .filter(|task| task.goal_id.as_deref() == Some(id))
                .collect(),
            Err(_) => return Acted::Again,
        };
        let mut acted = Acted::Done;
        for task in tasks {
            acted = worse(acted, self.act_on_far_task(&task).await);
        }
        let references = match store.source_task_references(self.host).await {
            Ok(references) => references,
            Err(_) => return Acted::Again,
        };
        for reference in references.iter().filter(|r| r.goal_id == id) {
            acted = worse(acted, self.act_on_reference(reference).await);
        }
        worse(acted, self.end_linked_goals(id).await)
    }

    /// Send a legacy far task that is free to start (037 rule 97).
    async fn act_on_far_task(&self, task: &Task) -> Acted {
        match self.free(task).await {
            Ok(true) => {}
            Ok(false) => return Acted::Done,
            Err(error) => {
                warn!(task = %task.id, %error, "cannot read the dependencies of a far task");
                return Acted::Again;
            }
        }
        match self.dispatch(task).await {
            Ok(()) => {
                info!(host = self.host, task = %task.id, "sent a far task to its host");
                Acted::Done
            }
            Err(Unsent::Refused(reason)) => {
                self.refused(task, &reason).await;
                Acted::Done
            }
            Err(Unsent::Left) => Acted::Left,
            Err(Unsent::Unanswered(error)) => {
                warn!(host = self.host, task = %task.id, %error, "the host did not take a far task");
                Acted::Again
            }
        }
    }

    /// End each linked goal of local goal `goal_id` on the host, where the
    /// local goal ended (rules 18 and 20).
    async fn end_linked_goals(&self, goal_id: &str) -> Acted {
        let store = &self.ctx.store;
        let action = match store.get_goal(goal_id).await {
            Ok(goal) => match goal.status() {
                GoalStatus::Completed => "complete",
                GoalStatus::Cancelled => "cancel",
                _ => return Acted::Done,
            },
            Err(ariadne_store::StoreError::NotFound { .. }) => return Acted::Done,
            Err(_) => return Acted::Again,
        };
        let Ok(sent) = store.list_sent_far_tasks(self.host).await else {
            return Acted::Again;
        };
        let mut linked: Vec<String> = sent
            .into_iter()
            .filter(|task| task.goal_id.as_deref() == Some(goal_id))
            .filter_map(|task| task.far_goal_id)
            .filter(|id| !id.is_empty())
            .collect();
        linked.sort();
        linked.dedup();
        let mut acted = Acted::Done;
        for far in linked {
            let key = (self.host.to_string(), far.clone());
            if self.ctx.ended.lock().unwrap().contains(&key) {
                continue;
            }
            let path = format!("/v1/goals/{far}");
            let ended = match self
                .fenced(
                    self.client.post_json::<GoalDto, _>(
                        &format!("{path}/{action}"),
                        &serde_json::json!({}),
                    ),
                )
                .await
            {
                None => return Acted::Left,
                Some(Ok(_)) => true,
                // Rule 20: the goal alone, by its id. An answer that was lost
                // ended it all the same.
                Some(Err(ClientError::Api { status, .. })) if status == StatusCode::CONFLICT => {
                    match self.fenced(self.client.get_json::<GoalDto>(&path)).await {
                        None => return Acted::Left,
                        Some(Ok(goal)) => {
                            matches!(goal.status, GoalStatus::Completed | GoalStatus::Cancelled)
                        }
                        Some(Err(_)) => {
                            acted = Acted::Again;
                            continue;
                        }
                    }
                }
                Some(Err(ClientError::Api { status, .. })) if status == StatusCode::NOT_FOUND => {
                    true
                }
                Some(Err(_)) => {
                    acted = Acted::Again;
                    continue;
                }
            };
            if ended {
                self.ctx.ended.lock().unwrap().insert(key);
            }
        }
        acted
    }

    /// Do what is due for one source reference, decided from the store and
    /// its cached worker task alone (rules 17 and 20).
    async fn act_on_reference(&self, reference: &SourceTaskReference) -> Acted {
        match self.reference_action(reference).await {
            Ok(()) => Acted::Done,
            Err(Unsent::Left) => Acted::Left,
            Err(Unsent::Refused(reason)) => {
                warn!(host = self.host, task = %reference.id, %reason, "the host refused an action");
                Acted::Done
            }
            Err(Unsent::Unanswered(error)) => {
                warn!(host = self.host, task = %reference.id, %error, "the host did not answer an action");
                Acted::Again
            }
        }
    }

    async fn reference_action(&self, reference: &SourceTaskReference) -> Result<(), Unsent> {
        let store = &self.ctx.store;
        let Some(reference) = store.source_task_reference(&reference.id).await? else {
            return Ok(());
        };
        let worker_id = self.worker_id.as_deref().unwrap_or_default();
        if reference.worker_id != worker_id {
            store.source_tasks_unreachable(self.host, true).await?;
            return Err(Unsent::Refused(
                "worker identity changed; restore the original worker or upgrade Ariadne".into(),
            ));
        }
        // A reservation whose create was not answered: the send is due.
        if let Some(request) = &reference.request {
            let request: serde_json::Value =
                serde_json::from_str(request).map_err(|e| Unsent::Refused(e.to_string()))?;
            let far: TaskDto = self
                .fenced(
                    self.client
                        .put_json(&format!("/v1/remote-tasks/{}", reference.id), &request),
                )
                .await
                .ok_or(Unsent::Left)??;
            self.cache_reference(&reference, &far).await?;
            return Ok(());
        }
        let Some(far) = cached(&reference) else {
            return Ok(());
        };
        let goal = store.get_goal(&reference.goal_id).await;
        let cancel = (!reference.goal_id.is_empty() && goal.is_err())
            || reference.cancel_requested != 0
            || goal
                .as_ref()
                .is_ok_and(|g| g.status() == GoalStatus::Cancelled);
        let path = |action: &str| format!("/v1/remote-tasks/{}/{action}", reference.id);
        let answer: Option<TaskDto> = if cancel && !far.status.is_terminal() {
            match self
                .fenced(
                    self.client
                        .post_empty::<TaskDto>(&format!("/v1/tasks/{}/cancel", reference.id)),
                )
                .await
                .ok_or(Unsent::Left)?
            {
                Ok(task) => Some(task),
                // Completion can win this race: read that one task (rule 20).
                Err(ClientError::Api { status, .. }) if status == StatusCode::CONFLICT => Some(
                    self.fenced(self.client.get_json(&format!("/v1/tasks/{}", reference.id)))
                        .await
                        .ok_or(Unsent::Left)??,
                ),
                Err(error) => return Err(error.into()),
            }
        } else if !cancel
            && far.status == TaskStatus::Pending
            && let (Some(reason), Some(operation), Some(revision)) = (
                &reference.dependency_failure,
                &reference.failure_operation_id,
                reference.failure_revision,
            )
        {
            let request = ariadne_api::tasks::FailRemoteDependencyRequest {
                revision,
                operation_id: operation.clone(),
                reason: reason.clone(),
            };
            match self
                .fenced(self.client.post_json(&path("dependency-failure"), &request))
                .await
                .ok_or(Unsent::Left)?
            {
                Ok(task) => Some(task),
                Err(ClientError::Api { status, .. }) if status == StatusCode::CONFLICT => {
                    store
                        .clear_source_dependency_request(&reference.id, operation)
                        .await?;
                    None
                }
                Err(error) => return Err(error.into()),
            }
        } else if !cancel
            && reference.retry_requested != 0
            && far.status == TaskStatus::Failed
            && store.task_dependencies_merged(&reference.id).await?
        {
            let authorized = far.execution_context.as_ref().is_some_and(|c| c.authorized);
            Some(
                if !authorized && let Some(operation) = &reference.failure_operation_id {
                    let request = ariadne_api::tasks::RetryRemoteDependencyRequest {
                        revision: far.execution_context.as_ref().map_or(0, |c| c.revision),
                        operation_id: operation.clone(),
                    };
                    self.fenced(self.client.post_json(&path("retry-dependency"), &request))
                        .await
                        .ok_or(Unsent::Left)??
                } else {
                    self.fenced(
                        self.client
                            .post_empty(&format!("/v1/tasks/{}/retry", reference.id)),
                    )
                    .await
                    .ok_or(Unsent::Left)??
                },
            )
        } else if !cancel
            && (reference.goal_id.is_empty()
                || goal
                    .as_ref()
                    .is_ok_and(|g| g.status() == GoalStatus::Active))
            && reference.dependency_failure.is_none()
            && !far.execution_context.as_ref().is_some_and(|c| c.authorized)
            && far.status == TaskStatus::Pending
            && store.task_dependencies_merged(&reference.id).await?
        {
            let revision = far
                .execution_context
                .as_ref()
                .ok_or_else(|| {
                    Unsent::Refused("worker omitted execution context; upgrade Ariadne".into())
                })?
                .revision;
            if !store.source_authorization(&reference.id, revision).await? {
                return Ok(());
            }
            Some(
                self.fenced(self.client.post_json(
                    &path("authorize"),
                    &ariadne_api::tasks::AuthorizeRemoteTaskRequest { revision },
                ))
                .await
                .ok_or(Unsent::Left)??,
            )
        } else {
            None
        };
        let far = match answer {
            Some(answer) => {
                self.cache_reference(&reference, &answer).await?;
                answer
            }
            None => far,
        };
        if !reference.goal_id.is_empty() && goal.is_err() && far.status.is_terminal() {
            store.remove_source_task_reference(&reference.id).await?;
        }
        Ok(())
    }
}

/// The worker task a source reference last cached.
fn cached(reference: &SourceTaskReference) -> Option<TaskDto> {
    serde_json::from_str(&reference.cache).ok()
}

/// Whether a cached worker task can change no more.
fn final_status(task: TaskDto) -> bool {
    matches!(task.status, TaskStatus::Finished | TaskStatus::Cancelled)
}

/// The worse of two outcomes: a host that left wins over a retry.
fn worse(a: Acted, b: Acted) -> Acted {
    match (a, b) {
        (Acted::Left, _) | (_, Acted::Left) => Acted::Left,
        (Acted::Again, _) | (_, Acted::Again) => Acted::Again,
        _ => Acted::Done,
    }
}
