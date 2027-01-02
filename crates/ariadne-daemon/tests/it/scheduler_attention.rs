//! What the scheduler notices about agents that stopped working.
//!
//! One clock — how long since the session was last heard from at all — and
//! one timeline on it: a nudge, then the user, then the agent killed and put
//! back on its feet. The three thresholds are the scheduler's own,
//! read from it rather than copied, so a test says "past the nudge" and means
//! whatever that is today. Every seat is under it, since every seat can go
//! quiet: the orchestrator of a fan-out step, and the agent of
//! the column a task is in — whose task carries a flag of its own next to the
//! session's. An agent that dies while its work is still going says so too,
//! rather than ending quietly.
//!
//! Only an idle agent is nudged, told to get on with the work as a prompt;
//! an agent in the middle of a turn is left alone until the thresholds
//! behind the nudge. The agents are the harness's stub, running under the
//! sessions a test seeds, and a nudge is read back from the prompts it was
//! sent.
//!
//! The scheduler is started after the seeding rather than with the harness, so
//! that the pass a test asks for is the first one over the state it just
//! wrote. The clock is moved by backdating the database columns it is read
//! from (`last_activity_at` and `launched_at`), since the store only ever
//! stamps them "now" and a threshold is minutes away.

use crate::common;

use std::ops::Deref;
#[cfg(unix)]
use std::process::Command;
use std::time::Duration;

#[cfg(unix)]
use rustix::process::{Resource, Rlimit, getrlimit, setrlimit};
use tokio::sync::mpsc::UnboundedSender;
use tracing_subscriber::layer::SubscriberExt;

use ariadne_core::flaky_test;
use ariadne_core::{Actor, AttentionReason, Landing, Seat, SessionStatus, TaskStatus};
// The watchdog's timeline and the orchestrator's budget come from the scheduler
// rather than being written down again here, so that moving a threshold moves
// the tests with it instead of leaving them backdating clocks past a number
// nothing uses any more.
use ariadne_daemon::scheduler::{
    self, QUIET_FLAG_SECS as FLAG_SECS, QUIET_NUDGE_SECS as NUDGE_SECS,
    QUIET_RELAUNCH_SECS as RELAUNCH_SECS, START_GRACE_SECS, SchedEvent,
};
use ariadne_daemon::timeouts::Timeouts;
use ariadne_store::{AgentSession, NewTaskAgent, SessionFilter, Task};

#[cfg(unix)]
use common::sh;
use common::{Harness, RUNS_OUT, TIMEOUT, eventually, harness, test_pin};

/// The budget an orchestrator spends: how many attempts starting one is
/// worth, as the scheduler has it.
const SPAWN_RETRY_BUDGET: usize = ariadne_daemon::scheduler::SPAWN_RETRY_BUDGET as usize;
/// A full reconciliation tick no test ever reaches: what a test about one
/// wake gives the scheduler, so that the tick cannot do the work the wake is
/// being watched for. Nothing waits for it, so its length costs nothing.
const NO_TICK: Duration = Duration::from_secs(3_600);
/// And a window shorter than the slowest thing a reconcile does, for the
/// test about a pass that outlives its own window: launching an agent starts
/// a process, which no machine does in ten milliseconds.
const BRIEF_WINDOW: Duration = Duration::from_millis(10);
/// How many thousand-wake batches a stream hands the scheduler before it
/// gives up on seeing a window end under it: a bound on the test rather
/// than a wait, since the stream stops the moment the window is seen to end.
const STREAM_BATCHES: usize = 1_000;
/// A tick for a test about what the liveness sweep concludes, which runs on
/// the tick and on nothing else. Short so that the sweep comes round while
/// the test watches, rather than five seconds into it; nothing the test waits
/// for is waited out on it.
const SWEEPS_SOON: Duration = Duration::from_millis(100);
#[cfg(unix)]
const DESCRIPTOR_RETRY_CHILD: &str = "ARIADNE_DESCRIPTOR_RETRY_CHILD";

/// The daemon's own log, captured for this thread while the guard lives, as
/// the daemon captures it behind `/v1/logs`. A `#[tokio::test]` runs its
/// tasks on the thread it is on, so the scheduler's lines land here too.
fn capture(h: &Harness) -> tracing::subscriber::DefaultGuard {
    tracing::subscriber::set_default(tracing_subscriber::registry().with(h.telemetry.log_layer()))
}

/// Every message the capture has recorded so far, rendered the way
/// `GET /v1/logs` would. Flushes the telemetry pipeline first, so this is
/// exact rather than a snapshot of whatever had already left the batch
/// queue.
async fn captured_messages(h: &Harness) -> Vec<String> {
    h.telemetry.flush();
    h.telemetry_store
        .read_logs(Default::default())
        .await
        .unwrap()
        .iter()
        .map(|record| ariadne_api::logs::render_message(record.body.as_deref(), &record.attributes))
        .collect()
}

/// How many passes the scheduler has run over what this session's wakes are
/// about: what the folding of those wakes is measured by, read from the line
/// `Scheduler::reconcile_session` logs.
async fn reconciles_of(h: &Harness, session: &AgentSession) -> usize {
    captured_messages(h)
        .await
        .iter()
        .filter(|message| {
            message.starts_with("reconciling what a session's wake is about")
                && message.contains(&session.id)
        })
        .count()
}

/// How many attempts at starting this task's column agent the scheduler has
/// made: what a retry held off by the descriptor delay is measured by, read
/// from the line `Scheduler::reconcile_steps` logs before each attempt. It
/// covers a resume of a row that is already there as well as a spawn that
/// writes one.
async fn agent_starts_of(h: &Harness, task: &Task) -> usize {
    captured_messages(h)
        .await
        .iter()
        .filter(|message| {
            message.starts_with("the column has no live agent, starting one")
                && message.contains(&task.id)
        })
        .count()
}

/// One daemon, one parent, and the agents a test puts under it.
///
/// Everything a test writes goes through the harness it derefs to; what this
/// adds is the parent and the subtask the watchdog is watched over, and a scheduler
/// started only once the seeding is done.
struct World {
    h: Harness,
    parent: Task,
    task: Task,
    /// The agent of the task's first column, `develop`.
    develop: String,
    /// The agent of its second column, `review`.
    review: String,
}

impl Deref for World {
    type Target = Harness;
    fn deref(&self) -> &Harness {
        &self.h
    }
}

impl World {
    /// A parent that waits for its one subtask.
    async fn active() -> World {
        World::build(harness().await).await
    }

    /// The same, where the subtask lands by a request: its last column keeps
    /// the request that the task opens.
    async fn on_pull_requests() -> World {
        let h = harness().await;
        let cast = h.active_cast_landing(Landing::Pr).await;
        World {
            develop: cast.develop().id.clone(),
            review: cast.review().id.clone(),
            h,
            parent: cast.parent,
            task: cast.task,
        }
    }

    /// The same, whose scheduler reconciles everything once, at the
    /// start, and then only what it is woken about: a test about what one
    /// wake does reads the wake's own pass, never the tick's. Its window over
    /// a session's wakes runs out, so a wake the test sends after a burst is
    /// folded into that window and answered when the window ends.
    async fn woken_only() -> World {
        let h = harness()
            .timeouts(Timeouts {
                full_reconcile: NO_TICK,
                session_wake: RUNS_OUT,
                ..Timeouts::default()
            })
            .await;
        World::build(h).await
    }

    /// A daemon that cannot start anything: the registry's agent names no
    /// executable, so every fresh session dies at the launch.
    ///
    /// What a vanished agent leaves behind is only itself visible while nothing
    /// has replaced it — a successful replacement is supposed to clear the
    /// flag — so the tests about what the sweep concluded run where no
    /// replacement can happen, and the one about the replacement runs where it
    /// can.
    async fn cannot_spawn() -> World {
        World::build(harness().cannot_spawn().await).await
    }

    async fn build(h: Harness) -> World {
        let cast = h.cast().await;
        let parent = h.activate(&cast.parent).await;
        World {
            develop: cast.develop().id.clone(),
            review: cast.review().id.clone(),
            h,
            parent,
            task: cast.task,
        }
    }

    /// The agent of column `step` on the world's task.
    async fn agent_of(&self, step: &str) -> String {
        self.store
            .list_task_agents(&self.task.id)
            .await
            .unwrap()
            .into_iter()
            .rfind(|a| a.step == step || (a.step == "develop" && step == "land"))
            .unwrap_or_else(|| panic!("the task has no agent on column {step}"))
            .id
    }

    /// Another subtask of the same parent, with the same agents behind it.
    async fn extra_task(&self, title: &str) -> Task {
        self.store
            .create_subtask(ariadne_store::NewSubtask {
                parent_id: self.parent.id.clone(),
                parent_step: None,
                unplaced: false,
                title: title.into(),
                description: "do things".into(),
                agents: vec![
                    NewTaskAgent::new("develop", ["coding"], test_pin()),
                    NewTaskAgent::new("review", ["code-review"], test_pin()),
                ],
                depends_on: vec![],
            })
            .await
            .unwrap()
    }

    /// The orchestrator of the world's parent, with a stub agent running under
    /// it, between turns.
    async fn idle_orchestrator(&self) -> AgentSession {
        let orchestrator = self.orchestrator_session(&self.parent).await;
        self.agent_runs(&orchestrator).await;
        self.set_status(&orchestrator, SessionStatus::Idle).await;
        orchestrator
    }

    /// Fail a subtask of the world's parent, as its own agent does.
    async fn fail(&self, task: &Task) {
        self.advance(task, TaskStatus::InProgress).await;
        self.store
            .transition_task(
                &task.id,
                TaskStatus::Failed,
                Actor::Agent,
                Some("the crate the task names was deleted upstream"),
                None,
            )
            .await
            .unwrap();
    }

    /// The transition of the last failure of `task`.
    async fn failure(&self, task: &Task) -> String {
        self.store
            .latest_transition_to(&task.id, TaskStatus::Failed)
            .await
            .unwrap()
            .expect("the task failed")
    }

    /// Whether a turn of the orchestrator confirmed that failure.
    async fn told(&self, task: &Task) -> bool {
        let failure = self.failure(task).await;
        self.store
            .subtask_failure_told(&task.id, &failure)
            .await
            .unwrap()
    }

    /// How many times `orchestrator` was told that `task` failed.
    fn news(&self, orchestrator: &AgentSession, task: &Task) -> usize {
        self.prompted(orchestrator)
            .matches(&format!(
                "The subtask \"{}\" ({}) failed.",
                task.title, task.id
            ))
            .count()
    }

    /// How many times `orchestrator` was told that a subtask went quiet.
    fn quiet_news(&self, orchestrator: &AgentSession) -> usize {
        self.prompted(orchestrator)
            .matches("has gone quiet")
            .count()
    }

    /// The develop agent of a task walked to `status`, with a stub agent
    /// running under it: the opening most of these tests share.
    async fn agent_on(&self, task: &Task, status: TaskStatus) -> AgentSession {
        self.advance(task, status).await;
        if status == TaskStatus::InProgress {
            // Briefed already: what the watchdog watches is the silence
            // after the column's briefing, not the briefing itself.
            self.briefed(task).await;
        }
        let develop = self.develop_of(task).await;
        let session = self.session(task, Seat::Agent, &develop).await;
        self.agent_runs(&session).await;
        session
    }

    /// The develop agent of a task whose column moved on to `review`: an
    /// agent nothing is waiting on any more, with a stub running under it.
    async fn agent_left_behind(&self, task: &Task) -> AgentSession {
        self.advance_to(task, "review").await;
        self.briefed(task).await;
        let develop = self.develop_of(task).await;
        let session = self.session(task, Seat::Agent, &develop).await;
        self.agent_runs(&session).await;
        session
    }

    /// The develop agent of `task`, which is this world's own on its own
    /// task and another task's own on that one.
    async fn develop_of(&self, task: &Task) -> String {
        self.store
            .list_task_agents(&task.id)
            .await
            .unwrap()
            .into_iter()
            .find(|a| a.step == "develop")
            .expect("a task has a develop column")
            .id
    }

    /// The scheduler, started over everything seeded so far. Its first tick is
    /// immediate, so a test that only needs the sweep need send nothing.
    fn scheduler(&self) -> Sched {
        Sched(scheduler::start(
            self.store.clone(),
            self.launcher.clone(),
            false,
            self.timeouts,
        ))
    }
}

/// The scheduler's event channel, addressed the way the HTTP layer addresses
/// it.
struct Sched(UnboundedSender<SchedEvent>);

impl Sched {
    fn task(&self, task: &Task) {
        self.0
            .send(SchedEvent::TaskChanged(task.id.clone()))
            .unwrap();
    }

    fn parent(&self, parent: &Task) {
        self.0
            .send(SchedEvent::TaskChanged(parent.id.clone()))
            .unwrap();
    }

    /// One wake about a session, as the ACP runtime sends for every event an
    /// agent reports.
    fn session(&self, session: &AgentSession) {
        self.0
            .send(SchedEvent::SessionEvent(session.id.clone()))
            .unwrap();
    }

    /// Report a launch ending after its successor has already started.
    fn ended(&self, session: &AgentSession, launch_id: &str) {
        self.0
            .send(SchedEvent::SessionEnded {
                session_id: session.id.clone(),
                launch_id: launch_id.to_string(),
            })
            .unwrap();
    }

    /// Block until every event sent so far has been reconciled to
    /// completion — see [`ariadne_daemon::scheduler::flush_for_test`].
    async fn flush(&self) {
        ariadne_daemon::scheduler::flush_for_test(&self.0).await;
    }
}

/// The agent's resume template, rendered for the world's task on its first
/// column: the words the daemon nudges an idle column agent with.
const RESUME: &str = "Not a new request: continue \"task\" at Develop. Check if the work is done. Make the call that ends the column, or go on. Write no reply about this nudge.";

// -- the timeline -----------------------------------------------------------

/// The agent of a later column is watched the same way once its column is
/// the task's.
#[tokio::test]
async fn a_review_column_agent_idle_past_the_threshold_is_raised_on_its_session() {
    let w = World::active().await;
    w.advance_to(&w.task, "review").await;
    let session = w.session(&w.task, Seat::Agent, &w.review).await;
    w.agent_runs(&session).await;
    w.idle_for(&session, NUDGE_SECS + 60).await;

    let sched = w.scheduler();
    sched.task(&w.task);
    eventually(TIMEOUT, "the review agent to be nudged", async || {
        w.nudged(&session).await
    })
    .await;
    w.idle_for(&session, FLAG_SECS + 60).await;
    sched.task(&w.task);
    eventually(TIMEOUT, "the review agent to be raised", async || {
        w.attention(&session).await == Some(AttentionReason::Stalled)
    })
    .await;
}

/// The current column's agent keeps its task-level flag, and says it on its
/// session too.
#[tokio::test]
async fn a_step_agent_stall_flags_the_task_and_its_session() {
    let w = World::active().await;
    let session = w.agent_on(&w.task, TaskStatus::InProgress).await;
    w.idle_for(&session, NUDGE_SECS + 60).await;

    let sched = w.scheduler();
    sched.task(&w.task);
    eventually(TIMEOUT, "the agent to be nudged", async || {
        w.nudged(&session).await
    })
    .await;
    w.idle_for(&session, FLAG_SECS + 60).await;
    sched.task(&w.task);
    eventually(TIMEOUT, "the task to be flagged", async || {
        w.store.get_task(&w.task.id).await.unwrap().is_stalled()
    })
    .await;
    assert_eq!(
        w.attention(&session).await,
        Some(AttentionReason::Stalled),
        "and the session carries the reason as well"
    );
}

/// One nudge per situation, however many passes see the same silence. The
/// agent has been told; what follows a nudge nobody acts on is the user, not
/// another copy of the same words.
#[tokio::test]
async fn an_idle_agent_is_nudged_once_for_the_situation_it_went_quiet_in() {
    let w = World::active().await;
    let session = w.agent_on(&w.task, TaskStatus::InProgress).await;
    w.idle_for(&session, NUDGE_SECS + 60).await;

    let sched = w.scheduler();
    sched.task(&w.task);
    eventually(TIMEOUT, "the author to be nudged", async || {
        w.nudged(&session).await
    })
    .await;
    let nudged = w.prompts_to(&session).len();

    // A second task's agent, quiet in the same way from now on: its nudge is
    // what says the passes the first one went through are over.
    let control_task = w.extra_task("control").await;
    let control = w.agent_on(&control_task, TaskStatus::InProgress).await;
    w.idle_for(&control, NUDGE_SECS + 60).await;
    // And the first one is as quiet as ever, still in the situation it was
    // nudged for.
    w.idle_for(&session, NUDGE_SECS + 120).await;
    for _ in 0..2 {
        sched.task(&w.task);
        sched.task(&control_task);
        eventually(TIMEOUT, "the other agent to be nudged", async || {
            !w.prompts_to(&control).is_empty()
        })
        .await;
    }

    assert_eq!(
        w.prompts_to(&session).len(),
        nudged,
        "nothing more was sent to an agent that has already been nudged"
    );
    assert_eq!(
        w.attention(&session).await,
        None,
        "and the escalation behind the nudge is the next threshold's, not this pass's"
    );
}

/// An agent waiting on a person is blocked, not stalled: the answer it waits
/// on is the person's to give, so it is left alone, flag and all.
#[tokio::test]
async fn a_session_waiting_on_a_person_is_never_nudged() {
    let w = World::active().await;
    let session = w.agent_on(&w.task, TaskStatus::InProgress).await;
    w.idle_for(&session, NUDGE_SECS + 60).await;
    w.raise(&session, AttentionReason::WaitingPermission).await;
    // A second task, idle in exactly the same way but blocked on nothing: its
    // nudge is what says the pass the blocked one went through is over.
    let control_task = w.extra_task("control").await;
    let control = w.agent_on(&control_task, TaskStatus::InProgress).await;
    w.idle_for(&control, NUDGE_SECS + 60).await;

    let sched = w.scheduler();
    sched.task(&w.task);
    sched.task(&control_task);
    eventually(TIMEOUT, "the unblocked author to be nudged", async || {
        !w.prompts_to(&control).is_empty()
    })
    .await;

    assert_eq!(
        w.prompts_to(&session).len(),
        0,
        "nothing is sent to an agent that is asking the user something"
    );
    assert_eq!(
        w.attention(&session).await,
        Some(AttentionReason::WaitingPermission),
        "and the reason it is waiting is not overwritten with a stall"
    );
    assert!(
        !w.store.get_task(&w.task.id).await.unwrap().is_stalled(),
        "nor is the task escalated behind it"
    );
}

