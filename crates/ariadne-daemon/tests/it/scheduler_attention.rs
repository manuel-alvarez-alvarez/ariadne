//! What the scheduler notices about agents that stopped working.
//!
//! One clock — how long since the session was last heard from at all — and
//! one timeline on it: a nudge, then the user, then the agent killed and put
//! back on its feet. The three thresholds are the scheduler's own,
//! read from it rather than copied, so a test says "past the nudge" and means
//! whatever that is today. Every seat is under it, since every seat can go
//! quiet: the orchestrator of a goal still being planned, and the agent of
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
use ariadne_core::{Actor, AttentionReason, GoalStatus, Seat, SessionStatus, TaskStatus};
// The watchdog's timeline and the orchestrator's budget come from the scheduler
// rather than being written down again here, so that moving a threshold moves
// the tests with it instead of leaving them backdating clocks past a number
// nothing uses any more.
use ariadne_daemon::scheduler::{
    self, QUIET_FLAG_SECS as FLAG_SECS, QUIET_NUDGE_SECS as NUDGE_SECS,
    QUIET_RELAUNCH_SECS as RELAUNCH_SECS, START_GRACE_SECS, SchedEvent,
};
use ariadne_daemon::timeouts::Timeouts;
use ariadne_store::defaults::PULL_REQUEST_WORKFLOW;
use ariadne_store::{AgentSession, Goal, NewTaskAgent, SessionFilter, Task};

#[cfg(unix)]
use common::sh;
use common::{Harness, QUIET, RUNS_OUT, TIMEOUT, eventually, harness, test_pin};

/// The budget the goal's orchestrator spends: how many attempts starting one is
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

/// One daemon, one goal, and the agents a test puts under it.
///
/// Everything a test writes goes through the harness it derefs to; what this
/// adds is the goal and task the watchdog is watched over, and a scheduler
/// started only once the seeding is done.
struct World {
    h: Harness,
    goal: Goal,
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
    /// An active goal with one task on it.
    async fn active() -> World {
        World::build(harness().await).await
    }

    /// An active goal on the `develop-review-pr` workflow, whose last column
    /// keeps the request the task opens.
    async fn on_pull_requests() -> World {
        let h = harness().await;
        let cast = h.active_cast_running(Some(PULL_REQUEST_WORKFLOW)).await;
        World {
            develop: cast.develop().id.clone(),
            review: cast.review().id.clone(),
            h,
            goal: cast.goal,
            task: cast.task,
        }
    }

    /// An active goal whose scheduler reconciles everything once, at the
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
        let goal = h.activate(&cast.goal).await;
        World {
            develop: cast.develop().id.clone(),
            review: cast.review().id.clone(),
            h,
            goal,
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
            .find(|a| a.step == step)
            .unwrap_or_else(|| panic!("the task has no agent on column {step}"))
            .id
    }

    /// Another task on the same goal, with the same agents behind it.
    async fn extra_task(&self, title: &str) -> Task {
        let repo = self
            .store
            .list_goal_repositories(&self.goal.id)
            .await
            .unwrap()[0]
            .clone();
        self.store
            .create_task(ariadne_store::NewTask {
                goal_id: self.goal.id.clone(),
                repo_id: repo.id,
                title: title.into(),
                description: "do things".into(),
                agents: vec![
                    NewTaskAgent::new("develop", ["coding"], test_pin()),
                    NewTaskAgent::new("review", ["code-review"], test_pin()),
                    NewTaskAgent::new("merge", ["merge"], test_pin()),
                ],
                depends_on: vec![],
            })
            .await
            .unwrap()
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
        let session = self
            .session(&self.goal, Some(task), Seat::Agent, &develop)
            .await;
        self.agent_runs(&session).await;
        session
    }

