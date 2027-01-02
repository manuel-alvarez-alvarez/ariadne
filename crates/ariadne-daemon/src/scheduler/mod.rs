//! Scheduler: an event-driven reconciliation loop.
//!
//! HTTP handlers send [`SchedEvent`]s after writes; a periodic tick reconciles
//! everything so crashes, missed events and dead agent processes self-heal.
//! Every rule is idempotent — read state, compare desired, act — which is why
//! a pass that arrives late does what the state says now rather than replaying
//! what it missed.
//!
//! The rules are a module each: `tasks` and `subtasks` for what a task and its
//! tree want, `sweeps` for the two passes that see every session whatever it
//! belongs to, and `quiet` for the watchdog over an agent that stopped
//! reporting. What the scheduler says to an agent goes out through
//! [`Scheduler::hand_prompt`].

mod auto_retry;
pub(crate) mod auto_switch;
mod coalesce;
mod explanations;
mod pull_requests;
mod quiet;
mod starts;
mod subtasks;
mod sweeps;
mod tasks;

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::{Duration, Instant};

use tokio::sync::mpsc;
use tracing::{debug, warn};

use ariadne_core::{PromptKind, Seat};
use ariadne_store::{AgentSession, Store, TaskCleanup};

use crate::gitwt::WorkerBaseFetch;
use crate::launcher::{Launcher, MissingBase};
use crate::sleep::SleepInhibitor;
use crate::timeouts::Timeouts;

use auto_switch::ExhaustedNotice;
use coalesce::Coalesced;
use quiet::Quiet;
pub(crate) use starts::is_paced;
use starts::{Item, Rank, Starts};
pub(crate) use tasks::stacked_upstreams;

/// Events that wake the scheduler for reconciliation.
pub enum SchedEvent {
    /// A task's status, reviews or deps changed.
    TaskChanged(String),
    /// An agent session reported activity.
    SessionEvent(String),
    /// An agent session's process is gone and the runtime has let it go.
    /// Reconciled at once rather than folded into the session's window: it
    /// comes once per launch, and it is the first moment a pass can see the
    /// seat empty — every wake before it may have found the agent still
    /// registered.
    SessionEnded {
        session_id: String,
        launch_id: String,
    },
    /// A pull request of the ledger changed: a fetch read it, a session
    /// reported on it, or it was closed with its integration (pull-requests).
    PullRequestChanged(String),
    /// An agent ended a turn, or its process went: its place among the
    /// agents at work can be free (scheduler-attention-and-watchdogs, "Agents
    /// at work").
    AgentStopped,
    /// Test support: wait this long between two starts from now on.
    StartSettleForTest(Duration),
    /// Test support: reconcile every row, as the periodic tick does.
    FullReconcile,
    /// Test support: reconcile every row with this retry clock.
    FullReconcileAt(Instant),
    /// Test support: answered the moment this event is dequeued, which is
    /// only once every event sent before it has been reconciled to
    /// completion — the loop below awaits each one fully before it asks the
    /// channel for the next, and takes every session wake still folded into
    /// an open window before it answers. A test racing a fixed sleep against
    /// the scheduler's own pace can wait on this instead: sent right after
    /// the event under test, its answer proves that one already ran.
    Flush(tokio::sync::oneshot::Sender<()>),
}

/// Test support: block until every event sent on `tx` before this call has
/// been fully reconciled — see [`SchedEvent::Flush`].
pub async fn flush_for_test(tx: &mpsc::UnboundedSender<SchedEvent>) {
    let (done, wait) = tokio::sync::oneshot::channel();
    tx.send(SchedEvent::Flush(done))
        .expect("the scheduler is still running");
    wait.await.expect("the scheduler answered the flush");
}