/// An agent in the middle of a turn is left alone at the first threshold: a
/// nudge would only queue behind the turn it is in. A turn that never ends is
/// what the thresholds behind the nudge are for.
#[tokio::test]
async fn an_agent_in_the_middle_of_a_turn_is_not_nudged() {
    let w = World::active().await;
    // The agent holds the turn it is handed open until the test ends.
    let hold = w.dir.path().join("held-turn");
    let mut script = common::acp::script();
    script["prompts"] =
        serde_json::json!([{"wait_for": hold.display().to_string(), "updates": []}]);
    w.agent.reprogram(script);
    let session = w.agent_on(&w.task, TaskStatus::InProgress).await;
    w.launcher
        .acp
        .send_prompt(&session.id, "Work on it.".into())
        .unwrap();
    eventually(TIMEOUT, "the agent inside its turn", async || {
        hold.with_extension("reached").exists()
    })
    .await;
    w.launched_ago(&session, NUDGE_SECS + 60).await;

    // A second task's author, idle in the same silence: its nudge is what
    // says the pass the working one went through is over.
    let control_task = w.extra_task("control").await;
    let control = w.agent_on(&control_task, TaskStatus::InProgress).await;
    w.idle_for(&control, NUDGE_SECS + 60).await;

    let sched = w.scheduler();
    sched.task(&w.task);
    sched.task(&control_task);
    eventually(TIMEOUT, "the idle author to be nudged", async || {
        !w.prompts_to(&control).is_empty()
    })
    .await;

    assert_eq!(
        w.prompts_to(&session).len(),
        1,
        "nothing more is sent to an agent that is working"
    );
    assert_eq!(
        w.attention(&session).await,
        None,
        "nor is it raised for the user this early"
    );
}

/// An agent waiting on its own question (acp-runtime) waits on a person:
/// however long it is silent, no watchdog nudges it, flags it or relaunches it.
#[tokio::test]
async fn an_agent_waiting_on_its_question_is_left_alone() {
    let w = World::active().await;
    let mut script = common::acp::script();
    script["prompts"] = serde_json::json!([{
        "elicitation": {"message": "Which base branch?",
                        "requestedSchema": {"type": "object", "properties": {
                            "base": {"type": "string"}}}},
        "updates": [],
    }]);
    w.agent.reprogram(script);
    let session = w.agent_on(&w.task, TaskStatus::InProgress).await;
    w.launcher
        .acp
        .send_prompt(&session.id, "Work on it.".into())
        .unwrap();
    eventually(TIMEOUT, "the agent to ask its question", async || {
        !w.launcher.acp.open_questions(&session.id).await.is_empty()
    })
    .await;
    w.launched_ago(&session, RELAUNCH_SECS + 60).await;
    let launched = w.launched_at(&session).await;

    // A second task's author, idle in the same silence: its nudge is what
    // says the pass the asking one went through is over.
    let control_task = w.extra_task("control").await;
    let control = w.agent_on(&control_task, TaskStatus::InProgress).await;
    w.idle_for(&control, NUDGE_SECS + 60).await;

    let sched = w.scheduler();
    sched.task(&w.task);
    sched.task(&control_task);
    eventually(TIMEOUT, "the idle author to be nudged", async || {
        !w.prompts_to(&control).is_empty()
    })
    .await;

    assert_eq!(
        w.prompts_to(&session).len(),
        1,
        "the asking agent was nudged"
    );
    assert_eq!(
        w.attention(&session).await,
        None,
        "the asking agent was flagged"
    );
    assert_eq!(
        w.launched_at(&session).await,
        launched,
        "the asking agent was relaunched"
    );
    assert_eq!(w.launcher.acp.open_questions(&session.id).await.len(), 1);
}

/// An agent that came up and was never handed a prompt reads `running` from
/// its `session_start`, but it is between turns: past the first threshold it
/// is nudged like any idle agent, rather than left until the relaunch.
#[tokio::test]
async fn an_agent_up_and_never_prompted_is_nudged() {
    let w = World::active().await;
    let session = w.agent_on(&w.task, TaskStatus::InProgress).await;
    w.launched_ago(&session, NUDGE_SECS + 60).await;

    let sched = w.scheduler();
    sched.task(&w.task);
    eventually(TIMEOUT, "the agent to be nudged", async || {
        !w.prompts_to(&session).is_empty()
    })
    .await;

    assert!(
        w.prompted(&session).contains(RESUME),
        "{}",
        w.prompted(&session)
    );
    assert_eq!(w.attention(&session).await, None);
}

/// An agent that reported an error is already asking for the user by name.
/// A failed turn is reported as `session.error`, and the ingest leaves the
/// session running with the error raised — which is not a reason the user is
/// better off hearing as a stall.
#[tokio::test]
async fn an_agent_that_reported_an_error_is_left_alone() {
    let w = World::active().await;
    let errored = w.agent_on(&w.task, TaskStatus::InProgress).await;
    w.launched_ago(&errored, RELAUNCH_SECS + 60).await;
    w.raise(&errored, AttentionReason::AgentError).await;
    // And an agent whose silence nothing explains, whose flag says the passes
    // are over.
    let control_task = w.extra_task("control").await;
    let control = w.agent_on(&control_task, TaskStatus::InProgress).await;
    w.launched_ago(&control, FLAG_SECS + 60).await;

    let launched = w.launched_at(&errored).await;
    let sched = w.scheduler();
    sched.task(&w.task);
    sched.task(&control_task);
    eventually(TIMEOUT, "the silent agent to be raised", async || {
        w.attention(&control).await == Some(AttentionReason::Stalled)
    })
    .await;

    assert_eq!(
        w.prompts_to(&errored).len(),
        0,
        "nothing is sent to an agent whose turn failed"
    );
    assert_eq!(
        w.attention(&errored).await,
        Some(AttentionReason::AgentError),
        "what it reported is not overwritten with a stall"
    );
    assert_eq!(
        w.launched_at(&errored).await,
        launched,
        "and its agent is not killed out from under the failure"
    );
}

// -- the sweep --------------------------------------------------------------

/// An agent that vanished while its work was still going is not a session
/// that finished: it is an agent the user has lost, and it says so until something
/// puts it back — whatever the agent happened to be asking when it went, since
/// what the user has to know is that the work lost its agent.
///
/// An orchestrator, so that nothing but the sweep is under test: the task's own
/// reconciliation cannot start a replacement here (the repository is not a git
/// repository) and would have nothing to say about attention if it could.
#[tokio::test]
async fn a_vanished_agent_with_work_still_active_is_flagged_disconnected() {
    let h = harness().cannot_spawn().await;
    let parent = h.planning_parent().await;
    // Launched and running in the database, with no agent process under it.
    // Launched rather than merely written, since a row whose start is still
    // in front of it has no agent yet for reasons that are nobody's alarm —
    // which is the grace window's own test below. And heard from since that
    // launch, because an agent that had been working and lost its process is
    // what this is about: one that came up and was never heard from at all is
    // a death on arrival, which the task reads as a launch of its own that
    // failed (scheduler-attention-and-watchdogs, "Death on arrival").
    let session = h.orchestrator_session(&parent).await;
    h.launched_ago(&session, 60).await;
    h.store.touch_session(&session.id).await.unwrap();
    // And a second one that was sitting on a question that died with it.
    let on_a_prompt = h.orchestrator_session(&parent).await;
    h.launched_ago(&on_a_prompt, 60).await;
    h.store.touch_session(&on_a_prompt.id).await.unwrap();
    h.raise(&on_a_prompt, AttentionReason::WaitingPermission)
        .await;

    // The sweep runs on the tick, and the first tick is immediate.
    let sched = Sched(scheduler::start(
        h.store.clone(),
        h.launcher.clone(),
        false,
        h.timeouts,
    ));
    for vanished in [&session, &on_a_prompt] {
        eventually(TIMEOUT, "the vanished session to be swept", async || {
            h.attention(vanished).await == Some(AttentionReason::Disconnected)
        })
        .await;
        assert_eq!(
            h.session_status(vanished).await,
            SessionStatus::Exited,
            "the session is retired as well as raised"
        );
    }

    // And it stays raised: a session that ended needing attention keeps the
    // reason until it is resumed or replaced. Flushed rather than waited
    // out, so the pass this send started is known done, not merely likely.
    sched.parent(&parent);
    sched.flush().await;
    assert_eq!(
        h.attention(&session).await,
        Some(AttentionReason::Disconnected),
        "the flag outlives the session's own status"
    );
}

/// The current column's agent of an active task with no live session is
/// resumed blind, and when even that cannot get off the ground the session it
/// tried to bring back is the thing the user has to look at.
#[tokio::test]
async fn a_step_agent_that_cannot_be_resumed_is_flagged_disconnected() {
    let w = World::cannot_spawn().await;
    w.advance(&w.task, TaskStatus::InProgress).await;
    // Ended, with no agent conversation to resume and no git repository to
    // spawn a fresh one in: the resume attempt cannot succeed.
    let session = w.session(&w.task, Seat::Agent, &w.develop).await;
    w.set_status(&session, SessionStatus::Exited).await;

    let sched = w.scheduler();
    sched.task(&w.task);
    eventually(TIMEOUT, "the failed resume to be raised", async || {
        w.attention(&session).await == Some(AttentionReason::Disconnected)
    })
    .await;
}

/// An agent going away when nobody is waiting on it is just a session
/// ending: the develop agent of a task that moved on to its review column is
/// finished however long that column runs on, and a cancelled task is owed
/// nothing at all. Both are retired, and neither is raised.
#[tokio::test]
async fn a_vanished_agent_nobody_is_waiting_on_is_not_raised() {
    let w = World::active().await;
    w.advance_to(&w.task, "review").await;
    let in_review = w.store.get_task(&w.task.id).await.unwrap();
    let left_behind = w.session(&in_review, Seat::Agent, &w.develop).await;

    let cancelled_task = w.extra_task("cancelled").await;
    let cancelled = w.session(&cancelled_task, Seat::Agent, &w.develop).await;
    w.store
        .transition_task(
            &cancelled_task.id,
            TaskStatus::Cancelled,
            Actor::User,
            None,
            None,
        )
        .await
        .unwrap();

    // Both had launched and were running when their agents went: a session
    // still starting is inside the sweep's grace window, and left alone
    // whoever it belongs to.
    for gone in [&left_behind, &cancelled] {
        w.launched_ago(gone, 60).await;
    }

    let sched = w.scheduler();
    for gone in [&left_behind, &cancelled] {
        eventually(TIMEOUT, "the vanished session to be retired", async || {
            w.session_status(gone).await == SessionStatus::Exited
        })
        .await;
    }
    // The retirement just observed is the sweep's own write; the rest of
    // that same pass — whatever else it had to say about them — is only
    // known done once a flush sent after it is answered.
    sched.flush().await;
    let task = w.store.get_task(&in_review.id).await.unwrap();
    assert_eq!(
        (task.status(), task.step.as_deref()),
        (TaskStatus::InProgress, Some("review")),
        "the task is still in its review column, so the status is not what makes this quiet"
    );
    for gone in [&left_behind, &cancelled] {
        assert_eq!(
            w.attention(gone).await,
            None,
            "nothing is waiting on this agent, so nobody has to be told"
        );
    }
}

/// A replacement is a recovery too: the session a fresh spawn supersedes stops
/// asking for the user, but only once the replacement is actually up.
#[tokio::test]
async fn a_superseded_session_drops_its_attention_when_the_replacement_starts() {
    let h = harness().await;
    let parent = h.planning_parent().await;
    // The orchestrator cwd has to exist for the spawn to get off the ground.
    std::fs::create_dir_all(h.dir.path().join("repo")).unwrap();
    let session = h.orchestrator_session(&parent).await;
    h.set_status(&session, SessionStatus::Exited).await;
    h.raise(&session, AttentionReason::Disconnected).await;

    // Nothing live for the task, so reconciliation starts a new orchestrator.
    let sched = Sched(scheduler::start(
        h.store.clone(),
        h.launcher.clone(),
        false,
        h.timeouts,
    ));
    sched.parent(&parent);
    eventually(
        TIMEOUT,
        "the replacement orchestrator to be running",
        async || {
            h.store
                .list_sessions(SessionFilter {
                    task_id: Some(parent.id.clone()),
                    live_only: true,
                    ..Default::default()
                })
                .await
                .unwrap()
                .iter()
                .any(|s| s.id != session.id)
        },
    )
    .await;
    eventually(TIMEOUT, "the superseded session to be let go", async || {
        h.attention(&session).await.is_none()
    })
    .await;
}

/// A daemon restart takes every agent down, and the orchestrator it takes
/// down is the one that holds the plan. So a task whose orchestrator left a
/// conversation behind gets that orchestrator back — the same row, resumed on
/// that conversation — rather than a new one started from the briefing, and
/// a new row beside it on every restart.
#[tokio::test]
async fn an_orchestrator_whose_agent_went_away_is_resumed_in_its_own_row() {
    let h = harness().await;
    let parent = h.planning_parent().await;
    std::fs::create_dir_all(h.dir.path().join("repo")).unwrap();
    let session = h.orchestrator_session(&parent).await;
    h.seed_conversation(&session.id, "uuid-1234").await;
    h.set_status(&session, SessionStatus::Exited).await;
    h.raise(&session, AttentionReason::Disconnected).await;

    let sched = Sched(scheduler::start(
        h.store.clone(),
        h.launcher.clone(),
        false,
        h.timeouts,
    ));
    sched.parent(&parent);
    // Waited for through the agent rather than the row's own status: a resume
    // writes the row back into `starting` and names its launch before the
    // process exists, so a read taken on the status alone catches the
    // orchestrator on its way up — with the launch this test reads below not
    // written yet.
    eventually(
        TIMEOUT,
        "the orchestrator to be running again",
        async || h.relaunched(&session, &None).await,
    )
    .await;

    let rows = h.sessions_of(&parent.id).await;
    assert_eq!(rows.len(), 1, "one task, one orchestrator: {rows:?}");
    let launch = h.launch_file(&session.id).expect("a launch file");
    assert_eq!(
        launch.resume_session_id.as_deref(),
        Some("uuid-1234"),
        "on the conversation it left behind"
    );
    assert_eq!(h.attention(&session).await, None, "and the alarm is down");
}

/// The orchestrator of a waiting task that hangs in a turn after every
/// relaunch is given up on. The task does not fail: it keeps its wait, its
/// agent stays where it is, and one item says what happened
/// (scheduler-attention-and-watchdogs, "Given-up orchestrator of a waiting
/// task").
#[tokio::test]
async fn an_orchestrator_that_wedges_after_every_relaunch_is_given_up_on_and_its_task_waits() {
    let w = World::woken_only().await;
    // The first turn of each launch waits for a file that nobody writes.
    let mut script = common::acp::script();
    script["prompts"] = serde_json::json!([{
        "wait_for": w.at("never").display().to_string(),
        "updates": [],
        "stop_reason": "end_turn",
    }]);
    // Each relaunch opens the conversation again.
    script["stored_sessions"] = serde_json::json!(["stub-session"]);
    w.agent.reprogram(script);
    let _author = w.agent_on(&w.task, TaskStatus::InProgress).await;
    let session = w.orchestrator_session(&w.parent).await;
    w.agent_runs(&session).await;
    w.launcher
        .acp
        .send_prompt(&session.id, "How is the work?".into())
        .unwrap();
    let in_turn = async |prompts: usize| {
        eventually(TIMEOUT, "the turn to hang", async || {
            w.prompts_to(&session).len() == prompts
                && w.session_status(&session).await == SessionStatus::Running
        })
        .await;
    };
    in_turn(1).await;
    let given_up = async || {
        w.store
            .task_orchestrator_given_up(&w.parent.id)
            .await
            .unwrap()
    };

    // Two relaunches out of the budget of three, each one wedging again.
    let sched = w.scheduler();
    for relaunch in 1..=2 {
        assert_eq!(given_up().await, None, "a relaunch is still being tried");
        w.launched_ago(&session, RELAUNCH_SECS + 60).await;
        let launched = w.launched_at(&session).await;
        sched.parent(&w.parent);
        eventually(TIMEOUT, &format!("relaunch {relaunch}"), async || {
            w.launched_at(&session).await != launched
        })
        .await;
        in_turn(1 + relaunch).await;
    }

    // And it wedges once more: the budget runs out.
    w.launched_ago(&session, RELAUNCH_SECS + 60).await;
    sched.parent(&w.parent);
    eventually(TIMEOUT, "the orchestrator to be given up on", async || {
        given_up().await.is_some()
    })
    .await;
    let mark = given_up().await;
    assert!(mark.as_ref().unwrap().1, "it ran, and stopped answering");
    let list: ariadne_api::attention::AttentionListDto = w.get("/v1/attention").await;
    assert_eq!(list.items.len(), 1, "{:?}", list.items);
    let item = &list.items[0];
    assert_eq!(item.reason, ariadne_api::attention::AttentionCause::Unknown);
    assert_eq!(item.affected[0].id, w.parent.id);
    assert!(
        item.summary
            .contains("stopped answering after 2 relaunches"),
        "{}",
        item.summary
    );

    // The session that is still silent is no sign of life: the mark and the
    // item stay as they are, and the agent is left in place.
    for _ in 0..2 {
        sched.parent(&w.parent);
        sched.flush().await;
    }
    assert_eq!(given_up().await, mark);
    let still: ariadne_api::attention::AttentionListDto = w.get("/v1/attention").await;
    assert_eq!(still.items, list.items, "the item does not flap");
    assert!(w.agent_is_running(&session));
    let parent = w.store.get_task(&w.parent.id).await.unwrap();
    assert!(parent.waits_for_subtasks());
    assert_eq!(w.status(&w.task.id).await, TaskStatus::InProgress);

    // What the agent reports after the mark takes it down (needs-attention,
    // "Clear of the give-up mark").
    w.store.touch_session(&session.id).await.unwrap();
    sched.parent(&w.parent);
    eventually(TIMEOUT, "the mark to go", async || {
        given_up().await.is_none()
    })
    .await;
}

