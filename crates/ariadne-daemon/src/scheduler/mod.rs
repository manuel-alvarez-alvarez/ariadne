//! Scheduler: an event-driven reconciliation loop.
//!
//! HTTP handlers send [`SchedEvent`]s after writes; a periodic tick reconciles
//! everything so crashes, missed events and dead agent processes self-heal.
//! Every rule is idempotent — read state, compare desired, act — which is why
//! a pass that arrives late does what the state says now rather than replaying
//! what it missed.
//!
//! The rules are a module each: `goals` and `tasks` for what the two entities
//! want, `sweeps` for the two passes that see every session whatever it
//! belongs to, and `quiet` for the watchdog over an agent that stopped
//! reporting. What the scheduler says to an agent goes out through
//! [`Scheduler::hand_prompt`].

mod auto_retry;
pub(crate) mod auto_switch;
mod coalesce;
pub(crate) mod goals;
mod incidents;
mod pull_requests;
mod quiet;
mod sweeps;
mod tasks;
mod watchdog;

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::{Duration, Instant};

use tokio::sync::mpsc;
use tracing::{debug, info, warn};

use ariadne_core::{GoalStatus, PromptKind, Seat};
use ariadne_store::{AgentSession, SessionFilter, Store, TaskFilter};

use crate::launcher::Launcher;
use crate::sleep::SleepInhibitor;
use crate::timeouts::Timeouts;

use auto_switch::ExhaustedNotice;
use coalesce::Coalesced;
use quiet::Quiet;

/// Events that wake the scheduler for reconciliation.
pub enum SchedEvent {
    /// A task's status, reviews or deps changed.
    TaskChanged(String),
    /// A bounded watchdog relaunch refunds the task launch budget.
    WatchdogRelaunch(String),
    /// A goal was created, finalized or cancelled.
    GoalChanged(String),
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
    /// reported on it, or it was closed with its integration (026).
    PullRequestChanged(String),
    /// Test support: reconcile every row, as the periodic tick does.
    FullReconcile,
    /// Test support: reconcile every row with this retry clock.
    FullReconcileAt(Instant),
    /// Test support: make goal-done repeats due on the next reconciliation.
    GoalDoneRepeatDueForTest,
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
/// failed, and per goal, after which its orchestrator is left alone.
pub const SPAWN_RETRY_BUDGET: u32 = 3;
/// Renew the idle watchdog before its conversation exhausts its window (042).
const WATCHDOG_RENEW_CONTEXT_PERCENT: i64 = 70;
/// Fallback for an agent that reports no context window size (042).
const WATCHDOG_RENEW_TURNS: usize = 100;
/// Notes writes permitted per watchdog in one hour (042).
pub(crate) const WATCHDOG_NOTES_WRITES: i64 = 30;
pub(crate) const WATCHDOG_NOTES_WINDOW_SECS: i64 = 3600;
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
    /// Spawn failures per task, and per goal whose orchestrator will not
    /// start, by the id of whichever it is — the two never collide, and what
    /// a failure means is the same either way (in-memory: resets on daemon
    /// restart, which is fine — a restart is exactly when a retry is
    /// warranted).
    spawn_failures: HashMap<String, u32>,
    /// The earliest time a task may retry after the process ran out of file
    /// descriptors.
    spawn_retry_at: HashMap<String, tokio::time::Instant>,
    /// The targets of each shared loop whose last pass failed.
    loop_failures: LoopFailures,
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
    /// Each task that waits on a held host, with that host and the moment
    /// the sweep first saw the wait (042 `task_held_wait`). In memory: a
    /// restart starts each wait again.
    held_waits: HashMap<String, (String, Instant)>,
    watchdog_state: Option<(String, Option<String>)>,
    /// What each goal's orchestrator was last told its tasks needed, by goal
    /// id, so a situation that has not changed is not sent to it every tick.
    /// In memory like the maps below: a daemon that restarts over a failed
    /// task tells the orchestrator once more, which is the right way round —
    /// a wake too many costs a turn, one too few leaves a goal with nobody
    /// deciding.
    goal_told: HashMap<String, String>,
    /// Why each goal's situation was last held back from its orchestrator,
    /// with the situation, by goal id: what keeps the log to one line per
    /// reason and situation rather than one per pass.
    goal_held: HashMap<String, (String, HashSet<String>)>,
    /// How many times each goal's "Every task is done" message was repeated,
    /// and when the last one went out, by goal id. In memory like
    /// `goal_told`.
    goal_done: HashMap<String, GoalDone>,
    /// The interval of those repeats.
    goal_done_repeat: Duration,
    /// Exhausted switches the task's orchestrator has not received yet.
    exhausted_notices: HashMap<String, ExhaustedNotice>,
    /// The wait before each automatic retry of a task (009 rule 50).
    auto_retry_delays: [Duration; 3],
    pull_request_cleanup_retry: HashMap<String, std::time::Instant>,
    /// Next permitted periodic forge read of an open kept request.
    pull_request_read_retry: HashMap<String, Instant>,
    /// Successfully marked request heads in this scheduler lifetime.
    draft_marks: HashSet<(String, String)>,
    /// The skills a request's live keeper session last ran with, by pull
    /// request id: in memory, since nothing but a later ask ever moves
    /// them, and a session already running them needs no backfill but the
    /// first pass that sees it (032).
    keeper_skills_applied: HashMap<String, Vec<String>>,
    /// Held while any session is live, so the machine does not idle-sleep
    /// out from under a working agent.
    sleep: SleepInhibitor,
    /// Whether taking that inhibition is wanted at all (`prevent_sleep`).
    prevent_sleep: bool,
}