/// How long a session that is starting is given to get an agent process
/// before the liveness sweep concludes there is none.
///
/// A row is put into `starting` before its agent exists: the launcher writes
/// it and then spawns, and a resume from the API takes the old agent down
/// before the new one is up. A sweep landing in that window would retire a
/// session on its way up and raise `disconnected` on it — an alarm that
/// clears itself the moment the agent's first event arrives, having flashed
/// on the strip and over SSE in the meantime. Long enough for a launch to
/// come up, short enough that one which never will is still noticed within a
/// tick or two.
pub const START_GRACE_SECS: i64 = 30;
/// Spawn attempts before the daemon stops trying: per task, after which it is
/// failed, and per waiting task, after which its orchestrator is left alone.
pub const SPAWN_RETRY_BUDGET: u32 = 3;
/// A process-wide descriptor shortage cannot clear between adjacent scheduler
/// wakes. Leave time for another task to end before spending another attempt.
const DESCRIPTOR_RETRY: Duration = Duration::from_secs(30);
const SPAWN_FAILURE_REASON: &str = "the agent could not be started";
pub const DESCRIPTOR_LIMIT_REASON: &str =
    "the agent could not start because the daemon reached its open file descriptor limit";
/// How long a session may report nothing before it is nudged: told to get on
/// with the work in front of it.
///
/// Long enough that a slow start or a long tool call is not read as a stuck
/// one — three minutes. What makes the short clock safe is that the nudge is
/// not sent on it alone: an agent in the middle of a turn is left exactly
/// where it is (see [`quiet`]). So the only agent this reaches is one idle
/// with the work still in front of it, and that is not a `cargo build`.
pub const QUIET_NUDGE_SECS: i64 = 180;
/// And before the silence is raised for the user, whom the nudge did not
/// spare.
///
/// Ten minutes. Unlike the nudge this one is spent whatever the agent is
/// doing, so it has to clear the longest tool call an agent is *told* to
/// make: a whole test suite run with a timeout of up to ten minutes, which is
/// what the review and merge columns run. A flag raised over a tool call that
/// ran longer still is not the end of anything — the agent's next event takes
/// it down again.
pub const QUIET_FLAG_SECS: i64 = 600;
/// And before the agent is killed and put back on its feet: the flag
/// plus enough of a wait for a person to have looked at it first — twenty
/// minutes of one, after which nobody is coming and the agent has been silent
/// for half an hour.
pub const QUIET_RELAUNCH_SECS: i64 = 1_800;
/// The watchdog is one timeline, and the order of its thresholds is what
/// makes it one: nudged before the user is told, told before an agent is
/// killed under them. The flag has a floor of its own — it is spent whatever
/// the agent is doing, so it has to clear the longest tool call an agent is
/// *told* to make, which is the ten-minute suite run a column's skill allows.
/// Checked here rather than in a test, so that a number edited into the wrong
/// order does not build.
const _: () = assert!(
    QUIET_NUDGE_SECS < QUIET_FLAG_SECS,
    "an agent is nudged before the user is told about it"
);
const _: () = assert!(
    QUIET_FLAG_SECS < QUIET_RELAUNCH_SECS,
    "and told before the agent is killed and put back on its feet"
);
const _: () = assert!(
    QUIET_FLAG_SECS >= 600,
    "the flag stays clear of a ten-minute suite run"
);