/// Resuming an agent is the recovery: whatever it needed the user for goes
/// with the relaunch, so a session that came back drops off the attention
/// list.
#[tokio::test]
async fn resuming_a_session_clears_its_attention() {
    let w = World::active().await;
    let session = w.session(&w.task, Seat::Agent, &w.develop).await;
    w.make_resumable(&w.task, &session).await;
    w.set_status(&session, SessionStatus::Exited).await;
    w.raise(&session, AttentionReason::Disconnected).await;

    let resumed = w
        .resume_agent(&w.task, "develop", "Continue where you left off.")
        .await
        .unwrap();

    assert_eq!(resumed.id, session.id, "the same session, put back on air");
    assert_eq!(
        resumed.attention_reason(),
        None,
        "an agent that is running again needs nobody"
    );
    assert_eq!(resumed.attention_since, None);
}

/// A flag raised by an agent event is only ever taken down by another one, and
/// a session waiting on an answer reports nothing: the sweep is what lets go of
/// an agent that was blocked on a permission prompt when its task moved on
/// to its next column — and only then. An agent the work is still waiting on
/// keeps its flag, down to the moment it went up, since how long it has been
/// stuck is the half of it the user acts on.
#[tokio::test]
async fn the_sweep_lets_go_of_a_blocked_agent_only_once_its_work_moved_on() {
    let w = World::cannot_spawn().await;
    let session = w.agent_on(&w.task, TaskStatus::InProgress).await;
    w.raise(&session, AttentionReason::WaitingPermission).await;
    let raised_at = w
        .store
        .get_session(&session.id)
        .await
        .unwrap()
        .attention_since;

    // A second develop agent, blocked in exactly the same way but on a task
    // that has gone to its review column: whatever the prompt was about, it
    // got past it and completed its step, and nothing more will ever be
    // reported on that session.
    let handed_over = w.extra_task("in review").await;
    let control = w.agent_left_behind(&handed_over).await;
    w.raise(&control, AttentionReason::WaitingPermission).await;

    // The sweep runs on the tick, and the first tick is immediate.
    let _sched = w.scheduler();
    eventually(TIMEOUT, "the finished agent to be let go", async || {
        w.attention(&control).await.is_none()
    })
    .await;

    let kept = w.store.get_session(&session.id).await.unwrap();
    assert_eq!(
        kept.attention_reason(),
        Some(AttentionReason::WaitingPermission),
        "the work is still this agent's, so what it is waiting on stands"
    );
    assert_eq!(
        kept.attention_since, raised_at,
        "and how long it has been waiting is not reset under it"
    );
}

/// A prompt is a question to a live agent: nobody can answer one on a
/// session that has ended, so retiring a session takes what it was waiting on
/// with it. Every seat, and every one of them with its work still owed —
/// which is exactly when nothing else would take the flag down.
#[tokio::test]
async fn a_prompt_flag_does_not_outlive_the_session_it_was_raised_on() {
    /// Flag a session, retire it, and say what it is left carrying.
    async fn retire_on(
        h: &Harness,
        session: &AgentSession,
        reason: AttentionReason,
    ) -> Option<AttentionReason> {
        h.raise(session, reason).await;
        h.set_status(session, SessionStatus::Exited).await;
        let ended = h.store.get_session(&session.id).await.unwrap();
        assert_eq!(ended.attention_since, None, "and the clock under it");
        ended.attention_reason()
    }

    // One parent, before and after the pass, so every seat is retired in
    // the state its own work is still going in.
    let h = harness().await;
    let cast = h.cast().await;
    let orchestrator_session = h.orchestrator_session(&cast.parent).await;
    assert_eq!(
        retire_on(&h, &orchestrator_session, AttentionReason::WaitingInput).await,
        None,
        "the orchestrator has still to pass its step, and is waiting on nobody"
    );

    let parent = h.activate(&cast.parent).await;
    h.advance(&cast.task, TaskStatus::InProgress).await;
    let author_session = h.session(&cast.task, Seat::Agent, &cast.develop().id).await;
    let review = h
        .task_on(&parent, &cast.repo, "in review", test_pin())
        .await;
    h.advance_to(&review, "review").await;
    let reviewer_session = h.session(&review, Seat::Agent, &cast.review().id).await;

    assert_eq!(
        retire_on(&h, &author_session, AttentionReason::WaitingPermission).await,
        None,
        "nor is the author of a task still in progress"
    );
    assert_eq!(
        retire_on(&h, &reviewer_session, AttentionReason::WaitingPermission).await,
        None,
        "nor the reviewer of a round it has not voted in"
    );
}

/// Rows that were already stale when the daemon started are healed by the
/// first sweep — and only the ones that are nonsense: a session that ended
/// reporting an error, or having stalled, ended carrying something true.
#[tokio::test]
async fn a_stale_prompt_flag_from_before_the_daemon_started_is_swept_up() {
    let h = harness().cannot_spawn().await;
    let parent = h.planning_parent().await;

    // Written the way an older daemon left them: ended, and still saying they
    // are waiting on somebody.
    let mut sessions = Vec::new();
    for reason in [
        AttentionReason::WaitingInput,
        AttentionReason::AgentError,
        AttentionReason::Stalled,
    ] {
        let session = h.orchestrator_session(&parent).await;
        h.set_status(&session, SessionStatus::Exited).await;
        h.stale_attention(&session, reason).await;
        sessions.push(session);
    }

    // The sweep runs on the tick, and the first tick is immediate.
    let _sched = scheduler::start(h.store.clone(), h.launcher.clone(), false, h.timeouts);
    eventually(TIMEOUT, "the stale prompt flag to be dropped", async || {
        h.attention(&sessions[0]).await.is_none()
    })
    .await;
    assert_eq!(
        h.attention(&sessions[1]).await,
        Some(AttentionReason::AgentError),
        "an error the agent reported before it died is still worth reading"
    );
    assert_eq!(
        h.attention(&sessions[2]).await,
        Some(AttentionReason::Stalled),
        "and so is the stall it ended in"
    );
}

/// A session on its way up has no agent yet, and that is not an agent that
/// vanished. The row goes into `starting` before its agent exists — a spawn
/// writes it before it launches, and a resume from the API takes the old
/// agent down before the new one is up — so a sweep landing in that window
/// used to retire a session that was coming back and raise `disconnected` on
/// it: an alarm that took itself down again on the agent's first event,
/// having flashed on the strip and over SSE in between. A start older than
/// the window is a launch that is not coming, and is swept as ever.
#[tokio::test]
async fn a_starting_session_is_swept_only_once_its_grace_window_has_run_out() {
    let w = World::cannot_spawn().await;
    w.advance(&w.task, TaskStatus::InProgress).await;
    // Two sessions of the column's agent with no process between them, and
    // nothing but the age of their start to tell them apart.
    let coming_up = w.session(&w.task, Seat::Agent, &w.develop).await;
    let never_came_up = w.session(&w.task, Seat::Agent, &w.develop).await;
    w.starting_for(&never_came_up, START_GRACE_SECS + 60).await;

    // The sweep runs on the tick, and the first tick is immediate.
    let _sched = w.scheduler();
    eventually(
        TIMEOUT,
        "the launch that never arrived to be swept",
        async || w.attention(&never_came_up).await == Some(AttentionReason::Disconnected),
    )
    .await;
    assert_eq!(
        w.session_status(&never_came_up).await,
        SessionStatus::Exited,
        "a session that has been starting for longer than the window is retired"
    );
    assert_eq!(
        w.session_status(&coming_up).await,
        SessionStatus::Starting,
        "and one whose row was written a moment ago is left where it is"
    );
    assert_eq!(
        w.attention(&coming_up).await,
        None,
        "with nothing raised on it: it has not failed to do anything yet"
    );
}

// -- ended tasks ------------------------------------------------------------

/// A task that ended owns nothing live, and the scheduler keeps it that way on
/// every pass rather than only on the way in.
///
/// The kill that runs at the transition is a one-off: a `resume` landing just
/// after it puts an agent back under a task with no work left, where it sits
/// for ever holding the machine awake. So the pass of an ended task kills it,
/// and does nothing where no session is live.
#[tokio::test]
async fn a_session_that_outlived_its_ended_task_is_killed() {
    let h = harness().await;
    let parent = h.planning_parent().await;
    h.cancel(&parent.id).await;
    let session = h.orchestrator_session(&parent).await;
    h.agent_runs(&session).await;

    let sched = Sched(scheduler::start(
        h.store.clone(),
        h.launcher.clone(),
        false,
        h.timeouts,
    ));
    sched.parent(&parent);
    eventually(
        TIMEOUT,
        "the leftover orchestrator to be killed",
        async || !h.session_status(&session).await.is_live(),
    )
    .await;

    // And the passes after it do nothing at all.
    let prompted = h.prompts_to(&session).len();
    for _ in 0..3 {
        sched.parent(&parent);
    }
    sched.flush().await;
    assert_eq!(h.prompts_to(&session).len(), prompted);
    assert_eq!(h.session_status(&session).await, SessionStatus::Exited);
}

/// A task nothing could be started for is a task nobody is coming back to:
/// the retry budget runs out, and the task itself says what stopped it — its
/// status, and the reason on the transition that ended it.
#[tokio::test]
async fn a_task_that_could_never_be_started_fails_with_the_reason_on_it() {
    let w = World::cannot_spawn().await;
    let sched = w.scheduler();
    eventually(TIMEOUT, "the retry budget to run out", async || {
        sched.task(&w.task);
        w.store.get_task(&w.task.id).await.unwrap().status() == TaskStatus::Failed
    })
    .await;

    // Failed once, however many passes ask about a task that has already
    // ended. Flushed rather than waited out, so every one of the sends
    // above is known reconciled before the count below is read.
    for _ in 0..3 {
        sched.task(&w.task);
    }
    sched.flush().await;
    let ended: Vec<_> = w
        .store
        .list_task_transitions(&w.task.id)
        .await
        .unwrap()
        .into_iter()
        .filter(|t| t.to_status == TaskStatus::Failed.as_str())
        .collect();
    assert_eq!(ended.len(), 1, "{ended:?}");
    assert_eq!(
        ended[0].reason.as_deref(),
        Some("the agent could not be started"),
        "the task does not say what stopped it"
    );
}

/// A descriptor shortage receives one attempt, not one attempt per adjacent
/// wake. Once descriptors return, the task still waits for the retry delay.
///
/// The attempts are counted from the line the scheduler logs before each one,
/// and what is asserted is that the adjacent wakes add none. The session rows
/// cannot carry that count: where in the launch the shortage bites is the
/// machine's to decide — the worktree git runs before the row is written, the
/// skills and the launch file after it — so an attempt leaves one row here and
/// none there, and a resume of a row that already exists leaves no new row at
/// all. The count is read twice, so the shortage's own attempt is not confused
/// with an adjacent wake's, whichever of them the machine let through.
#[tokio::test]
#[cfg(unix)]
async fn a_descriptor_shortage_does_not_spend_adjacent_retry_attempts() {
    if std::env::var_os(DESCRIPTOR_RETRY_CHILD).is_none() {
        let output = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "scheduler_attention::a_descriptor_shortage_does_not_spend_adjacent_retry_attempts",
                "--nocapture",
            ])
            .env(DESCRIPTOR_RETRY_CHILD, "1")
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "child failed:\n{}\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        return;
    }

    let h = harness()
        .timeouts(Timeouts {
            full_reconcile: NO_TICK,
            ..Timeouts::default()
        })
        .await;
    let repo = h.git_repo("repo");
    let w = World::build(h).await;
    w.advance_to(&w.task, "review").await;
    sh(&repo, &format!("git branch {}", w.task.branch));

    let original = getrlimit(Resource::Nofile);
    setrlimit(
        Resource::Nofile,
        Rlimit {
            current: Some(original.maximum.map_or(64, |maximum| maximum.min(64))),
            maximum: original.maximum,
        },
    )
    .unwrap();
    let mut held = Vec::new();
    while let Ok(file) = std::fs::File::open("/dev/null") {
        held.push(file);
    }
    // Everything the scheduler logs from here is this test's to count.
    let _capture = capture(&w);
    let sched = w.scheduler();
    sched.task(&w.task);
    sched.flush().await;
    // What the shortage itself bought: one attempt, or none where it bit
    // before the attempt was made.
    let spent = agent_starts_of(&w, &w.task).await;
    assert!(spent <= 1, "the shortage spent {spent} attempts");
    drop(held);
    setrlimit(Resource::Nofile, original).unwrap();

    for _ in 0..SPAWN_RETRY_BUDGET {
        sched.task(&w.task);
    }
    sched.flush().await;

    let reviewers: Vec<_> = w
        .store
        .list_sessions(SessionFilter {
            task_id: Some(w.task.id.clone()),
            ..Default::default()
        })
        .await
        .unwrap()
        .into_iter()
        .filter(|session| session.task_agent_id.as_deref() == Some(w.review.as_str()))
        .collect();
    assert_eq!(
        agent_starts_of(&w, &w.task).await,
        spent,
        "an adjacent wake retried the reviewer: {reviewers:#?}"
    );
    assert_eq!(
        w.store.get_task(&w.task.id).await.unwrap().status(),
        TaskStatus::InProgress,
        "adjacent wakes spent the retry budget"
    );
}

/// An agent that was heard from once and then went away is not an agent that
/// runs. Its old word used to give the task's budget back on every pass, so a
/// column's agent that could not be started again — a worktree git would not
/// move — was tried every tick for ever, the count going back to zero
/// between attempts, and the task never failed. Only a live agent gives the
/// budget back.
#[tokio::test]
async fn a_step_agent_heard_from_once_that_cannot_be_started_again_fails_its_task() {
    let w = World::active().await;
    w.advance_to(&w.task, "review").await;
    let reviewer = w.session(&w.task, Seat::Agent, &w.review).await;
    w.seed_conversation(&reviewer.id, "uuid-1234").await;
    w.launched_ago(&reviewer, 60).await;
    w.store.touch_session(&reviewer.id).await.unwrap();
    w.set_status(&reviewer, SessionStatus::Exited).await;

    // The task branch has no commits, so every resume of the agent fails
    // before it is launched.
    let sched = w.scheduler();
    eventually(TIMEOUT, "the retry budget to run out", async || {
        sched.task(&w.task);
        w.store.get_task(&w.task.id).await.unwrap().status() == TaskStatus::Failed
    })
    .await;
}

/// The orchestrator of a waiting task that cannot start uses its spawn-retry
/// budget, and is started no more. The task keeps its wait, one row carries
/// the alarm, and each later pass tries nothing
/// (scheduler-attention-and-watchdogs, "Orchestrator that never starts").
#[tokio::test]
async fn an_orchestrator_that_can_never_be_started_gives_up_with_one_alarm() {
    let w = World::cannot_spawn().await;
    // The cwd of a launch has to exist for an attempt to get that far.
    std::fs::create_dir_all(w.dir.path().join("repo")).unwrap();
    w.fail(&w.task).await;

    let sched = w.scheduler();
    eventually(TIMEOUT, "the spawn budget to run out", async || {
        sched.parent(&w.parent);
        w.store
            .task_orchestrator_given_up(&w.parent.id)
            .await
            .unwrap()
            .is_some_and(|(_, wedged)| !wedged)
    })
    .await;
    sched.flush().await;
    let rows = w.sessions_of(&w.parent.id).await;
    assert_eq!(alarms(&rows), 1, "{rows:?}");
    assert!(rows.iter().all(|s| !s.status().is_live()), "{rows:?}");

    for _ in 0..3 {
        sched.parent(&w.parent);
    }
    sched.flush().await;
    let after = w.sessions_of(&w.parent.id).await;
    assert_eq!(after.len(), rows.len(), "it is not started again");
    assert_eq!(alarms(&after), 1, "{after:?}");
    let parent = w.store.get_task(&w.parent.id).await.unwrap();
    assert!(parent.waits_for_subtasks());
}

/// Before the pass of its step, the same orchestrator fails its task, as each
/// other step agent does (scheduler-attention-and-watchdogs, "Given-up
/// orchestrator of a waiting task").
#[tokio::test]
async fn an_orchestrator_that_cannot_start_before_the_pass_fails_its_task() {
    let h = harness().cannot_spawn().await;
    let parent = h.planning_parent().await;
    let sched = Sched(scheduler::start(
        h.store.clone(),
        h.launcher.clone(),
        false,
        h.timeouts,
    ));
    eventually(TIMEOUT, "the spawn budget to run out", async || {
        sched.parent(&parent);
        h.status(&parent.id).await == TaskStatus::Failed
    })
    .await;
}