    /// The develop agent of a task whose column moved on to `review`: an
    /// agent nothing is waiting on any more, with a stub running under it.
    async fn agent_left_behind(&self, task: &Task) -> AgentSession {
        self.advance_to(task, "review").await;
        self.briefed(task).await;
        let develop = self.develop_of(task).await;
        let session = self
            .session(&self.goal, Some(task), Seat::Agent, &develop)
            .await;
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

    fn goal(&self, goal: &Goal) {
        self.0
            .send(SchedEvent::GoalChanged(goal.id.clone()))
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

/// Planning turns never receive automatic nudges or stalled flags.
/// The separate planning producer can request console input (031).
#[tokio::test]
async fn an_idle_planning_orchestrator_is_never_nudged_or_flagged_stalled() {
    let h = harness().await;
    let goal = h.planning_goal().await;
    let session = h.orchestrator_session(&goal).await;
    h.agent_runs(&session).await;
    h.idle_for(&session, FLAG_SECS + 60).await;

    // A second orchestrator, stuck mid-turn for exactly as long: its flag is
    // what says the pass over this goal ran to completion.
    let control = h.orchestrator_session(&goal).await;
    h.agent_runs(&control).await;
    h.launched_ago(&control, FLAG_SECS + 60).await;

    let sched = Sched(scheduler::start(
        h.store.clone(),
        h.launcher.clone(),
        false,
        h.timeouts,
    ));
    sched.goal(&goal);
    eventually(
        TIMEOUT,
        "the mid-turn orchestrator to be raised",
        async || h.attention(&control).await == Some(AttentionReason::Stalled),
    )
    .await;

    assert_eq!(
        h.prompts_to(&session).len(),
        0,
        "an orchestrator between turns is waiting on the user, not silent"
    );
    assert_eq!(
        h.attention(&session).await,
        None,
        "and it is not flagged stalled while it waits"
    );
}

/// The agent of a later column is watched the same way once its column is
/// the task's.
#[tokio::test]
async fn a_review_column_agent_idle_past_the_threshold_is_raised_on_its_session() {
    let w = World::active().await;
    w.advance_to(&w.task, "review").await;
    let session = w
        .session(&w.goal, Some(&w.task), Seat::Agent, &w.review)
        .await;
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

/// An agent waiting on its own question (021) waits on a person: however
/// long it is silent, no watchdog nudges it, flags it or relaunches it.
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
/// An orchestrator, so that nothing but the sweep is under test: the goal's own
/// reconciliation cannot start a replacement here (the repository is not a git
/// repository) and would have nothing to say about attention if it could.
#[tokio::test]
async fn a_vanished_agent_with_work_still_active_is_flagged_disconnected() {
    let h = harness().cannot_spawn().await;
    let goal = h.planning_goal().await;
    // Launched and running in the database, with no agent process under it.
    // Launched rather than merely written, since a row whose start is still
    // in front of it has no agent yet for reasons that are nobody's alarm —
    // which is the grace window's own test below. And heard from since that
    // launch, because an agent that had been working and lost its process is
    // what this is about: one that came up and was never heard from at all is
    // a death on arrival, which the goal reads as a launch of its own that
    // failed (rule 27).
    let session = h.orchestrator_session(&goal).await;
    h.launched_ago(&session, 60).await;
    h.store.touch_session(&session.id).await.unwrap();
    // And a second one that was sitting on a question that died with it.
    let on_a_prompt = h.orchestrator_session(&goal).await;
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
    sched.goal(&goal);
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
    let session = w
        .session(&w.goal, Some(&w.task), Seat::Agent, &w.develop)
        .await;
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
    let left_behind = w
        .session(&w.goal, Some(&in_review), Seat::Agent, &w.develop)
        .await;

    let cancelled_task = w.extra_task("cancelled").await;
    let cancelled = w
        .session(&w.goal, Some(&cancelled_task), Seat::Agent, &w.develop)
        .await;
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
    let goal = h.planning_goal().await;
    // The orchestrator cwd has to exist for the spawn to get off the ground.
    std::fs::create_dir_all(h.dir.path().join("repo")).unwrap();
    let session = h.orchestrator_session(&goal).await;
    h.set_status(&session, SessionStatus::Exited).await;
    h.raise(&session, AttentionReason::Disconnected).await;

    // Nothing live for the goal, so reconciliation starts a new orchestrator.
    let sched = Sched(scheduler::start(
        h.store.clone(),
        h.launcher.clone(),
        false,
        h.timeouts,
    ));
    sched.goal(&goal);
    eventually(
        TIMEOUT,
        "the replacement orchestrator to be running",
        async || {
            h.store
                .list_sessions(ariadne_store::SessionFilter {
                    goal_id: Some(goal.id.clone()),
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
/// down is the one that holds the plan. So a goal whose orchestrator left a
/// conversation behind gets that orchestrator back — the same row, resumed on
/// that conversation — rather than a new one started from the briefing, and
/// a new row beside it on every restart.
#[tokio::test]
async fn an_orchestrator_whose_agent_went_away_is_resumed_in_its_own_row() {
    let h = harness().await;
    let goal = h.planning_goal().await;
    std::fs::create_dir_all(h.dir.path().join("repo")).unwrap();
    let session = h.orchestrator_session(&goal).await;
    h.seed_conversation(&session.id, "uuid-1234").await;
    h.set_status(&session, SessionStatus::Exited).await;
    h.raise(&session, AttentionReason::Disconnected).await;

    let sched = Sched(scheduler::start(
        h.store.clone(),
        h.launcher.clone(),
        false,
        h.timeouts,
    ));
    sched.goal(&goal);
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

    let rows = orchestrators(&h, &goal).await;
    assert_eq!(rows.len(), 1, "one goal, one orchestrator: {rows:?}");
    let launch = h.launch_file(&session.id).expect("a launch file");
    assert_eq!(
        launch.resume_session_id.as_deref(),
        Some("uuid-1234"),
        "on the conversation it left behind"
    );
    assert_eq!(h.attention(&session).await, None, "and the alarm is down");
}

/// A taskless orchestrator that goes quiet again after every relaunch has
/// no task to fail instead — unlike a column's agent, whose task carries
/// why it ended. This exhausted-relaunch decision is its own give-up,
/// recorded the same way the spawn-retry path's own give-up already is
/// (`Goal::orchestrator_given_up_at`), so `GET /v1/attention` still
/// raises one item for it rather than leaving only the bare `stalled`
/// flag the watchdog itself has stopped acting on.
#[tokio::test]
async fn an_orchestrator_that_wedges_after_every_relaunch_is_given_up_on_without_a_task_to_fail() {
    let h = harness().await;
    let goal = h.planning_goal().await;
    std::fs::create_dir_all(h.dir.path().join("repo")).unwrap();
    let session = h.orchestrator_session(&goal).await;
    h.agent_runs(&session).await;

    let sched = Sched(scheduler::start(
        h.store.clone(),
        h.launcher.clone(),
        false,
        h.timeouts,
    ));
    sched.goal(&goal);

    // Two relaunches out of the budget of three, each one wedging again.
    for relaunch in 1..=2 {
        h.launched_ago(&session, RELAUNCH_SECS + 60).await;
        let launched = h.launched_at(&session).await;
        sched.goal(&goal);
        eventually(TIMEOUT, &format!("relaunch {relaunch}"), async || {
            h.relaunched(&session, &launched).await
        })
        .await;
    }
    assert!(
        h.store
            .get_goal(&goal.id)
            .await
            .unwrap()
            .orchestrator_given_up_at
            .is_none(),
        "not given up on while a relaunch is still being tried"
    );

    // And it wedges once more: the budget runs out.
    h.launched_ago(&session, RELAUNCH_SECS + 60).await;
    sched.goal(&goal);

    eventually(
        TIMEOUT,
        "the goal's orchestrator to be given up on",
        async || {
            h.store
                .get_goal(&goal.id)
                .await
                .unwrap()
                .orchestrator_given_up_at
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
    assert_eq!(list.items[0].affected[0].id, goal.id);
    let goal_row = h.store.get_goal(&goal.id).await.unwrap();
    assert!(
        goal_row.orchestrator_given_up_wedged,
        "the budget ran out on a relaunch, not a spawn that never started"
    );
    // The jump straight from the first pass to the relaunch threshold
    // (`h.launched_ago(&session, RELAUNCH_SECS + 60)`) skips the flag
    // threshold entirely, so the alarm session never actually carries
    // `AttentionReason::Stalled` — the summary's cause must still read
    // right, read from the persisted mark rather than inferred from that
    // flag. Only two relaunches actually ran: the third call gave up in
    // place of relaunching, per `SPAWN_RETRY_BUDGET - 1`.
    assert!(
        list.items[0]
            .summary
            .contains("stopped answering after 2 relaunches"),
        "{}",
        list.items[0].summary
    );
    let given_up_at = goal_row
        .orchestrator_given_up_at
        .expect("already given up on");

    // The exhausted relaunch left the wedged session alive, still silent.
    // A later pass finding that same, still-live session must not clear
    // the give-up mark, re-set it with a new `since`, or otherwise change
    // the item a client already has: no genuine recovery happened.
    // Flushed, not merely slept past: this waits for the two passes just
    // sent to have actually been reconciled to completion before the
    // assertion below reads their effect.
    sched.goal(&goal);
    sched.flush().await;
    sched.goal(&goal);
    sched.flush().await;

    assert_eq!(
        h.store
            .get_goal(&goal.id)
            .await
            .unwrap()
            .orchestrator_given_up_at,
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

/// Resuming an agent is the recovery: whatever it needed the user for goes
/// with the relaunch, so a session that came back drops off the attention
/// list.
#[tokio::test]
async fn resuming_a_session_clears_its_attention() {
    let w = World::active().await;
    let session = w
        .session(&w.goal, Some(&w.task), Seat::Agent, &w.develop)
        .await;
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

    // One goal, walked from planning to active, so every seat is retired in
    // the state its own work is still going in.
    let h = harness().await;
    let cast = h.cast().await;
    let orchestrator_session = h.orchestrator_session(&cast.goal).await;
    assert_eq!(
        retire_on(&h, &orchestrator_session, AttentionReason::WaitingInput).await,
        None,
        "the goal is still being planned, and the orchestrator is still waiting on nobody"
    );

    let goal = h.activate(&cast.goal).await;
    h.advance(&cast.task, TaskStatus::InProgress).await;
    let author_session = h
        .session(&goal, Some(&cast.task), Seat::Agent, &cast.develop().id)
        .await;
    let review = h.task_on(&goal, &cast.repo, "in review", test_pin()).await;
    h.advance_to(&review, "review").await;
    let reviewer_session = h
        .session(&goal, Some(&review), Seat::Agent, &cast.review().id)
        .await;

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
    let goal = h.planning_goal().await;

    // Written the way an older daemon left them: ended, and still saying they
    // are waiting on somebody.
    let mut sessions = Vec::new();
    for reason in [
        AttentionReason::WaitingInput,
        AttentionReason::AgentError,
        AttentionReason::Stalled,
    ] {
        let session = h.orchestrator_session(&goal).await;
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
    let coming_up = w
        .session(&w.goal, Some(&w.task), Seat::Agent, &w.develop)
        .await;
    let never_came_up = w
        .session(&w.goal, Some(&w.task), Seat::Agent, &w.develop)
        .await;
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

// -- finished goals ---------------------------------------------------------

/// A finished goal owns nothing live, and the scheduler keeps it that way on
/// every pass rather than only on the way in.
///
/// The kill that runs at the transition is a one-off: a `resume` landing just
/// after it — the UI's button on the orchestrator of a goal that had completed
/// seconds earlier — puts an agent back under a goal with no work left, where
/// it sits for ever holding the machine awake. So the completed arm reconciles
/// like every other one — convergently, rather than re-issuing the kill every
/// tick at a session that has already ended.
#[tokio::test]
async fn a_session_that_outlived_its_completed_goal_is_killed() {
    let h = harness().await;
    let goal = h.planning_goal().await;
    h.store
        .set_goal_status(&goal.id, GoalStatus::Completed)
        .await
        .unwrap();
    // Live under a goal that was already finished, which is what a revive
    // racing the completion leaves behind.
    let session = h.orchestrator_session(&goal).await;
    h.agent_runs(&session).await;

    let sched = Sched(scheduler::start(
        h.store.clone(),
        h.launcher.clone(),
        false,
        h.timeouts,
    ));
    sched.goal(&goal);
    eventually(
        TIMEOUT,
        "the leftover orchestrator to be killed",
        async || !h.session_status(&session).await.is_live(),
    )
    .await;

    // And the passes after it do nothing at all. The sends are ordered on one
    // channel, so the last one having been seen means the others have too.
    let prompted = h.prompts_to(&session).len();
    for _ in 0..3 {
        sched.goal(&goal);
    }
    eventually(TIMEOUT, "the passes to have run", async || {
        h.store.get_goal(&goal.id).await.unwrap().status() == GoalStatus::Completed
    })
    .await;
    assert_eq!(
        h.prompts_to(&session).len(),
        prompted,
        "a finished session is sent nothing"
    );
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
    let reviewer = w
        .session(&w.goal, Some(&w.task), Seat::Agent, &w.review)
        .await;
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

/// Every session this goal has, which on a goal with no tasks is every
/// orchestrator it ever tried to start.
async fn orchestrators(h: &Harness, goal: &Goal) -> Vec<AgentSession> {
    h.store
        .list_sessions(SessionFilter {
            goal_id: Some(goal.id.clone()),
            ..Default::default()
        })
        .await
        .unwrap()
}

/// A goal in planning always wants an orchestrator, and its row goes in
/// before the launch: a spawn that cannot get off the ground — a model the
/// agent does not know, an agent that is not installed — used to leave a
/// fresh "disconnected" session on the strip every tick, for ever. So the
/// attempts are counted the way a task's author's are, and when they run out
/// one row is left carrying the alarm.
///
/// The user's answer to it is that alarm coming down: taking it down is what
/// says somebody has dealt with what stopped it, and the count starts again
/// from there.
#[tokio::test]
async fn an_orchestrator_that_can_never_be_started_gives_up_with_one_alarm() {
    let h = harness().cannot_spawn().await;
    let goal = h.planning_goal().await;
    // The orchestrator's cwd has to exist for an attempt to get as far as the
    // launch it cannot perform — and for the user's resume to get that far
    // too.
    std::fs::create_dir_all(h.dir.path().join("repo")).unwrap();

    let sched = Sched(scheduler::start(
        h.store.clone(),
        h.launcher.clone(),
        false,
        h.timeouts,
    ));
    for _ in 0..SPAWN_RETRY_BUDGET + 2 {
        sched.goal(&goal);
    }
    eventually(
        TIMEOUT,
        "the orchestrator's spawn budget to run out",
        async || {
            orchestrators(&h, &goal)
                .await
                .iter()
                .any(|s| s.attention_reason() == Some(AttentionReason::Disconnected))
        },
    )
    .await;

    let rows = orchestrators(&h, &goal).await;
    let mut flagged = rows
        .iter()
        .filter(|s| s.attention_reason() == Some(AttentionReason::Disconnected));
    let alarm = flagged.next().expect("a row carrying the alarm").clone();
    assert!(
        flagged.next().is_none(),
        "one goal, one row that says anything: {rows:?}"
    );
    assert!(
        rows.iter().all(|s| !s.status().is_live()),
        "and no orchestrator left running: {rows:?}"
    );

    // And the passes after it try nothing at all: no new row. Flushed
    // rather than waited out, so every send above is known reconciled.
    for _ in 0..3 {
        sched.goal(&goal);
    }
    sched.flush().await;
    assert_eq!(
        orchestrators(&h, &goal).await.len(),
        rows.len(),
        "an orchestrator that was given up on is not spawned again"
    );

    // The user's answer: the alarm taken down. An orchestrator that never
    // started has no conversation for a resume to go back to, so the flag
    // coming down is the whole of it — which is what the daemon reads as
    // dealt with.
    h.store.clear_session_attention(&alarm.id).await.unwrap();
    assert_eq!(h.attention(&alarm).await, None, "the alarm is down");

    sched.goal(&goal);
    eventually(
        TIMEOUT,
        "the daemon to try starting one again",
        async || orchestrators(&h, &goal).await.len() > rows.len(),
    )
    .await;
}

/// A launch that works and an agent that runs are not the same thing. An
/// orchestrator whose agent comes up and exits — a protocol it will not
/// speak, a folder it will not open — leaves the seat empty again
/// within a tick, and a goal always wants that seat filled: the daemon spawned
/// one every five seconds for as long as the goal lived, and the user was
/// never told, because the alarm each death raised was cleared by the
/// replacement that went on to die the same way.
///
/// So a death on arrival spends an attempt like a launch that never got off
/// the ground, and it ends where that one ends: one alarm, on one row, and
/// nothing started again. Here every launch works — the agent process is
/// started — and it exits at once, never heard from.
///
/// One alarm however the deaths are noticed. Each of these rows is a dead
/// agent, and the liveness sweep raises `disconnected` on any it finds before
/// the retirement the runtime is about to write — which under load is a
/// second alarm on a goal that has already given up, since the count that
/// cleared the others is not spent again. So the goal is swept while a
/// retirement lags behind it, and it still leaves the user one alarm.
#[tokio::test]
async fn an_orchestrator_that_dies_the_moment_it_starts_is_given_up_on() {
    let h = harness()
        .dying_agent()
        .timeouts(Timeouts {
            full_reconcile: SWEEPS_SOON,
            ..Timeouts::default()
        })
        .await;
    let goal = h.planning_goal().await;
    // The cwd of a launch has to exist for the launch to be performed at all.
    std::fs::create_dir_all(h.dir.path().join("repo")).unwrap();

    let sched = Sched(scheduler::start(
        h.store.clone(),
        h.launcher.clone(),
        false,
        h.timeouts,
    ));
    sched.goal(&goal);
    // Every death is flagged by the sweep and cleared by the launch that
    // replaces it, so the flag alone says nothing: what is waited for is the
    // budget out — as many launches as it is worth, every one of them over,
    // and the last of them still carrying its alarm. Woken on every poll
    // rather than left to the tick: a death this session's own agent already
    // reported is a goal event away, not a sweep away.
    eventually(TIMEOUT, "the deaths to run the budget out", async || {
        sched.goal(&goal);
        let rows = orchestrators(&h, &goal).await;
        rows.len() >= SPAWN_RETRY_BUDGET
            && rows.iter().all(|s| !s.status().is_live())
            && rows
                .iter()
                .any(|s| s.attention_reason() == Some(AttentionReason::Disconnected))
    })
    .await;

    let rows = orchestrators(&h, &goal).await;
    assert_eq!(
        alarms(&rows),
        1,
        "one goal, one row that says anything: {rows:?}"
    );

    // A retirement that lagged: a row whose agent is long gone and whose
    // status has not caught up with it, which is what the sweep finds under
    // load. The sweep retires it and raises its own alarm, and the goal takes
    // that one down again — waited for as one state, since the sweep and the
    // pass that answers it are one tick.
    let lagging = rows
        .iter()
        .find(|s| s.attention_reason().is_none())
        .expect("a death the alarm is not on")
        .clone();
    h.set_status(&lagging, SessionStatus::Running).await;
    eventually(TIMEOUT, "the swept row to leave one alarm", async || {
        !h.session_status(&lagging).await.is_live() && alarms(&orchestrators(&h, &goal).await) == 1
    })
    .await;

    // And nothing has been started again: given up on, rather than between
    // two launches. Three more passes over the same goal is what "a tick
    // later" needs proving, and a flush sent after them is what proves they
    // ran, rather than a wait that only bets they were fast enough.
    for _ in 0..3 {
        sched.goal(&goal);
    }
    sched.flush().await;
    let after = orchestrators(&h, &goal).await;
    assert_eq!(
        after.len(),
        rows.len(),
        "an orchestrator that was given up on is not spawned again: {after:?}"
    );
    assert_eq!(
        alarms(&after),
        1,
        "and the alarm the user answers stands: {after:?}"
    );

    // A taskless orchestrator has no failed task to be named by: this is
    // its only route onto `GET /v1/attention`, through the scheduler's own
    // give-up decision (`Goal::orchestrator_given_up_at`) rather than the
    // `disconnected` flag above, which a mere crash also raises and which
    // the sweep could still resolve on its own.
    let list: ariadne_api::attention::AttentionListDto = h.get("/v1/attention").await;
    assert_eq!(list.items.len(), 1, "{:?}", list.items);
    assert_eq!(
        list.items[0].reason,
        ariadne_api::attention::AttentionCause::Unknown
    );
    assert_eq!(list.items[0].affected[0].id, goal.id);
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
    let goal = h.activate(&cast.goal).await;

    let sched = Sched(scheduler::start(
        h.store.clone(),
        h.launcher.clone(),
        false,
        h.timeouts,
    ));
    sched.goal(&goal);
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
    let session = w
        .session(&w.goal, Some(&w.task), Seat::Agent, &develop)
        .await;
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

/// A goal the user cancelled takes its tasks with it, and every one of them
/// records why: a cancelled task is not a task that quietly stopped.
#[tokio::test]
async fn a_cancelled_goal_records_why_on_every_task_it_took_with_it() {
    let w = World::cannot_spawn().await;
    let second = w.extra_task("the other one").await;
    w.store
        .set_goal_status(&w.goal.id, GoalStatus::Cancelled)
        .await
        .unwrap();

    let sched = w.scheduler();
    for _ in 0..3 {
        sched.goal(&w.goal);
    }
    for task in [&w.task, &second] {
        eventually(TIMEOUT, "the task to be cancelled", async || {
            w.store.get_task(&task.id).await.unwrap().status() == TaskStatus::Cancelled
        })
        .await;
        let ended: Vec<_> = w
            .store
            .list_task_transitions(&task.id)
            .await
            .unwrap()
            .into_iter()
            .filter(|t| t.to_status == TaskStatus::Cancelled.as_str())
            .collect();
        assert_eq!(ended.len(), 1, "{ended:?}");
        assert_eq!(ended[0].reason.as_deref(), Some("goal cancelled"));
    }
}

/// A goal whose tasks all landed is not completed by the daemon: whether the
/// goal is *met* is a judgement about the work, and only its orchestrator can
/// make it. What the daemon does is say that there is nothing left running,
/// to the orchestrator's own agent, and `complete_goal` is the answer.
#[tokio::test]
async fn a_goal_whose_tasks_all_landed_wakes_its_orchestrator() {
    let w = World::active().await;
    let orchestrator = w.orchestrator_session(&w.goal).await;
    w.agent_runs(&orchestrator).await;
    w.set_status(&orchestrator, SessionStatus::Idle).await;
    w.advance_to(&w.task, "merge").await;
    w.store
        .transition_task(
            &w.task.id,
            TaskStatus::Finished,
            Actor::Agent,
            None,
            Some("cafe1234"),
        )
        .await
        .unwrap();

    let sched = w.scheduler();
    for _ in 0..3 {
        sched.goal(&w.goal);
    }
    eventually(TIMEOUT, "the orchestrator to be woken", async || {
        w.prompted(&orchestrator).contains("Every task is done.")
    })
    .await;
    assert_eq!(
        w.store.get_goal(&w.goal.id).await.unwrap().status(),
        GoalStatus::Active,
        "the daemon does not decide the goal is met"
    );
}

impl World {
    /// An active goal whose done message repeats twice inside a `QUIET` listen, and whose
    /// scheduler reconciles often.
    async fn repeating_done() -> World {
        World::build(
            harness()
                .timeouts(Timeouts {
                    goal_done_repeat: QUIET / 2,
                    full_reconcile: Duration::from_millis(50),
                    ..Timeouts::default()
                })
                .await,
        )
        .await
    }

    /// The task lands, and the orchestrator is idle to hear it.
    async fn landed_with_idle_orchestrator(&self) -> AgentSession {
        let orchestrator = self.orchestrator_session(&self.goal).await;
        self.agent_runs(&orchestrator).await;
        self.set_status(&orchestrator, SessionStatus::Idle).await;
        self.advance_to(&self.task, "merge").await;
        self.store
            .transition_task(
                &self.task.id,
                TaskStatus::Finished,
                Actor::Agent,
                None,
                Some("cafe1234"),
            )
            .await
            .unwrap();
        orchestrator
    }

    fn done_messages(&self, orchestrator: &AgentSession) -> usize {
        self.prompted(orchestrator)
            .matches("Every task is done.")
            .count()
    }

    async fn needs_attention(&self) -> ariadne_api::attention::AttentionListDto {
        self.get("/v1/attention").await
    }
}

// Both tests are confirmed intermittent. Each one fails and passes on
// the revisions recorded in the commit message. See
// `crates/AGENTS.md#checks` for the marker's import and retry rule.
flaky_test! {
    // Suspected race: the test counts the messages once it sees the
    // item, and the item is listed as soon as the third repeat is due.
    // The fourth message can still be missing from the transcript then,
    // so the count reads three.
    /// While every task is done and the goal is active, an idle orchestrator
    /// hears the message again after each interval, three times at most. One
    /// interval after the third repeat the goal has one item, and no fifth
    /// message follows.
    #[tokio::test]
    async fn a_goal_left_open_with_every_task_done_is_repeated_three_times_then_listed() {
        let w = World::repeating_done().await;
        let orchestrator = w.landed_with_idle_orchestrator().await;
        let _sched = w.scheduler();

        eventually(TIMEOUT, "the goal to be listed", async || {
            !w.needs_attention().await.items.is_empty()
        })
        .await;
        assert_eq!(
            w.done_messages(&orchestrator),
            4,
            "the first message and three repeats"
        );
        let list = w.needs_attention().await;
        assert_eq!(list.items.len(), 1, "{:?}", list.items);
        let item = &list.items[0];
        assert!(item.summary.contains("Every task is done"), "{item:?}");
        assert!(item.summary.contains("still open"), "{item:?}");
        assert!(
            item.required_action.contains("orchestrator console")
                && item.required_action.contains("complete the goal"),
            "{item:?}"
        );
        assert_eq!(
            item.target,
            ariadne_api::attention::AttentionTarget::Goal {
                goal_id: w.goal.id.clone()
            }
        );

        // Nothing more is sent: a message the daemon would still send arrives
        // inside the listen, which spans two intervals.
        tokio::time::sleep(QUIET).await;
        assert_eq!(w.done_messages(&orchestrator), 4);
        assert_eq!(w.needs_attention().await.items.len(), 1);
    }

    /// A repeat goes only to an idle orchestrator: one mid-turn is not
    /// interrupted, however many intervals pass.
    #[tokio::test]
    async fn a_repeat_does_not_interrupt_a_running_orchestrator() {
        let w = World::build(harness().timeouts(Timeouts {
            goal_done_repeat: Duration::MAX,
            ..Timeouts::default()
        }).await).await;

        let hold = w.dir.path().join("held-unrelated-turn");
        let settle = w.dir.path().join("held-settle-turn");
        let mut script = common::acp::script();
        script["prompts"] = serde_json::json!([
            {},
            {"wait_for": hold.display().to_string(), "updates": []},
            {"wait_for": settle.display().to_string(), "updates": []}
        ]);
        w.agent.reprogram(script);
        let orchestrator = w.landed_with_idle_orchestrator().await;
        let _sched = w.scheduler();
        eventually(TIMEOUT, "the first notification to finish", async || {
            w.done_messages(&orchestrator) == 1
                && w.session_status(&orchestrator).await == SessionStatus::Idle
        }).await;
        w.launcher.acp.send_prompt(&orchestrator.id, "Unrelated work".into()).unwrap();
        eventually(TIMEOUT, "the unrelated turn to start", async || {
            hold.with_extension("reached").exists()
        })
        .await;

        // Make the repeat due only after the unrelated turn is running.
        _sched.0.send(SchedEvent::GoalDoneRepeatDueForTest).unwrap();
        _sched.goal(&w.goal);
        _sched.flush().await;
        assert_eq!(w.session_status(&orchestrator).await, SessionStatus::Running);
        assert!(w.needs_attention().await.items.iter().all(|item| {
            item.target != ariadne_api::attention::AttentionTarget::Goal {
                goal_id: w.goal.id.clone(),
            }
        }));
        const MARKER: &str = "repeat-check-settled";
        w.launcher.acp.send_prompt(&orchestrator.id, MARKER.into()).unwrap();
        std::fs::write(&hold, "go").unwrap();
        eventually(TIMEOUT, "the marker behind any queued repeat", async || {
            w.prompted(&orchestrator).contains(MARKER)
        }).await;
        assert_eq!(w.done_messages(&orchestrator), 1);
    }
}

/// The item does not wait for an idle orchestrator: one that runs after the
/// third repeat does not hold it back, and it is sent no fifth message.
#[tokio::test]
async fn the_goal_done_item_appears_while_the_orchestrator_runs() {
    // An interval much longer than the turns of the stub: the orchestrator
    // is set running well before the item is due.
    let w = World::build(
        harness()
            .timeouts(Timeouts {
                goal_done_repeat: RUNS_OUT,
                full_reconcile: Duration::from_millis(50),
                ..Timeouts::default()
            })
            .await,
    )
    .await;
    let orchestrator = w.landed_with_idle_orchestrator().await;
    let _sched = w.scheduler();
    eventually(TIMEOUT, "the third repeat", async || {
        w.done_messages(&orchestrator) == 4
    })
    .await;
    eventually(TIMEOUT, "the last turn to end", async || {
        w.session_status(&orchestrator).await == SessionStatus::Idle
    })
    .await;
    w.set_status(&orchestrator, SessionStatus::Running).await;
    assert!(
        w.needs_attention().await.items.is_empty(),
        "the item is not due before one more interval"
    );

    eventually(TIMEOUT, "the goal to be listed", async || {
        !w.needs_attention().await.items.is_empty()
    })
    .await;
    assert_eq!(
        w.session_status(&orchestrator).await,
        SessionStatus::Running,
        "the orchestrator ran when the item appeared"
    );
    assert_eq!(w.done_messages(&orchestrator), 4);
}

/// The item goes when the goal leaves `active`.
#[tokio::test]
async fn the_goal_done_item_goes_when_the_goal_is_completed() {
    let w = World::repeating_done().await;
    let _orchestrator = w.landed_with_idle_orchestrator().await;
    let _sched = w.scheduler();
    eventually(TIMEOUT, "the goal to be listed", async || {
        !w.needs_attention().await.items.is_empty()
    })
    .await;

    w.store.complete_goal(&w.goal.id).await.unwrap();
    assert!(w.needs_attention().await.items.is_empty());
}

/// The item goes when a task of the goal is no longer finished or
/// cancelled.
#[tokio::test]
async fn the_goal_done_item_goes_when_a_task_is_open_again() {
    let w = World::repeating_done().await;
    let _orchestrator = w.landed_with_idle_orchestrator().await;
    let _sched = w.scheduler();
    eventually(TIMEOUT, "the goal to be listed", async || {
        !w.needs_attention().await.items.is_empty()
    })
    .await;

    let repo = w.store.get_repository(&w.task.repo_id).await.unwrap();
    w.task_on(&w.goal, &repo, "more work", test_pin()).await;
    assert!(w.needs_attention().await.items.is_empty());
}

/// An orchestrator between turns outlives a daemon restart in its relay
/// pane. The new daemon attaches to it again and replays the setup of its
/// launch. The replay stores no new event, and it must not move the row
/// back to `running` either: the orchestrator is idle, and the goal's last
/// task that ends after the restart still wakes it.
#[tokio::test]
async fn an_orchestrator_that_outlives_a_daemon_restart_hears_every_task_is_done() {
    let w = World::build(harness().session_place("tmux").await).await;
    let _cleanup = common::RelayCleanup(w.launcher.cfg.root.clone());
    let mut script = common::acp::script();
    // The stub's parent is the relay's pane, not this test.
    script["relay_parent"] = serde_json::json!(true);
    script["reject_config_value"] = serde_json::json!("refused-model");
    w.agent.reprogram(script);
    let orchestrator = w.orchestrator_session(&w.goal).await;
    w.agent_runs(&orchestrator).await;
    let (status, _) = w
        .send(common::post_json(
            &format!("/v1/sessions/{}/console/input", orchestrator.id),
            serde_json::json!({"text": "plan the goal"}),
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
    // that lands sends an idle orchestrator its resume (021, rule 4).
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

    w.advance_to(&w.task, "merge").await;
    w.store
        .transition_task(
            &w.task.id,
            TaskStatus::Finished,
            Actor::Agent,
            None,
            Some("cafe1234"),
        )
        .await
        .unwrap();
    let sched = w.scheduler();
    sched.goal(&w.goal);
    eventually(TIMEOUT, "the orchestrator to be woken", async || {
        w.prompted(&orchestrator).contains("Every task is done.")
    })
    .await;
    w.store
        .set_goal_status(&w.goal.id, GoalStatus::Cancelled)
        .await
        .unwrap();
    w.launcher.acp.kill_and_wait(&orchestrator.id).await;
}

/// A goal with every task done and an orchestrator mid-turn: the daemon
/// holds the message back until the turn ends. The log says why, and says
/// it once, however many passes find the same situation.
#[tokio::test]
async fn a_held_back_goal_message_is_logged_once_with_its_reason() {
    let w = World::active().await;
    let orchestrator = w.orchestrator_session(&w.goal).await;
    w.agent_runs(&orchestrator).await;
    w.advance_to(&w.task, "merge").await;
    w.store
        .transition_task(
            &w.task.id,
            TaskStatus::Finished,
            Actor::Agent,
            None,
            Some("cafe1234"),
        )
        .await
        .unwrap();
    assert_eq!(
        w.session_status(&orchestrator).await,
        SessionStatus::Running
    );

    let _capture = capture(&w);
    let sched = w.scheduler();
    for _ in 0..3 {
        sched.goal(&w.goal);
        sched.flush().await;
    }
    let held: Vec<String> = captured_messages(&w)
        .await
        .into_iter()
        .filter(|message| {
            message.starts_with("the daemon holds back the goal's message to the orchestrator")
                && message.contains(&w.goal.id)
        })
        .collect();
    assert_eq!(held.len(), 1, "{held:?}");
    assert!(
        held[0].contains("the orchestrator is running, not idle"),
        "{held:?}"
    );
    assert!(!w.prompted(&orchestrator).contains("Every task is done."));
}

/// A reason the daemon already logged for a situation stays logged: an
/// orchestrator that goes from running to starting and back to running does not
/// have the first reason said again.
#[tokio::test]
async fn a_reason_logged_for_a_situation_is_not_logged_again_when_it_returns() {
    let w = World::active().await;
    let orchestrator = w.orchestrator_session(&w.goal).await;
    w.agent_runs(&orchestrator).await;
    w.advance_to(&w.task, "merge").await;
    w.store
        .transition_task(
            &w.task.id,
            TaskStatus::Finished,
            Actor::Agent,
            None,
            Some("cafe1234"),
        )
        .await
        .unwrap();

    let _capture = capture(&w);
    let sched = w.scheduler();
    for status in [
        SessionStatus::Running,
        SessionStatus::Starting,
        SessionStatus::Running,
    ] {
        w.store
            .set_session_status(&orchestrator.id, status)
            .await
            .unwrap();
        sched.goal(&w.goal);
        sched.flush().await;
    }
    let held: Vec<String> = captured_messages(&w)
        .await
        .into_iter()
        .filter(|message| {
            message.starts_with("the daemon holds back the goal's message to the orchestrator")
                && message.contains(&w.goal.id)
        })
        .collect();
    assert_eq!(held.len(), 2, "{held:?}");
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
    let orchestrator = w.orchestrator_session(&w.goal).await;
    w.agent_runs(&orchestrator).await;
    w.set_status(&orchestrator, SessionStatus::Idle).await;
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

/// A retry that is due waits while the watchdog is on, and runs once it is off.
#[tokio::test]
async fn a_due_retry_waits_for_the_watchdog_to_go_off() {
    let w = World::active().await;
    let session = w.agent_on(&w.task, TaskStatus::InProgress).await;
    w.make_resumable(&w.task, &session).await;
    let sched = w.scheduler();
    w.wedge_until_failed(&sched, &session).await;
    w.make_retry_due(&w.task).await;
    w.store
        .update_watchdog_setting(Some(true), Some(&test_pin().model), None)
        .await
        .unwrap();
    sched.0.send(SchedEvent::FullReconcile).unwrap();
    sched.flush().await;
    assert_eq!(w.status(&w.task.id).await, TaskStatus::Failed);

    w.store
        .update_watchdog_setting(Some(false), None, None)
        .await
        .unwrap();
    sched.0.send(SchedEvent::FullReconcile).unwrap();
    eventually(TIMEOUT, "the retry to run", async || {
        w.status(&w.task.id).await != TaskStatus::Failed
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

/// With the watchdog on the daemon neither fails the task nor schedules a retry.
#[tokio::test]
async fn the_watchdog_on_means_no_automatic_retry_is_scheduled() {
    let w = World::active().await;
    let session = w.agent_on(&w.task, TaskStatus::InProgress).await;
    w.make_resumable(&w.task, &session).await;
    w.store
        .update_watchdog_setting(Some(true), Some(&test_pin().model), None)
        .await
        .unwrap();
    // Silent past every relaunch the budget allows: with the watchdog on
    // (042 rule 61) the daemon does not even fail the task.
    w.launched_ago(&session, RELAUNCH_SECS + 60).await;
    let sched = w.scheduler();
    sched.task(&w.task);
    sched.flush().await;
    assert_eq!(w.status(&w.task.id).await, TaskStatus::InProgress);
    assert_eq!(w.store.auto_retry_due_at(&w.task.id).await.unwrap(), None);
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
    // (009 rule 23): the row whose relaunches were spent.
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

/// The orchestrator outlives the plan. Once the goal it planned is being
/// worked on it stays up — it is what the user talks to about work already
/// running, and what the daemon tells when a task needs a decision — and an
/// orchestrator with nothing to do is neither ended nor nudged nor flagged.
#[tokio::test]
async fn an_idle_orchestrator_stays_up_for_the_whole_goal() {
    let w = World::active().await;
    // The orchestrator's own cwd, which a revive needs to be there.
    std::fs::create_dir_all(w.dir.path().join("repo")).unwrap();
    let orchestrator = w.orchestrator_session(&w.goal).await;
    w.agent_runs(&orchestrator).await;
    w.seed_conversation(&orchestrator.id, "uuid-orchestrator")
        .await;
    w.set_status(&orchestrator, SessionStatus::Idle).await;

    let sched = w.scheduler();
    sched.goal(&w.goal);
    // Whatever that pass had to say is known said once a flush sent after
    // it is answered, rather than guessed from how long it usually takes.
    sched.flush().await;
    assert_eq!(
        w.session_status(&orchestrator).await,
        SessionStatus::Idle,
        "the orchestrator was let go once its plan was under way"
    );
    assert_eq!(
        w.prompted(&orchestrator),
        "",
        "nothing happened on the goal, and the daemon prompted its agent anyway"
    );
    assert_eq!(
        w.attention(&orchestrator).await,
        None,
        "an orchestrator with nothing to do is not one the user is called for"
    );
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
/// The `pr` column's agent keeps the request until a human merges it (030):
/// the open request alone is no stretch where the user is owed anything. A
/// task on that column whose agent went away is read as a disconnect the way
/// any other is, and the resume that answers it puts the agent back on the
/// task with nothing carried forward.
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
    w.advance_to(&w.task, "pr").await;
    w.briefed(&w.task).await;
    let keeper = w.agent_of("pr").await;
    let session = w
        .session(&w.goal, Some(&w.task), Seat::Agent, &keeper)
        .await;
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
/// `waiting_user` of its own when its agent comes back (031): the bare
/// `ready` flag says nothing of a current approval, an open comment, a
/// failing check or an unconfirmed mergeability, so it is the
/// `pull_request` attention producer's own call, read fresh off the
/// forge every time, rather than this session's.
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

/// An idle `pr` agent whose request is open waits on the forge (030 rule 10,
/// 009 rule 41): however long it sits idle it is never nudged and never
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

/// A task that failed is a decision no column's agent can make: retry it, rewrite it,
/// staff it differently or give it up. So the daemon wakes the orchestrator,
/// the agent the user is also talking to, and says which task it is.
///
/// Once per situation, not once per pass: a second task failing is news, and
/// the same one still failed is not.
#[tokio::test]
async fn a_failed_task_wakes_the_orchestrator_once() {
    let w = World::active().await;
    let orchestrator = w.orchestrator_session(&w.goal).await;
    w.agent_runs(&orchestrator).await;
    // Start while no task needs attention. The immediate opening sweep must
    // not race the explicit notification and record this failure as told
    // before the stub has received its prompt.
    let sched = w.scheduler();
    w.set_status(&orchestrator, SessionStatus::Idle).await;
    w.advance(&w.task, TaskStatus::InProgress).await;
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

    sched.goal(&w.goal);
    eventually(TIMEOUT, "the orchestrator to be woken", async || {
        w.prompted(&orchestrator).contains("failed")
    })
    .await;
    let woken = w.prompted(&orchestrator);
    assert!(woken.contains(&w.task.title), "{woken}");
    assert!(woken.contains("`list_tasks`"), "{woken}");
    assert_eq!(
        woken.matches("`list_tasks`").count(),
        1,
        "exactly one delivery, the moment the orchestrator could hear it"
    );

    // Every pass after it says the same thing, so nothing is said again.
    // Flushed after each send, so every pass is known reconciled before the
    // count below is read, rather than counted against a baseline an
    // `eventually` loop could have already doubled before this point.
    for _ in 0..3 {
        sched.goal(&w.goal);
        sched.flush().await;
    }
    assert_eq!(
        w.prompted(&orchestrator).matches("`list_tasks`").count(),
        1,
        "the orchestrator was woken again for the same situation"
    );
}

/// Editing a confirmed, still-failed task's description must not erase its
/// recovery item: `Task::updated_at` moves on the edit
/// (`Store::update_task`), but the confirmation pair this scheduler writes
/// and `attention::recovery` reads is keyed on the task's failed
/// *transition* id, which the edit does not touch.
#[tokio::test]
async fn editing_a_failed_tasks_description_does_not_lose_its_recovery_item() {
    let w = World::active().await;
    let orchestrator = w.orchestrator_session(&w.goal).await;
    w.agent_runs(&orchestrator).await;
    w.set_status(&orchestrator, SessionStatus::Idle).await;
    w.advance(&w.task, TaskStatus::InProgress).await;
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

    let sched = w.scheduler();
    eventually(TIMEOUT, "the orchestrator to be woken", async || {
        sched.goal(&w.goal);
        w.prompted(&orchestrator).contains("failed")
    })
    .await;
    let transition_id = w
        .store
        .latest_transition_to(&w.task.id, TaskStatus::Failed)
        .await
        .unwrap()
        .expect("a failed task has a transition to failed on record");
    w.store
        .confirm_goal_orchestrator_answered(&w.goal.id, &[(w.task.id.clone(), transition_id)])
        .await
        .unwrap();

    let before: ariadne_api::attention::AttentionListDto = w.get("/v1/attention").await;
    assert_eq!(before.items.len(), 1, "{:?}", before.items);

    w.store
        .update_task(
            &w.task.id,
            ariadne_store::TaskUpdate {
                agents: None,
                title: None,
                description: Some("a rewritten description".to_string()),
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

/// A task retried and failed again before the scheduler ever reconciled the
/// brief non-failed window between the two failures sees the same
/// `goal_attention` situation text both times — title, id and `failed`
/// status, nothing else — so the in-memory `goal_told` cache alone cannot
/// tell the two failures apart. Only the persisted, transition-id-keyed
/// confirmation can, and it must: the second failure is unconfirmed, so the
/// orchestrator is told of it too.
#[tokio::test]
async fn a_second_failure_missed_between_reconciles_is_still_told() {
    let w = World::active().await;
    let orchestrator = w.orchestrator_session(&w.goal).await;
    w.agent_runs(&orchestrator).await;
    w.set_status(&orchestrator, SessionStatus::Idle).await;
    w.advance(&w.task, TaskStatus::InProgress).await;
    let reason = "the tests did not pass";
    w.store
        .transition_task(
            &w.task.id,
            TaskStatus::Failed,
            Actor::Agent,
            Some(reason),
            None,
        )
        .await
        .unwrap();

    let sched = w.scheduler();
    eventually(TIMEOUT, "the orchestrator to be woken", async || {
        sched.goal(&w.goal);
        w.prompted(&orchestrator).contains("failed")
    })
    .await;
    let told_once = w.prompted(&orchestrator).matches("Read them with").count();
    let first_transition = w
        .store
        .latest_transition_to(&w.task.id, TaskStatus::Failed)
        .await
        .unwrap()
        .expect("a failed task has a transition to failed on record");
    w.store
        .confirm_goal_orchestrator_answered(
            &w.goal.id,
            &[(w.task.id.clone(), first_transition.clone())],
        )
        .await
        .unwrap();
    w.set_status(&orchestrator, SessionStatus::Idle).await;

    // Retried and failed again, on the exact same words, with no
    // reconciliation pass sent in between: nothing has told the scheduler
    // this task ever left `failed`, let alone come back to it.
    w.store
        .transition_task(&w.task.id, TaskStatus::Ready, Actor::User, None, None)
        .await
        .unwrap();
    w.store
        .transition_task(
            &w.task.id,
            TaskStatus::Failed,
            Actor::Agent,
            Some(reason),
            None,
        )
        .await
        .unwrap();
    let second_transition = w
        .store
        .latest_transition_to(&w.task.id, TaskStatus::Failed)
        .await
        .unwrap()
        .expect("a failed task has a transition to failed on record");
    assert_ne!(
        first_transition, second_transition,
        "the retry must have stamped a new transition for this to prove anything"
    );

    eventually(
        TIMEOUT,
        "the orchestrator to be woken again for the new failure",
        async || {
            sched.goal(&w.goal);
            w.prompted(&orchestrator).matches("Read them with").count() > told_once
        },
    )
    .await;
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
    let orchestrator = w.orchestrator_session(&w.goal).await;
    w.agent_runs(&orchestrator).await;
    w.set_status(&orchestrator, SessionStatus::Idle).await;
    w.advance(&w.task, TaskStatus::InProgress).await;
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

    // Live per the registry, but its prompt channel is already closed.
    let reopen = w
        .launcher
        .acp
        .close_prompt_channel_until_reopened_for_test(&orchestrator.id);
    let sched = w.scheduler();
    sched.goal(&w.goal);
    // Waited out rather than slept past: the flush answers only once the
    // goal reconciliation just sent has been reconciled to completion, which
    // is the failed hand-off actually having been attempted.
    sched.flush().await;
    assert!(
        w.prompts_to(&orchestrator).is_empty(),
        "the closed channel could not have delivered anything"
    );

    // The same agent hears again, and the situation is still owed.
    reopen();
    sched.goal(&w.goal);
    eventually(
        TIMEOUT,
        "the orchestrator to be told now that it can hear it",
        async || w.prompted(&orchestrator).contains("failed"),
    )
    .await;

    // Told once, however many more passes ask about the same situation.
    // Flushed after each send, so every pass is known reconciled before the
    // count below is read, rather than counted across passes an `eventually`
    // loop fired before it stopped asking.
    for _ in 0..3 {
        sched.goal(&w.goal);
        sched.flush().await;
    }
    assert_eq!(
        w.prompted(&orchestrator).matches("Read them with").count(),
        1,
        "exactly one delivery, once the channel could carry it"
    );
}

/// Work in progress is what the orchestrator delegated, so it is not woken
/// for it: a task being written and a task under review are the delegation
/// working.
#[tokio::test]
async fn a_goal_whose_tasks_are_running_leaves_its_orchestrator_alone() {
    let w = World::active().await;
    let orchestrator = w.orchestrator_session(&w.goal).await;
    w.agent_runs(&orchestrator).await;
    w.set_status(&orchestrator, SessionStatus::Idle).await;
    w.advance_to(&w.task, "review").await;

    let sched = w.scheduler();
    // Flushed after each send, so every pass is known reconciled before the
    // next one is sent, rather than guessed from a wait between them.
    for _ in 0..3 {
        sched.goal(&w.goal);
        sched.flush().await;
    }
    assert!(
        !w.prompted(&orchestrator).contains("`list_tasks`"),
        "{:?}",
        w.prompted(&orchestrator)
    );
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
    let goal = h.activate(&cast.goal).await;
    h.advance(&cast.task, TaskStatus::InProgress).await;
    let author = h
        .session(&goal, Some(&cast.task), Seat::Agent, &cast.develop().id)
        .await;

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
    eventually(TIMEOUT, "the goal's own pass to be over", async || {
        h.sessions_of_goal(&goal.id).await.len() > 1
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
    let goal = h.activate(&cast.goal).await;
    h.advance(&cast.task, TaskStatus::InProgress).await;
    let author = h
        .session(&goal, Some(&cast.task), Seat::Agent, &cast.develop().id)
        .await;

    let _capture = capture(&h);
    let sched = Sched(scheduler::start(
        h.store.clone(),
        h.launcher.clone(),
        false,
        h.timeouts,
    ));
    eventually(TIMEOUT, "the goal's own pass to be over", async || {
        h.sessions_of_goal(&goal.id).await.len() > 1
    })
    .await;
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
/// the launcher leaves one (029). `number` tells two of them apart.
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
            goal_id: None,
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
            goal_id: None,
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
/// row the same way an exhausted spawn-retry budget already is (026 rule
/// 26).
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

/// The same refusal holds for a keeper session asked for by hand (032).
/// Its own recovery mark records the failure without affecting a reviewer.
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
            goal_id: None,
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
/// (026), and enough periodic passes eventually reach the same give-up
/// this test looks for regardless, hiding the very bypass it proves. One
/// explicit pass is every chance the scheduler gets here, so the give-up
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
            goal_id: None,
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
/// planning orchestrator waits on the user (009 rule 41): however long it
/// sits idle it is never nudged, never flagged and never relaunched. A
/// second one stuck mid-turn just as long is relaunched, which is also what
/// says the pass over the first ran.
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

/// `reconcile_goal` fetches the goal once, at the top, and carries that copy
/// through `keep_orchestrator` and `list_tasks`
/// before `tell_orchestrator` ever reads it: a pass that started before a
/// failure's turn confirmed, and only reaches that read afterward, used to
/// answer from the stale copy — "not confirmed yet" — and find the now-idle
/// session below it, handing the same, already-confirmed failure off a
/// second time.
///
/// Reading the confirmed list fresh, right before the hand-off, narrows the
/// window; it does not close it. The daemon's own runtime is multi-threaded
/// (`#[tokio::main]`, no `current_thread` flavor), so the ACP driver
/// confirming this exact failure can run on another worker at the very
/// moment this pass reaches that read, whatever stands between the read
/// and the send — no ordering inside one task excludes a different one
/// running on a different core.
///
/// What actually closes it is `AcpRuntime::goal_attention_lock`, held
/// across this pass's whole read-and-send on one side and
/// `acp::prompt_once`'s whole confirm-and-dequeue on the other: whichever
/// of the two acquires it first runs to completion before the other even
/// starts its own read, so the read never lands inside the write it would
/// otherwise race. That is a property of holding the same lock on both
/// sides, true for every interleaving of the two at once, not one more
/// timing window to land a test inside: a correctly held mutex has no gap
/// a scheduling accident can still find, so there is nothing here for a
/// forced run to turn red against, and none was found forcing one — on
/// this runtime, under load, against a version of this code with no lock
/// at all, repeatedly, nor is one on record from the review that raised
/// the question. The real check on the guarantee is the one above it:
/// both sides take the same lock before touching the state the other
/// reads or writes, which code reading confirms and a race cannot
/// contradict.
///
/// What this test does force, on the daemon's own multi-threaded runtime so
/// the scheduler and the ACP driver can actually land on different
/// workers, is the wider, pre-ledger gap this fix narrows: the first turn
/// is held open on a gate so its confirmation lands exactly when the gate
/// is released, and the goal carries fifty other failed tasks so the
/// second pass's own `latest_transition_to` loop is still reading when it
/// does.
#[tokio::test(flavor = "multi_thread")]
async fn a_pass_started_before_confirmation_does_not_retell_an_already_confirmed_failure() {
    let h = harness()
        .timeouts(Timeouts {
            full_reconcile: NO_TICK,
            ..Timeouts::default()
        })
        .await;
    let w = World::build(h).await;
    let orchestrator = w.orchestrator_session(&w.goal).await;
    w.agent_runs(&orchestrator).await;
    w.set_status(&orchestrator, SessionStatus::Idle).await;
    w.advance(&w.task, TaskStatus::InProgress).await;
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

    // Written all at once: the scheduler has not started, so the order of
    // the writes is nothing it can see.
    futures_util::future::join_all((0..50).map(|i| {
        let w = &w;
        async move {
            let extra = w.extra_task(&format!("padding {i}")).await;
            w.advance(&extra, TaskStatus::InProgress).await;
            w.store
                .transition_task(&extra.id, TaskStatus::Failed, Actor::Agent, None, None)
                .await
                .unwrap();
        }
    }))
    .await;

    // The orchestrator's next turn is held open until the gate file exists,
    // so its confirmation (`acp::prompt_once`) lands at a moment this test
    // chooses rather than whenever the stub happens to answer.
    let gate = w.dir.path().join("stale-goal-gate");
    let mut script = common::acp::script();
    script["prompts"] = serde_json::json!([{
        "wait_for": gate.display().to_string(),
        "updates": [],
        "stop_reason": "end_turn",
    }]);
    w.agent.reprogram(script);

    let sched = w.scheduler();
    sched.goal(&w.goal);
    eventually(
        TIMEOUT,
        "the orchestrator to hear the failure",
        async || w.prompted(&orchestrator).contains(&w.task.title),
    )
    .await;

    // Released and asked again in the same breath: the second pass's own
    // goal fetch races the first turn's confirmation, which the fifty
    // other failed tasks give it a real chance to lose.
    std::fs::write(&gate, "go").unwrap();
    sched.goal(&w.goal);
    sched.flush().await;

    // An ordinary prompt, queued only now and carrying no delivery of its
    // own, so nothing before it can be mistaken for it. The driver answers
    // every prompt on one session in the order it was queued behind
    // (021), so a wrongly queued duplicate of the attention prompt — which
    // would have been queued by the flush above, ahead of this one — has
    // already reached the stub and run its own turn to completion by the
    // moment this marker does. Settling for that reason rather than for
    // the session going idle: idle is also true in the narrow gap between
    // the first turn's own stop and a duplicate's start, which this marker
    // cannot be confused for, since nothing queues it until after this
    // point.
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
        w.prompts_to(&orchestrator)
            .iter()
            .filter(|prompt| prompt.contains(&w.task.title))
            .count(),
        1,
        "exactly one delivery of an already-confirmed failure"
    );
}

/// The ledger key the fix above protects names a goal's failed tasks alone
/// (`acp::Delivery::key`), so a stall warning and a later, distinct "every
/// task is done" notice — both confirmed with no failed task on record,
/// `failed_tasks` empty either way — could collide on it. Restoring the
/// ledger's original removal, taken off the moment each delivery's own
/// turn confirms it rather than kept for the rest of the launch, is what
/// keeps that collision from suppressing the second notice: once a
/// delivery is confirmed its key is gone, whatever the next one's is.
#[tokio::test]
async fn a_stalled_tasks_warning_does_not_suppress_the_done_notice_that_follows() {
    let w = World::active().await;
    let orchestrator = w.orchestrator_session(&w.goal).await;
    w.agent_runs(&orchestrator).await;
    w.set_status(&orchestrator, SessionStatus::Idle).await;
    let session = w.agent_on(&w.task, TaskStatus::InProgress).await;
    w.raise(&session, AttentionReason::Stalled).await;

    let sched = w.scheduler();
    sched.goal(&w.goal);
    eventually(
        TIMEOUT,
        "the orchestrator to hear the stall warning",
        async || w.prompted(&orchestrator).contains("has gone quiet"),
    )
    .await;
    eventually(
        TIMEOUT,
        "the stall warning's own turn to confirm",
        async || w.session_status(&orchestrator).await == SessionStatus::Idle,
    )
    .await;

    // The stall clears, and the task lands: a different situation, with
    // the same empty `failed_tasks` the stall warning's own key carried.
    w.store.clear_session_attention(&session.id).await.unwrap();
    w.advance_to(&w.task, "merge").await;
    w.store
        .transition_task(
            &w.task.id,
            TaskStatus::Finished,
            Actor::Agent,
            None,
            Some("cafe1234"),
        )
        .await
        .unwrap();

    sched.goal(&w.goal);
    eventually(
        TIMEOUT,
        "the orchestrator to hear every task is done, not suppressed by the stall's own key",
        async || w.prompted(&orchestrator).contains("Every task is done."),
    )
    .await;
}

/// The same task stalling twice renders the identical "has gone quiet"
/// line both times — nothing about a stall names which occurrence of it
/// this is, unlike a failure's own transition id. Clearing the first
/// stall's situation (`tell_orchestrator` dropping `goal_told` for this
/// goal once `goal_attention` has nothing left to say) and the ledger key
/// its own confirmed turn already took off is what lets the second stall
/// be told again rather than finding a cache or a key still saying it
/// already was.
#[tokio::test]
async fn a_tasks_stall_recurring_after_it_cleared_is_told_again() {
    let w = World::active().await;
    let orchestrator = w.orchestrator_session(&w.goal).await;
    w.agent_runs(&orchestrator).await;
    w.set_status(&orchestrator, SessionStatus::Idle).await;
    let session = w.agent_on(&w.task, TaskStatus::InProgress).await;

    let sched = w.scheduler();
    w.raise(&session, AttentionReason::Stalled).await;
    sched.goal(&w.goal);
    eventually(
        TIMEOUT,
        "the orchestrator to hear the first stall",
        async || w.prompted(&orchestrator).contains("has gone quiet"),
    )
    .await;
    eventually(
        TIMEOUT,
        "the first stall's own turn to confirm",
        async || w.session_status(&orchestrator).await == SessionStatus::Idle,
    )
    .await;
    let told_once = w.prompted(&orchestrator).matches("has gone quiet").count();

    // Cleared, and nothing else said while it stays clear: no situation to
    // render, so nothing for `tell_orchestrator` to send.
    w.store.clear_session_attention(&session.id).await.unwrap();
    sched.goal(&w.goal);
    sched.flush().await;
    assert_eq!(
        w.prompted(&orchestrator).matches("has gone quiet").count(),
        told_once,
        "a cleared stall says nothing more on its own"
    );

    // The same task, stalled again: the identical line, rendered fresh.
    w.raise(&session, AttentionReason::Stalled).await;
    sched.goal(&w.goal);
    eventually(
        TIMEOUT,
        "the recurring stall to be told again rather than found already confirmed",
        async || w.prompted(&orchestrator).matches("has gone quiet").count() > told_once,
    )
    .await;
}

/// The ledger key comes off a `GoalAttention` delivery's turn whether or
/// not `confirm_goal_orchestrator_answered`'s own write actually lands —
/// its only job is the one in-flight attempt, not standing in for the
/// store on whether a later pass should retry. A write that fails leaves
/// the store itself reading unconfirmed, which is what a later pass acts
/// on: forced here with a trigger that rejects the write once, so the
/// failure is the database's own rather than a guess about what a real
/// one looks like, on the same live launch throughout — no restart, no
/// relaunch, just the next pass finding the write can land now.
#[tokio::test]
async fn a_failed_confirmation_write_is_retried_once_the_write_can_land() {
    let w = World::active().await;
    let orchestrator = w.orchestrator_session(&w.goal).await;
    w.agent_runs(&orchestrator).await;
    w.set_status(&orchestrator, SessionStatus::Idle).await;
    w.advance(&w.task, TaskStatus::InProgress).await;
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

    w.reject_goal_confirm(&w.goal.id).await;

    let sched = w.scheduler();
    sched.goal(&w.goal);
    eventually(
        TIMEOUT,
        "the orchestrator to hear the failure, its confirming write rejected",
        async || w.prompted(&orchestrator).contains(&w.task.title),
    )
    .await;
    eventually(
        TIMEOUT,
        "that turn to end despite the write failing",
        async || w.session_status(&orchestrator).await == SessionStatus::Idle,
    )
    .await;
    assert!(
        w.store
            .get_goal(&w.goal.id)
            .await
            .unwrap()
            .orchestrator_answered_failed_task_ids
            .is_none(),
        "the rejected write must not have landed"
    );

    // The write can land now, and the next pass is the one that finds out:
    // the ledger key this delivery's own failed turn already freed is what
    // lets it try again, on the same launch, rather than finding its own
    // prior attempt still blocking it.
    w.stop_rejecting_goal_confirm(&w.goal.id).await;
    sched.goal(&w.goal);
    eventually(
        TIMEOUT,
        "the retried confirmation to land now that the write can succeed",
        async || {
            w.store
                .get_goal(&w.goal.id)
                .await
                .unwrap()
                .orchestrator_answered_failed_task_ids
                .is_some()
        },
    )
    .await;
}

#[tokio::test]
async fn watchdog_closes_missing_subjects_and_continues_the_failure_sweep() {
    let w = World::active().await;
    w.advance(&w.task, TaskStatus::InProgress).await;
    w.store
        .transition_task(
            &w.task.id,
            TaskStatus::Failed,
            Actor::Daemon,
            Some("failed"),
            None,
        )
        .await
        .unwrap();
    w.store
        .update_watchdog_setting(Some(true), Some(&test_pin().model), None)
        .await
        .unwrap();
    let mut stale = Vec::new();
    for kind in [
        "task_failed",
        "launch_failed",
        "session_quiet",
        "session_error",
        "session_exhausted",
        "session_disconnected",
    ] {
        let incident = w
            .store
            .observe_watchdog_incident(
                kind,
                &serde_json::json!({"type": "session", "id": format!("missing-{kind}")}),
                &format!("{kind}:missing"),
                &serde_json::json!({}),
            )
            .await
            .unwrap();
        stale.push(incident.unwrap().id);
    }
    let _sched = w.scheduler();
    eventually(
        TIMEOUT,
        "the failure sweep after missing subjects",
        async || {
            let incidents = w.store.watchdog_incidents(None, None, 100).await.unwrap();
            incidents
                .iter()
                .any(|i| i.kind == "task_failed" && i.subject["id"] == w.task.id)
                && stale
                    .iter()
                    .all(|id| !incidents.iter().any(|i| &i.id == id))
        },
    )
    .await;
    for id in stale {
        assert_eq!(
            w.store
                .watchdog_incident(&id)
                .await
                .unwrap()
                .close_reason
                .as_deref(),
            Some("cause_ended")
        );
    }
}

#[tokio::test]
async fn watchdog_reports_quiet_without_nudging_or_relaunching() {
    let w = World::active().await;
    let session = w.agent_on(&w.task, TaskStatus::InProgress).await;
    w.idle_for(&session, RELAUNCH_SECS + 60).await;
    w.store
        .update_watchdog_setting(Some(true), Some(&test_pin().model), None)
        .await
        .unwrap();
    let before = w.store.get_session(&session.id).await.unwrap();
    let sched = w.scheduler();
    sched.task(&w.task);
    eventually(TIMEOUT, "the quiet incident", async || {
        w.store
            .watchdog_incidents(None, None, 100)
            .await
            .unwrap()
            .iter()
            .any(|i| i.kind == "session_quiet")
    })
    .await;
    assert!(w.prompts_to(&session).is_empty());
    let row = w.store.get_session(&session.id).await.unwrap();
    assert_eq!(row.launch_id, before.launch_id);
    assert_eq!(row.attention_reason(), None);
}

#[tokio::test]
async fn watchdog_reports_failed_tasks_without_telling_the_orchestrator() {
    let w = World::active().await;
    w.advance(&w.task, TaskStatus::InProgress).await;
    let orchestrator = w.orchestrator_session(&w.goal).await;
    w.agent_runs(&orchestrator).await;
    w.set_status(&orchestrator, SessionStatus::Idle).await;
    w.store
        .update_watchdog_setting(Some(true), Some(&test_pin().model), None)
        .await
        .unwrap();
    let sched = w.scheduler();
    w.store
        .transition_task(
            &w.task.id,
            TaskStatus::Failed,
            Actor::Daemon,
            Some("failed check"),
            None,
        )
        .await
        .unwrap();
    sched.task(&w.task);
    sched.goal(&w.goal);
    sched.flush().await;
    let incidents = w
        .store
        .watchdog_incidents(None, Some("task_failed"), 100)
        .await
        .unwrap();
    assert_eq!(incidents.len(), 1);
    assert_eq!(incidents[0].evidence["reason"], "failed check");
    assert!(w.prompts_to(&orchestrator).is_empty());
    w.store
        .transition_task(&w.task.id, TaskStatus::Ready, Actor::User, None, None)
        .await
        .unwrap();
    sched.task(&w.task);
    sched.flush().await;
    assert!(
        w.store
            .watchdog_incidents(None, Some("task_failed"), 100)
            .await
            .unwrap()
            .is_empty()
    );
}

#[tokio::test]
async fn watchdog_keeps_a_task_with_a_spent_launch_budget_active() {
    let w = World::cannot_spawn().await;
    w.store
        .update_watchdog_setting(Some(true), Some(&test_pin().model), None)
        .await
        .unwrap();
    let sched = w.scheduler();
    eventually(TIMEOUT, "the launch incident", async || {
        sched.task(&w.task);
        w.store
            .watchdog_incidents(None, Some("launch_failed"), 100)
            .await
            .unwrap()
            .len()
            == 1
    })
    .await;
    assert_ne!(
        w.store.get_task(&w.task.id).await.unwrap().status(),
        TaskStatus::Failed
    );
    let before = w.sessions_of(&w.task.id).await.len();
    for _ in 0..3 {
        sched.task(&w.task);
    }
    sched.flush().await;
    assert_eq!(w.sessions_of(&w.task.id).await.len(), before);
    w.store
        .transition_task(
            &w.task.id,
            TaskStatus::Cancelled,
            Actor::User,
            Some("stop"),
            None,
        )
        .await
        .unwrap();
    sched.task(&w.task);
    sched.flush().await;
    assert!(
        w.store
            .watchdog_incidents(None, Some("launch_failed"), 100)
            .await
            .unwrap()
            .is_empty()
    );
}

#[tokio::test]
async fn watchdog_reports_exhaustion_without_switching() {
    let w = World::active().await;
    let session = w.agent_on(&w.task, TaskStatus::InProgress).await;
    w.launcher.kill_session(&session.id).await.unwrap();
    w.store
        .set_session_attention(&session.id, AttentionReason::Exhausted)
        .await
        .unwrap();
    w.store
        .update_watchdog_setting(Some(true), Some(&test_pin().model), None)
        .await
        .unwrap();
    let sched = w.scheduler();
    sched.session(&session);
    eventually(TIMEOUT, "the exhaustion incident", async || {
        w.store
            .watchdog_incidents(None, Some("session_exhausted"), 100)
            .await
            .unwrap()
            .len()
            == 1
    })
    .await;
    assert!(
        w.store
            .switched_successor(&session.id)
            .await
            .unwrap()
            .is_none()
    );
    w.launcher
        .revive_session(&session.id, Some("Continue."))
        .await
        .unwrap();
    sched.session(&session);
    sched.flush().await;
    assert!(
        w.store
            .watchdog_incidents(None, Some("session_exhausted"), 100)
            .await
            .unwrap()
            .is_empty()
    );
}

#[tokio::test]
async fn watchdog_closes_quiet_incidents_when_the_agent_reports() {
    let w = World::active().await;
    let session = w.agent_on(&w.task, TaskStatus::InProgress).await;
    w.idle_for(&session, NUDGE_SECS + 60).await;
    w.store
        .update_watchdog_setting(Some(true), Some(&test_pin().model), None)
        .await
        .unwrap();
    let sched = w.scheduler();
    sched.task(&w.task);
    eventually(TIMEOUT, "the quiet incident", async || {
        !w.store
            .watchdog_incidents(None, Some("session_quiet"), 100)
            .await
            .unwrap()
            .is_empty()
    })
    .await;
    w.launcher
        .acp
        .send_prompt(&session.id, "Continue.".into())
        .unwrap();
    eventually(TIMEOUT, "the closed quiet incident", async || {
        w.store
            .watchdog_incidents(None, Some("session_quiet"), 100)
            .await
            .unwrap()
            .is_empty()
    })
    .await;
}

#[tokio::test]
async fn watchdog_reports_disconnection_without_a_flag_before_the_deadline() {
    let h = harness().cannot_spawn().await;
    let goal = h.planning_goal().await;
    let session = h.orchestrator_session(&goal).await;
    h.launched_ago(&session, START_GRACE_SECS + 60).await;
    h.store.touch_session(&session.id).await.unwrap();
    h.store
        .update_watchdog_setting(Some(true), Some(&test_pin().model), None)
        .await
        .unwrap();
    let sched = Sched(scheduler::start(
        h.store.clone(),
        h.launcher.clone(),
        false,
        h.timeouts,
    ));
    sched.0.send(SchedEvent::FullReconcile).unwrap();
    sched.flush().await;
    eventually(TIMEOUT, "the disconnect incident", async || {
        !h.store
            .watchdog_incidents(None, Some("session_disconnected"), 100)
            .await
            .unwrap()
            .is_empty()
    })
    .await;
    sched.flush().await;
    assert_eq!(h.session_status(&session).await, SessionStatus::Exited);
    assert_ne!(
        h.attention(&session).await,
        Some(AttentionReason::Disconnected)
    );
    let pool = sqlx::SqlitePool::connect(&format!(
        "sqlite://{}",
        h.dir.path().join("test.db").display()
    ))
    .await
    .unwrap();
    sqlx::query("UPDATE watchdog_incidents SET deadline_at='2000-01-01T00:00:00.000Z' WHERE kind='session_disconnected'").execute(&pool).await.unwrap();
    sched.0.send(SchedEvent::FullReconcile).unwrap();
    eventually(TIMEOUT, "the disconnect backstop", async || {
        h.attention(&session).await == Some(AttentionReason::Disconnected)
    })
    .await;
    h.store.restart_session(&session.id, None).await.unwrap();
    h.agent_runs(&session).await;
    sched.0.send(SchedEvent::FullReconcile).unwrap();
    sched.flush().await;
    assert!(
        h.store
            .watchdog_incidents(None, Some("session_disconnected"), 100)
            .await
            .unwrap()
            .is_empty()
    );
    pool.close().await;
}

#[tokio::test]
async fn watchdog_leaves_sessions_waiting_on_people_alone() {
    let w = World::active().await;
    let session = w.agent_on(&w.task, TaskStatus::InProgress).await;
    w.idle_for(&session, RELAUNCH_SECS + 60).await;
    w.raise(&session, AttentionReason::WaitingInput).await;
    w.store
        .update_watchdog_setting(Some(true), Some(&test_pin().model), None)
        .await
        .unwrap();
    let sched = w.scheduler();
    sched.task(&w.task);
    sched.flush().await;
    assert!(
        w.store
            .watchdog_incidents(None, Some("session_quiet"), 100)
            .await
            .unwrap()
            .is_empty()
    );
    assert!(w.prompts_to(&session).is_empty());
    assert_eq!(
        w.attention(&session).await,
        Some(AttentionReason::WaitingInput)
    );
}

#[tokio::test]
async fn an_agent_error_is_an_incident_before_any_user_item() {
    let w = World::active().await;
    let session = w.agent_on(&w.task, TaskStatus::InProgress).await;
    w.store
        .update_watchdog_setting(Some(true), Some(&test_pin().model), None)
        .await
        .unwrap();
    w.ingest(
        &session,
        "session.error",
        serde_json::json!({"error":{"message":"broken transport"}}),
    )
    .await;
    let incidents = w
        .store
        .watchdog_incidents(None, Some("session_error"), 100)
        .await
        .unwrap();
    assert_eq!(incidents.len(), 1);
    assert_eq!(
        incidents[0].evidence["error"]["error"]["message"],
        "broken transport"
    );
    let attention: ariadne_api::attention::AttentionListDto = w.get("/v1/attention").await;
    assert!(
        attention
            .items
            .iter()
            .all(|i| i.id != format!("agent_request:agent_error:{}", session.id))
    );
    let pool = sqlx::SqlitePool::connect(&format!(
        "sqlite://{}",
        w.dir.path().join("test.db").display()
    ))
    .await
    .unwrap();
    sqlx::query("UPDATE watchdog_incidents SET deadline_at='2000-01-01T00:00:00.000Z' WHERE kind='session_error'").execute(&pool).await.unwrap();
    let attention: ariadne_api::attention::AttentionListDto = w.get("/v1/attention").await;
    assert!(
        attention
            .items
            .iter()
            .any(|i| i.id == format!("agent_request:agent_error:{}", session.id))
    );
    pool.close().await;
    w.ingest(&session, "post_tool_use", serde_json::json!({}))
        .await;
    assert!(
        w.store
            .watchdog_incidents(None, Some("session_error"), 100)
            .await
            .unwrap()
            .is_empty()
    );
    let sched = w.scheduler();
    sched.session(&session);
    sched.flush().await;
    assert!(
        w.store
            .watchdog_incidents(None, Some("session_error"), 100)
            .await
            .unwrap()
            .is_empty()
    );
}

#[tokio::test]
async fn a_running_turn_becomes_an_incident_at_the_flag_threshold() {
    let w = World::active().await;
    let hold = w.dir.path().join("watchdog-held-turn");
    let mut script = common::acp::script();
    script["prompts"] = serde_json::json!([{"wait_for":hold.display().to_string(),"updates":[]}]);
    w.agent.reprogram(script);
    let session = w.agent_on(&w.task, TaskStatus::InProgress).await;
    w.launcher
        .acp
        .send_prompt(&session.id, "Work.".into())
        .unwrap();
    eventually(TIMEOUT, "the running turn", async || {
        hold.with_extension("reached").exists()
    })
    .await;
    w.launched_ago(&session, NUDGE_SECS + 60).await;
    w.store
        .update_watchdog_setting(Some(true), Some(&test_pin().model), None)
        .await
        .unwrap();
    let sched = w.scheduler();
    sched.task(&w.task);
    sched.flush().await;
    assert!(
        w.store
            .watchdog_incidents(None, Some("session_quiet"), 100)
            .await
            .unwrap()
            .is_empty()
    );
    w.launched_ago(&session, FLAG_SECS + 60).await;
    sched.task(&w.task);
    eventually(TIMEOUT, "the running incident", async || {
        !w.store
            .watchdog_incidents(None, Some("session_quiet"), 100)
            .await
            .unwrap()
            .is_empty()
    })
    .await;
    let incidents = w
        .store
        .watchdog_incidents(None, Some("session_quiet"), 100)
        .await
        .unwrap();
    assert_eq!(incidents.len(), 1);
    assert_eq!(incidents[0].evidence["in_turn"], true);
    assert_eq!(incidents[0].evidence["column"], "develop");
    assert_eq!(w.prompts_to(&session).len(), 1);
    assert_eq!(w.attention(&session).await, None);
}

#[tokio::test]
async fn idle_planning_and_obsolete_column_sessions_record_no_quiet_incident() {
    let w = World::active().await;
    let obsolete = w.agent_left_behind(&w.task).await;
    w.idle_for(&obsolete, RELAUNCH_SECS + 60).await;
    let repo = w
        .store
        .list_goal_repositories(&w.goal.id)
        .await
        .unwrap()
        .remove(0);
    let planning = w.goal_on(&repo, test_pin()).await;
    let orchestrator = w.orchestrator_session(&planning).await;
    w.agent_runs(&orchestrator).await;
    w.idle_for(&orchestrator, RELAUNCH_SECS + 60).await;
    w.store
        .update_watchdog_setting(Some(true), Some(&test_pin().model), None)
        .await
        .unwrap();
    let sched = w.scheduler();
    sched.task(&w.task);
    sched.goal(&planning);
    sched.flush().await;
    let incidents = w
        .store
        .watchdog_incidents(None, Some("session_quiet"), 100)
        .await
        .unwrap();
    assert!(
        incidents
            .iter()
            .all(|i| i.subject["id"] != obsolete.id && i.subject["id"] != orchestrator.id)
    );
    assert!(w.prompts_to(&obsolete).is_empty());
    assert!(w.prompts_to(&orchestrator).is_empty());
}

#[tokio::test]
async fn a_held_host_records_no_quiet_incident() {
    let w = World::build(
        harness()
            .host_load(super::host_load::FULL)
            .timeouts(super::host_load::timeouts())
            .await,
    )
    .await;
    super::host_load::held(&w.h, true).await;
    let session = w.agent_on(&w.task, TaskStatus::InProgress).await;
    w.idle_for(&session, RELAUNCH_SECS + 60).await;
    w.store
        .update_watchdog_setting(Some(true), Some(&test_pin().model), None)
        .await
        .unwrap();
    let sched = w.scheduler();
    sched.task(&w.task);
    sched.flush().await;
    assert!(
        w.store
            .watchdog_incidents(None, Some("session_quiet"), 100)
            .await
            .unwrap()
            .is_empty()
    );
    assert!(w.prompts_to(&session).is_empty());
}

#[tokio::test]
async fn the_watchdog_turn_keeps_the_fixed_relaunch_rule() {
    let h = harness().await;
    let hold = h.dir.path().join("watchdog-own-turn");
    let mut script = common::acp::script();
    script["prompts"] = serde_json::json!([{"wait_for":hold.display().to_string(),"updates":[]}]);
    h.agent.reprogram(script);
    h.store
        .update_watchdog_setting(Some(true), Some(&test_pin().model), None)
        .await
        .unwrap();
    let session = h.launcher.spawn_watchdog_session(test_pin()).await.unwrap();
    h.launcher
        .acp
        .send_prompt(&session.id, "Watch.".into())
        .unwrap();
    eventually(TIMEOUT, "the watchdog turn", async || {
        hold.with_extension("reached").exists()
    })
    .await;
    h.launched_ago(&session, RELAUNCH_SECS + 60).await;
    let before = h.store.get_session(&session.id).await.unwrap().launch_id;
    let _sched = Sched(scheduler::start(
        h.store.clone(),
        h.launcher.clone(),
        false,
        h.timeouts,
    ));
    eventually(TIMEOUT, "the watchdog relaunch", async || {
        h.store.get_session(&session.id).await.unwrap().launch_id != before
    })
    .await;
    assert!(
        h.store
            .watchdog_incidents(None, None, 100)
            .await
            .unwrap()
            .iter()
            .all(|i| i.subject["id"] != session.id)
    );
}

#[tokio::test]
async fn the_watchdog_gate_keeps_the_all_done_notice() {
    let w = World::active().await;
    let orchestrator = w.orchestrator_session(&w.goal).await;
    w.agent_runs(&orchestrator).await;
    w.set_status(&orchestrator, SessionStatus::Idle).await;
    w.advance_to(&w.task, "merge").await;
    w.store
        .transition_task(
            &w.task.id,
            TaskStatus::Finished,
            Actor::Agent,
            None,
            Some("cafe1234"),
        )
        .await
        .unwrap();

    w.store
        .update_watchdog_setting(Some(true), Some(&test_pin().model), None)
        .await
        .unwrap();
    let sched = w.scheduler();
    for _ in 0..3 {
        sched.goal(&w.goal);
    }
    eventually(TIMEOUT, "the orchestrator to be woken", async || {
        w.prompted(&orchestrator).contains("Every task is done.")
    })
    .await;
    assert_eq!(
        w.store.get_goal(&w.goal.id).await.unwrap().status(),
        GoalStatus::Active,
        "the daemon does not decide the goal is met"
    );
}

#[tokio::test]
async fn an_obsolete_columns_error_incident_closes_and_does_not_reopen() {
    let w = World::active().await;
    let session = w.agent_on(&w.task, TaskStatus::InProgress).await;
    w.store
        .update_watchdog_setting(Some(true), Some(&test_pin().model), None)
        .await
        .unwrap();
    w.ingest(
        &session,
        "session.error",
        serde_json::json!({"error":{"message":"failed turn"}}),
    )
    .await;
    let opened = w
        .store
        .watchdog_incidents(None, Some("session_error"), 100)
        .await
        .unwrap();
    assert_eq!(opened.len(), 1);
    w.advance_to(&w.task, "review").await;
    w.raise(&session, AttentionReason::AgentError).await;
    let sched = w.scheduler();
    for _ in 0..2 {
        sched.0.send(SchedEvent::FullReconcile).unwrap();
        sched.flush().await;
        assert!(
            w.store
                .watchdog_incidents(None, Some("session_error"), 100)
                .await
                .unwrap()
                .is_empty()
        );
    }
    let closed = w.store.watchdog_incident(&opened[0].id).await.unwrap();
    assert_eq!(closed.close_reason.as_deref(), Some("cause_ended"));
}

#[tokio::test]
async fn a_host_hold_closes_an_existing_quiet_incident() {
    let w = World::build(
        harness()
            .host_load(super::host_load::FULL)
            .timeouts(super::host_load::timeouts())
            .await,
    )
    .await;
    super::host_load::push_limits(&w.h, super::host_load::limits(None)).await;
    super::host_load::held(&w.h, false).await;
    let session = w.agent_on(&w.task, TaskStatus::InProgress).await;
    w.idle_for(&session, NUDGE_SECS + 60).await;
    w.store
        .update_watchdog_setting(Some(true), Some(&test_pin().model), None)
        .await
        .unwrap();
    let sched = w.scheduler();
    sched.task(&w.task);
    eventually(TIMEOUT, "the quiet incident before the hold", async || {
        !w.store
            .watchdog_incidents(None, Some("session_quiet"), 100)
            .await
            .unwrap()
            .is_empty()
    })
    .await;
    let before = w.store.get_session(&session.id).await.unwrap();
    super::host_load::push_limits(&w.h, super::host_load::limits(Some(0.0))).await;
    super::host_load::held(&w.h, true).await;
    sched.0.send(SchedEvent::FullReconcile).unwrap();
    sched.flush().await;
    assert!(
        w.store
            .watchdog_incidents(None, Some("session_quiet"), 100)
            .await
            .unwrap()
            .is_empty()
    );
    let after = w.store.get_session(&session.id).await.unwrap();
    assert_eq!(after.last_activity_at, before.last_activity_at);
    assert_eq!(after.launched_at, before.launched_at);
}

#[tokio::test]
async fn an_idle_planning_orchestrator_closes_its_existing_quiet_incident() {
    let h = harness().await;
    let goal = h.planning_goal().await;
    let session = h.orchestrator_session(&goal).await;
    let hold = h.dir.path().join("planning-turn");
    let mut script = common::acp::script();
    script["prompts"] = serde_json::json!([{"wait_for":hold.display().to_string(),"updates":[]}]);
    h.agent.reprogram(script);
    h.agent_runs(&session).await;
    h.launcher
        .acp
        .send_prompt(&session.id, "Plan.".into())
        .unwrap();
    eventually(TIMEOUT, "the planning turn", async || {
        hold.with_extension("reached").exists()
    })
    .await;
    h.launched_ago(&session, FLAG_SECS + 60).await;
    h.store
        .update_watchdog_setting(Some(true), Some(&test_pin().model), None)
        .await
        .unwrap();
    let sched = Sched(scheduler::start(
        h.store.clone(),
        h.launcher.clone(),
        false,
        h.timeouts,
    ));
    sched.goal(&goal);
    eventually(TIMEOUT, "the planning quiet incident", async || {
        !h.store
            .watchdog_incidents(None, Some("session_quiet"), 100)
            .await
            .unwrap()
            .is_empty()
    })
    .await;
    let before = h.store.get_session(&session.id).await.unwrap();
    h.set_status(&session, SessionStatus::Idle).await;
    sched.0.send(SchedEvent::FullReconcile).unwrap();
    sched.flush().await;
    assert!(
        h.store
            .watchdog_incidents(None, Some("session_quiet"), 100)
            .await
            .unwrap()
            .is_empty()
    );
    let after = h.store.get_session(&session.id).await.unwrap();
    assert_eq!(after.last_activity_at, before.last_activity_at);
    assert_eq!(after.launched_at, before.launched_at);
}