pub(crate) struct Scheduler {
    store: Store,
    launcher: Arc<Launcher>,
    /// Spawn failures per task, and per waiting task whose orchestrator will
    /// not start, each under its own key — the two never collide, and what a
    /// failure means is the same either way (in-memory: resets on daemon
    /// restart, which is fine — a restart is exactly when a retry is
    /// warranted).
    spawn_failures: HashMap<String, u32>,
    /// The earliest time a task may retry after the process ran out of file
    /// descriptors.
    spawn_retry_at: HashMap<String, tokio::time::Instant>,
    /// The launch each seat's last death on arrival was already counted for,
    /// keyed like the map above and holding the `launch_id` that died: an
    /// agent that came up and was never heard from is counted once, not once
    /// per pass over the row it left, and a session put back on its feet
    /// under its own id is counted again for the run that died next. Cleared,
    /// like the count it guards, when a launch is heard from.
    dead_launch: HashMap<String, String>,
    /// The launch each seat last gave its budget back for, keyed like the map
    /// above: a launch that was heard from gives the attempts back once, not
    /// on every pass. A task's agents share one budget, so one column's agent
    /// that keeps reporting would otherwise refund, pass after pass, every
    /// attempt the next column's agent failed, and an agent that cannot be
    /// started would be tried for ever without the task ever failing.
    refunded_launch: HashMap<String, String>,
    /// What the quiet-clock watchdog has done about each session it has had
    /// to act on, by session id (in memory like the map above).
    quiet: HashMap<String, Quiet>,
    /// Exhausted switches the task's orchestrator has not received yet.
    exhausted_notices: HashMap<String, ExhaustedNotice>,
    /// The quiet subtasks that the orchestrator of each task was told of, by
    /// the id of the task. A subtask leaves it when its stall clears.
    quiet_subtasks_told: HashMap<String, HashSet<String>>,
    /// The wait before each automatic retry of a task
    /// (scheduler-attention-and-watchdogs, "Times of the automatic retries").
    auto_retry_delays: [Duration; 3],
    pull_request_cleanup_retry: HashMap<String, std::time::Instant>,
    /// Next permitted periodic forge read of an open kept request.
    pull_request_read_retry: HashMap<String, Instant>,
    /// Successfully marked request heads in this scheduler lifetime.
    draft_marks: HashSet<(String, String)>,
    /// The skills a request's live keeper session last ran with, by pull
    /// request id: in memory, since nothing but a later ask ever moves
    /// them, and a session already running them needs no backfill but the
    /// first pass that sees it (babysitting-a-request-by-hand).
    keeper_skills_applied: HashMap<String, Vec<String>>,
    /// The work that waits for a start on this host, and in which order.
    starts: Starts,
    /// Held while any session is live, so the machine does not idle-sleep
    /// out from under a working agent.
    sleep: SleepInhibitor,
    /// Whether taking that inhibition is wanted at all (`prevent_sleep`).
    prevent_sleep: bool,
}

/// Start the scheduler; returns the event sender for the HTTP layer.
pub fn start(
    store: Store,
    launcher: Arc<Launcher>,
    prevent_sleep: bool,
    timeouts: Timeouts,
) -> mpsc::UnboundedSender<SchedEvent> {
    let (tx, mut rx) = mpsc::unbounded_channel();
    // The ACP runtime reports agent events itself; give it the waker the
    // HTTP handlers poke after a write.
    launcher.acp.connect_scheduler(tx.clone());
    let mut held = launcher.cfg.load.subscribe();
    let mut samples = launcher.cfg.load.subscribe_samples();
    let mut scheduler = Scheduler {
        store,
        launcher,
        spawn_failures: HashMap::new(),
        spawn_retry_at: HashMap::new(),
        dead_launch: HashMap::new(),
        refunded_launch: HashMap::new(),
        quiet: HashMap::new(),
        exhausted_notices: HashMap::new(),
        quiet_subtasks_told: HashMap::new(),
        auto_retry_delays: timeouts.auto_retry_delays,
        pull_request_cleanup_retry: HashMap::new(),
        pull_request_read_retry: HashMap::new(),
        draft_marks: HashSet::new(),
        keeper_skills_applied: HashMap::new(),
        starts: Starts::new(timeouts.agent_start_settle),
        sleep: SleepInhibitor::new(),
        prevent_sleep,
    };
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(timeouts.full_reconcile);
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        // An agent reports far more often than its task changes, so its wakes
        // are folded per session rather than acted on one by one.
        let mut wakes = Coalesced::new(timeouts.session_wake);
        loop {
            tokio::select! {
                event = rx.recv() => {
                    let Some(event) = event else { break }; // daemon shutting down
                    scheduler.handle(event, &mut wakes).await;
                    // Then what the channel already holds, and no more. A
                    // burst that queued behind a slow pass is folded whole
                    // into the window that pass opened, before that window
                    // may end: taken one event per turn of this loop, the
                    // window could end with the rest of the burst still in
                    // the channel — a loop held off the CPU for longer than
                    // the window, under exactly the load the folding is
                    // for — and the wakes behind it would cost a pass of
                    // their own. Bounded by what was queued when the batch
                    // began, so a stream of wakes that never pauses still
                    // lets every window end, right below, and the tick
                    // come round, at the select above.
                    for _ in 0..rx.len() {
                        match rx.try_recv() {
                            Ok(event) => scheduler.handle(event, &mut wakes).await,
                            Err(_) => break,
                        }
                    }
                    scheduler.settle_due(&mut wakes).await;
                    scheduler.start_due().await;
                }
                _ = window_end(wakes.next_window_end()) => scheduler.settle_due(&mut wakes).await,
                // The host's hold started or lifted (hosts): what it holds
                // says why at once, and what it held starts at once.
                Ok(()) = held.changed() => scheduler.reconcile_all().await,
                // What the pacing holds back can start: the interval ended,
                // or a newer load sample is in.
                _ = window_end(scheduler.starts.interval_ends) => {
                    scheduler.reconcile_all().await;
                }
                Ok(()) = samples.changed(), if scheduler.starts.needs_sample => {
                    scheduler.reconcile_all().await;
                }
                _ = std::future::ready(()), if scheduler.starts.due => {
                    scheduler.start_due().await;
                }
                _ = tick.tick() => {
                    let started = Instant::now();
                    scheduler.reconcile_all().await;
                    crate::metrics::record_scheduler_tick(started.elapsed().as_secs_f64());
                }
            }
        }
    });
    tx
}