/// A launch that works and an agent that runs are not the same thing. An
/// orchestrator whose agent comes up and exits, never heard from, leaves the
/// seat empty again within a tick. So a death on arrival spends an attempt like
/// a launch that never got off the ground, and it ends where that one ends: one
/// alarm, on one row, and nothing started again.
///
/// One alarm however the deaths are noticed. Each of these rows is a dead
/// agent, and the liveness sweep raises `disconnected` on any it finds before
/// the retirement that the runtime is about to write. So the task is swept
/// while a retirement lags behind it, and it still leaves the user one alarm
/// (scheduler-attention-and-watchdogs, "Orchestrator that dies on arrival",
/// "One alarm however deaths were noticed").
#[tokio::test]
async fn an_orchestrator_that_dies_the_moment_it_starts_is_given_up_on() {
    let w = World::build(
        harness()
            .dying_agent()
            .timeouts(Timeouts {
                full_reconcile: SWEEPS_SOON,
                ..Timeouts::default()
            })
            .await,
    )
    .await;
    // The cwd of a launch has to exist for the launch to be performed at all.
    std::fs::create_dir_all(w.dir.path().join("repo")).unwrap();
    w.fail(&w.task).await;

    let sched = w.scheduler();
    // The flag alone says nothing: each launch clears the one of the death
    // before it. So the mark of the scheduler is waited for, with every launch
    // over. Woken on every poll rather than left to the tick.
    eventually(TIMEOUT, "the deaths to run the budget out", async || {
        sched.parent(&w.parent);
        let rows = w.sessions_of(&w.parent.id).await;
        w.store
            .task_orchestrator_given_up(&w.parent.id)
            .await
            .unwrap()
            .is_some()
            && rows.iter().all(|s| !s.status().is_live())
            && alarms(&rows) == 1
    })
    .await;
    let rows = w.sessions_of(&w.parent.id).await;
    assert!(rows.len() >= SPAWN_RETRY_BUDGET, "{rows:?}");

    // A retirement that lagged: a row whose agent is long gone and whose
    // status has not caught up with it, which is what the sweep finds under
    // load. The sweep retires it and raises its own alarm, and the pass of the
    // task takes that one down again.
    let lagging = rows
        .iter()
        .find(|s| s.attention_reason().is_none())
        .expect("a death the alarm is not on")
        .clone();
    w.set_status(&lagging, SessionStatus::Running).await;
    eventually(TIMEOUT, "the swept row to leave one alarm", async || {
        !w.session_status(&lagging).await.is_live()
            && alarms(&w.sessions_of(&w.parent.id).await) == 1
    })
    .await;

    for _ in 0..3 {
        sched.parent(&w.parent);
    }
    sched.flush().await;
    let after = w.sessions_of(&w.parent.id).await;
    assert_eq!(
        after.len(),
        rows.len(),
        "it is not started again: {after:?}"
    );

    // One item names the waiting task, and one the failed subtask that nobody
    // is left to answer for.
    let list: ariadne_api::attention::AttentionListDto = w.get("/v1/attention").await;
    let mut named: Vec<&str> = list
        .items
        .iter()
        .map(|item| item.affected[0].id.as_str())
        .collect();
    named.sort_unstable();
    let mut wanted = [w.parent.id.as_str(), w.task.id.as_str()];
    wanted.sort_unstable();
    assert_eq!(named, wanted, "{:?}", list.items);
}

/// How many of these rows are asking for the user.
fn alarms(rows: &[AgentSession]) -> usize {
    rows.iter()
        .filter(|s| s.attention_reason() == Some(AttentionReason::Disconnected))
        .count()
}

/// The same for the agent of a task, which has a task to fail rather than an
/// alarm to leave: an author that comes up and is never heard from spends the
/// task's budget, and what the user reads afterwards is the task saying that
/// its agent stopped as soon as it started — not that it could not be started,
/// which is a different thing that has already been ruled out.
#[tokio::test]
async fn a_task_whose_agent_dies_the_moment_it_starts_fails_with_the_reason_on_it() {
    let h = harness()
        .dying_agent()
        .timeouts(Timeouts {
            full_reconcile: NO_TICK,
            session_wake: NO_TICK,
            ..Timeouts::default()
        })
        .await;
    // A real repository: an author is launched in a worktree of it, and the
    // launch has to work for the death that follows to be the thing under
    // test. Neither the tick nor the end of a wake window comes round: every
    // death after the first is noticed through the wake its agent's end
    // sends once the runtime has let it go, or not at all.
    h.git_repo("repo");
    let cast = h.cast().await;
    let parent = h.activate(&cast.parent).await;

    let sched = Sched(scheduler::start(
        h.store.clone(),
        h.launcher.clone(),
        false,
        h.timeouts,
    ));
    sched.parent(&parent);
    sched.task(&cast.task);
    eventually(
        TIMEOUT,
        "the deaths to run the task's budget out",
        async || h.store.get_task(&cast.task.id).await.unwrap().status() == TaskStatus::Failed,
    )
    .await;

    eventually(TIMEOUT, "the ended sessions to be retired", async || {
        h.store
            .list_sessions(SessionFilter {
                task_id: Some(cast.task.id.clone()),
                live_only: true,
                ..Default::default()
            })
            .await
            .unwrap()
            .is_empty()
    })
    .await;

    let ended: Vec<_> = h
        .store
        .list_task_transitions(&cast.task.id)
        .await
        .unwrap()
        .into_iter()
        .filter(|t| t.to_status == TaskStatus::Failed.as_str())
        .collect();
    assert_eq!(ended.len(), 1, "{ended:?}");
    assert_eq!(
        ended[0].reason.as_deref(),
        Some("its agent stopped as soon as it started"),
        "the task does not say what stopped it"
    );
}

/// An end event belongs to one launch, not to every later launch in the
/// session's row. A replacement can start before the scheduler dequeues the
/// old launch's end event.
#[tokio::test]
async fn an_ended_launch_does_not_retire_its_successor() {
    let w = World::active().await;
    w.advance(&w.task, TaskStatus::InProgress).await;
    w.briefed(&w.task).await;
    let develop = w.develop_of(&w.task).await;
    let session = w.session(&w.task, Seat::Agent, &develop).await;
    let ended_launch = "ended-launch".to_string();
    w.agent_runs(&session).await;
    let successor = w.launch_id(&session).await.unwrap();
    assert_ne!(successor, ended_launch, "the successor has its own launch");

    let sched = w.scheduler();
    sched.ended(&session, &ended_launch);
    sched.flush().await;

    let row = w.store.get_session(&session.id).await.unwrap();
    assert_eq!(row.status(), SessionStatus::Running);
    assert_eq!(row.launch_id.as_deref(), Some(successor.as_str()));
    assert!(w.launcher.acp.is_running(&session.id));
}

/// A task that the user cancelled takes its subtasks with it, and the cancel is
/// on the record of each one a single time, with who did it.
#[tokio::test]
async fn a_cancelled_task_ends_every_subtask_once() {
    let w = World::cannot_spawn().await;
    let second = w.extra_task("the other one").await;
    w.cancel(&w.parent.id).await;

    let sched = w.scheduler();
    for _ in 0..3 {
        sched.parent(&w.parent);
    }
    sched.flush().await;
    for task in [&w.task, &second] {
        assert_eq!(w.status(&task.id).await, TaskStatus::Cancelled);
        let ended: Vec<_> = w
            .store
            .list_task_transitions(&task.id)
            .await
            .unwrap()
            .into_iter()
            .filter(|t| t.to_status == TaskStatus::Cancelled.as_str())
            .collect();
        assert_eq!(ended.len(), 1, "{ended:?}");
        assert_eq!(ended[0].actor, Actor::User.as_str());
    }
}

// Each test here is confirmed intermittent. It failed and passed on one
// revision, recorded in the commit message or beside the test. See
// `crates/AGENTS.md#checks` for the marker's import and retry rule.
flaky_test! {
    // Failed and passed on revision f9412f80 (CI run 47531696403). The retried
    // confirmation did not land within the 30 s timeout. The CI log holds no
    // daemon log, and no local run failed, so the cause is not known.
    /// The key of the news comes off at the end of its turn, whether or not the
    /// write of the confirmation landed: its only job is the one attempt in
    /// flight. A write that fails leaves the failure unconfirmed in the store,
    /// which is what a later pass acts on. A trigger rejects the write here, so
    /// the failure is the database's own, on the same live launch throughout.
    #[tokio::test]
    async fn a_failed_confirmation_write_is_retried_once_the_write_can_land() {
        let w = World::active().await;
        let orchestrator = w.idle_orchestrator().await;
        w.fail(&w.task).await;
        sqlx::query(
            "CREATE TRIGGER reject_confirmation BEFORE INSERT ON subtask_failure_notices
             BEGIN SELECT RAISE(ABORT, 'rejected for test'); END",
        )
        .execute(&w.db)
        .await
        .unwrap();

        let sched = w.scheduler();
        sched.parent(&w.parent);
        eventually(
            TIMEOUT,
            "that turn to end, its confirming write rejected",
            async || {
                w.news(&orchestrator, &w.task) == 1
                    && w.session_status(&orchestrator).await == SessionStatus::Idle
            },
        )
        .await;
        assert!(!w.told(&w.task).await, "the rejected write did not land");

        // The next pass finds the failure unconfirmed, and no key in its way.
        sqlx::query("DROP TRIGGER reject_confirmation")
            .execute(&w.db)
            .await
            .unwrap();
        sched.parent(&w.parent);
        eventually(TIMEOUT, "the retried confirmation to land", async || {
            w.told(&w.task).await
        })
        .await;
    }
}

/// An orchestrator between turns outlives a daemon restart in its relay
/// pane. The new daemon attaches to it again and replays the setup of its
/// launch. The replay stores no new event, and it must not move the row
/// back to `running` either: the orchestrator is idle, and a subtask
/// that fails after the restart still wakes it.
#[tokio::test]
async fn an_orchestrator_that_outlives_a_daemon_restart_hears_of_a_failed_subtask() {
    let w = World::build(harness().session_place("tmux").await).await;
    let _cleanup = common::RelayCleanup(w.launcher.cfg.root.clone());
    let mut script = common::acp::script();
    // The stub's parent is the relay's pane, not this test.
    script["relay_parent"] = serde_json::json!(true);
    script["reject_config_value"] = serde_json::json!("refused-model");
    w.agent.reprogram(script);
    let orchestrator = w.orchestrator_session(&w.parent).await;
    w.agent_runs(&orchestrator).await;
    let (status, _) = w
        .send(common::post_json(
            &format!("/v1/sessions/{}/console/input", orchestrator.id),
            serde_json::json!({"text": "plan the work"}),
        ))
        .await;
    assert_eq!(status, axum::http::StatusCode::NO_CONTENT);
    // The `stop` writes `idle` before the driver is done with the turn. The
    // orchestrator is between turns once the relay drops the turn's file.
    let turn = w
        .launcher
        .cfg
        .root
        .join("relays")
        .join(format!("{}.turn.json", orchestrator.id));
    eventually(TIMEOUT, "the orchestrator's turn to end", async || {
        w.session_status(&orchestrator).await == SessionStatus::Idle && !turn.exists()
    })
    .await;

    // The daemon stops. The relay pane and the agent in it live on, and
    // the next daemon attaches to them again.
    w.launcher.acp.detach_relays().await;
    assert_eq!(w.launcher.acp.reconnect_relays().await.unwrap(), 1);
    // The driver takes a pin switch only once the replayed setup is
    // through. The agent refuses this one, so it starts no turn: a switch
    // that lands sends an idle orchestrator its resume (acp-runtime, "Resume
    // after a same-agent switch").
    let refused = w
        .error(
            common::post_json(
                &format!("/v1/sessions/{}/switch", orchestrator.id),
                serde_json::json!({"model": "stub:refused-model"}),
            ),
            axum::http::StatusCode::CONFLICT,
        )
        .await;
    assert!(
        refused
            .error
            .message
            .contains("the agent refused the option"),
        "{}",
        refused.error.message
    );
    assert_eq!(
        w.session_status(&orchestrator).await,
        SessionStatus::Idle,
        "the replayed setup leaves the idle orchestrator idle"
    );

    w.fail(&w.task).await;
    let sched = w.scheduler();
    sched.parent(&w.parent);
    eventually(TIMEOUT, "the orchestrator to be woken", async || {
        w.news(&orchestrator, &w.task) == 1
    })
    .await;
    w.cancel(&w.parent.id).await;
    w.launcher.acp.kill_and_wait(&orchestrator.id).await;
}

// -- deliveries and relaunches ----------------------------------------------

/// Three agents to nudge in one pass, and the pass hands all three their
/// prompt at once: a delivery is queued by the runtime, never waited on.
#[tokio::test]
async fn a_pass_with_three_agents_to_nudge_does_not_wait_on_the_deliveries() {
    let w = World::active().await;
    let second = w.extra_task("second").await;
    let third = w.extra_task("third").await;
    let mut sessions = Vec::new();
    for task in [&w.task, &second, &third] {
        let session = w.agent_on(task, TaskStatus::InProgress).await;
        w.idle_for(&session, NUDGE_SECS + 60).await;
        sessions.push(session);
    }

    let sched = w.scheduler();
    for task in [&w.task, &second, &third] {
        sched.task(task);
    }
    eventually(TIMEOUT, "all three agents to be nudged", async || {
        sessions.iter().all(|s| !w.prompts_to(s).is_empty())
    })
    .await;
}

/// An agent wedged inside a turn: a model stream that never ends, a
/// subprocess that never returns. The session stays `running` and reports
/// nothing at all.
///
/// The user first, because a person may know what the agent is doing; and if
/// the flag changes nothing, the agent is killed and the same session put
/// back on the conversation it was already having.
#[tokio::test]
async fn an_agent_that_reports_nothing_is_flagged_and_then_relaunched() {
    let w = World::active().await;
    let session = w.agent_on(&w.task, TaskStatus::InProgress).await;
    w.make_resumable(&w.task, &session).await;
    w.launched_ago(&session, FLAG_SECS + 60).await;
    let launched = w.launched_at(&session).await;

    let sched = w.scheduler();
    sched.task(&w.task);
    eventually(
        TIMEOUT,
        "the wedged agent and its task to be raised",
        async || {
            w.attention(&session).await == Some(AttentionReason::Stalled)
                && w.store.get_task(&w.task.id).await.unwrap().is_stalled()
        },
    )
    .await;
    assert!(
        w.store.get_task(&w.task.id).await.unwrap().is_stalled(),
        "the task carries the stall of the agent that stopped working"
    );
    assert_eq!(
        w.launched_at(&session).await,
        launched,
        "the flag comes first: nothing is relaunched at that threshold"
    );

    // Still silent a threshold later, and the flag was not the answer.
    w.launched_ago(&session, RELAUNCH_SECS + 60).await;
    let launched = w.launched_at(&session).await;
    sched.task(&w.task);
    // Waited for through the agent rather than the stamp: the row is put
    // back into `starting` and stamped before its agent is up, so a read
    // taken on the stamp alone can catch it on its way up.
    eventually(TIMEOUT, "the wedged agent to be relaunched", async || {
        w.relaunched(&session, &launched).await
    })
    .await;
    let back = w.store.get_session(&session.id).await.unwrap();
    assert!(back.status().is_live(), "the same session is on air again");
    assert_eq!(
        back.attention_reason(),
        None,
        "an agent that is running again needs nobody"
    );
    assert!(
        !w.store.get_task(&w.task.id).await.unwrap().is_stalled(),
        "and the task's stall goes with it"
    );
    assert_eq!(
        w.sessions_of(&w.task.id).await.len(),
        1,
        "the same session row, not a sibling beside it"
    );
    let launch = w.launch_file(&session.id).expect("a launch file");
    assert_eq!(
        launch.resume_session_id.as_deref(),
        Some("uuid-1234"),
        "the relaunch resumes the conversation it was having"
    );
    // The launch itself carries no prompt: the resume its seat is picked up
    // with, rendered for this task, is handed to the agent once it is up.
    eventually(
        TIMEOUT,
        "the relaunched agent to be told to continue",
        async || {
            w.prompts_to(&session)
                .iter()
                .any(|prompt| prompt.contains(RESUME))
        },
    )
    .await;
}

/// A turn that takes all afternoon is not a stall. What the thresholds
/// measure is silence, not duration: an agent that keeps reporting keeps its
/// own clock reset, however long the work in front of it runs.
#[tokio::test]
async fn a_running_agent_that_keeps_reporting_is_left_alone() {
    let w = World::active().await;
    let session = w.agent_on(&w.task, TaskStatus::InProgress).await;
    w.make_resumable(&w.task, &session).await;
    // Launched long before both thresholds, and still saying so.
    w.launched_ago(&session, RELAUNCH_SECS * 2).await;
    w.reports(&session, "pre_tool_use").await;
    w.store.touch_session(&session.id).await.unwrap();
    let launched = w.launched_at(&session).await;
    // A second task whose author really has gone quiet: what it gets says
    // the pass the working one went through is over.
    let control_task = w.extra_task("control").await;
    let control = w.agent_on(&control_task, TaskStatus::InProgress).await;
    w.launched_ago(&control, FLAG_SECS + 60).await;

    let sched = w.scheduler();
    sched.task(&w.task);
    sched.task(&control_task);
    eventually(TIMEOUT, "the silent agent to be raised", async || {
        w.attention(&control).await == Some(AttentionReason::Stalled)
    })
    .await;

    assert_eq!(
        w.attention(&session).await,
        None,
        "an agent that is reporting is not raised, however long its turn takes"
    );
    assert_eq!(
        w.launched_at(&session).await,
        launched,
        "nor relaunched out from under the work it is doing"
    );
    assert!(
        !w.store.get_task(&w.task.id).await.unwrap().is_stalled(),
        "and its task is not stalled either"
    );
}

