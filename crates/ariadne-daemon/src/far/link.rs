//! The link of a host that lists `link-stream-v1` (041, part A).
//!
//! The worker follows one filtered stream that resumes from its cursor, and
//! reads the open tasks of the host in one batched request where the stream
//! cannot resume. It writes each task from its frame and reads nothing for
//! one. A local event reaches it only for its own tasks and goals, and it
//! sends a request only where an action is due.
//!
//! Two loops share the follower: the reader takes every frame of the stream
//! as it comes, so the stream answers for the host also while a request is
//! under way (rule 14), and the actor sends the actions. The actor starts
//! once the reader has caught up with the host (rules 11 and 21).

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
use tokio::sync::{mpsc, oneshot, watch};
use tokio::time::{Instant, sleep_until};
use tracing::{info, warn};

use super::{Follower, Kept, Kick, Link, Lost, Unsent, local_store};
use crate::bus::BusEvent;
use crate::hosts::LinkGuard;
use crate::link::parse;

/// What a worker acts on, and what a request that was not answered is tried
/// again for: its own task or goal alone (rule 21).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum Target {
    /// A local event of a task: the task and its dependents (rule 15).
    Task(String),
    /// The task alone: a request of its own to try again.
    Only(String),
    Goal(String),
    /// Every far task and source reference of the host. Tried again only
    /// where the local store could not list them.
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

/// The host left this `ready` during an action.
struct Left;