impl Scheduler {
    /// One event off the channel, acted on.
    async fn handle(&mut self, event: SchedEvent, wakes: &mut Coalesced) {
        match event {
            SchedEvent::TaskChanged(id) => self.reconcile(&id).await,
            SchedEvent::PullRequestChanged(id) => self.reconcile_pull_request(&id).await,
            SchedEvent::FullReconcile => self.reconcile_all().await,
            SchedEvent::FullReconcileAt(now) => Box::pin(self.reconcile_all_at(now)).await,
            SchedEvent::AgentStopped => self.agent_stopped().await,
            SchedEvent::StartSettleForTest(settle) => self.starts.set_settle(settle),
            SchedEvent::SessionEvent(id) => {
                if wakes.wake(&id, tokio::time::Instant::now()) {
                    self.reconcile_session(&id).await;
                    wakes.reconciled(&id, tokio::time::Instant::now());
                }
            }
            SchedEvent::SessionEnded {
                session_id,
                launch_id,
            } => {
                self.retire_ended(&session_id, &launch_id).await;
                self.reconcile_session(&session_id).await;
                wakes.reconciled(&session_id, tokio::time::Instant::now());
            }
            SchedEvent::Flush(done) => {
                for id in wakes.take_all() {
                    self.reconcile_session(&id).await;
                    wakes.reconciled(&id, tokio::time::Instant::now());
                }
                self.start_due().await;
                let _ = done.send(());
            }
        }
    }

    /// A full pass where waiting work can start now.
    async fn start_due(&mut self) {
        if self.starts.due {
            self.reconcile_all().await;
        }
    }

    /// The pass each window that has ended is owed, for the wakes folded
    /// into it.
    async fn settle_due(&mut self, wakes: &mut Coalesced) {
        for id in wakes.due(tokio::time::Instant::now()) {
            self.reconcile_session(&id).await;
            wakes.reconciled(&id, tokio::time::Instant::now());
        }
    }
}

/// Wait for the earliest open window to end, or for ever where no session is
/// inside one: a loop with nothing folded waits only on its channel and its
/// tick.
async fn window_end(at: Option<tokio::time::Instant>) {
    match at {
        Some(at) => tokio::time::sleep_until(at).await,
        None => std::future::pending().await,
    }
}

impl Scheduler {
    /// Hand `text` to a session's agent as a `session/prompt` (acp-runtime):
    /// sent at once when the agent is between turns, and queued in order behind
    /// whichever one runs. Answers whether the runtime took it.
    ///
    /// One it refused — no agent runs for the session — gives a nudge spent
    /// on it back, so the next pass over this session sends it again.
    fn hand_prompt(&mut self, session: &AgentSession, text: String) -> bool {
        let handed = self.launcher.acp.send_prompt(&session.id, text);
        self.handed(session, handed)
    }

    /// [`Self::hand_prompt`] for a resume nudge, recorded with its prompt
    /// `kind` so the handoff of a switch can leave it out.
    fn hand_nudge(&mut self, session: &AgentSession, text: String, kind: PromptKind) -> bool {
        let handed = self
            .launcher
            .acp
            .send_prompt_of_kind(&session.id, text, kind);
        self.handed(session, handed)
    }