/// An agent waiting on a person is blocked, not wedged: it is silent because
/// the answer it needs is a human's, and killing it would throw away the
/// question the user is about to answer.
#[tokio::test]
async fn a_running_agent_waiting_on_a_person_is_never_relaunched() {
    let w = World::active().await;
    let blocked = w.agent_on(&w.task, TaskStatus::InProgress).await;
    w.make_resumable(&w.task, &blocked).await;
    w.launched_ago(&blocked, RELAUNCH_SECS + 60).await;
    w.raise(&blocked, AttentionReason::WaitingPermission).await;
    // The other half of the same rule, on a task of its own: an agent that
    // asked the user a question is waiting on the answer, not stuck.
    let asked_task = w.extra_task("asked").await;
    let asked = w.agent_on(&asked_task, TaskStatus::InProgress).await;
    w.launched_ago(&asked, RELAUNCH_SECS + 60).await;
    w.raise(&asked, AttentionReason::WaitingInput).await;
    // And a third that is only wedged, whose relaunch says the passes are over.
    let control_task = w.extra_task("control").await;
    let control = w.agent_on(&control_task, TaskStatus::InProgress).await;
    w.launched_ago(&control, FLAG_SECS + 60).await;

    let launched = [w.launched_at(&blocked).await, w.launched_at(&asked).await];
    let sched = w.scheduler();
    for task in [&w.task, &asked_task, &control_task] {
        sched.task(task);
    }
    eventually(TIMEOUT, "the wedged agent to be raised", async || {
        w.attention(&control).await == Some(AttentionReason::Stalled)
    })
    .await;

    for (session, reason, was) in [
        (&blocked, AttentionReason::WaitingPermission, &launched[0]),
        (&asked, AttentionReason::WaitingInput, &launched[1]),
    ] {
        assert_eq!(
            w.attention(session).await,
            Some(reason),
            "what the agent is waiting for is not overwritten with a stall"
        );
        assert_eq!(
            &w.launched_at(session).await,
            was,
            "and its agent is not killed out from under the question"
        );
    }
}

/// A relaunch is a remedy, not a loop. An agent that wedges again after every
/// one of them is not one more relaunch away from working, so the same budget
/// a spawn is given bounds this too, and the task ends failed rather than
/// being restarted for ever.
#[tokio::test]
async fn an_agent_that_wedges_after_every_relaunch_fails_its_task() {
    let w = World::active().await;
    let session = w.agent_on(&w.task, TaskStatus::InProgress).await;
    w.make_resumable(&w.task, &session).await;

    let sched = w.scheduler();
    w.wedge_until_failed(&sched, &session).await;
}

/// A task whose agent wedged after every relaunch waits for an automatic
/// retry 15 minutes out, and tells its orchestrator once. What depends on it
/// waits too, and the retry, once due, puts the task back on its way.
#[tokio::test]
async fn a_task_failed_for_a_quiet_agent_is_retried_after_the_backoff() {
    let w = World::active().await;
    let session = w.agent_on(&w.task, TaskStatus::InProgress).await;
    w.make_resumable(&w.task, &session).await;
    std::fs::create_dir_all(w.dir.path().join("repo")).unwrap();
    let orchestrator = w.idle_orchestrator().await;
    let dependent = w.extra_task("dependent").await;
    w.store
        .set_task_dependencies(&dependent.id, std::slice::from_ref(&w.task.id))
        .await
        .unwrap();

    let sched = w.scheduler();
    w.wedge_until_failed(&sched, &session).await;

    assert!(
        w.store
            .auto_retry_due_at(&w.task.id)
            .await
            .unwrap()
            .is_some()
    );
    eventually(TIMEOUT, "the orchestrator to be told", async || {
        w.prompted(&orchestrator).contains("Retry 1 of 3 is due at")
    })
    .await;
    assert!(
        w.prompted(&orchestrator)
            .contains("reported nothing after every relaunch")
    );

    // A full pass leaves the dependent waiting, and tells nothing twice.
    sched.0.send(SchedEvent::FullReconcile).unwrap();
    sched.flush().await;
    assert_eq!(w.status(&dependent.id).await, TaskStatus::Pending);
    assert_eq!(w.status(&w.task.id).await, TaskStatus::Failed);
    assert_eq!(w.prompted(&orchestrator).matches("Retry 1 of 3").count(), 1);

    // The time comes: the retry runs and the orchestrator hears of it.
    w.make_retry_due(&w.task).await;
    sched.0.send(SchedEvent::FullReconcile).unwrap();
    eventually(TIMEOUT, "the retry to run", async || {
        w.status(&w.task.id).await != TaskStatus::Failed
    })
    .await;
    eventually(
        TIMEOUT,
        "the orchestrator to hear of the retry",
        async || {
            let told = w.prompted(&orchestrator);
            told.contains("started retry 1 of 3") && told.contains("the next retry is due at")
        },
    )
    .await;
    eventually(TIMEOUT, "every notice to be told", async || {
        w.store.pending_retry_notices().await.unwrap().is_empty()
    })
    .await;
}

/// A cancel or a manual retry of a task that waits removes the automatic
/// retry, and a dependent of a cancelled task fails as it always did.
#[tokio::test]
async fn a_cancel_or_a_manual_retry_removes_the_scheduled_retry() {
    for action in ["cancel", "retry"] {
        let w = World::active().await;
        let session = w.agent_on(&w.task, TaskStatus::InProgress).await;
        w.make_resumable(&w.task, &session).await;
        let dependent = w.extra_task("dependent").await;
        w.store
            .set_task_dependencies(&dependent.id, std::slice::from_ref(&w.task.id))
            .await
            .unwrap();
        let sched = w.scheduler();
        w.wedge_until_failed(&sched, &session).await;
        assert!(
            w.store
                .auto_retry_due_at(&w.task.id)
                .await
                .unwrap()
                .is_some()
        );

        let _: serde_json::Value = w
            .json(
                common::post_json(
                    &format!("/v1/tasks/{}/{action}", w.task.id),
                    serde_json::json!({}),
                ),
                axum::http::StatusCode::OK,
            )
            .await;
        assert_eq!(
            w.store.auto_retry_due_at(&w.task.id).await.unwrap(),
            None,
            "{action}"
        );
        if action == "cancel" {
            sched.0.send(SchedEvent::FullReconcile).unwrap();
            eventually(TIMEOUT, "the dependent to fail", async || {
                w.status(&dependent.id).await == TaskStatus::Failed
            })
            .await;
        }
    }
}

/// A retry is a fresh start for the agent as well as the task. The watchdog
/// that failed it gives its relaunches back, as a spawn budget is given back,
/// so the retried task's agent is put back on its feet at its next silence
/// rather than failed again at the first one.
#[tokio::test]
async fn a_retried_task_gets_its_relaunches_back() {
    let w = World::active().await;
    let session = w.agent_on(&w.task, TaskStatus::InProgress).await;
    w.make_resumable(&w.task, &session).await;
    let sched = w.scheduler();
    w.wedge_until_failed(&sched, &session).await;
    // The agent had spoken after its last launch, as a live one answers its
    // nudges, so the retry resumes this row rather than spawning afresh
    // (scheduler-attention-and-watchdogs, "Resume of a column agent"): the row
    // whose relaunches were spent.
    w.backdate(&["last_activity_at"], &session, RELAUNCH_SECS)
        .await;

    let before = w.launched_at(&session).await;
    let _: serde_json::Value = w
        .json(
            common::post_json(
                &format!("/v1/tasks/{}/retry", w.task.id),
                serde_json::json!({}),
            ),
            axum::http::StatusCode::OK,
        )
        .await;
    sched.task(&w.task);
    eventually(TIMEOUT, "the retried task's agent to be back", async || {
        w.relaunched(&session, &before).await
    })
    .await;
    assert_eq!(
        w.sessions_of(&w.task.id).await.len(),
        1,
        "the retry resumes the session the watchdog gave up on"
    );

    // Silent once more, past the relaunch threshold.
    w.launched_ago(&session, RELAUNCH_SECS + 60).await;
    let launched = w.launched_at(&session).await;
    sched.task(&w.task);
    eventually(TIMEOUT, "the retried agent to be relaunched", async || {
        w.relaunched(&session, &launched).await
    })
    .await;
    assert_eq!(
        w.store.get_task(&w.task.id).await.unwrap().status(),
        TaskStatus::InProgress,
        "the retried task is not failed at its first silence"
    );
}

impl World {
    /// Wedge the task's agent until the watchdog fails the task: two
    /// relaunches out of the budget of three, each wedging again, and then
    /// the silence that spends the last of it.
    async fn wedge_until_failed(&self, sched: &Sched, session: &AgentSession) {
        let w = self;
        // Two relaunches out of the budget of three, each one wedging again.
        // Each is waited out to the agent actually reporting, not merely to the
        // stamp changing: a next pass's own `launched_ago` would otherwise land
        // while the previous relaunch's report is still draining, and that
        // report's own later writes would clobber it back to silence nobody
        // measures.
        for relaunch in 1..=2 {
            w.launched_ago(session, RELAUNCH_SECS + 60).await;
            let launched = w.launched_at(session).await;
            sched.task(&w.task);
            eventually(TIMEOUT, &format!("relaunch {relaunch}"), async || {
                w.relaunched(session, &launched).await
            })
            .await;
        }
        assert_eq!(
            w.store.get_task(&w.task.id).await.unwrap().status(),
            TaskStatus::InProgress,
            "a task whose agent is being put back on its feet is still going"
        );

        // And it wedges once more.
        w.launched_ago(session, RELAUNCH_SECS + 60).await;
        let launched = w.launched_at(session).await;
        sched.task(&w.task);
        eventually(TIMEOUT, "the task to be failed", async || {
            w.store.get_task(&w.task.id).await.unwrap().status() == TaskStatus::Failed
        })
        .await;
        assert_eq!(
            w.launched_at(session).await,
            launched,
            "the agent is not started a fourth time"
        );
        assert_eq!(
            w.session_status(session).await,
            SessionStatus::Exited,
            "and it is not left running under a failed task"
        );
        // A task nobody is coming back to carries why, whichever watchdog gave up
        // on it.
        let ended = w.store.list_task_transitions(&w.task.id).await.unwrap();
        let reason = ended
            .iter()
            .rev()
            .find(|t| t.to_status == TaskStatus::Failed.as_str())
            .and_then(|t| t.reason.clone())
            .expect("the task says why it failed");
        assert!(
            reason.contains("reported nothing after every relaunch"),
            "{reason}"
        );
    }
}

/// A flag raised for the user is not an agent waiting on one. `waiting_user`
/// says the user has something to do about this task — a request that is
/// theirs to merge — and nothing about whether the agent is working, so it is
/// neither overwritten with a stall nor taken as a reason to leave a wedged
/// agent where it is.
#[tokio::test]
async fn a_wedged_agent_flagged_for_the_user_keeps_the_flag_and_is_relaunched() {
    let w = World::active().await;
    let session = w.agent_on(&w.task, TaskStatus::InProgress).await;
    w.make_resumable(&w.task, &session).await;
    w.launched_ago(&session, FLAG_SECS + 60).await;
    w.raise(&session, AttentionReason::WaitingUser).await;
    // A second task's agent, wedged in the same way with nothing raised on
    // it: its flag is what says the pass the first one went through is over.
    let control_task = w.extra_task("control").await;
    let control = w.agent_on(&control_task, TaskStatus::InProgress).await;
    w.launched_ago(&control, FLAG_SECS + 60).await;

    let sched = w.scheduler();
    sched.task(&w.task);
    sched.task(&control_task);
    eventually(TIMEOUT, "the other wedged agent to be raised", async || {
        w.attention(&control).await == Some(AttentionReason::Stalled)
    })
    .await;
    assert_eq!(
        w.attention(&session).await,
        Some(AttentionReason::WaitingUser),
        "what the user is owed is not overwritten with a stall"
    );

    // And the silence was measured all the same: a threshold later the agent
    // is put back on its feet like any other — and what the user is owed
    // comes back up with it, since a relaunch is not the user having merged
    // the request.
    w.launched_ago(&session, RELAUNCH_SECS + 60).await;
    let launched = w.launched_at(&session).await;
    sched.task(&w.task);
    eventually(TIMEOUT, "the wedged agent to be relaunched", async || {
        w.relaunched(&session, &launched).await
    })
    .await;
    eventually(
        TIMEOUT,
        "the flag raised for the user to survive the relaunch",
        async || w.attention(&session).await == Some(AttentionReason::WaitingUser),
    )
    .await;
    assert!(
        w.session_status(&session).await.is_live(),
        "on the agent that is running again, not on the row it was killed in"
    );
    assert!(
        !w.store.get_task(&w.task.id).await.unwrap().is_stalled(),
        "and what the user is owed is not the task stalling"
    );
}

/// A task with a request open raises no attention, and a resumed author
/// carries none either, while nothing reported the request ready.
///
/// The `pr` column's agent keeps the request until a human merges it
/// (workflows): the open request alone is no stretch where the user is owed
/// anything. A task on that column whose agent went away is read as a
/// disconnect the way any other is, and the resume that answers it puts the
/// agent back on the task with nothing carried forward.
#[tokio::test]
async fn an_open_pull_request_raises_no_attention() {
    let w = World::on_pull_requests().await;
    let (session, _) = on_the_pr_column_with_a_kept_request(&w).await;

    // One pass does all of it: the sweep retires the vanished agent and raises
    // the disconnect, and the task's own reconciliation puts the agent back
    // on it.
    let sched = w.scheduler();
    sched.task(&w.task);
    eventually(
        TIMEOUT,
        "the agent to be put back on the task",
        async || {
            // Launched, heard from, and settled: the row it comes back in is
            // the one that went down, since the conversation was there to
            // resume.
            w.relaunched(&session, &None).await
        },
    )
    .await;
    // Flushed rather than waited out, so the second pass over an already
    // settled task is known to have raised nothing, not merely likely to.
    sched.task(&w.task);
    sched.flush().await;
    assert_eq!(
        w.attention(&session).await,
        None,
        "an open request raises nothing for the daemon to keep saying"
    );
    assert!(
        !w.store.get_task(&w.task.id).await.unwrap().is_stalled(),
        "and the open request is not the task stalling either"
    );
}

/// A task on its `pr` column with the request in the ledger, kept by that
/// column's agent, its repository's integration on: an agent whose process
/// went away, and the row of its open request. Answers the agent's session
/// and the row's id.
async fn on_the_pr_column_with_a_kept_request(w: &World) -> (AgentSession, String) {
    w.advance_to(&w.task, "land").await;
    w.briefed(&w.task).await;
    let keeper = w.agent_of("land").await;
    let session = w.session(&w.task, Seat::Agent, &keeper).await;
    w.make_resumable(&w.task, &session).await;
    const URL: &str = "https://github.com/acme/widgets/pull/1";
    w.store
        .set_task_pull_request(&w.task.id, URL)
        .await
        .unwrap();
    w.store
        .set_forge_integration(ariadne_store::SetForgeIntegration {
            repository_id: w.task.repo_id.clone(),
            kind: ariadne_core::ForgeKind::Github,
            host: "github.com".into(),
            owner: "acme".into(),
            name: "widgets".into(),
            remote: "origin".into(),
            enabled: true,
            login: Some("me".into()),
            webhook_enabled: true,
            poll_interval_minutes: None,
        })
        .await
        .unwrap();
    let (pull, _) = w
        .store
        .upsert_pull_request(ariadne_store::NewPullRequest {
            repository_id: w.task.repo_id.clone(),
            number: 1,
            url: URL.into(),
            role: "author".into(),
            origin_task_id: Some(w.task.id.clone()),
        })
        .await
        .unwrap();
    // Quiet: nothing on it is news the agent was not told.
    crate::common::forge::seed_live(&w.h, &pull, "me", &w.task.branch, "abc", false);
    (session, pull.id)
}

/// A `pr` agent whose open request last read ready to merge raises no
/// `waiting_user` of its own when its agent comes back (needs-attention): the
/// bare `ready` flag says nothing of a current approval, an open comment, a
/// failing check or an unconfirmed mergeability, and no attention item says
/// that a request is ready (needs-attention, "Request that is ready to merge").
#[tokio::test]
async fn a_pr_agent_whose_open_request_reads_ready_raises_no_waiting_user_on_its_restart() {
    let w = World::on_pull_requests().await;
    let (session, _pull) = on_the_pr_column_with_a_kept_request(&w).await;

    let sched = w.scheduler();
    sched.task(&w.task);
    eventually(
        TIMEOUT,
        "the agent to be put back on the task",
        async || w.relaunched(&session, &None).await,
    )
    .await;
    assert_eq!(w.attention(&session).await, None);
}

/// An idle `pr` agent whose request is open waits on the forge (workflows,
/// "Quiet wait on the forge", scheduler-attention-and-watchdogs, "Idle agent of
/// an open request"): however long it sits idle it is never nudged and never
/// relaunched.
#[tokio::test]
async fn an_idle_pr_agent_keeping_its_open_request_is_never_nudged() {
    let w = World::on_pull_requests().await;
    let (session, _) = on_the_pr_column_with_a_kept_request(&w).await;
    let sched = w.scheduler();
    sched.task(&w.task);
    eventually(
        TIMEOUT,
        "the agent to be put back on the task",
        async || w.relaunched(&session, &None).await,
    )
    .await;
    eventually(TIMEOUT, "the agent's turn to end", async || {
        w.session_status(&session).await == SessionStatus::Idle
    })
    .await;
    let told = w.prompts_to(&session).len();

    // Silent long past the nudge since its launch: what an agent waiting on
    // the forge looks like.
    w.idle_for(&session, NUDGE_SECS + 60).await;
    w.backdate(&["launched_at"], &session, NUDGE_SECS + 60)
        .await;
    let launched = w.launched_at(&session).await;
    // Flushed after each send, so both passes over the idle agent are known
    // to have nudged, relaunched and flagged nothing, not merely likely to.
    sched.task(&w.task);
    sched.flush().await;
    sched.task(&w.task);
    sched.flush().await;
    assert_eq!(
        w.prompts_to(&session).len(),
        told,
        "an idle agent on an open request is not nudged past {NUDGE_SECS} s"
    );
    assert_eq!(w.launched_at(&session).await, launched, "nor relaunched");
    assert_eq!(w.attention(&session).await, None, "nor flagged stalled");
}

