//! Which work starts next on this host, and what the rest waits for
//! (scheduler-attention-and-watchdogs, "No new task on a held host" to "Switch
//! on a held host", "One agent start at a time" to "End of a waiting reason").
//!
//! Every start of an agent for a task or a request asks [`Scheduler::blocked`]
//! first: the host's hold, the limit on the agents at work, and the pacing of
//! the starts. A full pass takes the work in order, so the first start it
//! allows is the one that waited first by [`Rank`]. A pass that one event woke
//! gives way to work that waits with a better rank, and asks for a full pass.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::time::Duration;

use tokio::time::Instant;
use tracing::{debug, warn};

use ariadne_core::{Seat, SessionStatus, TaskStatus};
use ariadne_store::{AgentSession, SessionFilter, Task};

use crate::host_load::{self, Pace};

use super::sweeps::starting_up;

/// The place of some work among all that can start: work under way before new
/// work, then the oldest. An id is a ULID, so its order is its age.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Rank {
    new: bool,
    id: String,
}

impl Rank {
    pub(super) fn of_task(task: &Task) -> Self {
        Self {
            new: matches!(task.status(), TaskStatus::Pending | TaskStatus::Ready),
            id: task.id.clone(),
        }
    }

    pub(super) fn under_way(id: &str) -> Self {
        Self {
            new: false,
            id: id.into(),
        }
    }

    pub(super) fn new_work(id: &str) -> Self {
        Self {
            new: true,
            id: id.into(),
        }
    }
}

/// One step of a full pass, in the order the steps of one rank run.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Item {
    /// The switch of an exhausted session to another model.
    Switch(String),
    Task(String),
    PullRequest(String),
}

/// What an agent's start asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Start {
    /// Its work on a task or a request: a new process, or the next column for
    /// an agent that is up. The hold, the limit and the pacing apply.
    Work,
    /// One more turn of an agent that is up and idle. Only the limit applies.
    Turn,
}

/// Why a start waits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Blocked {
    Hold(String),
    Limit(usize),
    Pace,
    /// The full pass under way comes to this work later.
    Later,
}

impl Blocked {
    /// What the waiting task says. `None` leaves what it said before.
    fn reason(&self) -> Option<String> {
        match self {
            Self::Hold(held) => Some(host_load::waiting_reason(held)),
            Self::Limit(limit) => Some(host_load::limit_reason(*limit)),
            Self::Pace => Some(host_load::paced_reason()),
            Self::Later => None,
        }
    }
}

/// The steps that a full pass still has in front of it.
#[derive(Default)]
struct Pass {
    current: Option<Rank>,
    queue: BTreeSet<(Rank, Item)>,
}

/// The work that waits for a start, and what wakes the scheduler for it.
pub(super) struct Starts {
    /// The wait between two starts (`Timeouts::agent_start_settle`).
    settle: Duration,
    /// The work that waits, by the id of its task or request, and whether it
    /// waits for the agent limit.
    waiting: BTreeMap<String, (Rank, bool)>,
    /// The tasks whose idle agent waits for a place to take a turn.
    turns: HashSet<String>,
    /// The column entry handed to each agent of a task, by the task and the
    /// session of the agent, and the launch it was handed to: the driver marks
    /// the entry briefed only once it sends it.
    handed: HashMap<String, HashMap<String, (String, Option<String>)>>,
    pass: Option<Pass>,
    /// When the interval that paced work waits for ends.
    pub(super) interval_ends: Option<Instant>,
    /// Whether paced work waits for a newer load sample.
    pub(super) needs_sample: bool,
    /// Whether work waits for an agent to stop.
    at_limit: bool,
    /// Whether waiting work can start now.
    pub(super) due: bool,
}

impl Starts {
    pub(super) fn new(settle: Duration) -> Self {
        Self {
            settle,
            waiting: BTreeMap::new(),
            turns: HashSet::new(),
            handed: HashMap::new(),
            pass: None,
            interval_ends: None,
            needs_sample: false,
            at_limit: false,
            due: false,
        }
    }

    pub(super) fn set_settle(&mut self, settle: Duration) {
        self.settle = settle;
    }

    /// A full pass begins: it finds again all that waits.
    pub(super) fn begin_pass(&mut self) {
        self.waiting.clear();
        self.interval_ends = None;
        self.needs_sample = false;
        self.at_limit = false;
        self.due = false;
        self.pass = Some(Pass::default());
    }

    /// Give the full pass one more step.
    pub(super) fn queue(&mut self, rank: Rank, item: Item) {
        if let Some(pass) = &mut self.pass {
            pass.queue.insert((rank, item));
        }
    }

    /// The next step of the full pass. `None` ends the pass.
    pub(super) fn next_step(&mut self) -> Option<Item> {
        let pass = self.pass.as_mut()?;
        let Some((rank, item)) = pass.queue.pop_first() else {
            self.pass = None;
            return None;
        };
        pass.current = Some(rank);
        Some(item)
    }