    /// Whether the runtime took a prompt, with a refused one's nudge given
    /// back.
    pub(super) fn handed(&mut self, session: &AgentSession, handed: anyhow::Result<()>) -> bool {
        match handed {
            Ok(()) => true,
            Err(e) => {
                warn!(session = %session.id, error = %format!("{e:#}"), "handing the agent a prompt failed");
                if let Some(done) = self.quiet.get_mut(&session.id) {
                    done.nudged = false;
                }
                false
            }
        }
    }

    /// One reconciliation of task `id`, with nowhere to hand an error: the
    /// event loop and the tick are the only callers, and what they do about a
    /// failure is say so and count it against the spawn-retry budget, since a
    /// task whose agent will not start is what that budget is for.
    async fn reconcile(&mut self, id: &str) {
        if self
            .spawn_retry_at
            .get(id)
            .is_some_and(|retry| *retry > tokio::time::Instant::now())
        {
            return;
        }
        self.spawn_retry_at.remove(id);
        // On the heap: each caller up to the loop of the scheduler holds this
        // future inline, and a debug build copies it in each of their frames.
        let Err(e) = Box::pin(self.reconcile_task(id)).await else {
            self.spawn_retry_at.remove(id);
            return;
        };
        warn!(task = %id, error = %format!("{e:#}"), "task reconciliation failed");
        let cost = cost_of(&e, out_of_descriptors());
        let exhausted = match cost.attempt {
            Some(reason) => self.record_spawn_failure(id, &reason).await,
            None => false,
        };
        if !exhausted && let Some(delay) = cost.wait {
            self.spawn_retry_at
                .insert(id.to_string(), tokio::time::Instant::now() + delay);
        }
    }

    async fn reconcile_all(&mut self) {
        Box::pin(self.reconcile_all_at(Instant::now())).await;
    }

    /// Run every periodic pass, using `now` for pull-request retry waits.
    ///
    /// Every task and request goes in the order of its rank, so the work that waited first starts first
    /// (scheduler-attention-and-watchdogs, "Order of waiting work").
    async fn reconcile_all_at(&mut self, now: Instant) {
        self.starts.begin_pass();
        // The sweep is the one place that sees every session, so its count
        // decides whether the machine stays awake. `None` means the store did
        // not answer: leave the inhibition as it is rather than guess.
        if let Some(live) = self.liveness_sweep().await {
            self.sleep.set_active(self.prevent_sleep && live > 0);
        }
        self.settle_explainers().await;
        self.exhausted_sweep().await;
        self.auto_retry_sweep().await;
        self.tell_exhausted_notices().await;
        self.queue_tasks().await;
        self.queue_pull_requests(now).await;
        while let Some(item) = self.starts.next_step() {
            match item {
                Item::Switch(id) => {
                    if let Ok(session) = self.store.get_session(&id).await {
                        self.auto_switch_exhausted(&session).await;
                    }
                }
                Item::Task(id) => self.reconcile(&id).await,
                Item::PullRequest(id) => self.reconcile_pull_request_on_tick(&id, now).await,
            }
        }
        self.stale_attention_sweep().await;
        let _ = crate::attention::collect(&self.store, &self.launcher).await;
    }

    /// Queue every task that has work left for the full pass
    /// (scheduler-attention-and-watchdogs, "Queue of an ended task").
    async fn queue_tasks(&mut self) {
        let settings = self.launcher.cfg.live_settings();
        let wanted = TaskCleanup {
            worktrees: settings.delete_merged_worktrees,
            branch: settings.delete_merged_worktrees && settings.delete_merged_branches,
        };
        match self.store.tasks_with_work(wanted).await {
            Ok(tasks) => {
                for task in tasks {
                    self.starts.queue(Rank::of_task(&task), Item::Task(task.id));
                }
            }
            Err(error) => warn!(%error, "reconcile: listing the tasks with work failed"),
        }
    }