/// What the daemon did about a goal whose tasks are all done.
struct GoalDone {
    repeats: u32,
    last: Instant,
}

/// The most times "Every task is done" is sent again after the first.
const GOAL_DONE_REPEATS: u32 = 3;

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
    let mut scheduler = Scheduler {
        store,
        launcher,
        spawn_failures: HashMap::new(),
        spawn_retry_at: HashMap::new(),
        loop_failures: LoopFailures::default(),
        dead_launch: HashMap::new(),
        refunded_launch: HashMap::new(),
        quiet: HashMap::new(),
        held_waits: HashMap::new(),
        watchdog_state: None,
        goal_told: HashMap::new(),
        goal_held: HashMap::new(),
        goal_done: HashMap::new(),
        goal_done_repeat: timeouts.goal_done_repeat,
        exhausted_notices: HashMap::new(),
        auto_retry_delays: timeouts.auto_retry_delays,
        pull_request_cleanup_retry: HashMap::new(),
        pull_request_read_retry: HashMap::new(),
        draft_marks: HashSet::new(),
        keeper_skills_applied: HashMap::new(),
        sleep: SleepInhibitor::new(),
        prevent_sleep,
    };
    tokio::spawn(crate::watchdog::typed::guard(
        scheduler.store.clone(),
        "scheduler",
        async move {
            let mut tick = tokio::time::interval(timeouts.full_reconcile);
            tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            // An agent reports far more often than its task changes, so its wakes
            // are folded per session rather than acted on one by one.
            let mut wakes = Coalesced::new(timeouts.session_wake);
            scheduler.reconcile_watchdog().await;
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
                    }
                    _ = window_end(wakes.next_window_end()) => scheduler.settle_due(&mut wakes).await,
                    // The host's hold started or lifted (037): what it holds
                    // says why at once, and what it held starts at once.
                    Ok(()) = held.changed() => scheduler.reconcile_all().await,
                    _ = tick.tick() => {
                        let started = Instant::now();
                        scheduler.reconcile_all().await;
                        crate::metrics::record_scheduler_tick(started.elapsed().as_secs_f64());
                    }
                }
            }
        },
    ));
    tx
}