    /// Whether `rank` has to let other work go first. A turn takes only a
    /// place, so it goes ahead of work that waits for the hold or the pacing.
    fn gives_way(&mut self, rank: &Rank, item: &Item, start: Start) -> Option<Blocked> {
        if let Some(pass) = &mut self.pass
            && pass.current.as_ref() < Some(rank)
        {
            pass.queue.insert((rank.clone(), item.clone()));
            return Some(Blocked::Later);
        }
        if self.waiting.iter().any(|(id, (waiting, for_place))| {
            *id != rank.id && waiting < rank && (start == Start::Work || *for_place)
        }) {
            self.due = true;
            return Some(Blocked::Pace);
        }
        None
    }

    /// The agent of `session` took the column entry `entry` of `task`.
    pub(super) fn entry_handed(&mut self, task: &str, entry: &str, session: &AgentSession) {
        self.handed.entry(task.into()).or_default().insert(
            session.id.clone(),
            (entry.to_string(), session.launch_id.clone()),
        );
    }

    /// Whether the running agent of `session` has the column entry `entry`
    /// of `task` in its queue.
    pub(super) fn has_entry(&self, task: &str, entry: &str, session: &AgentSession) -> bool {
        self.handed
            .get(task)
            .and_then(|sessions| sessions.get(&session.id))
            .is_some_and(|(had, launch)| had == entry && *launch == session.launch_id)
    }

    /// The task of `id` ended.
    pub(super) fn forget(&mut self, id: &str) {
        self.handed.remove(id);
        self.turns.remove(id);
        self.waiting.remove(id);
    }
}

/// Whether the starts of this session are paced and counted: the agent of a
/// column, a reviewer and a keeper. An orchestrator and an explainer are not.
pub(crate) fn is_paced(session: &AgentSession) -> bool {
    matches!(
        session.seat(),
        Some(Seat::Agent | Seat::Reviewer | Seat::Keeper)
    )
}

impl super::Scheduler {
    /// Hold back a task that has a `start` to make while something is in its
    /// way: keep why it waits, and answer true. Nothing is spent of its launch
    /// budget and no watchdog runs for it, since nothing of it is at work.
    /// Otherwise clear the wait and answer false. `session` is the one the
    /// start uses or replaces, which takes no second place.
    pub(super) async fn held_back(
        &mut self,
        task: &Task,
        (rank, item): (Rank, Item),
        start: Option<Start>,
        session: Option<&str>,
    ) -> anyhow::Result<bool> {
        let Some(start) = start else {
            // An agent that waits for a turn keeps its reason: the step that
            // has the turn to give clears it.
            if !self.starts.turns.contains(&task.id) {
                self.starts.waiting.remove(&task.id);
                self.store.set_task_wait(&task.id, None).await?;
            }
            return Ok(false);
        };
        let blocked = self.blocked(rank, item, start, session).await?;
        if start == Start::Work {
            self.starts.turns.remove(&task.id);
        }
        let Some(blocked) = blocked else {
            self.store.set_task_wait(&task.id, None).await?;
            return Ok(false);
        };
        if let Some(reason) = blocked.reason() {
            debug!(task = %task.id, %reason, "the task waits");
            self.store.set_task_wait(&task.id, Some(&reason)).await?;
        }
        Ok(true)
    }

    /// Whether the agent of `session`, up with no turn, waits for a place before it takes
    /// the turn that is `due` to it. `task` says why, where one is given.
    pub(super) async fn turn_held(
        &mut self,
        session: &AgentSession,
        task: Option<&Task>,
        (rank, item): (Rank, Item),
        due: bool,
    ) -> anyhow::Result<bool> {
        // An agent at work takes the next turn after its own, in its place. A
        // revived one says running before it has a turn, so the runtime is asked.
        let due = due && !self.launcher.acp.at_work(&session.id).await;
        let Some(task) = task else {
            return Ok(due
                && self
                    .blocked(rank, item, Start::Turn, Some(&session.id))
                    .await?
                    .is_some());
        };
        let held = due
            && self
                .held_back(task, (rank, item), Some(Start::Turn), Some(&session.id))
                .await?;
        if held {
            self.starts.turns.insert(task.id.clone());
        } else if self.starts.turns.remove(&task.id) {
            self.store.set_task_wait(&task.id, None).await?;
        }
        Ok(held)
    }

    /// What is in the way of a start now, if anything.
    pub(super) async fn blocked(
        &mut self,
        rank: Rank,
        item: Item,
        start: Start,
        session: Option<&str>,
    ) -> anyhow::Result<Option<Blocked>> {
        let load = self.launcher.cfg.load.clone();
        let mut blocked = None;
        // Whether only its own place lets this start through: work that waits
        // ahead of it has no use for that place.
        let mut own_place = false;
        if start == Start::Work
            && let Some(held) = load.held_reason()
        {
            blocked = Some(Blocked::Hold(held));
        }
        if blocked.is_none()
            && let Some(limit) = self.agent_limit()
        {
            let at_work = self.agents_at_work().await?;
            let others = at_work
                .iter()
                .filter(|id| Some(id.as_str()) != session)
                .count();
            own_place = at_work.len() >= limit;
            if others >= limit {
                self.starts.at_limit = true;
                blocked = Some(Blocked::Limit(limit));
            }
        }
        if blocked.is_none() && start == Start::Work {
            match load.pace(self.starts.settle, Instant::now()) {
                Some(Pace::Interval(ends)) => {
                    self.starts.interval_ends = Some(ends);
                    blocked = Some(Blocked::Pace);
                }
                Some(Pace::Sample) => {
                    self.starts.needs_sample = true;
                    blocked = Some(Blocked::Pace);
                }
                None => {}
            }
        }
        if blocked.is_none() && !own_place {
            blocked = self.starts.gives_way(&rank, &item, start);
        }
        match &blocked {
            Some(Blocked::Later) => {}
            Some(_) => {
                let for_place = matches!(blocked, Some(Blocked::Limit(_)));
                self.starts
                    .waiting
                    .insert(rank.id.clone(), (rank, for_place));
            }
            None => {
                self.starts.waiting.remove(&rank.id);
            }
        }
        Ok(blocked)
    }