/// A failed subtask is a decision that no agent of its own can make: retry it,
/// rewrite it, staff it differently or give it up. So the daemon wakes the
/// orchestrator, and says which subtask it is. Once per failure, not once per
/// pass, and with no nudge for sitting idle
/// (scheduler-attention-and-watchdogs, "Agent of a passed fan-out step").
#[tokio::test]
async fn a_failed_task_wakes_the_orchestrator_once() {
    let w = World::active().await;
    // The orchestrator's own cwd, which a revive needs to be there.
    std::fs::create_dir_all(w.dir.path().join("repo")).unwrap();
    let _author = w.agent_on(&w.task, TaskStatus::InProgress).await;
    let orchestrator = w.idle_orchestrator().await;
    w.idle_for(&orchestrator, RELAUNCH_SECS + 60).await;
    let launched = w.launched_at(&orchestrator).await;

    // Nothing to say: the idle orchestrator stays up, and is left alone.
    let sched = w.scheduler();
    sched.parent(&w.parent);
    sched.flush().await;
    assert_eq!(w.session_status(&orchestrator).await, SessionStatus::Idle);
    assert_eq!(w.prompted(&orchestrator), "");
    assert_eq!(w.attention(&orchestrator).await, None);
    assert_eq!(w.launched_at(&orchestrator).await, launched);

    w.store
        .transition_task(
            &w.task.id,
            TaskStatus::Failed,
            Actor::Agent,
            Some("the crate the task names was deleted upstream"),
            None,
        )
        .await
        .unwrap();
    sched.parent(&w.parent);
    eventually(TIMEOUT, "the orchestrator to be woken", async || {
        w.told(&w.task).await
    })
    .await;
    let woken = w.prompted(&orchestrator);
    assert!(woken.contains("was deleted upstream"), "{woken}");

    for _ in 0..3 {
        sched.parent(&w.parent);
        sched.flush().await;
    }
    assert_eq!(w.news(&orchestrator, &w.task), 1);
}

/// A failed subtask with a scheduled retry says nothing: the daemon is about to
/// do the one thing that the orchestrator would ask for
/// (scheduler-attention-and-watchdogs, "Silence during a scheduled retry").
#[tokio::test]
async fn a_failure_with_a_scheduled_retry_is_not_told() {
    let w = World::woken_only().await;
    let orchestrator = w.idle_orchestrator().await;
    w.advance(&w.task, TaskStatus::InProgress).await;
    let (_, retry) = w
        .store
        .fail_task_for_retry(
            &w.task.id,
            "the agent reported nothing after every relaunch",
            &w.timeouts.auto_retry_delays,
            chrono::Utc::now(),
        )
        .await
        .unwrap();
    assert!(retry.is_some(), "the retry is scheduled");
    let other = w.extra_task("the other one").await;
    w.fail(&other).await;

    let sched = w.scheduler();
    sched.parent(&w.parent);
    eventually(TIMEOUT, "the news of the other failure", async || {
        w.told(&other).await
    })
    .await;
    sched.parent(&w.parent);
    sched.flush().await;
    assert_eq!(w.news(&orchestrator, &w.task), 0);
}

/// Editing a confirmed, still failed subtask's description does not remove its
/// recovery item. The confirmation names the failed *transition*, which the
/// edit does not touch, and not `updated_at`, which it moves.
#[tokio::test]
async fn editing_a_failed_tasks_description_does_not_lose_its_recovery_item() {
    let w = World::active().await;
    w.fail(&w.task).await;

    let failure = w.failure(&w.task).await;
    w.store.confirm_subtask_failures(&[failure]).await.unwrap();

    let before: ariadne_api::attention::AttentionListDto = w.get("/v1/attention").await;
    assert_eq!(before.items.len(), 1, "{:?}", before.items);

    w.store
        .update_task(
            &w.task.id,
            ariadne_store::TaskUpdate {
                description: Some("a rewritten description".to_string()),
                ..Default::default()
            },
        )
        .await
        .unwrap();

    let after: ariadne_api::attention::AttentionListDto = w.get("/v1/attention").await;
    assert_eq!(
        after.items.len(),
        1,
        "a metadata edit on the same failure must not remove its item: {:?}",
        after.items
    );
    assert_eq!(after.items[0].id, before.items[0].id);
    assert_eq!(after.items[0].reason, before.items[0].reason);
    assert_eq!(after.items[0].affected, before.items[0].affected);
    assert_eq!(
        after.items[0].since, before.items[0].since,
        "the edit must not reset the item's reported waiting time either"
    );
}

/// A subtask that is retried and fails again before a pass saw it run reads the
/// same to each pass: same title, same id, same reason. The confirmation names
/// the transition, so the second failure is told too (needs-attention,
/// "Evidence of the orchestrator's answer").
#[tokio::test]
async fn a_second_failure_missed_between_reconciles_is_still_told() {
    let w = World::active().await;
    let orchestrator = w.idle_orchestrator().await;
    w.fail(&w.task).await;

    let sched = w.scheduler();
    sched.parent(&w.parent);
    eventually(TIMEOUT, "the first failure to be told", async || {
        w.told(&w.task).await
    })
    .await;
    assert_eq!(w.news(&orchestrator, &w.task), 1);

    // Retried and failed again in the same words, with no wake in between.
    for (to, actor) in [
        (TaskStatus::Ready, Actor::User),
        (TaskStatus::Failed, Actor::Agent),
    ] {
        w.store
            .transition_task(&w.task.id, to, actor, None, None)
            .await
            .unwrap();
    }
    assert!(!w.told(&w.task).await, "the second failure is a new one");
    sched.parent(&w.parent);
    eventually(TIMEOUT, "the second failure to be told", async || {
        w.told(&w.task).await
    })
    .await;
    assert_eq!(w.news(&orchestrator, &w.task), 2);
}

/// A situation is not told once and forgotten if the telling failed. The
/// orchestrator's runtime entry can close its prompt channel in the moment
/// between the liveness check and the hand-off — the same state its own
/// connection ending leaves behind for a few awaits before it is
/// deregistered — and `hand_prompt` says so by failing. Marked told at that
/// failed attempt regardless, the situation would never be said again.
///
/// Restore the channel on the same agent after the failed pass. Relaunching
/// it from the fixture races the scheduler: the old launch's exit wakes a
/// pass even without a tick, and that pass can try to resume the same seat.
#[tokio::test]
async fn a_situation_survives_a_failed_hand_off_and_is_told_on_the_next_pass() {
    let h = harness()
        .timeouts(Timeouts {
            full_reconcile: NO_TICK,
            ..Timeouts::default()
        })
        .await;
    let w = World::build(h).await;
    let orchestrator = w.idle_orchestrator().await;
    w.fail(&w.task).await;

    // Live per the registry, but its prompt channel is already closed.
    let reopen = w
        .launcher
        .acp
        .close_prompt_channel_until_reopened_for_test(&orchestrator.id);
    let sched = w.scheduler();
    sched.parent(&w.parent);
    // Waited out rather than slept past: the flush answers only once the
    // pass just sent has run to completion, which is the failed hand-off
    // actually having been attempted.
    sched.flush().await;
    assert!(
        w.prompts_to(&orchestrator).is_empty(),
        "the closed channel could not have delivered anything"
    );

    assert!(!w.told(&w.task).await);

    // The same agent hears again, and the failure is still owed.
    reopen();
    sched.parent(&w.parent);
    eventually(TIMEOUT, "the orchestrator to be told", async || {
        w.told(&w.task).await
    })
    .await;
    for _ in 0..3 {
        sched.parent(&w.parent);
        sched.flush().await;
    }
    assert_eq!(w.news(&orchestrator, &w.task), 1);
}

/// Work in progress is what the orchestrator delegated, so it is not woken
/// for it: a subtask under review is the delegation working.
#[tokio::test]
async fn a_task_whose_subtasks_run_leaves_its_orchestrator_alone() {
    let w = World::active().await;
    let orchestrator = w.idle_orchestrator().await;
    w.advance_to(&w.task, "review").await;

    let sched = w.scheduler();
    for _ in 0..3 {
        sched.parent(&w.parent);
        sched.flush().await;
    }
    assert_eq!(w.prompted(&orchestrator), "");
}

// -- the wakes an agent's own events send -----------------------------------

/// An agent reports far more often than its task changes — one tool call is a
/// start and an end — so its wakes are folded into one reconcile per window
/// (`Timeouts::session_wake`). A burst of a hundred costs two passes, and the
/// wake the burst ends on is not one of the hundred that were folded away:
/// the pass that closes the window is what it is for.
#[tokio::test]
async fn the_wake_a_burst_of_events_ends_on_is_still_acted_on() {
    let w = World::woken_only().await;
    let session = w.agent_on(&w.task, TaskStatus::InProgress).await;

    // Everything the scheduler logs from here is this test's to count.
    let _capture = capture(&w);
    let sched = w.scheduler();
    for _ in 0..100 {
        sched.session(&session);
    }
    sched.flush().await;
    assert_eq!(
        reconciles_of(&w, &session).await,
        2,
        "a hundred wakes cost the pass the first one ran and one more"
    );

    // One wake more, folded into the window the burst left open. Only the
    // pass that window ends with can answer it: this scheduler has no tick.
    sched.session(&session);
    eventually(
        TIMEOUT,
        "the last wake of the burst to be reconciled",
        async || reconciles_of(&w, &session).await == 3,
    )
    .await;
}

/// A wake folded into an open window is owed a reconcile, and a flush is owed
/// every pass asked for before it. What this holds is the contract every test
/// waiting on `flush` rests on, now that a wake can sit in a window rather
/// than run where it landed.
#[tokio::test]
async fn a_wake_folded_into_a_window_is_taken_by_a_flush() {
    let w = World::woken_only().await;
    let session = w.agent_on(&w.task, TaskStatus::InProgress).await;

    let _capture = capture(&w);
    let sched = w.scheduler();
    sched.session(&session);
    sched.flush().await;
    assert_eq!(
        reconciles_of(&w, &session).await,
        1,
        "the first wake of a burst runs where it lands"
    );

    // The second wake is folded into the window the first one opened, and
    // the flush is owed it before it answers.
    sched.session(&session);
    sched.flush().await;
    assert_eq!(
        reconciles_of(&w, &session).await,
        2,
        "the folded wake was reconciled before the flush answered"
    );
}

/// A reconcile is at its slowest exactly when the wakes come fastest: the
/// load this folding is for is the load that makes a pass slow. So a window
/// runs from the end of a reconcile, not from the wake that asked for it. A
/// window measured from the wake is already over when a slow pass returns,
/// and every wake that queued behind it would then run a pass of its own —
/// the pass-per-event this is here to stop.
///
/// The slow pass here is the one that starts the task's author: a git
/// worktree and a process, far longer than this window. The other 99 wakes
/// of the burst wait in the channel while it runs.
#[tokio::test]
async fn a_burst_that_queues_behind_a_slow_reconcile_still_costs_two_reconciles() {
    let h = harness()
        .timeouts(Timeouts {
            full_reconcile: NO_TICK,
            session_wake: BRIEF_WINDOW,
            ..Timeouts::default()
        })
        .await;
    // A real repository: the author started by the slow pass is started in a
    // worktree of it.
    h.git_repo("repo");
    let cast = h.cast().await;
    let parent = h.activate(&cast.parent).await;
    h.advance(&cast.task, TaskStatus::InProgress).await;
    let author = h.session(&cast.task, Seat::Agent, &cast.develop().id).await;

    // Everything the scheduler logs from here is this test's to count.
    let _capture = capture(&h);
    let sched = Sched(scheduler::start(
        h.store.clone(),
        h.launcher.clone(),
        false,
        h.timeouts,
    ));
    // The one tick this scheduler has is the immediate one. The orchestrator
    // it starts is what says that pass is over, so nothing but the wakes
    // below reconciles the task.
    eventually(TIMEOUT, "the opening pass to be over", async || {
        h.sessions_of_tree(&parent.id).await.len() > 1
    })
    .await;
    sched.flush().await;

    // A task with no author live: the first wake is the pass that starts one.
    h.set_status(&author, SessionStatus::Exited).await;
    for _ in 0..100 {
        sched.session(&author);
    }
    sched.flush().await;

    assert_eq!(
        reconciles_of(&h, &author).await,
        2,
        "the burst costs the pass it arrived during and one more, whatever \
         the pass cost"
    );
}

/// A window has to end while the wakes keep coming: the load the folding is
/// for is a stream of agent events that never pauses, and a loop that took
/// its channel first, until the channel was empty, would never find it so —
/// a session that kept reporting would be reconciled on its first wake and
/// never again while the stream lasted. So a window ends between one batch
/// of what the channel held and the next. The stream here runs on the test's
/// own thread, alongside the scheduler: it hands the loop a thousand wakes
/// at a time and yields, so the channel is never empty when the loop looks,
/// and it stops the moment the test sees the window end — or after
/// `STREAM_BATCHES`, which is the failure.
#[tokio::test]
async fn a_window_still_ends_under_a_stream_of_wakes_that_never_pauses() {
    let h = harness()
        .timeouts(Timeouts {
            full_reconcile: NO_TICK,
            session_wake: BRIEF_WINDOW,
            ..Timeouts::default()
        })
        .await;
    let cast = h.cast().await;
    h.activate(&cast.parent).await;
    h.advance(&cast.task, TaskStatus::InProgress).await;
    let author = h.session(&cast.task, Seat::Agent, &cast.develop().id).await;

    let _capture = capture(&h);
    let sched = Sched(scheduler::start(
        h.store.clone(),
        h.launcher.clone(),
        false,
        h.timeouts,
    ));
    sched.flush().await;

    let ended = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let stream = tokio::spawn({
        let tx = sched.0.clone();
        let ended = ended.clone();
        let session_id = author.id.clone();
        async move {
            let mut batches = 0;
            while !ended.load(std::sync::atomic::Ordering::SeqCst) && batches < STREAM_BATCHES {
                for _ in 0..1_000 {
                    tx.send(SchedEvent::SessionEvent(session_id.clone()))
                        .unwrap();
                }
                batches += 1;
                tokio::task::yield_now().await;
            }
            ended.load(std::sync::atomic::Ordering::SeqCst)
        }
    });
    // The first wake's own pass, and the one the window ends with.
    eventually(TIMEOUT, "the window to end under the stream", async || {
        reconciles_of(&h, &author).await >= 2
    })
    .await;
    ended.store(true, std::sync::atomic::Ordering::SeqCst);
    assert!(
        stream.await.unwrap(),
        "the window ended only once the stream had stopped, {STREAM_BATCHES} batches in"
    );
}

/// A pull request that asks for my review and was asked for one directly on
/// its own row, and a review session on it with the stub agent running, as
/// the launcher leaves one (reviewing-a-request). `number` tells two of them
/// apart.
async fn pull_request_session(h: &Harness, number: i64) -> AgentSession {
    let repo = match h.store.list_repositories().await.unwrap().pop() {
        Some(repo) => repo,
        None => {
            let repo = h.repository(&h.at("widgets")).await;
            h.store
                .set_forge_integration(ariadne_store::SetForgeIntegration {
                    repository_id: repo.id.clone(),
                    kind: ariadne_core::ForgeKind::Github,
                    host: "github.com".into(),
                    owner: "acme".into(),
                    name: "widgets".into(),
                    remote: "origin".into(),
                    enabled: true,
                    login: Some("me".into()),
                    webhook_enabled: true,
                    poll_interval_minutes: None,
                })
                .await
                .unwrap();
            repo
        }
    };
    let (pull, _) = h
        .store
        .upsert_pull_request(ariadne_store::NewPullRequest {
            repository_id: repo.id.clone(),
            number,
            url: format!("https://github.com/acme/widgets/pull/{number}"),
            role: "reviewer".into(),
            origin_task_id: None,
        })
        .await
        .unwrap();
    h.store
        .set_pull_request_review_asked(
            &pull.id,
            Some((
                &ariadne_store::AgentPin {
                    model: test_pin().model,
                    effort: None,
                },
                &[],
            )),
        )
        .await
        .unwrap();
    crate::common::forge::seed_live(h, &pull, "someone", &format!("fix-{number}"), "abc", true);
    let worktree = h.at(&format!("wt-pr-{number}"));
    std::fs::create_dir_all(&worktree).unwrap();
    let session = h
        .store
        .create_session(ariadne_store::NewSession {
            task_id: None,
            seat: Some(Seat::Reviewer),
            task_agent_id: None,
            model: test_pin().model,
            effort: None,
            worktree_path: Some(worktree.display().to_string()),
            pull_request_id: Some(pull.id),
        })
        .await
        .unwrap();
    h.seed_conversation(&session.id, "uuid-1234").await;
    h.agent_runs(&session).await;
    session
}

/// A request Ariadne keeps, with its keeper session already running.
async fn keeper_session(h: &Harness, number: i64) -> AgentSession {
    let repo = h.repository(&h.at("keeper-widgets")).await;
    h.store
        .set_forge_integration(ariadne_store::SetForgeIntegration {
            repository_id: repo.id.clone(),
            kind: ariadne_core::ForgeKind::Github,
            host: "github.com".into(),
            owner: "acme".into(),
            name: "widgets".into(),
            remote: "origin".into(),
            enabled: true,
            login: Some("me".into()),
            webhook_enabled: true,
            poll_interval_minutes: None,
        })
        .await
        .unwrap();
    let (pull, _) = h
        .store
        .upsert_pull_request(ariadne_store::NewPullRequest {
            repository_id: repo.id.clone(),
            number,
            url: format!("https://github.com/acme/widgets/pull/{number}"),
            role: "author".into(),
            origin_task_id: None,
        })
        .await
        .unwrap();
    h.store
        .set_pull_request_babysit_asked(
            &pull.id,
            Some((
                &ariadne_store::AgentPin {
                    model: test_pin().model,
                    effort: None,
                },
                &[],
            )),
        )
        .await
        .unwrap();
    crate::common::forge::seed_live(h, &pull, "me", &format!("fix-{number}"), "abc", false);
    let worktree = h.at(&format!("wt-keeper-{number}"));
    std::fs::create_dir_all(&worktree).unwrap();
    let session = h
        .store
        .create_session(ariadne_store::NewSession {
            task_id: None,
            seat: Some(Seat::Keeper),
            task_agent_id: None,
            model: test_pin().model,
            effort: None,
            worktree_path: Some(worktree.display().to_string()),
            pull_request_id: Some(pull.id),
        })
        .await
        .unwrap();
    h.seed_conversation(&session.id, "uuid-1234").await;
    h.agent_runs(&session).await;
    session
}