/// Which sends under way a recovery looks at.
#[derive(Clone, Copy)]
enum Sends<'a> {
    All,
    Goal(&'a str),
    Task(&'a str),
}

/// The targets whose request the host did not answer.
type Again = Vec<Target>;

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
        let (caught_up, opened) = oneshot::channel();
        let epoch = self.epoch;
        tokio::select! {
            lost = self.read(&mut stream, &guard, caught_up) => lost,
            lost = self.act(kicks, opened) => lost,
            lost = async {
                loop {
                    if ready.changed().await.is_err() {
                        return Lost::Closed;
                    }
                    if ready.borrow_and_update().epoch != epoch {
                        return Lost::Left;
                    }
                }
            } => lost,
        }
    }

    /// Take each frame of the stream: catch up, then apply each frame as it
    /// comes and move the cursor past it.
    async fn read(
        &self,
        stream: &mut SseStream,
        guard: &LinkGuard,
        caught_up: oneshot::Sender<()>,
    ) -> Lost {
        if let Err(lost) = self.catch_up(stream, guard).await {
            return lost;
        }
        let _ = caught_up.send(());
        loop {
            let frame = match next_frame(self.host, stream).await {
                Ok(frame) => frame,
                Err(lost) => return lost,
            };
            guard.beat();
            if let Err(lost) = self.apply(&frame, guard, true).await {
                return lost;
            }
            self.pass_frame(&frame);
        }
    }

    /// The frames up to `link`, the batched read where the stream did not
    /// resume, and the frames that came during the read (rules 8, 10 and
    /// 11). Each is written as the host sent it, but no task is fresh, and
    /// the cursor does not move, until all of them are written: a drop on
    /// the way leaves both as they were.
    async fn catch_up(&self, stream: &mut SseStream, guard: &LinkGuard) -> Result<(), Lost> {
        let link = loop {
            let frame = next_frame(self.host, stream).await?;
            guard.beat();
            if frame.event == "link" {
                break serde_json::from_str::<LinkDto>(&frame.data).map_err(|error| {
                    warn!(host = self.host, %error, "the host sent a link frame this daemon cannot read");
                    Lost::Stream
                })?;
            }
            self.apply(&frame, guard, false).await?;
        };
        let mut kept: Vec<SseEvent> = Vec::new();
        if !link.resumed {
            let read = self.read_open_tasks();
            tokio::pin!(read);
            // The stream is read on during the read: its frames count as
            // answers, and wait for the read to be written first.
            loop {
                tokio::select! {
                    done = &mut read => {
                        match done {
                            Ok(true) => break,
                            Ok(false) => return Err(Lost::Left),
                            Err(error) => {
                                warn!(host = self.host, %error, "cannot read the far tasks of the host");
                                return Err(Lost::Stream);
                            }
                        }
                    }
                    frame = next_frame(self.host, stream) => {
                        guard.beat();
                        kept.push(frame?);
                    }
                }
            }
        }
        for frame in &kept {
            self.apply(frame, guard, false).await?;
        }
        if !self.current() {
            return Err(Lost::Left);
        }
        self.advance(&link.cursor, true);
        for frame in &kept {
            self.pass_frame(frame);
        }
        // Fresh, but for the tasks of the sends whose frames are kept and
        // not written yet: they stay stale until the send writes them.
        let waiting = self.waiting_on_kept();
        let store = &self.ctx.store;
        let marked = async {
            store
                .set_host_unreachable_except(self.host, false, &waiting)
                .await?;
            for task in &waiting {
                store.set_far_task_unreachable(task, true).await?;
            }
            Ok::<(), ariadne_store::StoreError>(())
        };
        if let Err(error) = marked.await {
            warn!(host = self.host, %error, "cannot record whether the far tasks are reachable");
            return Err(Lost::Stream);
        }
        Ok(())
    }

    /// The local tasks whose send may have made a host task with a kept
    /// frame: the owner of each, or every send under way where a frame has
    /// no one owner.
    fn waiting_on_kept(&self) -> Vec<String> {
        let unmatched = self.ctx.unmatched.lock().unwrap();
        let mut owners: Vec<Option<String>> = unmatched
            .iter()
            .filter(|((host, _), _)| host == self.host)
            .map(|(_, kept)| kept.owner.clone())
            .collect();
        drop(unmatched);
        let mut waiting: Vec<String> = Vec::new();
        if owners.iter().any(Option::is_none) {
            waiting.extend(
                self.ctx
                    .sending
                    .lock()
                    .unwrap()
                    .keys()
                    .filter(|(host, _)| host == self.host)
                    .map(|(_, task)| task.clone()),
            );
        }
        waiting.extend(owners.drain(..).flatten());
        waiting.sort();
        waiting.dedup();
        waiting
    }

    /// Move the cursor past a frame that is written (rule 11).
    fn pass_frame(&self, frame: &SseEvent) {
        if frame.event == "heartbeat" {
            if let Ok(beat) = serde_json::from_str::<HeartbeatDto>(&frame.data)
                && let Some(cursor) = beat.cursor
            {
                self.advance(&cursor, false);
            }
        } else if let Some(id) = frame.id.as_deref().filter(|id| !id.is_empty()) {
            self.advance(id, false);
        }
    }

    /// Write what one frame says. No frame causes a read (rule 6). A write
    /// that fails ends the stream, so the cursor stays before the frame.
    async fn apply(&self, frame: &SseEvent, guard: &LinkGuard, fresh: bool) -> Result<(), Lost> {
        let applied = match frame.event.as_str() {
            "task_created" => match serde_json::from_str::<TaskDto>(&frame.data) {
                Ok(task) => self.write_task(&task, fresh, frame.id.as_deref()).await,
                Err(error) => Err(error.into()),
            },
            "task_updated" => match serde_json::from_str::<TaskUpdatedDto>(&frame.data) {
                Ok(update) => {
                    self.write_task(&update.task, fresh, frame.id.as_deref())
                        .await
                }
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

    /// Write a task of the host from its frame, at ring `position`, or
    /// from the batched read.
    async fn write_task(
        &self,
        far: &TaskDto,
        fresh: bool,
        position: Option<&str>,
    ) -> Result<(), ClientError> {
        let store = &self.ctx.store;
        let local = match store
            .source_task_reference(&far.id)
            .await
            .map_err(local_store)?
        {
            Some(reference) if reference.host == self.host => Some(reference.id),
            Some(_) => return Ok(()),
            None => store
                .far_task_by_far_id(self.host, &far.id)
                .await
                .map_err(local_store)?
                .map(|task| task.id),
        };
        let key = (self.host.to_string(), far.id.clone());
        if let Some(id) = local {
            return self.write_with_kept(&id, far, fresh, &key).await;
        }
        // A task that a send under way may have made: keep its newest frame
        // for the send that records it, and hold the cursor before the frame
        // until it is written (rules 7 and 11).
        // The sends under way that may have made it: their linked goal is
        // the task's, or not known yet.
        let owners: Vec<String> = self
            .ctx
            .sending
            .lock()
            .unwrap()
            .iter()
            .filter(|((host, _), _)| host == self.host)
            .filter(|(_, linked)| {
                linked
                    .as_deref()
                    .is_none_or(|linked| far.goal_id.as_deref() == Some(linked))
            })
            .map(|((_, task), _)| task.clone())
            .collect();
        if !owners.is_empty() {
            let mut unmatched = self.ctx.unmatched.lock().unwrap();
            match unmatched.get_mut(&key) {
                Some(kept) => kept.update(far, position),
                None => {
                    let owner = (owners.len() == 1).then(|| owners[0].clone());
                    unmatched.insert(
                        key.clone(),
                        Kept {
                            task: far.clone(),
                            position: position.map(str::to_string),
                            owner,
                        },
                    );
                }
            }
        }
        // The send may have recorded the task meanwhile, also one that ended
        // before the look for a send under way.
        if let Some(task) = store
            .far_task_by_far_id(self.host, &far.id)
            .await
            .map_err(local_store)?
        {
            self.write_with_kept(&task.id, far, fresh, &key).await?;
        }
        Ok(())
    }

    /// Write `far` to far task `id`, and a frame kept of it, which then
    /// leaves the map and holds the cursor no more.
    async fn write_with_kept(
        &self,
        id: &str,
        far: &TaskDto,
        fresh: bool,
        key: &super::HostTask,
    ) -> Result<(), ClientError> {
        self.write(id, far, fresh).await.map_err(local_store)?;
        let kept = self.ctx.unmatched.lock().unwrap().get(key).cloned();
        if let Some(kept) = kept {
            self.write(id, &kept.task, fresh)
                .await
                .map_err(local_store)?;
            self.ctx.unmatched.lock().unwrap().remove(key);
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
    /// not final here, 500 ids for each request (rule 10), and write each
    /// one, not fresh yet. `false` where the host left this `ready`.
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
                self.write_task(task, false, None).await?;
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
        let Some((boot, mut seq)) = parse(to) else {
            return;
        };
        // Not past a frame that is kept, not written yet: a reconnect sends
        // it again.
        {
            let unmatched = self.ctx.unmatched.lock().unwrap();
            let positions = unmatched
                .iter()
                .filter(|((host, _), _)| host == self.host)
                .filter_map(|(_, kept)| kept.position.as_deref());
            seq = super::capped(boot, seq, positions);
        }
        let to = crate::link::position(boot, seq);
        let to = to.as_str();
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

    /// Send the actions that are due: one pass once the reader caught up,
    /// then the targets of each local event, and each target again after
    /// `far_retry` where the host did not answer.
    async fn act(
        &self,
        kicks: &mut mpsc::UnboundedReceiver<Kick>,
        opened: oneshot::Receiver<()>,
    ) -> Lost {
        if opened.await.is_err() {
            // The reader ended: it says why.
            return std::future::pending().await;
        }
        let mut retry: HashMap<Target, Instant> = HashMap::new();
        if self.run(Target::All, &mut retry).await.is_err() {
            return Lost::Left;
        }
        loop {
            let next = retry.values().min().copied();
            tokio::select! {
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
                        if self.run(target, &mut retry).await.is_err() {
                            return Lost::Left;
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
                        if self.run(target, &mut retry).await.is_err() {
                            return Lost::Left;
                        }
                    }
                }
            }
        }
    }

    /// Do what is due for `target`, and keep each task or goal whose request
    /// the host did not answer for a try after `far_retry`.
    async fn run(&self, target: Target, retry: &mut HashMap<Target, Instant>) -> Result<(), Left> {
        let mut again = Again::new();
        match &target {
            Target::All => self.pass(&mut again).await?,
            Target::Task(id) => self.act_on_task(id, &mut again).await?,
            Target::Only(id) => self.act_on_one(id, &mut again).await?,
            Target::Goal(id) => self.act_on_goal(id, &mut again).await?,
        }
        let at = Instant::now() + self.ctx.timeouts.far_retry;
        for target in again {
            retry.insert(target, at);
        }
        Ok(())
    }

    /// One pass over every far task and source reference of the host (rule
    /// 21).
    async fn pass(&self, again: &mut Again) -> Result<(), Left> {
        let store = &self.ctx.store;
        let (tasks, references, sent) = match (
            store.list_far_tasks(self.host).await,
            store.source_task_references(self.host).await,
            store.list_sent_far_tasks(self.host).await,
        ) {
            (Ok(tasks), Ok(references), Ok(sent)) => (tasks, references, sent),
            _ => {
                again.push(Target::All);
                return Ok(());
            }
        };
        for task in tasks {
            self.act_on_far_task(&task, again).await?;
        }
        for reference in references {
            self.act_on_reference(&reference, again).await?;
        }
        self.recover_sends(Sends::All, again).await?;
        let mut goals: Vec<String> = sent.into_iter().filter_map(|task| task.goal_id).collect();
        goals.sort();
        goals.dedup();
        for goal in goals {
            self.end_linked_goals(&goal, again).await?;
        }
        Ok(())
    }

    /// A local task changed: act on it where it is on this host, and on
    /// each task of this host that depends on it (rule 15).
    async fn act_on_task(&self, id: &str, again: &mut Again) -> Result<(), Left> {
        self.act_on_one(id, again).await?;
        let Ok(dependents) = self.ctx.store.far_dependents(id).await else {
            again.push(Target::Task(id.to_string()));
            return Ok(());
        };
        for (dependent, host) in dependents {
            if host == self.host {
                self.act_on_one(&dependent, again).await?;
            }
        }
        Ok(())
    }

    /// Act on task `id` alone, where it is on this host: a source reference,
    /// or a legacy far task with the send of it that may be under way.
    async fn act_on_one(&self, id: &str, again: &mut Again) -> Result<(), Left> {
        let store = &self.ctx.store;
        let retry = |again: &mut Again| again.push(Target::Only(id.to_string()));
        match store.source_task_reference(id).await {
            Ok(Some(reference)) if reference.host == self.host => {
                self.act_on_reference(&reference, again).await?;
            }
            Ok(Some(_)) => {}
            Ok(None) => match store.get_task(id).await {
                Ok(task) if task.host.as_deref() == Some(self.host) => {
                    self.act_on_far_task(&task, again).await?;
                    self.recover_sends(Sends::Task(id), again).await?;
                }
                Ok(_) | Err(ariadne_store::StoreError::NotFound { .. }) => {}
                Err(_) => retry(again),
            },
            Err(_) => retry(again),
        }
        Ok(())
    }

    /// A local goal changed: act on its far tasks and source references on
    /// this host, and end its linked goal there where it ended here.
    async fn act_on_goal(&self, id: &str, again: &mut Again) -> Result<(), Left> {
        let store = &self.ctx.store;
        let (tasks, references) = match (
            store.list_far_tasks(self.host).await,
            store.source_task_references(self.host).await,
        ) {
            (Ok(tasks), Ok(references)) => (tasks, references),
            _ => {
                again.push(Target::Goal(id.to_string()));
                return Ok(());
            }
        };
        for task in tasks
            .iter()
            .filter(|task| task.goal_id.as_deref() == Some(id))
        {
            self.act_on_far_task(task, again).await?;
        }
        for reference in references.iter().filter(|r| r.goal_id == id) {
            self.act_on_reference(reference, again).await?;
        }
        self.recover_sends(Sends::Goal(id), again).await?;
        self.end_linked_goals(id, again).await
    }

    /// Send a legacy far task that is free to start (037 rule 97).
    async fn act_on_far_task(&self, task: &Task, again: &mut Again) -> Result<(), Left> {
        // Cancelled here, while the host's own status has not ended: the
        // cancel is due, also one made here while the send was under way.
        if task.status() == TaskStatus::Cancelled
            && let Some(far_id) = &task.far_task_id
        {
            let host_status = match self.ctx.store.far_task_host_status(&task.id).await {
                Ok(status) => status,
                Err(_) => {
                    again.push(Target::Only(task.id.clone()));
                    return Ok(());
                }
            };
            if host_status.is_some_and(|status| status.is_terminal()) {
                return Ok(());
            }
            match self.cancel_far(&task.id, far_id).await {
                Ok(()) => {}
                Err(Unsent::Left) => return Err(Left),
                Err(_) => again.push(Target::Only(task.id.clone())),
            }
            return Ok(());
        }
        match self.free(task).await {
            Ok(true) => {}
            Ok(false) => return Ok(()),
            Err(error) => {
                warn!(task = %task.id, %error, "cannot read the dependencies of a far task");
                again.push(Target::Only(task.id.clone()));
                return Ok(());
            }
        }
        match self.dispatch(task).await {
            Ok(()) => info!(host = self.host, task = %task.id, "sent a far task to its host"),
            Err(Unsent::Refused(reason)) => self.refused(task, &reason).await,
            Err(Unsent::Left) => return Err(Left),
            Err(Unsent::Unanswered(error)) => {
                warn!(host = self.host, task = %task.id, %error, "the host did not take a far task");
                again.push(Target::Only(task.id.clone()));
            }
        }
        Ok(())
    }

    /// Record what the host made of each send whose answer was lost, where
    /// the far task will not be sent again: its goal ended here, or the task
    /// was cancelled here. The task is found by its own id. A cancelled task
    /// gets its cancel, and its linked goal and the other tasks stay. A
    /// linked goal of an ended goal with no task is ended by the id its
    /// answer gave (rules 17, 18 and 20).
    async fn recover_sends(&self, sends: Sends<'_>, again: &mut Again) -> Result<(), Left> {
        let store = &self.ctx.store;
        let sending: Vec<(String, Option<String>)> = self
            .ctx
            .sending
            .lock()
            .unwrap()
            .iter()
            .filter(|((host, _), _)| host == self.host)
            .map(|((_, task), linked)| (task.clone(), linked.clone()))
            .collect();
        for (task_id, linked) in sending {
            let Ok(task) = store.get_task(&task_id).await else {
                continue;
            };
            let goal_id = task.goal_id.clone().unwrap_or_default();
            let ours = match sends {
                Sends::All => true,
                Sends::Goal(goal) => goal == goal_id,
                Sends::Task(id) => id == task_id,
            };
            if task.far_task_id.is_some() {
                // Recorded already: no send of it is under way.
                self.send_ended(&task_id, false).await;
                continue;
            }
            if !ours {
                continue;
            }
            let retry = Target::Only(task_id.clone());
            let end = match store.get_goal(&goal_id).await.map(|goal| goal.status()) {
                Ok(GoalStatus::Completed) => Some("complete"),
                Ok(GoalStatus::Cancelled) | Err(_) => Some("cancel"),
                Ok(_) => None,
            };
            let cancelled = task.status() == TaskStatus::Cancelled;
            if end.is_none() && !task.status().is_terminal() {
                // The far task may still be sent: the send recovers it.
                continue;
            }
            let made = self
                .fenced(
                    self.client
                        .get_json::<Vec<TaskDto>>(&format!("/v1/tasks?origin_task_id={task_id}")),
                )
                .await
                .ok_or(Left)?;
            let Ok(made) = made else {
                again.push(retry);
                continue;
            };
            match made.into_iter().next() {
                Some(far) => {
                    if store
                        .set_far_task(
                            &task_id,
                            far.goal_id.as_deref().unwrap_or_default(),
                            &far.id,
                        )
                        .await
                        .is_err()
                    {
                        again.push(retry);
                        continue;
                    }
                    // The host's status, recorded: a cancel that fails now
                    // is due again on the next try.
                    self.mirror(&task_id, &far).await;
                    self.send_ended(&task_id, false).await;
                    if cancelled && !far.status.is_terminal() {
                        match self.cancel_far(&task_id, &far.id).await {
                            Ok(()) => {}
                            Err(Unsent::Left) => return Err(Left),
                            Err(_) => again.push(retry),
                        }
                    }
                    // An ended goal: the end of its linked goals takes the
                    // recorded id.
                    if end.is_some() {
                        again.push(Target::Goal(goal_id));
                    }
                }
                None => {
                    if let (Some(action), Some(linked)) = (end, linked)
                        && !self.end_goal_on_host(&linked, action).await?
                    {
                        again.push(retry);
                        continue;
                    }
                    // The host made no task of it: its kept frames go.
                    self.send_ended(&task_id, true).await;
                }
            }
        }
        Ok(())
    }

    /// End each linked goal of local goal `goal_id` on the host, where the
    /// local goal ended (rules 18 and 20).
    async fn end_linked_goals(&self, goal_id: &str, again: &mut Again) -> Result<(), Left> {
        let store = &self.ctx.store;
        let retry = |again: &mut Again| again.push(Target::Goal(goal_id.to_string()));
        let action = match store.get_goal(goal_id).await {
            Ok(goal) => match goal.status() {
                GoalStatus::Completed => "complete",
                GoalStatus::Cancelled => "cancel",
                _ => return Ok(()),
            },
            Err(ariadne_store::StoreError::NotFound { .. }) => return Ok(()),
            Err(_) => {
                retry(again);
                return Ok(());
            }
        };
        let Ok(sent) = store.list_sent_far_tasks(self.host).await else {
            retry(again);
            return Ok(());
        };
        let mut linked: Vec<String> = sent
            .into_iter()
            .filter(|task| task.goal_id.as_deref() == Some(goal_id))
            .filter_map(|task| task.far_goal_id)
            .filter(|id| !id.is_empty())
            .collect();
        linked.sort();
        linked.dedup();
        for far in linked {
            if !self.end_goal_on_host(&far, action).await? {
                retry(again);
            }
        }
        Ok(())
    }

    /// End linked goal `far` on the host with `action`, once. `false` where
    /// the host did not answer.
    async fn end_goal_on_host(&self, far: &str, action: &str) -> Result<bool, Left> {
        let key = (self.host.to_string(), far.to_string());
        if self.ctx.ended.lock().unwrap().contains(&key) {
            return Ok(true);
        }
        let path = format!("/v1/goals/{far}");
        let ended = match self
            .fenced(
                self.client
                    .post_json::<GoalDto, _>(&format!("{path}/{action}"), &serde_json::json!({})),
            )
            .await
            .ok_or(Left)?
        {
            Ok(_) => true,
            // Rule 20: the goal alone, by its id. An answer that was lost
            // ended it all the same.
            Err(ClientError::Api { status, .. }) if status == StatusCode::CONFLICT => {
                match self
                    .fenced(self.client.get_json::<GoalDto>(&path))
                    .await
                    .ok_or(Left)?
                {
                    Ok(goal) => {
                        matches!(goal.status, GoalStatus::Completed | GoalStatus::Cancelled)
                    }
                    Err(_) => return Ok(false),
                }
            }
            Err(ClientError::Api { status, .. }) if status == StatusCode::NOT_FOUND => true,
            Err(_) => return Ok(false),
        };
        if ended {
            self.ctx.ended.lock().unwrap().insert(key);
        }
        Ok(ended)
    }

    /// Do what is due for one source reference, decided from the store and
    /// its cached worker task alone (rules 17 and 20).
    async fn act_on_reference(
        &self,
        reference: &SourceTaskReference,
        again: &mut Again,
    ) -> Result<(), Left> {
        match self.reference_action(reference).await {
            Ok(()) => {}
            Err(Unsent::Left) => return Err(Left),
            Err(Unsent::Refused(reason)) => {
                warn!(host = self.host, task = %reference.id, %reason, "the host refused an action");
            }
            Err(Unsent::Unanswered(error)) => {
                warn!(host = self.host, task = %reference.id, %error, "the host did not answer an action");
                again.push(Target::Only(reference.id.clone()));
            }
        }
        Ok(())
    }

    /// Rule 20: the one task of an action that answered `409`, read by its
    /// id.
    async fn read_one(&self, id: &str) -> Result<TaskDto, Unsent> {
        Ok(self
            .fenced(self.client.get_json(&format!("/v1/tasks/{id}")))
            .await
            .ok_or(Unsent::Left)??)
    }

    /// The answer of an action, or the one task read again after `409`.
    async fn answer_of(
        &self,
        id: &str,
        answer: Option<Result<TaskDto, ClientError>>,
    ) -> Result<TaskDto, Unsent> {
        match answer.ok_or(Unsent::Left)? {
            Ok(task) => Ok(task),
            Err(ClientError::Api { status, .. }) if status == StatusCode::CONFLICT => {
                self.read_one(id).await
            }
            Err(error) => Err(error.into()),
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
        let id = reference.id.as_str();
        // A reservation whose create was not answered: the send is due.
        if let Some(request) = &reference.request {
            let request: serde_json::Value =
                serde_json::from_str(request).map_err(|e| Unsent::Refused(e.to_string()))?;
            let far: TaskDto = self
                .fenced(
                    self.client
                        .put_json(&format!("/v1/remote-tasks/{id}"), &request),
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
        let path = |action: &str| format!("/v1/remote-tasks/{id}/{action}");
        let answer: Option<TaskDto> = if cancel && !far.status.is_terminal() {
            let sent = self
                .fenced(
                    self.client
                        .post_empty::<TaskDto>(&format!("/v1/tasks/{id}/cancel")),
                )
                .await;
            // Completion can win this race.
            Some(self.answer_of(id, sent).await?)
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
                    store.clear_source_dependency_request(id, operation).await?;
                    Some(self.read_one(id).await?)
                }
                Err(error) => return Err(error.into()),
            }
        } else if !cancel
            && reference.retry_requested != 0
            && far.status == TaskStatus::Failed
            && store.task_dependencies_merged(id).await?
        {
            let authorized = far.execution_context.as_ref().is_some_and(|c| c.authorized);
            let sent = if !authorized && let Some(operation) = &reference.failure_operation_id {
                let request = ariadne_api::tasks::RetryRemoteDependencyRequest {
                    revision: far.execution_context.as_ref().map_or(0, |c| c.revision),
                    operation_id: operation.clone(),
                };
                self.fenced(self.client.post_json(&path("retry-dependency"), &request))
                    .await
            } else {
                self.fenced(self.client.post_empty(&format!("/v1/tasks/{id}/retry")))
                    .await
            };
            Some(self.answer_of(id, sent).await?)
        } else if !cancel
            && (reference.goal_id.is_empty()
                || goal
                    .as_ref()
                    .is_ok_and(|g| g.status() == GoalStatus::Active))
            && reference.dependency_failure.is_none()
            && !far.execution_context.as_ref().is_some_and(|c| c.authorized)
            && far.status == TaskStatus::Pending
            && store.task_dependencies_merged(id).await?
        {
            let revision = far
                .execution_context
                .as_ref()
                .ok_or_else(|| {
                    Unsent::Refused("worker omitted execution context; upgrade Ariadne".into())
                })?
                .revision;
            if !store.source_authorization(id, revision).await? {
                return Ok(());
            }
            let sent = self
                .fenced(self.client.post_json(
                    &path("authorize"),
                    &ariadne_api::tasks::AuthorizeRemoteTaskRequest { revision },
                ))
                .await;
            Some(self.answer_of(id, sent).await?)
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
            store.remove_source_task_reference(id).await?;
        }
        Ok(())
    }
}

/// The next frame of the stream, or why the stream ended.
async fn next_frame(host: &str, stream: &mut SseStream) -> Result<SseEvent, Lost> {
    match stream.next().await {
        Some(Ok(frame)) => Ok(frame),
        Some(Err(error)) => {
            warn!(host, %error, "the link stream of the host broke");
            Err(Lost::Stream)
        }
        None => Err(Lost::Stream),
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