    /// One pass over what the session's own wakes are about: its task, or
    /// its request.
    ///
    /// The line it logs is how often that pass runs, which is what the
    /// coalescing of the wakes (`coalesce`) is measured by: an agent's events
    /// are the busiest thing the daemon hears, and a pass per event is what
    /// read the store out of connections.
    async fn reconcile_session(&mut self, session_id: &str) {
        self.tell_exhausted_notices().await;
        debug!(session = %session_id, "reconciling what a session's wake is about");
        let Ok(session) = self.store.get_session(session_id).await else {
            return;
        };
        if self.launcher.acp.is_user_resumed(&session.id) {
            return;
        }
        // An explainer is no agent of its task's or its request's
        // (explanations): its end is all there is to act on.
        if session.seat() == Some(Seat::Explainer) {
            self.settle_explainer(&session).await;
            return;
        }
        self.auto_switch_exhausted(&session).await;
        match (&session.pull_request_id, &session.task_id) {
            // A request's own session is the request's to reconcile, even
            // where an operation's task stands behind it
            // (reviewing-a-request).
            (Some(pull_request), _) => self.reconcile_pull_request(pull_request).await,
            (None, Some(task)) => self.reconcile(task).await,
            (None, None) => {}
        }
    }
}

impl Scheduler {
    /// Count this seat's last launch if it died on arrival, and say whether
    /// the budget for starting another has run out.
    ///
    /// An agent that comes up and dies without a word is not one more launch
    /// away from working, and the seat it left empty is one the daemon wants
    /// filled: the two together are a loop that starts an agent every tick for
    /// as long as the task lives, and the user is never told, because every
    /// alarm the sweep raises is cleared by the replacement that goes on to
    /// die the same way. So the deaths are counted against the same budget a
    /// spawn that never got off the ground spends, one per launch, and the
    /// caller says what running out of it means for the seat.
    /// `seat` names the seat the launch was for — the staffed agent for a
    /// column's agent, the request for a review session — and `budget` the count it spends, which for every
    /// agent of a task is the task's own.
    pub(super) fn spent_on_a_dead_launch(
        &mut self,
        seat: &str,
        budget: &str,
        last: &AgentSession,
    ) -> bool {
        // Once per launch, and per launch rather than per row: a column's
        // agent is put back on its feet under the id it already has, so the
        // row says nothing about which run of it died. Every
        // pass over the same dead launch would otherwise spend the budget
        // again, and no relaunch of a session would ever spend it once. The
        // same holds for giving it back: a launch heard from refunds once.
        let launch = last.launch_id.clone().unwrap_or_else(|| last.id.clone());
        if last.heard_from() {
            self.dead_launch.remove(seat);
            if self.refunded_launch.get(seat) != Some(&launch) {
                self.refunded_launch.insert(seat.to_string(), launch);
                self.spawn_failures.remove(budget);
            }
            return false;
        }
        if !last.died_on_arrival() {
            return false;
        }
        if self.dead_launch.get(seat) == Some(&launch) {
            return false;
        }
        self.dead_launch.insert(seat.to_string(), launch);
        true
    }
}

/// Whether an error is the store failing to answer rather than the work
/// failing: a pool that timed out, a statement that could not run.
///
/// Every other [`ariadne_store::StoreError`] is about the data — a row that
/// is not there, a transition the state machine refuses — and is a real
/// answer to the question it was read for.
fn unanswered(error: &anyhow::Error) -> bool {
    matches!(
        error.downcast_ref::<ariadne_store::StoreError>(),
        Some(ariadne_store::StoreError::Db(_))
    )
}

/// What a failed task reconciliation costs the task.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Cost {
    /// The attempt to count against the spawn-retry budget, and what the task
    /// will say if it was the last one, or `None` where nothing was spent.
    attempt: Option<Cow<'static, str>>,
    /// How long before this task is reconciled again, where the failure is one
    /// the next wake cannot do better on.
    wait: Option<Duration>,
}