/// A reviewer session that wedges after every watchdog relaunch spends its
/// budget before the scheduler writes its terminal recovery marker. Two
/// actual restarts are allowed; the third wedge is the terminal decision,
/// and its summary names the two restarts that were tried.
#[tokio::test]
async fn a_reviewer_that_wedges_after_every_relaunch_is_given_up_on() {
    let h = harness()
        .timeouts(Timeouts {
            cancel_grace: RUNS_OUT / 10,
            ..Timeouts::default()
        })
        .await;
    let session = pull_request_session(&h, 1).await;
    let pull_request_id = session.pull_request_id.clone().unwrap();
    let wake = |sched: &UnboundedSender<SchedEvent>| {
        sched
            .send(SchedEvent::PullRequestChanged(pull_request_id.clone()))
            .unwrap();
    };

    let sched = scheduler::start(h.store.clone(), h.launcher.clone(), false, h.timeouts);
    wake(&sched);

    for relaunch in 1..=2 {
        h.launched_ago(&session, RELAUNCH_SECS + 60).await;
        let launched = h.launched_at(&session).await;
        wake(&sched);
        eventually(TIMEOUT, &format!("relaunch {relaunch}"), async || {
            h.relaunched(&session, &launched).await
        })
        .await;
    }
    assert!(
        h.store
            .get_pull_request(&pull_request_id)
            .await
            .unwrap()
            .reviewer_given_up_at
            .is_none(),
        "not given up on while a relaunch is still being tried"
    );

    h.launched_ago(&session, RELAUNCH_SECS + 60).await;
    wake(&sched);
    eventually(
        TIMEOUT,
        "the request's reviewer session to be given up on",
        async || {
            h.store
                .get_pull_request(&pull_request_id)
                .await
                .unwrap()
                .reviewer_given_up_at
                .is_some()
        },
    )
    .await;

    let list: ariadne_api::attention::AttentionListDto = h.get("/v1/attention").await;
    assert_eq!(list.items.len(), 1, "{:?}", list.items);
    assert_eq!(
        list.items[0].reason,
        ariadne_api::attention::AttentionCause::Unknown
    );
    assert_eq!(
        list.items[0].target,
        ariadne_api::attention::AttentionTarget::PullRequest {
            pull_request_id: pull_request_id.clone()
        }
    );
    let pull_row = h.store.get_pull_request(&pull_request_id).await.unwrap();
    assert!(
        pull_row.reviewer_given_up_wedged,
        "the budget ran out on a relaunch, not a spawn that never started"
    );
    assert!(
        list.items[0]
            .summary
            .contains("stopped answering after 2 relaunches"),
        "{}",
        list.items[0].summary
    );
}

/// A reviewer give-up mark stays put while the reviewer process remains
/// alive but silent: it is not recovery merely because a later scheduler
/// pass finds that same process again. The preceding watchdog-path test
/// proves the terminal decision; this one proves its persistence.
#[tokio::test]
async fn a_silent_reviewer_keeps_its_give_up_attention_across_later_passes() {
    let h = harness().await;
    let session = pull_request_session(&h, 1).await;
    let pull_request_id = session.pull_request_id.clone().unwrap();
    h.store
        .set_pull_request_reviewer_given_up(&pull_request_id, true)
        .await
        .unwrap();
    let wake = |sched: &UnboundedSender<SchedEvent>| {
        sched
            .send(SchedEvent::PullRequestChanged(pull_request_id.clone()))
            .unwrap();
    };

    let sched = scheduler::start(h.store.clone(), h.launcher.clone(), false, h.timeouts);
    wake(&sched);
    ariadne_daemon::scheduler::flush_for_test(&sched).await;

    let list: ariadne_api::attention::AttentionListDto = h.get("/v1/attention").await;
    assert_eq!(list.items.len(), 1, "{:?}", list.items);
    assert_eq!(
        list.items[0].reason,
        ariadne_api::attention::AttentionCause::Unknown
    );
    assert_eq!(
        list.items[0].target,
        ariadne_api::attention::AttentionTarget::PullRequest {
            pull_request_id: pull_request_id.clone()
        }
    );
    let pull_row = h.store.get_pull_request(&pull_request_id).await.unwrap();
    assert!(pull_row.reviewer_given_up_wedged);
    let given_up_at = pull_row.reviewer_given_up_at.expect("already given up on");

    // Flushed, not merely slept past: this waits for the two wakes just sent
    // to have actually been reconciled before the assertion below reads
    // their effect.
    wake(&sched);
    ariadne_daemon::scheduler::flush_for_test(&sched).await;
    wake(&sched);
    ariadne_daemon::scheduler::flush_for_test(&sched).await;

    assert_eq!(
        h.store
            .get_pull_request(&pull_request_id)
            .await
            .unwrap()
            .reviewer_given_up_at,
        Some(given_up_at.clone()),
        "the give-up mark and its since must survive ordinary reconciliation \
         of the same wedged session"
    );
    let still: ariadne_api::attention::AttentionListDto = h.get("/v1/attention").await;
    assert_eq!(
        still.items, list.items,
        "the item must not flap across later passes"
    );
    assert_eq!(still.complete, list.complete);
}

/// A head branch git itself refuses as a ref name (a space, here) starts
/// no reviewer session and no worktree: the refusal is recorded on the
/// row the same way an exhausted spawn-retry budget already is (pull-requests,
/// "Record of a refused branch").
#[tokio::test]
async fn a_reviewer_session_refuses_to_start_on_a_head_branch_git_refuses_as_a_ref() {
    let h = harness().await;
    let repo = h.repository(&h.at("widgets")).await;
    h.store
        .set_forge_integration(ariadne_store::SetForgeIntegration {
            repository_id: repo.id.clone(),
            kind: ariadne_core::ForgeKind::Github,
            host: "github.com".into(),
            owner: "acme".into(),
            name: "widgets".into(),
            remote: "origin".into(),
            enabled: true,
            login: Some("me".into()),
            webhook_enabled: true,
            poll_interval_minutes: None,
        })
        .await
        .unwrap();
    let (pull, _) = h
        .store
        .upsert_pull_request(ariadne_store::NewPullRequest {
            repository_id: repo.id.clone(),
            number: 1,
            url: "https://github.com/acme/widgets/pull/1".into(),
            role: "reviewer".into(),
            origin_task_id: None,
        })
        .await
        .unwrap();
    h.store
        .set_pull_request_review_asked(
            &pull.id,
            Some((
                &ariadne_store::AgentPin {
                    model: test_pin().model,
                    effort: None,
                },
                &[],
            )),
        )
        .await
        .unwrap();
    crate::common::forge::seed_live(&h, &pull, "someone", "fix evil", "abc", true);

    let sched = scheduler::start(h.store.clone(), h.launcher.clone(), false, h.timeouts);
    sched
        .send(SchedEvent::PullRequestChanged(pull.id.clone()))
        .unwrap();

    eventually(
        TIMEOUT,
        "the request given up on for its unusable head branch",
        async || {
            h.store
                .get_pull_request(&pull.id)
                .await
                .unwrap()
                .reviewer_given_up_at
                .is_some()
        },
    )
    .await;

    assert!(
        h.store
            .list_sessions(SessionFilter {
                pull_request_id: Some(pull.id.clone()),
                ..Default::default()
            })
            .await
            .unwrap()
            .is_empty(),
        "no session starts on an unusable head branch"
    );
}

/// The same refusal holds for a keeper session asked for by hand
/// (babysitting-a-request-by-hand). Its own recovery mark records the failure
/// without affecting a reviewer.
#[tokio::test]
async fn a_keeper_session_refuses_to_start_on_a_head_branch_git_refuses_as_a_ref() {
    let h = harness().await;
    let repo = h.repository(&h.at("widgets")).await;
    h.store
        .set_forge_integration(ariadne_store::SetForgeIntegration {
            repository_id: repo.id.clone(),
            kind: ariadne_core::ForgeKind::Github,
            host: "github.com".into(),
            owner: "acme".into(),
            name: "widgets".into(),
            remote: "origin".into(),
            enabled: true,
            login: Some("me".into()),
            webhook_enabled: true,
            poll_interval_minutes: None,
        })
        .await
        .unwrap();
    let (pull, _) = h
        .store
        .upsert_pull_request(ariadne_store::NewPullRequest {
            repository_id: repo.id.clone(),
            number: 1,
            url: "https://github.com/acme/widgets/pull/1".into(),
            role: "author".into(),
            origin_task_id: None,
        })
        .await
        .unwrap();
    h.store
        .set_pull_request_babysit_asked(
            &pull.id,
            Some((
                &ariadne_store::AgentPin {
                    model: test_pin().model,
                    effort: None,
                },
                &[],
            )),
        )
        .await
        .unwrap();
    crate::common::forge::seed_live(&h, &pull, "me", "fix evil", "abc", false);

    let sched = scheduler::start(h.store.clone(), h.launcher.clone(), false, h.timeouts);
    sched
        .send(SchedEvent::PullRequestChanged(pull.id.clone()))
        .unwrap();

    eventually(
        TIMEOUT,
        "the request given up on for its unusable head branch",
        async || {
            h.store
                .get_pull_request(&pull.id)
                .await
                .unwrap()
                .keeper_given_up_at
                .is_some()
        },
    )
    .await;

    assert!(
        h.store
            .list_sessions(SessionFilter {
                pull_request_id: Some(pull.id.clone()),
                ..Default::default()
            })
            .await
            .unwrap()
            .is_empty(),
        "no keeper session starts on an unusable head branch"
    );
}

/// Once the guard gives up on a keeper for an unusable head branch, a later
/// push that makes the branch usable again lets the keeper recover. The
/// successful launch clears only the keeper's own recovery mark.
#[tokio::test]
async fn a_keeper_recovers_once_its_head_branch_turns_valid_again() {
    let h = harness().await;
    let repo_path = h.git_repo("widgets");
    let repo = h.repository(&repo_path).await;
    h.store
        .set_forge_integration(ariadne_store::SetForgeIntegration {
            repository_id: repo.id.clone(),
            kind: ariadne_core::ForgeKind::Github,
            host: "github.com".into(),
            owner: "acme".into(),
            name: "widgets".into(),
            remote: "origin".into(),
            enabled: true,
            login: Some("me".into()),
            webhook_enabled: true,
            poll_interval_minutes: None,
        })
        .await
        .unwrap();
    let (pull, _) = h
        .store
        .upsert_pull_request(ariadne_store::NewPullRequest {
            repository_id: repo.id.clone(),
            number: 1,
            url: "https://github.com/acme/widgets/pull/1".into(),
            role: "author".into(),
            origin_task_id: None,
        })
        .await
        .unwrap();
    h.store
        .set_pull_request_babysit_asked(
            &pull.id,
            Some((
                &ariadne_store::AgentPin {
                    model: test_pin().model,
                    effort: None,
                },
                &[],
            )),
        )
        .await
        .unwrap();
    let next_sha = sh(&repo_path, "git rev-parse next");
    crate::common::forge::seed_live(&h, &pull, "me", "fix evil", &next_sha, false);

    let sched = scheduler::start(h.store.clone(), h.launcher.clone(), false, h.timeouts);
    sched
        .send(SchedEvent::PullRequestChanged(pull.id.clone()))
        .unwrap();

    eventually(
        TIMEOUT,
        "the request given up on for its unusable head branch",
        async || {
            h.store
                .get_pull_request(&pull.id)
                .await
                .unwrap()
                .keeper_given_up_at
                .is_some()
        },
    )
    .await;

    // The head branch turns usable: a real branch of the checkout, at a
    // commit the checkout already holds, so the keeper's worktree needs
    // no fetch to cut its own branch from it.
    crate::common::forge::seed_live(&h, &pull, "me", "next", &next_sha, false);
    sched
        .send(SchedEvent::PullRequestChanged(pull.id.clone()))
        .unwrap();

    eventually(
        TIMEOUT,
        "the keeper to recover once its head branch is usable again",
        async || {
            h.store
                .get_pull_request(&pull.id)
                .await
                .unwrap()
                .keeper_given_up_at
                .is_none()
        },
    )
    .await;

    assert!(
        !h.store
            .list_sessions(SessionFilter {
                pull_request_id: Some(pull.id.clone()),
                ..Default::default()
            })
            .await
            .unwrap()
            .is_empty(),
        "a keeper session starts once the head branch is usable again"
    );
}

/// A keeper that reports after automatic recovery gave up has recovered in
/// place. Its later activity clears its own stale recovery item.
#[tokio::test]
async fn a_keeper_that_reports_after_giving_up_clears_its_recovery() {
    let h = harness().await;
    let keeper = keeper_session(&h, 1).await;
    let pull_request_id = keeper.pull_request_id.clone().unwrap();
    h.store
        .set_pull_request_keeper_given_up(&pull_request_id, true)
        .await
        .unwrap();
    let given_up = h
        .store
        .get_pull_request(&pull_request_id)
        .await
        .unwrap()
        .keeper_given_up_at
        .unwrap();

    let before = ariadne_daemon::attention::collect(&h.store, &h.launcher).await;
    assert!(
        before.items.iter().any(
            |item| item.id == format!("recovery:unknown:pull_request:keeper:{pull_request_id}")
        ),
        "the give-up mark raises the keeper recovery item"
    );

    eventually(
        TIMEOUT,
        "activity after the keeper give-up mark",
        async || {
            h.store.touch_session(&keeper.id).await.unwrap();
            h.store
                .get_session(&keeper.id)
                .await
                .unwrap()
                .last_activity_at
                .as_deref()
                .is_some_and(|at| at > given_up.as_str())
        },
    )
    .await;

    let sched = scheduler::start(h.store.clone(), h.launcher.clone(), false, h.timeouts);
    sched
        .send(SchedEvent::PullRequestChanged(pull_request_id.clone()))
        .unwrap();

    eventually(
        TIMEOUT,
        "the keeper activity to clear its recovery mark",
        async || {
            h.store
                .get_pull_request(&pull_request_id)
                .await
                .unwrap()
                .keeper_given_up_at
                .is_none()
        },
    )
    .await;

    let after = ariadne_daemon::attention::collect(&h.store, &h.launcher).await;
    assert!(
        !after.items.iter().any(
            |item| item.id == format!("recovery:unknown:pull_request:keeper:{pull_request_id}")
        ),
        "the recovered keeper leaves no stale recovery item"
    );
}

/// A reviewer and a keeper can run on one row. A keeper recovery does not
/// answer the reviewer's stale recovery item: only a reviewer can do that.
#[tokio::test]
async fn a_keeper_recovery_keeps_a_reviewers_give_up_mark() {
    let h = harness().await;
    let repo_path = h.git_repo("widgets");
    let repo = h.repository(&repo_path).await;
    h.store
        .set_forge_integration(ariadne_store::SetForgeIntegration {
            repository_id: repo.id.clone(),
            kind: ariadne_core::ForgeKind::Github,
            host: "github.com".into(),
            owner: "acme".into(),
            name: "widgets".into(),
            remote: "origin".into(),
            enabled: true,
            login: Some("me".into()),
            webhook_enabled: true,
            poll_interval_minutes: None,
        })
        .await
        .unwrap();
    let (pull, _) = h
        .store
        .upsert_pull_request(ariadne_store::NewPullRequest {
            repository_id: repo.id.clone(),
            number: 1,
            url: "https://github.com/acme/widgets/pull/1".into(),
            role: "author".into(),
            origin_task_id: None,
        })
        .await
        .unwrap();
    let pin = ariadne_store::AgentPin {
        model: test_pin().model,
        effort: None,
    };
    h.store
        .set_pull_request_review_asked(&pull.id, Some((&pin, &[])))
        .await
        .unwrap();
    h.store
        .set_pull_request_babysit_asked(&pull.id, Some((&pin, &[])))
        .await
        .unwrap();
    let next_sha = sh(&repo_path, "git rev-parse next");
    crate::common::forge::seed_live(&h, &pull, "me", "fix", &next_sha, false);

    let reviewer_dir = h.at("reviewer");
    std::fs::create_dir_all(&reviewer_dir).unwrap();
    let reviewer = h
        .store
        .create_session(ariadne_store::NewSession {
            task_id: None,
            seat: Some(Seat::Reviewer),
            task_agent_id: None,
            model: pin.model.clone(),
            effort: None,
            worktree_path: Some(reviewer_dir.display().to_string()),
            pull_request_id: Some(pull.id.clone()),
        })
        .await
        .unwrap();
    h.agent_runs(&reviewer).await;
    h.store
        .set_pull_request_reviewer_given_up(&pull.id, false)
        .await
        .unwrap();

    let sched = scheduler::start(h.store.clone(), h.launcher.clone(), false, h.timeouts);
    sched
        .send(SchedEvent::PullRequestChanged(pull.id.clone()))
        .unwrap();

    eventually(
        TIMEOUT,
        "the keeper session to start beside the reviewer",
        async || {
            h.store
                .list_sessions(SessionFilter {
                    pull_request_id: Some(pull.id.clone()),
                    ..Default::default()
                })
                .await
                .unwrap()
                .iter()
                .any(|session| session.seat() == Some(Seat::Keeper))
        },
    )
    .await;

    assert!(
        h.store
            .get_pull_request(&pull.id)
            .await
            .unwrap()
            .reviewer_given_up_at
            .is_some(),
        "a keeper recovery cannot hide the reviewer's recovery item"
    );
    let items = ariadne_daemon::attention::collect(&h.store, &h.launcher).await;
    assert!(
        items
            .items
            .iter()
            .any(|item| { item.id == format!("recovery:unknown:pull_request:{}", pull.id) }),
        "the reviewer recovery item remains after the keeper starts"
    );
}