impl Scheduler {
    /// One event off the channel, acted on.
    async fn handle(&mut self, event: SchedEvent, wakes: &mut Coalesced) {
        match event {
            SchedEvent::WatchdogRelaunch(id) => {
                self.spawn_failures.remove(&id);
            }
            SchedEvent::TaskChanged(id) => self.reconcile(Target::Task(&id)).await,
            SchedEvent::GoalChanged(id) => self.reconcile(Target::Goal(&id)).await,
            SchedEvent::PullRequestChanged(id) => self.reconcile_pull_request(&id).await,
            SchedEvent::FullReconcile => self.reconcile_all().await,
            SchedEvent::FullReconcileAt(now) => self.reconcile_all_at(now).await,
            SchedEvent::GoalDoneRepeatDueForTest => self.goal_done_repeat = Duration::ZERO,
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
                let _ = done.send(());
            }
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

/// What one pass of reconciliation is about.
///
/// The two are one pass with a different subject — read the entity, work out
/// what it wants, act — so they share the one entry point rather than a
/// logging wrapper each.
#[derive(Clone, Copy)]
enum Target<'a> {
    Goal(&'a str),
    Task(&'a str),
}

impl Scheduler {
    /// Hand `text` to a session's agent as a `session/prompt` (021): sent at
    /// once when the agent is between turns, and queued in order behind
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

    /// [`Self::hand_prompt`] for a goal's own attention briefing (031),
    /// tagged with the failed tasks it names so the turn that answers it
    /// can confirm exactly those once it ends, through the ACP driver —
    /// never from an ambient session status.
    fn hand_goal_attention(
        &mut self,
        session: &AgentSession,
        text: String,
        goal_id: &str,
        failed_tasks: Vec<(String, String)>,
    ) -> bool {
        let handed = self.launcher.acp.send_goal_attention(
            &session.id,
            text,
            goal_id.to_string(),
            failed_tasks,
        );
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

    /// One reconciliation, with nowhere to hand an error: the event loop and
    /// the tick are the only callers, and what they do about a failure is say
    /// so — and, for a task, count it against the spawn-retry budget, since a
    /// task whose agent will not start is what that budget is for. A goal
    /// spends the same budget on its orchestrator, but counts it where the
    /// spawn fails rather than here: a goal reconciliation has other ways to
    /// fail — a store that would not answer, a nudge that went nowhere — and
    /// none of them says anything about whether an orchestrator can be
    /// started.
    async fn reconcile(&mut self, target: Target<'_>) {
        if let Target::Task(id) = target {
            if self
                .spawn_retry_at
                .get(id)
                .is_some_and(|retry| *retry > tokio::time::Instant::now())
            {
                return;
            }
            self.spawn_retry_at.remove(id);
        }
        let failed = match target {
            Target::Goal(id) => self.reconcile_goal(id).await.err(),
            Target::Task(id) => self.reconcile_task(id).await.err(),
        };
        let (name, id) = match target {
            Target::Goal(id) => ("scheduler_goals", id),
            Target::Task(id) => ("scheduler_tasks", id),
        };
        self.loop_pass(name, id, failed.as_ref().map(|error| format!("{error:#}")))
            .await;
        let Some(e) = failed else {
            if let Target::Task(id) = target {
                self.spawn_retry_at.remove(id);
            }
            return;
        };
        match target {
            Target::Goal(id) => {
                warn!(incident="background_loop_failed", goal = %id, error = %format!("{e:#}"), "goal reconciliation failed")
            }
            Target::Task(id) => {
                warn!(incident="background_loop_failed", task = %id, error = %format!("{e:#}"), "task reconciliation failed");
                let cost = cost_of(&e, out_of_descriptors());
                let exhausted = match cost.attempt {
                    Some(reason) => self.record_spawn_failure(id, reason).await,
                    None => false,
                };
                if !exhausted && let Some(delay) = cost.wait {
                    self.spawn_retry_at
                        .insert(id.to_string(), tokio::time::Instant::now() + delay);
                }
            }
        }
    }

    /// Kill the live sessions a filter names — all of them, or only those of
    /// one seat.
    ///
    /// Failures are logged and otherwise swallowed: reconciliation carries on
    /// for the rest of the sessions, and the next tick asks again — but a
    /// session that will not die has to be visible, or the only symptom is a
    /// machine that never sleeps.
    async fn kill_sessions(&self, filter: SessionFilter, seat: Option<Seat>, why: &str) {
        let sessions = match self.store.list_sessions(filter).await {
            Ok(sessions) => sessions,
            Err(e) => {
                warn!(error = %e, why, "listing the sessions to kill failed");
                return;
            }
        };
        for session in sessions {
            if self.launcher.acp.is_user_resumed(&session.id) {
                continue;
            }
            if seat.is_some_and(|wanted| session.seat() != Some(wanted)) {
                continue;
            }
            info!(session = %session.id, seat = ?session.seat, why, "killing session");
            if let Err(e) = self.launcher.kill_session(&session.id).await {
                warn!(session = %session.id, error = %e, "killing the session failed");
            }
        }
    }

    async fn reconcile_all(&mut self) {
        self.reconcile_all_at(Instant::now()).await;
    }

    /// Run every periodic pass, using `now` for pull-request retry waits.
    async fn reconcile_all_at(&mut self, now: Instant) {
        // The sweep is the one place that sees every session, so its count
        // decides whether the machine stays awake. `None` means the store did
        // not answer: leave the inhibition as it is rather than guess.
        if let Some(live) = self.liveness_sweep().await {
            self.sleep.set_active(self.prevent_sleep && live > 0);
        }
        if let Err(error) = self.store.maintain_watchdog_incidents().await {
            tracing::warn!(target:"ariadne_daemon::watchdog", %error,"cannot maintain watchdog incidents");
            self.store
                .watchdog_incident_code_error(Some(error.to_string()));
        }
        if let Err(error) = self.watchdog_failure_sweep().await {
            tracing::warn!(%error, "cannot sweep watchdog failures");
        }
        if let Err(error) = self.held_wait_sweep(now).await {
            tracing::warn!(%error, "cannot sweep held waits");
        }
        self.exhausted_sweep().await;
        self.auto_retry_sweep().await;
        self.reconcile_watchdog().await;
        self.tell_exhausted_notices().await;
        self.reconcile_entities().await;
        self.reconcile_pull_requests_at(now).await;
        self.stale_attention_sweep().await;
        crate::watchdog::typed::background(&self.store, "scheduler", None).await;
        let _ = crate::attention::collect(&self.store, &self.launcher).await;
    }

    /// One pass of a shared loop over one target. The loop's incident
    /// closes only when no target of the loop still fails (042 rule 91).
    async fn loop_pass(&mut self, name: &'static str, id: &str, error: Option<String>) {
        if self.loop_failures.pass(name, id, error.is_some()) {
            crate::watchdog::typed::background(&self.store, name, error).await;
        }
    }

    /// Forget the failed targets a complete sweep of the loop no longer
    /// reaches, and close the loop's incident when none is left.
    async fn loop_swept(&mut self, name: &'static str, swept: &HashSet<String>) {
        if self.loop_failures.swept(name, swept) {
            crate::watchdog::typed::background(&self.store, name, None).await;
        }
    }

    /// Every goal, and every task of the active ones, reconciled in turn.
    async fn reconcile_entities(&mut self) {
        let mut swept_tasks = HashSet::new();
        let mut tasks_complete = true;
        match self.store.tasks_without_local_goals().await {
            Ok(tasks) => {
                for task in tasks {
                    swept_tasks.insert(task.id.clone());
                    self.reconcile(Target::Task(&task.id)).await;
                }
            }
            Err(error) => {
                tasks_complete = false;
                warn!(%error, "reconcile: listing tasks without local goals failed")
            }
        }
        let goals = match self.store.list_goals(&[]).await {
            Ok(goals) => goals,
            Err(e) => {
                warn!(error = %e, "reconcile: listing goals failed");
                return;
            }
        };
        let swept_goals = goals.iter().map(|goal| goal.id.clone()).collect();
        for goal in goals {
            self.reconcile(Target::Goal(&goal.id)).await;
            if goal.status() == GoalStatus::Active {
                let tasks = match self
                    .store
                    .list_tasks(TaskFilter {
                        goal_id: Some(goal.id.clone()),
                        status: None,
                    })
                    .await
                {
                    Ok(tasks) => tasks,
                    Err(e) => {
                        tasks_complete = false;
                        warn!(goal = %goal.id, error = %e, "reconcile: listing tasks failed");
                        continue;
                    }
                };
                // Tasks with live sessions are reconciled even when
                // terminal, so a crash between merge/cancel and cleanup
                // still converges on the next tick.
                let live_task_ids: std::collections::HashSet<String> = self
                    .store
                    .list_sessions(SessionFilter {
                        goal_id: Some(goal.id.clone()),
                        live_only: true,
                        ..Default::default()
                    })
                    .await
                    .unwrap_or_default()
                    .into_iter()
                    .filter_map(|s| s.task_id)
                    .collect();
                for task in tasks {
                    if !task.status().is_terminal() || live_task_ids.contains(&task.id) {
                        swept_tasks.insert(task.id.clone());
                        self.reconcile(Target::Task(&task.id)).await;
                    }
                }
            }
        }
        self.loop_swept("scheduler_goals", &swept_goals).await;
        if tasks_complete {
            self.loop_swept("scheduler_tasks", &swept_tasks).await;
        }
    }

    /// One pass over what the session's own wakes are about: its task, or its
    /// goal where it belongs to no task.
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
        if let Err(error) = self.observe_session_failure(&session).await {
            warn!(%error, "cannot record the session incident");
        }
        let _ = self.close_scheduler_incidents(Some(&session.id)).await;
        if let Some(task) = &session.task_id {
            let _ = self.close_scheduler_incidents(Some(task)).await;
        }
        if self.launcher.acp.is_user_resumed(&session.id) {
            return;
        }
        self.auto_switch_exhausted(&session).await;
        if session.seat() == Some(Seat::Watchdog) {
            self.reconcile_watchdog().await;
            return;
        }
        match (&session.task_id, &session.goal_id, &session.pull_request_id) {
            // A request's own session is the request's to reconcile, even
            // where an operation's goal and task stand behind it (029).
            (_, _, Some(pull_request)) => self.reconcile_pull_request(pull_request).await,
            (Some(task), _, None) => self.reconcile(Target::Task(task)).await,
            (None, Some(goal_id), None) => self.reconcile(Target::Goal(goal_id)).await,
            (None, None, None) => {}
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
    /// as long as the goal lives, and the user is never told, because every
    /// alarm the sweep raises is cleared by the replacement that goes on to
    /// die the same way. So the deaths are counted against the same budget a
    /// spawn that never got off the ground spends, one per launch, and the
    /// caller says what running out of it means for the seat.
    /// `seat` names the seat the launch was for — the goal for an
    /// orchestrator, the staffed agent for a column's agent, the request for
    /// a review session — and `budget` the count it spends, which for every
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
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Cost {
    /// The attempt to count against the spawn-retry budget, and what the task
    /// will say if it was the last one, or `None` where nothing was spent.
    attempt: Option<&'static str>,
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
            true => DESCRIPTOR_LIMIT_REASON,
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct SpawnFailure {
    reason: &'static str,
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
            reason: DESCRIPTOR_LIMIT_REASON,
            retry: Some(DESCRIPTOR_RETRY),
        },
        false => SpawnFailure {
            reason: SPAWN_FAILURE_REASON,
            retry: None,
        },
    }
}

/// The targets whose last pass failed, by the shared loop that passes them.
/// The loop's incident stays open while one of them still fails.
#[derive(Default)]
struct LoopFailures(HashMap<&'static str, HashSet<String>>);

impl LoopFailures {
    /// Whether the pass goes to the loop's incident: a failure always, a
    /// success only when no target of the loop still fails.
    fn pass(&mut self, name: &'static str, id: &str, failed: bool) -> bool {
        let failing = self.0.entry(name).or_default();
        if failed {
            failing.insert(id.to_owned());
        } else {
            failing.remove(id);
        }
        failed || failing.is_empty()
    }

    /// Whether a complete sweep ends the loop's incident: it forgets the
    /// failed targets the sweep no longer reaches. An incident kept from
    /// before a restart ends with the first sweep where nothing fails.
    fn swept(&mut self, name: &'static str, swept: &HashSet<String>) -> bool {
        let failing = self.0.entry(name).or_default();
        failing.retain(|id| swept.contains(id));
        failing.is_empty()
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_loop_incident_stays_while_any_target_still_fails() {
        let mut failures = super::LoopFailures::default();
        assert!(failures.pass("loop", "a", true));
        assert!(!failures.pass("loop", "b", false));
        assert!(failures.pass("other", "b", false));
        assert!(failures.pass("loop", "a", false));
        assert!(failures.pass("loop", "a", true));
        let swept = ["a".to_owned()].into_iter().collect();
        assert!(!failures.swept("loop", &swept));
        assert!(failures.swept("loop", &Default::default()));
        assert!(super::LoopFailures::default().swept("loop", &Default::default()));
    }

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
            cost_of(&launch, false).attempt,
            Some(DESCRIPTOR_LIMIT_REASON)
        );
        // A read that could not open its file, while the machine has none to
        // spare: waited out, and no attempt spent, since no agent was asked
        // for.
        assert_eq!(cost_of(&read, true).wait, Some(DESCRIPTOR_RETRY));
        assert_eq!(
            cost_of(&read, true).attempt,
            None,
            "the store was asked, not an agent"
        );
        // The same read with descriptors to spare is the store not answering,
        // and the next wake may do better.
        assert_eq!(cost_of(&read, false).wait, None);
        assert_eq!(cost_of(&timed_out, false).wait, None);
        assert_eq!(cost_of(&timed_out, false).attempt, None);
        // And a spawn that said nothing about descriptors is named by the
        // shortage it ran into.
        assert_eq!(cost_of(&git, true).attempt, Some(DESCRIPTOR_LIMIT_REASON));
        assert_eq!(cost_of(&git, true).wait, Some(DESCRIPTOR_RETRY));
        assert_eq!(cost_of(&git, false).attempt, Some(SPAWN_FAILURE_REASON));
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