/// What this failure costs the task it happened on.
///
/// A store that would not answer says nothing about whether an agent can be
/// started, so it spends no attempt. Under load the write pool hands out a
/// timeout instead of a connection, and every task's reconciliation fails
/// together for as long as that lasts: counted as spawn attempts, three ticks
/// of it fail a task whose agent was never asked for — which is how a pool
/// timeout under load failed two tasks whose agents had already committed.
///
/// A descriptor shortage is waited out whichever layer noticed it, and
/// `short_of_descriptors` is that state asked of the machine rather than read
/// off the error. The store opens files too: a shortage arrives at a pass
/// worded by whichever layer met it first — a spawn that could not fork, a
/// skill file the adapter could not write, or SQLite answering "unable to open
/// database file" — and only the first of those carries an error a reader can
/// recognise. The state is the daemon's own either way, and it cannot clear
/// between two adjacent wakes, so the wait is taken from it and the attempt
/// from who failed.
fn cost_of(error: &anyhow::Error, short_of_descriptors: bool) -> Cost {
    let failure = spawn_failure(error);
    let descriptors = failure.retry.is_some() || short_of_descriptors;
    Cost {
        attempt: (!unanswered(error)).then_some(match descriptors {
            true => DESCRIPTOR_LIMIT_REASON.into(),
            false => failure.reason,
        }),
        wait: descriptors.then_some(DESCRIPTOR_RETRY),
    }
}