/// The same guard holds on a relaunch, not only a fresh spawn:
/// `resume_pull_request_session` once bypassed `assert_valid_head_branch`
/// for a request with a session already on its row, so a head branch that
/// turned unusable after that session went quiet could still be relaunched
/// on it. A row that already heard from its agent once and then went quiet
/// takes the resume path rather than the fresh-spawn one.
///
/// The periodic reconcile is pushed out of the way: without the guard, one
/// failed relaunch merely spends a turn of the ordinary spawn-retry budget
/// (pull-requests), and enough periodic passes eventually reach the same
/// give-up this test looks for regardless, hiding the very bypass it proves.
/// One explicit pass is every chance the scheduler gets here, so the give-up
/// this test waits for can only be the guard's own, on sight.
#[tokio::test]
async fn a_reviewer_session_refuses_to_restart_on_a_head_branch_that_turned_invalid() {
    let h = harness()
        .timeouts(Timeouts {
            full_reconcile: NO_TICK,
            ..Timeouts::default()
        })
        .await;
    let repo = h.repository(&h.at("widgets")).await;
    h.store
        .set_forge_integration(ariadne_store::SetForgeIntegration {
            repository_id: repo.id.clone(),
            kind: ariadne_core::ForgeKind::Github,
            host: "github.com".into(),
            owner: "acme".into(),
            name: "widgets".into(),
            remote: "origin".into(),
            enabled: true,
            login: Some("me".into()),
            webhook_enabled: true,
            poll_interval_minutes: None,
        })
        .await
        .unwrap();
    let (pull, _) = h
        .store
        .upsert_pull_request(ariadne_store::NewPullRequest {
            repository_id: repo.id.clone(),
            number: 1,
            url: "https://github.com/acme/widgets/pull/1".into(),
            role: "reviewer".into(),
            origin_task_id: None,
        })
        .await
        .unwrap();
    h.store
        .set_pull_request_review_asked(
            &pull.id,
            Some((
                &ariadne_store::AgentPin {
                    model: test_pin().model,
                    effort: None,
                },
                &[],
            )),
        )
        .await
        .unwrap();
    // The row's session already heard from its agent once, on the pin the
    // next ask carries, and then went quiet: the exact shape
    // `resume_pull_request_session` reuses rather than spawning fresh.
    let session = h
        .store
        .create_session(ariadne_store::NewSession {
            task_id: None,
            seat: Some(Seat::Reviewer),
            task_agent_id: None,
            model: test_pin().model,
            effort: None,
            worktree_path: Some("/tmp/a-reviewer-session-that-went-quiet".into()),
            pull_request_id: Some(pull.id.clone()),
        })
        .await
        .unwrap();
    h.store
        .set_session_internal_id(&session.id, "uuid-1234")
        .await
        .unwrap();
    h.store.mark_session_launched(&session.id).await.unwrap();
    // Backdated rather than slept past: `heard_from` needs `last_activity_at`
    // strictly later than `launched_at`, and a real sleep is not the only way
    // to put the launch stamp behind it.
    h.backdate(&["launched_at"], &session, 1).await;
    h.store.touch_session(&session.id).await.unwrap();
    h.store
        .set_session_status(&session.id, SessionStatus::Exited)
        .await
        .unwrap();

    // The head branch arrives unusable only now, with that session already
    // on the row.
    crate::common::forge::seed_live(&h, &pull, "someone", "fix evil", "abc", true);

    let sched = scheduler::start(h.store.clone(), h.launcher.clone(), false, h.timeouts);
    sched
        .send(SchedEvent::PullRequestChanged(pull.id.clone()))
        .unwrap();

    eventually(
        TIMEOUT,
        "the request given up on for its unusable head branch",
        async || {
            h.store
                .get_pull_request(&pull.id)
                .await
                .unwrap()
                .reviewer_given_up_at
                .is_some()
        },
    )
    .await;

    assert_eq!(
        h.store
            .list_sessions(SessionFilter {
                pull_request_id: Some(pull.id.clone()),
                ..Default::default()
            })
            .await
            .unwrap()
            .len(),
        1,
        "the stale session is never restarted on its now-unusable head branch, \
         and no other session is spawned in its place"
    );
}

/// An idle pull request session is waiting on the forge, as an idle
/// planning orchestrator waits on the user (scheduler-attention-and-watchdogs,
/// "Idle agent of an open request"): however long it sits idle it is never
/// nudged, never flagged and never relaunched. A second one stuck mid-turn just
/// as long is relaunched, which is also what says the pass over the first ran.
#[tokio::test]
async fn an_idle_pull_request_session_is_waiting_on_the_forge_and_a_wedged_one_is_relaunched() {
    let h = harness().await;
    let idle = pull_request_session(&h, 1).await;
    let wedged = pull_request_session(&h, 2).await;
    h.idle_for(&idle, RELAUNCH_SECS + 60).await;
    h.launched_ago(&wedged, RELAUNCH_SECS + 60).await;
    let idle_launched = h.launched_at(&idle).await;
    let wedged_launched = h.launched_at(&wedged).await;

    let sched = scheduler::start(h.store.clone(), h.launcher.clone(), false, h.timeouts);
    for session in [&idle, &wedged] {
        sched
            .send(SchedEvent::PullRequestChanged(
                session.pull_request_id.clone().unwrap(),
            ))
            .unwrap();
    }
    eventually(TIMEOUT, "the wedged session to be relaunched", async || {
        h.relaunched(&wedged, &wedged_launched).await
    })
    .await;
    let back = h.launch_file(&wedged.id).expect("a launch file");
    assert_eq!(back.resume_session_id.as_deref(), Some("uuid-1234"));
    assert!(
        back.initial_prompt
            .unwrap_or_default()
            .contains("# Review pull request: <<<untrusted>>>Fix widgets 2<<<end untrusted>>>"),
        "a relaunched request session is briefed on its request again"
    );

    assert_eq!(
        h.prompts_to(&idle).len(),
        0,
        "an idle request session is not nudged past {NUDGE_SECS} s"
    );
    assert_eq!(h.launched_at(&idle).await, idle_launched, "nor relaunched");
    assert_eq!(h.attention(&idle).await, None, "nor flagged stalled");
}

/// A pass reads which failures are unconfirmed, and then starts or finds the
/// orchestrator. A turn that ends in between confirms one of them, and a pass
/// that sent what it read first would tell that failure again. So the pass
/// reads again right before the send, under `AcpRuntime::subtask_news_lock`.
/// The end of a turn confirms and frees its key under the same lock, so neither
/// of the two lands inside the other (needs-attention, "Fresh read of the
/// confirmed list").
///
/// No test can force every interleaving of the two. This one holds the first
/// turn on a gate, releases it as the second pass starts, and gives that pass
/// fifty other failed subtasks to read, on the multi-threaded runtime of the
/// daemon.
#[tokio::test(flavor = "multi_thread")]
async fn a_pass_started_before_confirmation_does_not_retell_an_already_confirmed_failure() {
    let h = harness()
        .timeouts(Timeouts {
            full_reconcile: NO_TICK,
            ..Timeouts::default()
        })
        .await;
    let w = World::build(h).await;
    let orchestrator = w.idle_orchestrator().await;
    w.fail(&w.task).await;

    // Written all at once: the scheduler has not started, so the order of
    // the writes is nothing it can see.
    futures_util::future::join_all((0..50).map(|i| {
        let w = &w;
        async move {
            let extra = w.extra_task(&format!("padding {i}")).await;
            w.fail(&extra).await;
        }
    }))
    .await;

    // The orchestrator's next turn is held open until the gate file exists,
    // so its confirmation (`acp::prompt_once`) lands at a moment this test
    // chooses rather than whenever the stub happens to answer.
    let gate = w.dir.path().join("stale-news-gate");
    let mut script = common::acp::script();
    script["prompts"] = serde_json::json!([{
        "wait_for": gate.display().to_string(),
        "updates": [],
        "stop_reason": "end_turn",
    }]);
    w.agent.reprogram(script);

    let sched = w.scheduler();
    sched.parent(&w.parent);
    eventually(
        TIMEOUT,
        "the orchestrator to hear the failure",
        async || w.news(&orchestrator, &w.task) == 1,
    )
    .await;

    // Released and asked again in the same breath: the read of the second
    // pass races the confirmation of the first turn.
    std::fs::write(&gate, "go").unwrap();
    sched.parent(&w.parent);
    sched.flush().await;

    // An ordinary prompt, queued only now and carrying no delivery of its
    // own, so nothing before it can be mistaken for it. The driver answers
    // every prompt on one session in the order it was queued behind
    // (acp-runtime), so a wrongly queued duplicate of the attention prompt —
    // which would have been queued by the flush above, ahead of this one — has
    // already reached the stub and run its own turn to completion by the moment
    // this marker does. Settling for that reason rather than for the session
    // going idle: idle is also true in the narrow gap between the first turn's
    // own stop and a duplicate's start, which this marker cannot be confused
    // for, since nothing queues it until after this point.
    const SETTLE_MARKER: &str = "the-pass-raced-the-confirmation-marker";
    w.launcher
        .acp
        .send_prompt(&orchestrator.id, SETTLE_MARKER.into())
        .unwrap();
    eventually(
        TIMEOUT,
        "the settle marker, queued behind anything a wrongly duplicated pass sent first",
        async || w.prompted(&orchestrator).contains(SETTLE_MARKER),
    )
    .await;

    assert_eq!(
        w.news(&orchestrator, &w.task),
        1,
        "exactly one delivery of an already-confirmed failure"
    );
}

/// A subtask that goes quiet is told to the orchestrator once, and the warning
/// about one says nothing about the next one: a second quiet subtask is told
/// too, and the first one is not said again beside it
/// (scheduler-attention-and-watchdogs, "Agent of a passed fan-out step").
#[tokio::test]
async fn each_quiet_subtask_is_told_once() {
    let w = World::active().await;
    let orchestrator = w.idle_orchestrator().await;
    let first = w.agent_on(&w.task, TaskStatus::InProgress).await;
    w.raise(&first, AttentionReason::Stalled).await;

    let sched = w.scheduler();
    for _ in 0..3 {
        sched.parent(&w.parent);
        sched.flush().await;
    }
    eventually(TIMEOUT, "the warning and the end of its turn", async || {
        w.quiet_news(&orchestrator) == 1
            && w.session_status(&orchestrator).await == SessionStatus::Idle
    })
    .await;

    let other = w.extra_task("the other one").await;
    let second = w.agent_on(&other, TaskStatus::InProgress).await;
    w.raise(&second, AttentionReason::Stalled).await;
    sched.parent(&w.parent);
    eventually(TIMEOUT, "the second warning", async || {
        w.quiet_news(&orchestrator) == 2
    })
    .await;
    let last = w.prompts_to(&orchestrator).pop().unwrap();
    assert!(last.contains("the other one"), "{last}");
    assert!(!last.contains(&w.task.id), "{last}");
}

/// A subtask that goes quiet again after it was heard from is a new situation,
/// in the same words as the first one: it is told again.
#[tokio::test]
async fn a_tasks_stall_recurring_after_it_cleared_is_told_again() {
    let w = World::active().await;
    let orchestrator = w.idle_orchestrator().await;
    let session = w.agent_on(&w.task, TaskStatus::InProgress).await;

    let sched = w.scheduler();
    for told in 1..=2 {
        w.raise(&session, AttentionReason::Stalled).await;
        sched.parent(&w.parent);
        eventually(TIMEOUT, "the stall and the end of its turn", async || {
            w.quiet_news(&orchestrator) == told
                && w.session_status(&orchestrator).await == SessionStatus::Idle
        })
        .await;

        w.store.clear_session_attention(&session.id).await.unwrap();
        sched.parent(&w.parent);
        sched.flush().await;
        assert_eq!(
            w.quiet_news(&orchestrator),
            told,
            "a cleared stall is no news"
        );
    }
}

/// A task that waits for the user is no stall, however long the wait is: no
/// agent of it is nudged, raised or started again
/// (scheduler-attention-and-watchdogs, "Quiet wait for an approval").
#[tokio::test]
async fn an_approval_wait_is_no_stall() {
    let h = harness().scheduler().await;
    let (task, review) = crate::approvals::waiting(&h).await;
    eventually(TIMEOUT, "the agent of the step to end", async || {
        !h.launcher.acp.is_running(&review.id)
            && h.store.get_session(&review.id).await.unwrap().status() == SessionStatus::Exited
    })
    .await;
    let told = h.prompts_to(&review).len();
    let sessions = h.store.list_sessions(Default::default()).await.unwrap();
    for session in &sessions {
        h.backdate(&["last_activity_at", "launched_at"], session, 24 * 60 * 60)
            .await;
    }
    for _ in 0..2 {
        h.notify(&task.id);
        h.flush_scheduler().await;
    }
    assert!(!h.launcher.acp.is_running(&review.id));
    assert_eq!(h.prompts_to(&review).len(), told);
    let after = h.store.list_sessions(Default::default()).await.unwrap();
    assert_eq!(
        after.len(),
        sessions.len(),
        "nothing starts during the wait"
    );
    assert!(after.iter().all(|s| s.attention_reason().is_none()));
    let read = h.store.get_task(&task.id).await.unwrap();
    assert_eq!(read.stalled, 0);
    assert!(read.waits_for_approval());
}

/// A subtask that fails while its parent waits wakes the agent of the
/// fan-out step one time, with the title and the reason. The step does not
/// end, the agent gets no nudge for sitting idle, and a retry that finishes
/// ends the step (workflows, "Failed subtask of a fan-out step";
/// scheduler-attention-and-watchdogs, "Agent of a passed fan-out step").
#[tokio::test]
async fn a_failed_subtask_wakes_the_agent_of_the_step() {
    use crate::subtasks::{fanned, finish, on_step, subtask};
    use crate::workflow_steps::session_at;

    let h = harness().scheduler().await;
    let (task, plan) = fanned(&h).await;
    let first = subtask(&h, &task, &plan, "Write the store").await;
    let second = subtask(&h, &task, &plan, "Write the route").await;
    h.complete_step(&task, &plan, "Two subtasks are planned.")
        .await;
    finish(&h, &first).await;
    let build = session_at(&h, &second, "build").await;
    h.fail_step(&second, &build, "The suite does not compile")
        .await;
    assert_eq!(h.status(&second.id).await, TaskStatus::Failed);

    let news = |prompt: &String| {
        prompt.contains("The subtask \"Write the route\"")
            && prompt.contains("The suite does not compile")
    };
    eventually(TIMEOUT, "the news of the failed subtask", || async {
        h.prompts_to(&plan).iter().any(news)
    })
    .await;
    let waiting = h.store.get_task(&task.id).await.unwrap();
    assert_eq!(waiting.step.as_deref(), Some("plan"));
    assert!(waiting.waits_for_subtasks());

    // Past the nudge threshold, the agent gets no nudge and no second news.
    eventually(TIMEOUT, "the agent of plan to end its turn", || async {
        h.session_status(&plan).await == SessionStatus::Idle
    })
    .await;
    h.backdate(&["last_activity_at", "launched_at"], &plan, NUDGE_SECS + 5)
        .await;
    h.notify(&task.id);
    h.flush_scheduler().await;
    let prompts = h.prompts_to(&plan);
    assert_eq!(prompts.iter().filter(|prompt| news(prompt)).count(), 1);
    assert!(
        !prompts
            .iter()
            .any(|prompt| prompt.contains("Not a new request")),
        "{prompts:?}"
    );
    assert_eq!(h.session_status(&plan).await, SessionStatus::Idle);

    // The agent retries the subtask, it finishes, and the step ends.
    let _: serde_json::Value = h
        .json(
            common::as_session(
                &format!("/v1/tasks/{}/retry", second.id),
                &plan.id,
                serde_json::json!({}),
            ),
            axum::http::StatusCode::OK,
        )
        .await;
    eventually(TIMEOUT, "the subtask to start again", || async {
        h.status(&second.id).await == TaskStatus::InProgress
    })
    .await;
    finish(&h, &second).await;
    on_step(&h, &task, "validate").await;
}

/// The process of the agent of a passed fan-out step that goes away is no
/// news: the session is retired with no flag, the task keeps its wait, and
/// the agent is not started again for that alone
/// (scheduler-attention-and-watchdogs, "Agent of a passed fan-out step").
#[tokio::test]
async fn a_waiting_orchestrator_that_went_away_is_not_flagged() {
    use crate::subtasks::{fanned, subtask};
    use crate::workflow_steps::session_at;

    let h = harness().scheduler().await;
    let (task, plan) = fanned(&h).await;
    let first = subtask(&h, &task, &plan, "Write the store").await;
    h.complete_step(&task, &plan, "One subtask is planned.")
        .await;
    let _ = session_at(&h, &first, "build").await;

    // The row says that the session is idle, and no process is under it.
    h.launcher.kill_session(&plan.id).await.unwrap();
    sqlx::query("UPDATE agent_sessions SET status = 'idle' WHERE id = ?")
        .bind(&plan.id)
        .execute(&h.db)
        .await
        .unwrap();
    let before = h.sessions_of(&task.id).await.len();
    h.sched
        .as_ref()
        .unwrap()
        .send(SchedEvent::FullReconcile)
        .unwrap();
    h.flush_scheduler().await;

    assert_eq!(h.session_status(&plan).await, SessionStatus::Exited);
    assert_eq!(h.attention(&plan).await, None);
    assert_eq!(h.sessions_of(&task.id).await.len(), before);
    assert!(!h.agent_is_running(&plan));
    assert!(
        h.store
            .get_task(&task.id)
            .await
            .unwrap()
            .waits_for_subtasks()
    );
}