    fn agent_limit(&self) -> Option<usize> {
        let set = self.launcher.cfg.live_settings().host_agent_limit;
        self.launcher.cfg.load.agent_limit(set)
    }

    /// The sessions at work on tasks and requests here: each one that is
    /// starting or owes a turn (scheduler-attention-and-watchdogs, "Agents at
    /// work").
    async fn agents_at_work(&self) -> anyhow::Result<HashSet<String>> {
        let live = self
            .store
            .list_sessions(SessionFilter {
                live_only: true,
                ..Default::default()
            })
            .await?;
        let acp = &self.launcher.acp;
        let mut at_work = HashSet::new();
        for session in live.into_iter().filter(is_paced) {
            let starting = session.status() == SessionStatus::Starting
                && (acp.is_running(&session.id) || starting_up(&session));
            if starting || acp.at_work(&session.id).await {
                at_work.insert(session.id);
            }
        }
        Ok(at_work)
    }

    /// An agent stopped its work: the work that waits for its place can start
    /// where the limit has room now.
    pub(super) async fn agent_stopped(&mut self) {
        if !self.starts.at_limit || self.starts.due {
            return;
        }
        let Some(limit) = self.agent_limit() else {
            self.starts.due = true;
            return;
        };
        match self.agents_at_work().await {
            Ok(at_work) => self.starts.due = at_work.len() < limit,
            Err(error) => warn!(%error, "counting the agents at work failed"),
        }
    }

    /// The rank of a review or babysit operation by its task: new work until
    /// it had a session.
    pub(super) async fn operation_rank(&self, task: &Task) -> anyhow::Result<Rank> {
        let started = !self
            .store
            .list_sessions(SessionFilter {
                task_id: Some(task.id.clone()),
                ..Default::default()
            })
            .await?
            .is_empty();
        Ok(match started {
            true => Rank::under_way(&task.id),
            false => Rank::new_work(&task.id),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(id: &str) -> Item {
        Item::Task(id.into())
    }

    /// Work under way goes before new work, and the oldest first in each.
    #[test]
    fn work_under_way_ranks_before_older_new_work() {
        let mut ranks = [
            Rank::new_work("01"),
            Rank::under_way("04"),
            Rank::new_work("02"),
            Rank::under_way("03"),
        ];
        ranks.sort();
        assert_eq!(
            ranks,
            [
                Rank::under_way("03"),
                Rank::under_way("04"),
                Rank::new_work("01"),
                Rank::new_work("02"),
            ]
        );
    }

    /// Work that a full pass comes to later is queued for its own step.
    #[test]
    fn a_full_pass_defers_work_to_its_own_step() {
        let mut starts = Starts::new(Duration::ZERO);
        starts.begin_pass();
        starts.queue(Rank::new_work("01"), item("01"));
        assert_eq!(starts.next_step(), Some(item("01")));
        let later = Rank::new_work("02");
        assert_eq!(
            starts.gives_way(&later, &item("02"), Start::Work),
            Some(Blocked::Later)
        );
        assert_eq!(starts.next_step(), Some(item("02")));
        assert_eq!(starts.gives_way(&later, &item("02"), Start::Work), None);
        assert_eq!(starts.next_step(), None);
    }

    /// A turn does not wait behind work that waits for the pacing, which the
    /// turn does not take: a pass for it would find both as they were. It
    /// waits behind work that waits for a place.
    #[test]
    fn a_turn_gives_way_only_to_work_that_waits_for_a_place() {
        let mut starts = Starts::new(Duration::ZERO);
        let turn = Rank::under_way("02");
        starts
            .waiting
            .insert("01".into(), (Rank::under_way("01"), false));
        assert_eq!(starts.gives_way(&turn, &item("02"), Start::Turn), None);
        assert!(!starts.due);
        assert_eq!(
            starts.gives_way(&turn, &item("02"), Start::Work),
            Some(Blocked::Pace)
        );

        starts.due = false;
        starts
            .waiting
            .insert("01".into(), (Rank::under_way("01"), true));
        assert_eq!(
            starts.gives_way(&turn, &item("02"), Start::Turn),
            Some(Blocked::Pace)
        );
        assert!(starts.due, "a full pass gives the place to the first");
    }
}