/// Whether the daemon has no descriptor left to open a file with, asked of the
/// operating system on the failure path: one open of `/dev/null`, which costs
/// nothing where there is one to spare and answers the question where there is
/// not.
fn out_of_descriptors() -> bool {
    match std::fs::File::open("/dev/null") {
        Ok(_) => false,
        Err(e) => e.raw_os_error() == Some(rustix::io::Errno::MFILE.raw_os_error()),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct SpawnFailure {
    reason: Cow<'static, str>,
    retry: Option<Duration>,
}

fn spawn_failure(error: &anyhow::Error) -> SpawnFailure {
    let descriptor_limit = error.chain().any(|cause| {
        cause
            .downcast_ref::<std::io::Error>()
            .and_then(std::io::Error::raw_os_error)
            == Some(rustix::io::Errno::MFILE.raw_os_error())
    });
    match descriptor_limit {
        true => SpawnFailure {
            reason: DESCRIPTOR_LIMIT_REASON.into(),
            retry: Some(DESCRIPTOR_RETRY),
        },
        false => SpawnFailure {
            // Only the user can bring a deleted base back, so the task says
            // which branch it is.
            reason: if let Some(missing) = error.downcast_ref::<MissingBase>() {
                missing.to_string().into()
            } else if let Some(fetch) = error.downcast_ref::<WorkerBaseFetch>() {
                fetch.to_string().into()
            } else {
                SPAWN_FAILURE_REASON.into()
            },
            retry: None,
        },
    }
}

#[cfg(test)]
mod tests {
    use ariadne_core::{TaskStatus, TransitionError};
    use ariadne_store::StoreError;

    use super::{
        DESCRIPTOR_LIMIT_REASON, DESCRIPTOR_RETRY, SPAWN_FAILURE_REASON, cost_of, spawn_failure,
        unanswered,
    };

    /// The descriptor limit reached, as each layer that opens a file reports
    /// it: the launch that could not spawn, and the store that could not open
    /// a connection.
    fn descriptor_limit() -> std::io::Error {
        std::io::Error::from_raw_os_error(rustix::io::Errno::MFILE.raw_os_error())
    }

    /// The spawn-retry budget is for a task whose agent will not start. A
    /// store that would not answer is the daemon failing to read, not the
    /// agent failing to run, and three ticks of it must not fail a task —
    /// which is how a pool timeout under load failed two tasks whose authors
    /// had already committed.
    #[test]
    fn only_a_store_that_would_not_answer_is_waited_out() {
        let timed_out = anyhow::Error::from(StoreError::Db(sqlx::Error::PoolTimedOut));
        assert!(unanswered(&timed_out), "a pool timeout is not an answer");

        for real in [
            StoreError::NotFound {
                entity: "task",
                id: "gone".into(),
            },
            StoreError::Conflict("already landed".into()),
            StoreError::Invalid("no agent".into()),
            StoreError::Transition(TransitionError::IllegalTransition {
                from: TaskStatus::Failed,
                to: TaskStatus::InProgress,
            }),
        ] {
            let error = anyhow::Error::from(real);
            assert!(
                !unanswered(&error),
                "the store answered, and the answer counts: {error}"
            );
        }

        let other = anyhow::anyhow!("git would not spawn");
        assert!(!unanswered(&other), "not a store error at all: {other}");
    }

    #[test]
    fn an_open_file_limit_failure_names_the_limit_and_waits_before_retrying() {
        let error = anyhow::Error::new(descriptor_limit()).context("starting the ACP agent");

        let failure = spawn_failure(&error);

        assert_eq!(failure.reason, DESCRIPTOR_LIMIT_REASON);
        assert_eq!(failure.retry, Some(DESCRIPTOR_RETRY));
    }

    /// A descriptor shortage cannot clear between two adjacent wakes, and only
    /// the layer that spawns words it as the limit: SQLite says "unable to open
    /// database file" and git says nothing of the kind. So the shortage is
    /// asked of the machine, and a failure that met it is waited out and named
    /// by it, whichever error carried it here.
    #[test]
    fn a_descriptor_shortage_is_waited_out_whichever_layer_noticed_it() {
        let launch = anyhow::Error::new(descriptor_limit()).context("starting the ACP agent");
        let read = anyhow::Error::from(StoreError::Db(sqlx::Error::Database(Box::new(CannotOpen))));
        let timed_out = anyhow::Error::from(StoreError::Db(sqlx::Error::PoolTimedOut));
        let git = anyhow::anyhow!("git could not start");

        // The launch error says the limit itself, with no descriptor to spare
        // needed to know it.
        assert_eq!(cost_of(&launch, false).wait, Some(DESCRIPTOR_RETRY));
        assert_eq!(
            cost_of(&launch, false).attempt.as_deref(),
            Some(DESCRIPTOR_LIMIT_REASON)
        );
        // A read that could not open its file, while the machine has none to
        // spare: waited out, and no attempt spent, since no agent was asked
        // for.
        assert_eq!(cost_of(&read, true).wait, Some(DESCRIPTOR_RETRY));
        assert_eq!(
            cost_of(&read, true).attempt.as_deref(),
            None,
            "the store was asked, not an agent"
        );
        // The same read with descriptors to spare is the store not answering,
        // and the next wake may do better.
        assert_eq!(cost_of(&read, false).wait, None);
        assert_eq!(cost_of(&timed_out, false).wait, None);
        assert_eq!(cost_of(&timed_out, false).attempt.as_deref(), None);
        // And a spawn that said nothing about descriptors is named by the
        // shortage it ran into.
        assert_eq!(
            cost_of(&git, true).attempt.as_deref(),
            Some(DESCRIPTOR_LIMIT_REASON)
        );
        assert_eq!(cost_of(&git, true).wait, Some(DESCRIPTOR_RETRY));
        assert_eq!(
            cost_of(&git, false).attempt.as_deref(),
            Some(SPAWN_FAILURE_REASON)
        );
        assert_eq!(cost_of(&git, false).wait, None);
    }

    /// SQLite's answer when it cannot open its file, which is what a descriptor
    /// shortage looks like from the store: code 14, and nothing in it that
    /// names a limit.
    #[derive(Debug)]
    struct CannotOpen;

    impl std::fmt::Display for CannotOpen {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            write!(f, "unable to open database file")
        }
    }

    impl std::error::Error for CannotOpen {}

    impl sqlx::error::DatabaseError for CannotOpen {
        fn message(&self) -> &str {
            "unable to open database file"
        }

        fn code(&self) -> Option<std::borrow::Cow<'_, str>> {
            Some(std::borrow::Cow::Borrowed("14"))
        }

        fn as_error(&self) -> &(dyn std::error::Error + Send + Sync + 'static) {
            self
        }

        fn as_error_mut(&mut self) -> &mut (dyn std::error::Error + Send + Sync + 'static) {
            self
        }

        fn into_error(self: Box<Self>) -> Box<dyn std::error::Error + Send + Sync + 'static> {
            self
        }

        fn kind(&self) -> sqlx::error::ErrorKind {
            sqlx::error::ErrorKind::Other
        }
    }
}
