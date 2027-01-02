//! Which stored events a fold opens on (trajectory).
//!
//! A session that ran for a day holds tens of thousands of events, and a
//! tool end averages ten kilobytes. So a read walks the heads of the events
//! it needs — their kind, lane and facts, and no payload — and folds them
//! once to learn what each turn holds. Then it picks the few events whose
//! payloads a client sees — the prompts, the answers, what waits on a person,
//! the last steps of the running turn, the subagents, the plans, and the
//! messages and questions each turn shows — and loads at most the budget of
//! them. Every query of one read stops at the one newest id the read began
//! with.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use ariadne_api::events::AgentEventDto;
use ariadne_api::trajectory::{MAIN_LANE, SessionStateDto};
use ariadne_core::SessionStatus;
use ariadne_core::event_facts::EventFacts;
use ariadne_store::{AgentEvent, EventHead, Store, StoreError};

use super::fold::{ATTENTION_ERRORS, ATTENTION_WAITS, Fold, Lane, NOTICES, STEP_WINDOW, TurnIndex};

/// The most full event payloads one read loads: an open of a trajectory, a
/// page of older turns, or a page of a turn's steps. Five hundred events
/// are about five megabytes at the ten-kilobyte average of a tool end,
/// which a client opens on at once.
pub(crate) const READ_EVENTS: usize = 500;

/// How many turns with an error older than the ones a read shows it holds,
/// for a diagnosis that may still name the error. Twenty keeps a day of
/// failed turns, and keeps the scan of their heads short. A turn with a
/// permission or a question that waits is held whatever its age.
const ERROR_TURNS: usize = 20;

/// The event kind that opens a turn.
const PROMPT: &str = "user_prompt_submit";

/// The kinds a read pairs over the whole session: a reply answers the
/// newest pending permission, and a resolution closes its question, wherever
/// in the session they are.
const PAIR_KINDS: &[&str] = &[
    "permission_request",
    "permission.replied",
    "question",
    "question.resolved",
    "agent_request",
    "agent_request.resolved",
    "session.error",
];

/// One input of a fold, in id order.
#[derive(Debug)]
pub(crate) enum Item {
    /// An event the read loaded whole.
    Full(Box<AgentEvent>),
    /// An event the read loaded whole that comes before every turn it holds,
    /// with the turn it belongs to.
    Seed(Box<AgentEvent>, String),
    /// An event of a turn the fold holds, read without its payload.
    Head(EventHead),
    /// A permission or a question outside every turn the fold holds.
    Pair(EventHead),
    /// The newest update of a compaction that a shown step holds, loaded
    /// outside the turns the read holds: a turn the read skips, or a turn
    /// after its bound. It changes that step, and opens no turn.
    Update(Box<AgentEvent>),
}

impl Item {
    fn id(&self) -> &str {
        match self {
            Self::Full(event) | Self::Seed(event, _) | Self::Update(event) => &event.id,
            Self::Head(head) | Self::Pair(head) => &head.id,
        }
    }
}

/// What one read took.
#[derive(Debug, Default)]
pub(crate) struct Read {
    /// Oldest first.
    pub(crate) items: Vec<Item>,
    /// The newest stored id the read stopped at.
    pub(crate) upper: Option<String>,
    /// The oldest turn the read holds: the turns before it are outside.
    pub(crate) first_turn: Option<String>,
    /// The oldest turn the read chose to show whole: the fold holds the
    /// turns between `first_turn` and it by their heads alone.
    pub(crate) chosen_from: Option<String>,
    /// Whether turns older than `first_turn` exist.
    pub(crate) has_older: bool,
    /// The prompt after the read, which a page folds to close its last turn
    /// and then drops.
    pub(crate) successor: Option<String>,
    /// The first stored event of each plan, by its lane and its `plan_id`,
    /// from the heads: a plan keeps that id whatever the budget loads.
    pub(crate) plan_firsts: Vec<(Option<String>, Option<String>, String)>,
    /// The first stored event of each compaction, by its lane and its
    /// compaction id: an update after a prompt changes the step that event
    /// opened, and opens none.
    pub(crate) compaction_firsts: Vec<CompactionRows>,
    /// The first event of each subagent, by its id: an event of a later
    /// turn finds the subagent and opens no step of its own.
    pub(crate) subagent_firsts: Vec<(String, String)>,
    /// The lifecycle events that wait for the first prompt, where the read
    /// holds no turn.
    pub(crate) lifecycle: Vec<EventHead>,
}

impl Read {
    /// How many full payloads the read loaded.
    #[cfg(test)]
    pub(crate) fn loaded(&self) -> usize {
        self.items
            .iter()
            .filter(|item| matches!(item, Item::Full(_) | Item::Seed(..) | Item::Update(_)))
            .count()
    }

    /// Fold the read, and the live events that joined it, into a fold that
    /// has seen nothing yet.
    pub(crate) fn fold_into(self, fold: &mut Fold, live: Vec<AgentEventDto>) {
        for (lane, plan, first) in &self.plan_firsts {
            fold.seed_plan(lane.as_deref().unwrap_or(MAIN_LANE), plan.clone(), first);
        }
        seed_compactions(fold, &self.compaction_firsts);
        seed_subagents(fold, &self.subagent_firsts);
        fold.seed_lifecycle(&self.lifecycle);
        let mut live = live.into_iter().peekable();
        for item in self.items {
            while let Some(event) = live.next_if(|event| event.id.as_str() < item.id()) {
                fold.apply(&event, false);
            }
            match item {
                Item::Full(event) => {
                    fold.apply(&crate::http::convert::event_dto(*event), true);
                }
                Item::Seed(event, turn) => {
                    fold.apply_in(&turn, &crate::http::convert::event_dto(*event));
                }
                Item::Update(event) => {
                    fold.apply_update(&crate::http::convert::event_dto(*event));
                }
                Item::Head(head) => fold.apply_head(&head),
                Item::Pair(head) => fold.pair_head(&head),
            }
        }
        for event in live {
            fold.apply(&event, false);
        }
        if let Some(first) = &self.first_turn {
            fold.retire_before(first);
        }
        if let Some(chosen) = &self.chosen_from {
            fold.mark_partial_before(chosen);
        }
        if let Some(successor) = &self.successor {
            fold.drop_turn(successor);
        }
        fold.set_has_older(self.has_older);
    }
}

/// A fold that learns what turns hold, from heads alone.
fn scratch(session_id: &str) -> Fold {
    Fold::new(
        session_id,
        SessionStateDto {
            status: SessionStatus::Running,
            attention_reason: None,
            login: None,
            running_turn_id: None,
            title: None,
            mode: None,
            config_options: Vec::new(),
            choices: Vec::new(),
            queued: Vec::new(),
            context: None,
            usage: Default::default(),
            cost: None,
            commands: Vec::new(),
            seat: None,
            step: None,
            host: ariadne_api::tasks::LOCAL_HOST.into(),
            agent: String::new(),
            model: None,
            effort: None,
            send_now: Default::default(),
            prompt_capabilities: Default::default(),
        },
    )
}

/// The kinds that open a turn of their own where none exists (trajectory, "Turn
/// before the first prompt").
const OPENS_TURN: &[&str] = &[
    "agent_message_chunk",
    "agent_thought_chunk",
    "agent_message",
    "agent_thought",
    "user_message",
    "pre_tool_use",
    "tool_call_update",
    "post_tool_use",
    "tool_call_abandoned",
    "permission_request",
    "question",
    "agent_request",
    "session.error",
    "session.switched",
    "session.pin_fallback",
    "notice",
    "compaction_update",
    "subagent_update",
];

/// The starts of a session's turns up to `upper`: each prompt, and the
/// first event that opens a turn where it comes before the first prompt.
async fn turn_starts(
    store: &Store,
    session_id: &str,
    upper: &str,
) -> Result<Vec<EventHead>, StoreError> {
    let mut starts = store
        .session_event_heads(session_id, None, Some(upper), &[PROMPT])
        .await?;
    let before = starts.first().map(|first| first.id.clone());
    if let Some(opener) = store
        .first_session_event_head(session_id, before.as_deref(), upper, OPENS_TURN)
        .await?
    {
        starts.insert(0, opener);
    }
    Ok(starts)
}

/// The lifecycle events each prompt takes as notes, by prompt id: those that
/// came while no turn ran, as the fold queues them (trajectory, "Lifecycle
/// notes before the first prompt").
async fn queued_lifecycle(
    store: &Store,
    session_id: &str,
    upper: &str,
) -> Result<(BTreeMap<String, Vec<EventHead>>, Vec<EventHead>), StoreError> {
    let heads = store
        .session_event_heads(
            session_id,
            None,
            Some(upper),
            &[
                PROMPT,
                "stop",
                "session.error",
                "session_start",
                "session_end",
            ],
        )
        .await?;
    let mut queued = BTreeMap::new();
    let mut waiting: Vec<EventHead> = Vec::new();
    let mut running = false;
    for head in heads {
        match head.kind.as_str() {
            PROMPT => {
                queued.insert(head.id.clone(), std::mem::take(&mut waiting));
                running = true;
            }
            "stop" | "session.error" => running = false,
            _ if running => running = false,
            _ => waiting.push(head),
        }
    }
    Ok((queued, waiting))
}

/// How much of a read's budget the wholes of its shown turns may take: four
/// fifths. The fifth left keeps room for the running turn's last steps, the
/// attention of older turns, the plans and the subagents, which load after
/// them: a hundred rows of a 500-row budget hold a window of 50 calls. The
/// largest whole, of 100 waiting steps, 20 errors, 20 notices and 20 shown
/// messages with their changes, is about 320 rows, and fits.
fn whole_budget(budget: usize) -> usize {
    budget - budget / 5
}

/// The ids a read loads, under one budget.
pub(crate) struct Picks {
    ids: BTreeSet<String>,
    budget: usize,
}

impl Picks {
    /// Take all of `ids`, or none of them where they do not fit.
    fn take(&mut self, ids: impl IntoIterator<Item = String>) -> bool {
        let fresh: BTreeSet<String> = ids
            .into_iter()
            .filter(|id| !self.ids.contains(id))
            .collect();
        if self.ids.len() + fresh.len() > self.budget {
            return false;
        }
        self.ids.extend(fresh);
        true
    }

    fn full(&self) -> bool {
        self.ids.len() >= self.budget
    }
}

/// One turn as the choice of the shown turns reads it, from a fold of its
/// heads or of its full events alike.
pub(crate) struct Whole<'a> {
    /// The id of its prompt, where a prompt opened it.
    pub(crate) prompt: Option<&'a str>,
    pub(crate) lanes: &'a HashMap<String, Lane>,
    pub(crate) answer: Option<&'a str>,
    /// The steps that wait on a person.
    pub(crate) actions: &'a [String],
}

impl TurnIndex {
    fn whole(&self, prompt: bool) -> Whole<'_> {
        Whole {
            prompt: prompt.then_some(self.id.as_str()),
            lanes: &self.lanes,
            answer: self.answer.as_deref(),
            actions: &self.actions,
        }
    }
}

impl Whole<'_> {
    fn main(&self) -> Option<&Lane> {
        self.lanes.get(MAIN_LANE)
    }

    /// The rows a turn shows whatever its state: its prompt and its answer.
    fn mandatory(&self) -> Vec<String> {
        let mut ids: Vec<String> = self.prompt.map(str::to_string).into_iter().collect();
        if let (Some(lane), Some(answer)) = (self.main(), self.answer) {
            ids.extend(lane.rows(answer));
        }
        ids
    }

    /// The steps of the turn's `attention`, newest first, with the rows that
    /// show each: its newest waiting permissions and questions, and its
    /// newest errors with their diagnoses.
    fn attention(&self, errors: bool) -> Vec<Vec<String>> {
        let Some(lane) = self.main() else {
            return Vec::new();
        };
        let (ids, limit) = if errors {
            (lane.errors.as_slice(), ATTENTION_ERRORS)
        } else {
            (self.actions, ATTENTION_WAITS)
        };
        ids.iter()
            .rev()
            .take(limit)
            .map(|id| lane.rows(id))
            .collect()
    }

    /// The steps of the turn's `notices`, newest first, with the rows that
    /// show each: its newest warning notes and compactions, a compaction
    /// with its newest update wherever in the session that update is.
    fn notices(&self, compactions: &[CompactionRows]) -> Vec<Vec<String>> {
        let Some(lane) = self.main() else {
            return Vec::new();
        };
        lane.notices
            .iter()
            .rev()
            .take(NOTICES)
            .map(|id| {
                let mut rows = lane.rows(id);
                rows.extend(newest_update(compactions, id, MAIN_LANE));
                rows
            })
            .collect()
    }

    /// The messages and questions of the turn's `shown` in `lane`, newest
    /// first, with the rows that show each.
    fn shown(&self, lane: &str) -> Vec<Vec<String>> {
        let Some(index) = self.lanes.get(lane) else {
            return Vec::new();
        };
        index
            .shown_entries()
            .into_iter()
            .rev()
            .map(|step| index.rows(step))
            .collect()
    }

    /// Every row that shows the turn whole: the limits of `trajectory`,
    /// "Attention of a turn", and the `shown` of `trajectory`, "Shown steps of a
    /// turn".
    fn rows(&self, lane: &str, compactions: &[CompactionRows]) -> Vec<String> {
        self.mandatory()
            .into_iter()
            .chain(self.attention(false).into_iter().flatten())
            .chain(self.attention(true).into_iter().flatten())
            .chain(self.notices(compactions).into_iter().flatten())
            .chain(self.shown(lane).into_iter().flatten())
            .collect()
    }
}

/// Choose the turns a read shows, newest first, each whole, within
/// [`whole_budget`]. The first turn whose whole does not fit is not shown,
/// nor any older one, so each shown turn holds what a warm hub holds; the
/// newest shows its prompt and its answer whatever. Answers how many of
/// `turns` show, and the rows they take. A cold read and a warm snapshot
/// choose by this one rule.
pub(crate) fn choose(
    turns: &[Whole],
    lane: &str,
    compactions: &[CompactionRows],
    budget: usize,
) -> (usize, Picks) {
    let mut picks = Picks {
        ids: BTreeSet::new(),
        budget: whole_budget(budget),
    };
    let mut shown = 0;
    for (rank, turn) in turns.iter().enumerate() {
        if !picks.take(turn.rows(lane, compactions)) && !(rank == 0 && picks.take(turn.mandatory()))
        {
            break;
        }
        shown += 1;
    }
    picks.budget = budget;
    (shown.max(turns.len().min(1)), picks)
}

/// The newest update of the compaction whose first event is `step` in
/// `lane`, where it has one after that first event.
fn newest_update(compactions: &[CompactionRows], step: &str, lane: &str) -> Option<String> {
    compactions
        .iter()
        .find(|kept| kept.first == step && kept.lane.as_deref().unwrap_or(MAIN_LANE) == lane)
        .filter(|kept| kept.newest != kept.first)
        .map(|kept| kept.newest.clone())
}

/// The last `STEP_WINDOW` steps of a lane, newest first, each with the rows
/// that show it.
fn window(turn: &TurnIndex, lane: &str) -> Vec<Vec<String>> {
    let Some(index) = turn.lanes.get(lane) else {
        return Vec::new();
    };
    index
        .openers
        .iter()
        .rev()
        .take(STEP_WINDOW)
        .map(|opener| index.rows(&opener.step))
        .collect()
}

/// Take a window's steps newest first, as far as the budget goes.
fn take_window(picks: &mut Picks, steps: Vec<Vec<String>>) {
    for rows in steps {
        if !picks.take(rows) {
            return;
        }
    }
}

/// The newest `turns` turns of a session below `before`, or with `before`
/// unset its newest turns. With `lane`, the newest turns that hold steps of
/// that lane, each with its last steps of it.
pub(crate) async fn read_turns(
    store: &Store,
    session_id: &str,
    before: Option<&str>,
    turns: usize,
    lane: Option<&str>,
    budget: usize,
) -> Result<Read, StoreError> {
    let Some(newest) = store.newest_session_event_id(session_id, None).await? else {
        return Ok(Read::default());
    };
    let upper = match before {
        None => newest.clone(),
        Some(before) => match store
            .newest_session_event_id(session_id, Some(before))
            .await?
        {
            Some(upper) => upper,
            None => return Ok(Read::default()),
        },
    };
    read_turns_within(store, session_id, &upper, &newest, turns, lane, budget).await
}

/// [`read_turns`] at the bound `upper`: no event above it is in the read,
/// whatever the store holds by the time a query of it runs.
#[cfg(test)]
pub(crate) async fn read_turns_upto(
    store: &Store,
    session_id: &str,
    upper: &str,
    turns: usize,
    lane: Option<&str>,
    budget: usize,
) -> Result<Read, StoreError> {
    read_turns_within(store, session_id, upper, upper, turns, lane, budget).await
}

/// The turns up to `upper`. A compaction of those turns shows its newest
/// update up to `reach`, the bound the read began with: a page of older
/// turns ends at its cursor, and its compactions do not.
async fn read_turns_within(
    store: &Store,
    session_id: &str,
    upper: &str,
    reach: &str,
    turns: usize,
    lane: Option<&str>,
    budget: usize,
) -> Result<Read, StoreError> {
    let starts = turn_starts(store, session_id, upper).await?;
    if starts.is_empty() {
        // No turn yet: the lifecycle notes wait for the first prompt, and a
        // fold built now holds them for it.
        let (_, waiting) = queued_lifecycle(store, session_id, upper).await?;
        // A plan opens no turn: the snapshot carries it all the same.
        let plans = store
            .session_event_heads(
                session_id,
                None,
                Some(upper),
                &["plan", "plan_update", "plan_removed"],
            )
            .await?;
        let mut picks = Picks {
            ids: BTreeSet::new(),
            budget,
        };
        for rows in rows_per_plan(&plans) {
            picks.take(rows);
        }
        let loaded = store
            .events_by_ids(&picks.ids.into_iter().collect::<Vec<_>>())
            .await?;
        return Ok(Read {
            items: loaded
                .into_iter()
                .map(|event| Item::Full(Box::new(event)))
                .collect(),
            upper: Some(upper.to_string()),
            plan_firsts: first_per_plan(&plans),
            lifecycle: waiting,
            ..Read::default()
        });
    }
    let pairs = store
        .session_event_heads(session_id, None, Some(upper), PAIR_KINDS)
        .await?;
    let turn_of = |id: &str| starts.iter().rposition(|start| start.id.as_str() <= id);
    // The turns that may show: every turn, or the turns of the lane.
    let candidates: Vec<usize> = match lane {
        None => (0..starts.len()).collect(),
        Some(lane) => {
            let ids = store.session_lane_ids(session_id, lane, upper).await?;
            let found: BTreeSet<usize> = ids.iter().filter_map(|id| turn_of(id)).collect();
            found.into_iter().collect()
        }
    };
    // A lane no turn holds, such as a subagent the session never had, shows
    // nothing.
    if candidates.is_empty() {
        return Ok(Read {
            upper: Some(upper.to_string()),
            ..Read::default()
        });
    }
    let shown = &candidates[candidates.len() - candidates.len().min(turns.max(1))..];
    let mut held: BTreeSet<usize> = shown.iter().copied().collect();
    held.extend(attention_turns(&starts, &pairs, shown.first().copied()));
    let (queued, _) = queued_lifecycle(store, session_id, upper).await?;
    let mut heads = Vec::new();
    for (first, last) in runs(&held) {
        heads.extend(queued.get(&starts[first].id).cloned().unwrap_or_default());
        let upto = match starts.get(last + 1) {
            Some(next) => {
                store
                    .newest_session_event_id(session_id, Some(&next.id))
                    .await?
            }
            None => Some(upper.to_string()),
        };
        heads.extend(
            store
                .session_event_heads(session_id, Some(&starts[first].id), upto.as_deref(), &[])
                .await?,
        );
    }

    let compaction_firsts = compactions_of(store, session_id, reach).await?;
    let subagent_firsts = store.first_subagent_events(session_id, upper).await?;
    let mut fold = scratch(session_id);
    seed_compactions(&mut fold, &compaction_firsts);
    seed_subagents(&mut fold, &subagent_firsts);
    feed(&mut fold, &heads, &pairs);
    let index: BTreeMap<String, TurnIndex> = fold
        .index()
        .into_iter()
        .map(|turn| (turn.id.clone(), turn))
        .collect();
    let prompt = |at: usize| starts[at].kind == PROMPT;
    // Each shown turn whole, newest first: its prompt and answer, the
    // waiting steps and the errors its `attention` holds, the steps its
    // `notices` holds and the messages and questions of its `shown`, so a
    // cold read holds what a warm hub holds.
    let newest: Vec<(usize, &TurnIndex)> = shown
        .iter()
        .rev()
        .filter_map(|&at| index.get(&starts[at].id).map(|turn| (at, turn)))
        .collect();
    let wholes: Vec<Whole> = newest
        .iter()
        .map(|(at, turn)| turn.whole(prompt(*at)))
        .collect();
    let (count, mut picks) = choose(
        &wholes,
        lane.unwrap_or(MAIN_LANE),
        &compaction_firsts,
        budget,
    );
    let first_shown = newest
        .get(count.saturating_sub(1))
        .map_or(shown[shown.len() - 1], |(at, _)| *at);
    // The last steps of the newest turn if it runs, or with a lane the last
    // steps of that lane in each shown turn, newest first.
    for (rank, (_, turn)) in newest.iter().take(count).enumerate() {
        match lane {
            Some(lane) => take_window(&mut picks, window(turn, lane)),
            None if rank == 0 && turn.running => {
                take_window(&mut picks, window(turn, MAIN_LANE));
            }
            None => {}
        }
    }
    // The attention of the turns outside the shown ones, as far as the
    // budget goes, for the answers that may still come.
    for errors in [false, true] {
        for turn in index
            .values()
            .rev()
            .filter(|turn| turn.id < starts[first_shown].id)
        {
            for rows in turn.whole(false).attention(errors) {
                picks.take(rows);
            }
        }
    }
    let plans = store
        .session_event_heads(
            session_id,
            None,
            Some(upper),
            &["plan", "plan_update", "plan_removed"],
        )
        .await?;
    let plan_firsts = first_per_plan(&plans);
    for rows in rows_per_plan(&plans) {
        picks.take(rows);
    }
    // The commands the agent offers: its newest update of the session.
    let commands = store
        .session_event_heads(
            session_id,
            None,
            Some(upper),
            &["available_commands_update"],
        )
        .await?;
    if let Some(head) = commands.iter().rev().find(|head| head.lane.is_none()) {
        picks.take([head.id.clone()]);
    }
    // Each subagent's rows start with its first event: the read seeded it.
    for (_, rows) in fold.subagent_rows() {
        if picks.full() {
            break;
        }
        picks.take(rows);
    }

    let updates = updates_of(&compaction_firsts);
    let loaded = store
        .events_by_ids(&picks.ids.into_iter().collect::<Vec<_>>())
        .await?;
    // The read holds every candidate turn, the older ones by their heads
    // alone, so that a later event that makes a newer turn cheaper lets a
    // hub load the next older one (`reload`).
    Ok(Read {
        items: merge(heads, pairs, loaded, &starts, &updates),
        upper: Some(upper.to_string()),
        has_older: candidates.first().is_some_and(|&first| first < shown[0]),
        first_turn: Some(starts[shown[0]].id.clone()),
        chosen_from: Some(starts[first_shown].id.clone()),
        successor: None,
        plan_firsts,
        compaction_firsts,
        subagent_firsts,
        lifecycle: Vec::new(),
    })
}

/// Load whole the turns that `fold`, of the newest `turns` turns, holds by
/// their heads alone and now fits: a later event made a newer turn cheaper,
/// and a read of the store now chooses them (trajectory, "Order of the loaded
/// rows"). The read stops at `upto`, the last stored event the fold holds, so
/// it sees the events the fold has seen and no later one that waits to reach
/// it. The ops give the loaded turns to a subscriber.
pub(crate) async fn reload(
    store: &Store,
    fold: &mut Fold,
    turns: usize,
    upto: &str,
) -> Result<Vec<ariadne_api::trajectory::TrajectoryOpDto>, StoreError> {
    let Some(wanted) = fold.wants_reload(turns) else {
        return Ok(Vec::new());
    };
    let read = read_turns_within(
        store,
        fold.session_id(),
        upto,
        upto,
        turns,
        None,
        READ_EVENTS,
    )
    .await?;
    let mut fresh = fold.blank();
    read.fold_into(&mut fresh, Vec::new());
    Ok(fold.reload_from(fresh, &wanted, turns))
}

/// A page of the whole turns older than the turn `before`. The prompt of
/// `before` closes the last of them as it closed it in the session, and the
/// page drops the turn it opens.
pub(crate) async fn read_page(
    store: &Store,
    session_id: &str,
    before: &str,
    turns: usize,
    lane: Option<&str>,
    budget: usize,
) -> Result<Read, StoreError> {
    let mut read = read_turns(store, session_id, Some(before), turns, lane, budget).await?;
    let successor = store
        .session_event_heads(session_id, Some(before), Some(before), &[])
        .await?;
    if let Some(head) = successor.into_iter().next() {
        read.successor = Some(head.id.clone());
        read.items.push(Item::Head(head));
    }
    Ok(read)
}

/// One page of the steps of a lane of the turn `turn_id`.
pub(crate) struct StepsRead {
    pub(crate) read: Read,
    /// The steps of the page, by id, oldest first.
    pub(crate) page: Vec<String>,
    /// How many steps of the lane come before the page.
    pub(crate) earlier: u64,
}

/// One page of the steps of the turn `turn_id` in a lane: the `limit` steps
/// before the step `before` in the order the lane opened them, or its last
/// ones, as many as the budget loads. None where no turn opens on
/// `turn_id`; an empty page where `before` names no step of the lane.
pub(crate) async fn read_steps(
    store: &Store,
    session_id: &str,
    turn_id: &str,
    lane: &str,
    before: Option<&str>,
    limit: usize,
    budget: usize,
) -> Result<Option<StepsRead>, StoreError> {
    let Some(newest) = store.newest_session_event_id(session_id, None).await? else {
        return Ok(None);
    };
    let starts = turn_starts(store, session_id, &newest).await?;
    let Some(at) = starts.iter().position(|start| start.id == turn_id) else {
        return Ok(None);
    };
    let upper = match starts.get(at + 1) {
        Some(next) => {
            store
                .newest_session_event_id(session_id, Some(&next.id))
                .await?
        }
        None => Some(newest.clone()),
    };
    let Some(upper) = upper else {
        return Ok(None);
    };
    let mut heads = queued_lifecycle(store, session_id, &newest)
        .await?
        .0
        .remove(turn_id)
        .unwrap_or_default();
    heads.extend(
        store
            .session_event_heads(session_id, Some(turn_id), Some(&upper), &[])
            .await?,
    );
    let pairs = store
        .session_event_heads(session_id, None, Some(&upper), PAIR_KINDS)
        .await?;
    // Up to the read's own bound, past the turn: an update after a later
    // prompt is the newest change of a compaction this turn began.
    let compaction_firsts = compactions_of(store, session_id, &newest).await?;
    let subagent_firsts = store.first_subagent_events(session_id, &upper).await?;
    let mut fold = scratch(session_id);
    seed_compactions(&mut fold, &compaction_firsts);
    seed_subagents(&mut fold, &subagent_firsts);
    feed(&mut fold, &heads, &pairs);
    let Some(turn) = fold.index().into_iter().find(|turn| turn.id == turn_id) else {
        return Ok(None);
    };
    let index = turn.lanes.get(lane).cloned().unwrap_or_default();
    let end = match before {
        None => index.openers.len(),
        // A cursor that names no step of the lane is an empty page.
        Some(before) => index
            .openers
            .iter()
            .position(|opener| opener.step == before)
            .unwrap_or_default(),
    };
    let start = end.saturating_sub(limit);
    let mut picks = Picks {
        ids: BTreeSet::new(),
        budget,
    };
    if starts[at].kind == PROMPT {
        picks.take([turn_id.to_string()]);
    }
    let subagents: BTreeMap<String, Vec<String>> = fold.subagent_rows().into_iter().collect();
    // The page's steps newest first, as many as the budget loads: a page cut
    // short keeps its newest steps and counts the rest as earlier.
    let mut kept = 0;
    for opener in index.openers[start..end].iter().rev() {
        let mut rows = index.rows(&opener.step);
        rows.extend(newest_update(&compaction_firsts, &opener.step, lane));
        if let Some(child) = turn
            .lanes
            .get(lane)
            .and_then(|_| subagent_of(&subagents, &opener.step))
        {
            rows.extend(subagents[child].iter().cloned());
        }
        if !picks.take(rows) {
            break;
        }
        kept += 1;
    }
    let page: Vec<String> = index.openers[end - kept..end]
        .iter()
        .map(|opener| opener.step.clone())
        .collect();
    let loaded = store
        .events_by_ids(&picks.ids.into_iter().collect::<Vec<_>>())
        .await?;
    // The prompt after the turn closes it as it closed it in the session: a
    // call it cut short reads as interrupted, not pending.
    let updates = updates_of(&compaction_firsts);
    let mut items = merge(heads, pairs, loaded, &starts, &updates);
    let successor = starts.get(at + 1).cloned();
    let successor_id = successor.as_ref().map(|head| head.id.clone());
    items.extend(successor.map(Item::Head));
    Ok(Some(StepsRead {
        read: Read {
            items,
            upper: Some(upper),
            first_turn: Some(turn_id.to_string()),
            chosen_from: None,
            has_older: at > 0,
            successor: successor_id,
            plan_firsts: Vec::new(),
            compaction_firsts,
            subagent_firsts,
            lifecycle: Vec::new(),
        },
        page,
        earlier: (end - kept) as u64,
    }))
}

/// The subagent whose step `step` is, by the rows the fold keeps of it.
fn subagent_of<'a>(subagents: &'a BTreeMap<String, Vec<String>>, step: &str) -> Option<&'a str> {
    subagents
        .iter()
        .find(|(_, rows)| rows.first().is_some_and(|row| row == step))
        .map(|(id, _)| id.as_str())
}

/// Fold heads in id order, with the pairing heads outside them.
fn feed(fold: &mut Fold, heads: &[EventHead], pairs: &[EventHead]) {
    let held: BTreeSet<&str> = heads.iter().map(|head| head.id.as_str()).collect();
    let mut pairs = pairs
        .iter()
        .filter(|pair| !held.contains(pair.id.as_str()))
        .peekable();
    for head in heads {
        while let Some(pair) = pairs.next_if(|pair| pair.id < head.id) {
            fold.pair_head(pair);
        }
        fold.apply_head(head);
    }
    for pair in pairs {
        fold.pair_head(pair);
    }
}

/// The heads, the pairing heads outside them, and the loaded events in
/// their places, in id order.
fn merge(
    heads: Vec<EventHead>,
    pairs: Vec<EventHead>,
    loaded: Vec<AgentEvent>,
    starts: &[EventHead],
    updates: &BTreeSet<String>,
) -> Vec<Item> {
    let held: BTreeSet<String> = heads.iter().map(|head| head.id.clone()).collect();
    let mut loaded: BTreeMap<String, AgentEvent> = loaded
        .into_iter()
        .map(|event| (event.id.clone(), event))
        .collect();
    let mut items: Vec<Item> = heads
        .into_iter()
        .map(|head| match loaded.remove(&head.id) {
            Some(event) => Item::Full(Box::new(event)),
            None => Item::Head(head),
        })
        .collect();
    items.extend(
        pairs
            .into_iter()
            .filter(|pair| !held.contains(&pair.id))
            .map(|pair| match loaded.remove(&pair.id) {
                Some(event) => Item::Full(Box::new(event)),
                None => Item::Pair(pair),
            }),
    );
    // A plan or a subagent's first event outside the turns a read holds is
    // a plan or a subagent the snapshot shows all the same, in the turn it
    // came in.
    // A compaction's newest update outside the held turns changes its step
    // and opens no turn.
    items.extend(loaded.into_values().map(|event| {
        if updates.contains(&event.id) {
            return Item::Update(Box::new(event));
        }
        let turn = starts
            .iter()
            .rfind(|start| start.id <= event.id)
            .map_or_else(|| event.id.clone(), |start| start.id.clone());
        Item::Seed(Box::new(event), turn)
    }));
    items.sort_by(|a, b| a.id().cmp(b.id()));
    items
}

/// One compaction of a session: its lane and its compaction id, its first
/// stored event and its newest.
#[derive(Debug, Clone)]
pub(crate) struct CompactionRows {
    lane: Option<String>,
    compaction: String,
    first: String,
    newest: String,
}

/// Each compaction of a session up to `upper`, by its lane and its
/// compaction id.
async fn compactions_of(
    store: &Store,
    session_id: &str,
    upper: &str,
) -> Result<Vec<CompactionRows>, StoreError> {
    let heads = store
        .session_event_heads(session_id, None, Some(upper), &["compaction_update"])
        .await?;
    let mut keyed: BTreeMap<(Option<String>, String), (String, String)> = BTreeMap::new();
    for head in heads {
        let facts: EventFacts = serde_json::from_str(&head.facts).unwrap_or_default();
        if let Some(compaction) = facts.compaction {
            keyed
                .entry((head.lane, compaction))
                .and_modify(|(_, newest)| *newest = head.id.clone())
                .or_insert_with(|| (head.id.clone(), head.id));
        }
    }
    Ok(keyed
        .into_iter()
        .map(|((lane, compaction), (first, newest))| CompactionRows {
            lane,
            compaction,
            first,
            newest,
        })
        .collect())
}

/// The later updates of the compactions: a loaded one outside the held
/// turns is an [`Item::Update`].
fn updates_of(compactions: &[CompactionRows]) -> BTreeSet<String> {
    compactions
        .iter()
        .filter(|kept| kept.newest != kept.first)
        .map(|kept| kept.newest.clone())
        .collect()
}

fn seed_subagents(fold: &mut Fold, firsts: &[(String, String)]) {
    for (subagent, first) in firsts {
        fold.seed_subagent(subagent, first);
    }
}

fn seed_compactions(fold: &mut Fold, compactions: &[CompactionRows]) {
    for kept in compactions {
        fold.seed_compaction(
            kept.lane.as_deref().unwrap_or(MAIN_LANE),
            &kept.compaction,
            &kept.first,
        );
    }
}

/// The first event of each plan, by its lane and its ACP `plan_id`.
fn first_per_plan(plans: &[EventHead]) -> Vec<(Option<String>, Option<String>, String)> {
    let mut firsts: BTreeMap<(Option<String>, Option<String>), String> = BTreeMap::new();
    for plan in plans {
        let facts: EventFacts = serde_json::from_str(&plan.facts).unwrap_or_default();
        firsts
            .entry((plan.lane.clone(), facts.plan))
            .or_insert_with(|| plan.id.clone());
    }
    firsts
        .into_iter()
        .map(|((lane, plan), first)| (lane, plan, first))
        .collect()
}

/// The events that show each plan, by its lane and its ACP `plan_id`: the
/// first names the plan, the newest update says what it holds, and the
/// newest event says whether it is removed. A `plan` of the old kind has no
/// `plan_id`, so a lane has one such plan.
fn rows_per_plan(plans: &[EventHead]) -> Vec<Vec<String>> {
    let mut keyed: BTreeMap<(Option<&str>, Option<String>), Vec<String>> = BTreeMap::new();
    for plan in plans {
        let facts: EventFacts = serde_json::from_str(&plan.facts).unwrap_or_default();
        let rows = keyed.entry((plan.lane.as_deref(), facts.plan)).or_default();
        let update = plan.kind != "plan_removed";
        match rows.len() {
            0 => rows.extend([plan.id.clone(), plan.id.clone(), plan.id.clone()]),
            _ => {
                if update {
                    rows[1] = plan.id.clone();
                }
                rows[2] = plan.id.clone();
            }
        }
    }
    keyed
        .into_values()
        .map(|mut rows| {
            rows.dedup();
            rows
        })
        .collect()
}

/// Contiguous runs of turn indices, as first and last.
fn runs(turns: &BTreeSet<usize>) -> Vec<(usize, usize)> {
    let mut runs: Vec<(usize, usize)> = Vec::new();
    for &at in turns {
        match runs.last_mut() {
            Some((_, last)) if *last + 1 == at => *last = at,
            _ => runs.push((at, at)),
        }
    }
    runs
}

/// The turns before `first_shown` that hold attention: every turn with a
/// permission or a question that waits, and the newest [`ERROR_TURNS`]
/// turns with an error.
fn attention_turns(
    starts: &[EventHead],
    pairs: &[EventHead],
    first_shown: Option<usize>,
) -> BTreeSet<usize> {
    // A request the daemon answers itself is here for its reply alone.
    let mut pending: Vec<Option<&str>> = Vec::new();
    let mut open: BTreeMap<String, &str> = BTreeMap::new();
    let mut errors: Vec<&str> = Vec::new();
    for pair in pairs {
        let facts: EventFacts = serde_json::from_str(&pair.facts).unwrap_or_default();
        match pair.kind.as_str() {
            "permission_request" => pending.push((!facts.automatic).then_some(pair.id.as_str())),
            "permission.replied" => {
                pending.pop();
            }
            "question" | "agent_request" => {
                if (pair.kind == "question" || facts.asks)
                    && let Some(key) = facts.question.or(facts.request)
                {
                    open.insert(key, &pair.id);
                }
            }
            "question.resolved" | "agent_request.resolved" => {
                if let Some(key) = facts.question.or(facts.request) {
                    open.remove(&key);
                }
            }
            "session.error" => errors.push(&pair.id),
            _ => {}
        }
    }
    let first_shown = first_shown.unwrap_or(starts.len());
    let turn_of = |id: &str| {
        starts
            .iter()
            .rposition(|start| start.id.as_str() <= id)
            .filter(|&at| at < first_shown)
    };
    let mut turns: BTreeSet<usize> = pending
        .into_iter()
        .flatten()
        .chain(open.into_values())
        .filter_map(turn_of)
        .collect();
    let failed: BTreeSet<usize> = errors.into_iter().filter_map(turn_of).collect();
    turns.extend(failed.into_iter().rev().take(ERROR_TURNS));
    turns
}

#[cfg(test)]
mod tests {
    use ariadne_api::trajectory::{
        MAIN_LANE, QuestionState, RunSegmentDto, StepDto, TrajectoryOpDto, TurnSegmentDto,
        TurnState,
    };
    use ariadne_store::{NewAgentEvent, Store};
    use serde_json::{Value, json};

    use super::{Read, read_page, read_steps, read_turns, scratch};
    use crate::trajectory::{Fold, step_id};

    /// A session of its own in a store of its own.
    async fn session() -> (Store, String, tempfile::TempDir) {
        let (store, dir) = crate::test_store::open().await;
        let repository = store
            .create_repository(ariadne_store::NewRepository {
                auto_merge: None,
                landing: None,
                specification: None,
                // A goal runs no subflow, so it cannot run on `specification`.
                default_workflow: Some("develop-review-land".into()),
                path: "/tmp/probe".into(),
                base_branch: "main".into(),
                description: None,
                permission_mode: None,
            })
            .await
            .unwrap();
        let goal = store
            .create_goal(ariadne_store::NewGoal {
                base_branch: None,
                workflow: None,
                issue_url: None,
                title: "probe".into(),
                description: String::new(),
                repository_id: repository.id.clone(),
                pin: ariadne_store::AgentPin {
                    model: "stub:test-model".into(),
                    effort: None,
                },
            })
            .await
            .unwrap();
        let session = store
            .create_session(ariadne_store::NewSession {
                goal_id: Some(goal.id.clone()),
                task_id: None,
                seat: Some(ariadne_core::Seat::Orchestrator),
                task_agent_id: None,
                model: "stub:test-model".into(),
                effort: None,
                worktree_path: None,
                pull_request_id: None,
            })
            .await
            .unwrap()
            .id;
        (store, session, dir)
    }

    async fn commit(store: &Store, session: &str, kind: &str, payload: Value) -> String {
        store
            .create_event(NewAgentEvent {
                session_id: Some(session.into()),
                task_id: None,
                kind: kind.into(),
                payload,
            })
            .await
            .unwrap()
            .id
    }

    async fn prompt(store: &Store, session: &str) -> String {
        commit(store, session, "user_prompt_submit", json!({"text": "Go"})).await
    }

    async fn call(store: &Store, session: &str, id: &str, kind: &str, status: &str) -> String {
        let opened = commit(
            store,
            session,
            "pre_tool_use",
            json!({"tool_name": "Edit", "acp": {"toolCallId": id, "kind": kind, "status": "pending"}}),
        )
        .await;
        commit(
            store,
            session,
            "post_tool_use",
            json!({"tool_name": "Edit", "acp": {"toolCallId": id, "kind": kind, "status": status,
                                                "locations": [{"path": format!("{id}.rs")}],
                                                "content": [{"type": "content",
                                                             "content": {"type": "text",
                                                                         "text": "x".repeat(2000)}}]}}),
        )
        .await;
        opened
    }

    async fn stop(store: &Store, session: &str) {
        commit(store, session, "stop", json!({"stop_reason": "end_turn"})).await;
    }

    fn folded(session: &str, read: Read) -> Fold {
        let mut fold = scratch(session);
        read.fold_into(&mut fold, Vec::new());
        fold
    }

    /// An open of many turns loads at most the budget, and starts on a
    /// prompt; the turns it leaves out are older.
    #[tokio::test]
    async fn the_open_of_a_long_session_reads_a_bounded_count_of_payloads() {
        let (store, session, _dir) = session().await;
        let mut prompts = Vec::new();
        for turn in 0..12 {
            prompts.push(prompt(&store, &session).await);
            for n in 0..4 {
                call(
                    &store,
                    &session,
                    &format!("c-{turn}-{n}"),
                    "read",
                    "completed",
                )
                .await;
            }
            commit(
                &store,
                &session,
                "agent_message",
                json!({"text": format!("answer {turn}")}),
            )
            .await;
            stop(&store, &session).await;
        }

        let read = read_turns(&store, &session, None, 50, None, 12)
            .await
            .unwrap();
        assert!(
            read.loaded() <= 12,
            "the budget, and no more: {}",
            read.loaded()
        );
        let fold = folded(&session, read);
        let snapshot = fold.snapshot(0, 50, None);

        assert_eq!(
            snapshot.turns.len(),
            5,
            "five prompts and five answers fit in ten, four fifths of twelve"
        );
        assert_eq!(snapshot.turns[0].id, prompts[7]);
        assert!(snapshot.has_older);
        let last = snapshot.turns.last().unwrap();
        assert_eq!(last.activity.tool_calls, 4);
        assert_eq!(
            last.answer,
            vec![ariadne_api::trajectory::ContentBlockDto::Text {
                text: "answer 11".into()
            }]
        );
    }

    /// A closed turn far larger than the budget keeps its exact counts and
    /// its answer, though both come long before its newest events.
    #[tokio::test]
    async fn an_oversized_closed_turn_keeps_its_answer_and_exact_activity() {
        let (store, session, _dir) = session().await;
        let turn = prompt(&store, &session).await;
        call(&store, &session, "edit-1", "edit", "completed").await;
        call(&store, &session, "edit-2", "edit", "failed").await;
        commit(&store, &session, "agent_message", json!({"text": "Done."})).await;
        for _ in 0..300 {
            commit(&store, &session, "agent_thought", json!({"text": "think"})).await;
        }
        stop(&store, &session).await;

        let read = read_turns(&store, &session, None, 20, None, 20)
            .await
            .unwrap();
        assert!(read.loaded() <= 20, "{}", read.loaded());
        let fold = folded(&session, read);
        let shown = &fold.snapshot(0, 20, None).turns[0];

        assert_eq!(shown.id, turn);
        assert_eq!(shown.state, TurnState::Completed);
        assert_eq!(shown.activity.tool_calls, 2);
        assert_eq!(shown.activity.files_changed, 1);
        assert_eq!(shown.activity.failed, 1);
        assert_eq!(shown.activity.thoughts, 300);
        assert_eq!(shown.earlier_steps, 303);
        assert_eq!(
            shown.answer,
            vec![ariadne_api::trajectory::ContentBlockDto::Text {
                text: "Done.".into()
            }]
        );
    }

    /// A running turn whose newest events are plan updates still carries
    /// its last steps: the window is picked by steps, not by events.
    #[tokio::test]
    async fn a_running_turns_window_is_its_last_steps_whatever_follows_them() {
        let (store, session, _dir) = session().await;
        prompt(&store, &session).await;
        let mut calls = Vec::new();
        for n in 0..60 {
            calls.push(call(&store, &session, &format!("c-{n}"), "read", "completed").await);
        }
        for _ in 0..600 {
            commit(
                &store,
                &session,
                "plan",
                json!({"entries": [{"content": "a", "status": "pending"}]}),
            )
            .await;
        }

        let read = read_turns(&store, &session, None, 20, None, 500)
            .await
            .unwrap();
        assert!(read.loaded() <= 500);
        let fold = folded(&session, read);
        let snapshot = fold.snapshot(0, 20, None);
        let turn = &snapshot.turns[0];

        assert_eq!(turn.state, TurnState::Running);
        let ids: Vec<&str> = turn.steps.iter().map(crate::trajectory::step_id).collect();
        let expected: Vec<&str> = calls[10..].iter().map(String::as_str).collect();
        assert_eq!(ids, expected, "the last fifty calls");
        assert_eq!(turn.earlier_steps, 10);
        assert_eq!(snapshot.plans.len(), 1, "the newest plan");
    }

    /// A page of a turn's steps comes from its cursor, past what an open
    /// holds, and a page asks for a turn that exists.
    #[tokio::test]
    async fn the_steps_route_pages_by_its_cursor_and_names_a_turn() {
        let (store, session, _dir) = session().await;
        let turn = prompt(&store, &session).await;
        let mut calls = Vec::new();
        for n in 0..120 {
            calls.push(call(&store, &session, &format!("c-{n}"), "read", "completed").await);
        }
        stop(&store, &session).await;

        let page = read_steps(
            &store,
            &session,
            &turn,
            MAIN_LANE,
            Some(&calls[20]),
            10,
            500,
        )
        .await
        .unwrap()
        .expect("the turn exists");
        assert_eq!(page.page, calls[10..20]);
        assert_eq!(page.earlier, 10);
        assert!(
            page.read.loaded() <= 21,
            "the page, its updates and its prompt"
        );
        let fold = folded(&session, page.read);
        let held: Vec<String> = fold
            .held_steps(&turn, MAIN_LANE)
            .iter()
            .map(|step| crate::trajectory::step_id(step).to_string())
            .collect();
        assert_eq!(held, calls[10..20]);

        assert!(
            read_steps(&store, &session, &calls[3], MAIN_LANE, None, 10, 500)
                .await
                .unwrap()
                .is_none(),
            "a call opens no turn"
        );
    }

    /// A cold read between a request the daemon answers itself and its reply
    /// holds no waiting permission, in the turn it shows or outside it, and a
    /// person's request beside it still waits (trajectory, "Attention of a
    /// turn", "No attention for an answered request", "Older turns with
    /// attention in a read").
    #[tokio::test]
    async fn a_cold_read_holds_no_permission_the_daemon_answers_as_waiting() {
        let (store, session, _dir) = session().await;
        for (waiting, held) in [(false, 0), (true, 1)] {
            prompt(&store, &session).await;
            commit(
                &store,
                &session,
                "permission_request",
                json!({"tool_name": "Bash", "acp": {"toolCallId": "c"}, "waiting": waiting,
                       "options": [{"optionId": "yes", "name": "Allow", "kind": "allow_once"}]}),
            )
            .await;
            let read = read_turns(&store, &session, None, 1, None, 500)
                .await
                .unwrap();
            let snapshot = folded(&session, read).snapshot(0, 1, None);
            assert_eq!(
                snapshot.turns[0].attention.len(),
                held,
                "waiting: {waiting}"
            );
            assert_eq!(snapshot.turns[0].attention_more, 0, "waiting: {waiting}");
        }

        let heads = async |kinds: &[&str]| {
            store
                .session_event_heads(&session, None, None, kinds)
                .await
                .unwrap()
        };
        let starts = heads(&["user_prompt_submit"]).await;
        let pairs = heads(super::PAIR_KINDS).await;
        assert_eq!(
            super::attention_turns(&starts, &pairs, None),
            std::collections::BTreeSet::from([1]),
            "only the turn that waits on a person is held"
        );
    }

    /// An open question in a turn older than the window, and an error early
    /// in a large turn, stay attention in their own turns; a later answer
    /// changes the question in its turn.
    #[tokio::test]
    async fn attention_outside_the_window_keeps_its_turn() {
        let (store, session, _dir) = session().await;
        let old = prompt(&store, &session).await;
        let question = commit(
            &store,
            &session,
            "question",
            json!({"question": {"id": "q-1", "message": "Which?", "schema": {}}}),
        )
        .await;
        stop(&store, &session).await;
        for _ in 0..5 {
            prompt(&store, &session).await;
            stop(&store, &session).await;
        }
        let big = prompt(&store, &session).await;
        let error = commit(
            &store,
            &session,
            "session.error",
            json!({"message": "boom"}),
        )
        .await;
        prompt(&store, &session).await;
        for n in 0..80 {
            call(&store, &session, &format!("c-{n}"), "read", "completed").await;
        }

        let read = read_turns(&store, &session, None, 3, None, 500)
            .await
            .unwrap();
        let mut fold = folded(&session, read);
        let snapshot = fold.snapshot(0, 3, None);
        assert!(
            snapshot.turns.iter().all(|turn| turn.id != old),
            "the old turn is not shown"
        );
        let failed = snapshot.turns.iter().find(|turn| turn.id == big).unwrap();
        assert_eq!(failed.state, TurnState::Failed);
        assert!(
            matches!(failed.attention.as_slice(), [StepDto::Error(e)] if e.id == error),
            "{:?}",
            failed.attention
        );

        let ops = fold.apply(
            &ariadne_api::events::AgentEventDto {
                id: "zzzz".into(),
                session_id: Some(session.clone()),
                task_id: None,
                kind: "question.resolved".into(),
                payload: json!({"question_id": "q-1", "action": "accept", "content": {"a": "b"}}),
                summary: String::new(),
                created_at: "2026-11-27T00:00:00Z".into(),
            },
            true,
        );
        assert!(
            ops.iter().any(|op| matches!(op,
                TrajectoryOpDto::ItemUpsert { step: StepDto::Question(q) }
                    if q.id == question && q.turn_id == old && q.state == QuestionState::Answered)),
            "{ops:?}"
        );
    }

    /// A page before a prompt that cut its predecessor short shows that turn
    /// interrupted, as the session ran it, and not running.
    #[tokio::test]
    async fn a_page_before_an_interrupting_prompt_keeps_the_interruption() {
        let (store, session, _dir) = session().await;
        let first = prompt(&store, &session).await;
        commit(&store, &session, "agent_message", json!({"text": "half"})).await;
        let second = prompt(&store, &session).await;
        stop(&store, &session).await;

        let read = read_page(&store, &session, &second, 5, None, 500)
            .await
            .unwrap();
        let fold = folded(&session, read);
        let snapshot = fold.snapshot(0, 5, None);

        let [turn] = snapshot.turns.as_slice() else {
            panic!("the one older turn: {:?}", snapshot.turns);
        };
        assert_eq!(turn.id, first);
        assert_eq!(turn.state, TurnState::Interrupted);
        assert_eq!(snapshot.session.running_turn_id, None);
    }

    /// A subagent opened before the window and reported done inside it
    /// keeps the id of its first event and the turn of its parent.
    #[tokio::test]
    async fn a_subagent_opened_before_the_window_keeps_its_step_and_parent() {
        let (store, session, _dir) = session().await;
        let parent = prompt(&store, &session).await;
        let child = json!({"id": "child-1", "title": "explorer", "description": "Look"});
        let opened = commit(
            &store,
            &session,
            "subagent_update",
            json!({"subagent": child, "state": "running"}),
        )
        .await;
        stop(&store, &session).await;
        for _ in 0..3 {
            prompt(&store, &session).await;
            stop(&store, &session).await;
        }
        prompt(&store, &session).await;
        commit(
            &store,
            &session,
            "subagent_update",
            json!({"subagent": child, "state": "completed"}),
        )
        .await;

        let read = read_turns(&store, &session, None, 1, None, 500)
            .await
            .unwrap();
        let fold = folded(&session, read);
        let snapshot = fold.snapshot(0, 1, None);

        let [subagent] = snapshot.subagents.as_slice() else {
            panic!("one subagent: {:?}", snapshot.subagents);
        };
        assert_eq!(
            subagent.id, opened,
            "the step is the first event that named it"
        );
        assert_eq!(subagent.turn_id, parent, "in the turn of its parent");
        assert_eq!(subagent.state.as_deref(), Some("completed"));
        assert_eq!(subagent.title, "explorer");
        assert_eq!(
            snapshot.turns[0].activity.subagents, 0,
            "the newest turn started none"
        );
    }

    /// One turn of many more events than the budget loads no more than the
    /// budget, and counts every call. The budget is the read's parameter, so
    /// a budget of 120 proves what one of 500 does at a fifth of the events.
    #[tokio::test]
    async fn a_turn_of_many_more_events_than_the_budget_loads_the_budget_at_most() {
        let (store, session, _dir) = session().await;
        prompt(&store, &session).await;
        for n in 0..300 {
            call(&store, &session, &format!("c-{n}"), "read", "completed").await;
        }

        let read = read_turns(&store, &session, None, 20, None, 120)
            .await
            .unwrap();
        assert!(read.loaded() <= 120, "{}", read.loaded());
        let fold = folded(&session, read);
        let turn = &fold.snapshot(0, 20, None).turns[0];
        assert_eq!(turn.activity.tool_calls, 300);
        assert_eq!(turn.steps.len(), 50);
        assert_eq!(turn.earlier_steps, 250);
    }

    /// A session stored before the facts existed reads as exactly as a new
    /// one: the store fills its facts once, when it opens.
    #[tokio::test]
    async fn an_old_session_reads_exactly_once_its_facts_are_filled() {
        let (store, session, dir) = session().await;
        let turn = prompt(&store, &session).await;
        call(&store, &session, "edit-1", "edit", "completed").await;
        call(&store, &session, "edit-2", "edit", "failed").await;
        let question = commit(
            &store,
            &session,
            "question",
            json!({"question": {"id": "q-1", "message": "Which?", "schema": {}}}),
        )
        .await;
        commit(&store, &session, "agent_message", json!({"text": "Done."})).await;
        stop(&store, &session).await;
        let fresh = folded(
            &session,
            read_turns(&store, &session, None, 20, None, 500)
                .await
                .unwrap(),
        )
        .snapshot(0, 20, None);
        store.close().await;

        // As a release before migration 0031 left it: no facts, no fill.
        let path = dir.path().join("test.db");
        let pool = sqlx::SqlitePool::connect(&format!("sqlite://{}", path.display()))
            .await
            .unwrap();
        sqlx::query("UPDATE agent_events SET lane = NULL, facts = NULL")
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("DELETE FROM store_fills")
            .execute(&pool)
            .await
            .unwrap();
        pool.close().await;

        let store = Store::open(&path).await.unwrap();
        let old = folded(
            &session,
            read_turns(&store, &session, None, 20, None, 500)
                .await
                .unwrap(),
        )
        .snapshot(0, 20, None);

        assert_eq!(old, fresh, "the old session reads as it did when new");
        let shown = &old.turns[0];
        assert_eq!(shown.id, turn);
        assert_eq!(
            (
                shown.activity.tool_calls,
                shown.activity.failed,
                shown.activity.files_changed
            ),
            (2, 1, 1)
        );
        assert!(
            matches!(shown.attention.as_slice(), [StepDto::Question(q)] if q.id == question),
            "{:?}",
            shown.attention
        );
    }

    /// A read pinned at a bound holds nothing above it, whatever the store
    /// holds by the time its queries run (trajectory, "Newest event of a
    /// read").
    #[tokio::test]
    async fn a_read_holds_nothing_above_its_bound() {
        let (store, session, _dir) = session().await;
        let turn = prompt(&store, &session).await;
        commit(&store, &session, "agent_message", json!({"text": "Done."})).await;
        let upper = store
            .newest_session_event_id(&session, None)
            .await
            .unwrap()
            .unwrap();
        let newer = prompt(&store, &session).await;
        commit(&store, &session, "agent_message", json!({"text": "Later."})).await;

        let read = super::read_turns_upto(&store, &session, &upper, 20, None, 500)
            .await
            .unwrap();

        assert_eq!(read.upper.as_deref(), Some(upper.as_str()));
        let fold = folded(&session, read);
        let snapshot = fold.snapshot(0, 20, None);
        let ids: Vec<&str> = snapshot.turns.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(
            ids,
            [turn.as_str()],
            "the newer turn {newer} is above the bound"
        );
        assert_eq!(
            snapshot.turns[0].answer,
            vec![ariadne_api::trajectory::ContentBlockDto::Text {
                text: "Done.".into()
            }]
        );
    }

    /// A message whose `item_id` is not its event's id keeps its answer in
    /// a read, and pages by its wire id (trajectory, "Item id of a message or a
    /// thought", "Cursor of a run").
    #[tokio::test]
    async fn a_message_with_its_own_item_id_reads_and_pages_by_it() {
        let (store, session, _dir) = session().await;
        let turn = prompt(&store, &session).await;
        let first = call(&store, &session, "c-1", "read", "completed").await;
        commit(
            &store,
            &session,
            "agent_message",
            json!({"item_id": "item-a", "text": "Looking."}),
        )
        .await;
        call(&store, &session, "c-2", "read", "completed").await;
        commit(
            &store,
            &session,
            "agent_message",
            json!({"item_id": "item-b", "text": "Done."}),
        )
        .await;
        stop(&store, &session).await;

        let fold = folded(
            &session,
            read_turns(&store, &session, None, 20, None, 500)
                .await
                .unwrap(),
        );
        assert_eq!(
            fold.snapshot(0, 20, None).turns[0].answer,
            vec![ariadne_api::trajectory::ContentBlockDto::Text {
                text: "Done.".into()
            }]
        );

        let page = read_steps(&store, &session, &turn, MAIN_LANE, Some("item-b"), 2, 500)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(
            page.page[0], "item-a",
            "the cursor is the step's place, not its id's order"
        );
        assert_eq!(page.earlier, 1);
        let fold = folded(&session, page.read);
        let held: Vec<String> = fold
            .held_steps(&turn, MAIN_LANE)
            .iter()
            .map(|step| crate::trajectory::step_id(step).to_string())
            .collect();
        assert!(held.contains(&"item-a".to_string()), "{held:?}");
        assert!(
            !held.contains(&first),
            "the page starts after the first call"
        );
    }

    /// A cold read gives a call of any count of updates the step a warm
    /// fold gives it: the fields an intermediate update named and a later
    /// one omitted, and every update counted in `detail_rev`, from the
    /// facts; the preview from the newest payload that gives one, past an
    /// empty output (trajectory, "Preview of a call").
    #[tokio::test]
    async fn a_cold_read_keeps_the_fields_of_an_intermediate_update() {
        let (store, session, _dir) = session().await;
        prompt(&store, &session).await;
        commit(
            &store,
            &session,
            "pre_tool_use",
            json!({"tool_name": "Read", "acp": {"toolCallId": "c1", "status": "pending"}}),
        )
        .await;
        for n in 0..80 {
            let acp = match n {
                8 => json!({"toolCallId": "c1", "title": "Read config", "kind": "read",
                            "status": "in_progress",
                            "locations": [{"path": "config.json", "line": 3}],
                            "rawInput": {"path": "config.json", "content": "x".repeat(4000)}}),
                20 => json!({"toolCallId": "c1", "content": [{"type": "content",
                             "content": {"type": "text", "text": "first lines"}}]}),
                30 => {
                    json!({"toolCallId": "c1", "content": [{"type": "diff", "path": "config.json",
                             "oldText": "a\nb", "newText": "a\nc"}]})
                }
                40 => json!({"toolCallId": "c1", "rawOutput": ""}),
                50 => json!({"toolCallId": "c1", "rawOutput": {"stdout": "", "stderr": ""}}),
                _ => json!({"toolCallId": "c1", "status": "in_progress"}),
            };
            commit(&store, &session, "tool_call_update", json!({ "acp": acp })).await;
        }
        commit(
            &store,
            &session,
            "tool_call_update",
            json!({"acp": {"toolCallId": "c1", "status": "completed"}}),
        )
        .await;

        let mut warm = scratch(&session);
        for event in store.list_session_events(&session).await.unwrap() {
            warm.apply(&crate::http::convert::event_dto(event), true);
        }
        let read = read_turns(&store, &session, None, 20, None, 500)
            .await
            .unwrap();
        assert!(
            read.loaded() <= 5,
            "the opener, the prompt and three updates"
        );
        let cold = folded(&session, read);
        let step = |fold: &Fold| {
            let snapshot = fold.snapshot(0, 20, None);
            match snapshot.turns[0].steps.first() {
                Some(ariadne_api::trajectory::StepDto::ToolCall(call)) => call.clone(),
                other => panic!("a call step, not {other:?}"),
            }
        };
        let (warm, cold) = (step(&warm), step(&cold));
        assert_eq!(cold, warm);
        assert_eq!(cold.title, "Read config");
        assert_eq!(cold.kind.as_deref(), Some("read"));
        assert_eq!(cold.subject.as_deref(), Some("config.json:3"));
        assert_eq!(cold.locations[0].path, "config.json");
        assert_eq!(
            cold.status,
            ariadne_api::trajectory::ToolCallStatus::Completed
        );
        assert_eq!(cold.preview.as_deref(), Some("first lines"));
        assert_eq!(cold.diff_stat.map(|stat| stat.files), Some(1));
        assert_eq!(cold.detail_rev, 81);
    }

    /// A cold read holds the commands the agent offered before the shown
    /// turns (trajectory, "Stored command list in a cold read").
    #[tokio::test]
    async fn a_cold_read_holds_the_commands_the_agent_offered() {
        let (store, session, _dir) = session().await;
        commit(
            &store,
            &session,
            "available_commands_update",
            json!({"available_commands": [{"name": "help", "description": "Help"}]}),
        )
        .await;
        prompt(&store, &session).await;

        let fold = folded(
            &session,
            read_turns(&store, &session, None, 20, None, 500)
                .await
                .unwrap(),
        );
        let snapshot = fold.snapshot(0, 20, None);
        assert_eq!(snapshot.session.commands.len(), 1);
        assert_eq!(snapshot.session.commands[0].name, "help");
    }

    /// A plan keeps the id of its first event in a cold read (trajectory, "Plan
    /// names in a read").
    #[tokio::test]
    async fn a_cold_read_names_a_plan_by_its_first_event() {
        let (store, session, _dir) = session().await;
        prompt(&store, &session).await;
        let first = commit(
            &store,
            &session,
            "plan",
            json!({"entries": [{"content": "a", "status": "pending"}]}),
        )
        .await;
        commit(
            &store,
            &session,
            "plan",
            json!({"entries": [{"content": "a", "status": "completed"}]}),
        )
        .await;

        let fold = folded(
            &session,
            read_turns(&store, &session, None, 20, None, 500)
                .await
                .unwrap(),
        );
        let plans = fold.snapshot(0, 20, None).plans;
        assert_eq!(plans.len(), 1);
        assert_eq!(plans[0].plan_id, first);
        assert_eq!(plans[0].entries[0].status, "completed");
    }

    /// A plan whose events the budget leaves out keeps the id of its first
    /// event when a later update of it comes (trajectory, "Plan named by its
    /// first event", "Payload budget of a read").
    #[tokio::test]
    async fn a_plan_past_the_budget_keeps_its_first_id_for_a_later_update() {
        let (store, session, _dir) = session().await;
        prompt(&store, &session).await;
        let plan = |status: &str| {
            json!({"plan": {"type": "items", "plan_id": "plan-1",
                            "entries": [{"content": "a", "status": status}]}})
        };
        let first = commit(&store, &session, "plan_update", plan("pending")).await;
        commit(&store, &session, "plan_update", plan("in_progress")).await;

        // The budget holds the prompt alone.
        let read = read_turns(&store, &session, None, 20, None, 1)
            .await
            .unwrap();
        assert_eq!(read.loaded(), 1);
        let mut fold = folded(&session, read);
        assert!(fold.snapshot(0, 20, None).plans.is_empty());

        let later = store
            .create_event(NewAgentEvent {
                session_id: Some(session.clone()),
                task_id: None,
                kind: "plan_update".into(),
                payload: plan("completed"),
            })
            .await
            .unwrap();
        fold.apply(&crate::http::convert::event_dto(later), true);
        let plans = fold.snapshot(0, 20, None).plans;
        assert_eq!(plans.len(), 1);
        assert_eq!(plans[0].plan_id, first, "the plan keeps its first id");
        assert_eq!(plans[0].entries[0].status, "completed");
    }

    /// A rebuilt fold names a plan whose removal came first by that removal,
    /// as a warm fold does, and finds a compaction across a prompt in the
    /// turn it began in, whether or not it reads that turn (trajectory, "Turn
    /// of a compaction", "Plan names in a read").
    #[tokio::test]
    async fn a_rebuilt_fold_names_plans_and_compactions_by_their_first_event() {
        let (store, session, _dir) = session().await;
        let first = prompt(&store, &session).await;
        let removal = commit(&store, &session, "plan_removed", json!({"plan_id": "p-1"})).await;
        commit(
            &store,
            &session,
            "plan_update",
            json!({"plan": {"type": "items", "plan_id": "p-1", "entries": []}}),
        )
        .await;
        let opened = commit(
            &store,
            &session,
            "compaction_update",
            json!({"compaction_id": "c-2", "status": "in_progress"}),
        )
        .await;
        stop(&store, &session).await;
        let second = prompt(&store, &session).await;
        commit(
            &store,
            &session,
            "compaction_update",
            json!({"compaction_id": "c-2", "status": "completed"}),
        )
        .await;
        stop(&store, &session).await;

        let both = folded(
            &session,
            read_turns(&store, &session, None, 20, None, 500)
                .await
                .unwrap(),
        )
        .snapshot(0, 20, None);
        assert_eq!(both.plans[0].plan_id, removal);
        let counts: Vec<(&str, u64)> = both
            .turns
            .iter()
            .map(|turn| (turn.id.as_str(), turn.earlier_steps))
            .collect();
        assert_eq!(counts, [(first.as_str(), 1), (second.as_str(), 0)]);
        let page = read_steps(&store, &session, &first, MAIN_LANE, None, 50, 500)
            .await
            .unwrap()
            .unwrap();
        let steps = folded(&session, page.read).held_steps(&first, MAIN_LANE);
        let [StepDto::Compaction(kept)] = steps.as_slice() else {
            panic!("the compaction: {steps:?}");
        };
        assert_eq!(kept.id, opened);
        assert_eq!(
            kept.status,
            ariadne_api::trajectory::CompactionStatus::Completed
        );

        // The newest turn alone: the update opens no step of its own.
        let newest = folded(
            &session,
            read_turns(&store, &session, None, 1, None, 500)
                .await
                .unwrap(),
        )
        .snapshot(0, 1, None);
        assert_eq!(newest.turns[0].id, second);
        assert_eq!(newest.turns[0].earlier_steps, 0);
    }

    /// A child announced in one turn whose compaction ends after the next
    /// prompt is the child's: the later turn opens no step for it, a page of
    /// it holds its own steps, and every read counts each turn as a warm
    /// fold does, with the earlier turn shown, left out, or past the budget
    /// (trajectory, "Turn of a compaction", "Place of the step of a subagent",
    /// "One path for the index of a turn", "Page of a turn's steps").
    #[tokio::test]
    async fn a_child_known_from_an_earlier_turn_opens_no_step_in_a_later_one() {
        let (store, session, _dir) = session().await;
        let child = json!({"id": "child-1", "title": "explorer"});
        let first = prompt(&store, &session).await;
        commit(
            &store,
            &session,
            "subagent_update",
            json!({"subagent": child, "state": "running"}),
        )
        .await;
        let opened = commit(
            &store,
            &session,
            "compaction_update",
            json!({"compaction_id": "c-9", "status": "in_progress", "subagent": child}),
        )
        .await;
        stop(&store, &session).await;
        let second = prompt(&store, &session).await;
        let message = commit(&store, &session, "agent_message", json!({"text": "Hi."})).await;
        commit(
            &store,
            &session,
            "compaction_update",
            json!({"compaction_id": "c-9", "status": "completed", "subagent": child}),
        )
        .await;
        stop(&store, &session).await;

        // The warm fold: every event, in order.
        let mut warm = scratch(&session);
        for event in store.list_session_events(&session).await.unwrap() {
            warm.apply(&crate::http::convert::event_dto(event), true);
        }
        let counts = |fold: &Fold, limit: usize| -> Vec<(String, u64, u64)> {
            fold.snapshot(0, limit, None)
                .turns
                .iter()
                .map(|turn| (turn.id.clone(), turn.earlier_steps, turn.activity.subagents))
                .collect()
        };
        let expected = vec![(first.clone(), 1, 1), (second.clone(), 1, 0)];
        assert_eq!(counts(&warm, 20), expected, "the warm fold");
        // Three rows hold both prompts and the answer, and leave out the
        // child's first event and its compaction.
        for (label, budget) in [("whole", 500), ("past the budget", 3)] {
            let read = read_turns(&store, &session, None, 20, None, budget)
                .await
                .unwrap();
            let cold = folded(&session, read);
            assert_eq!(counts(&cold, 20), expected, "{label}");
        }
        let starved = read_turns(&store, &session, None, 20, None, 3)
            .await
            .unwrap();
        assert!(
            starved.items.iter().all(|item| !matches!(
                item,
                super::Item::Full(event) | super::Item::Seed(event, _) if event.id == opened
            )),
            "the child's compaction is past the budget"
        );
        let newest = folded(
            &session,
            read_turns(&store, &session, None, 1, None, 500)
                .await
                .unwrap(),
        );
        assert_eq!(counts(&newest, 1), expected[1..], "the later turn alone");

        let page = read_steps(&store, &session, &second, MAIN_LANE, None, 1, 500)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(
            page.page,
            std::slice::from_ref(&message),
            "the main lane's own step"
        );
        assert_eq!(page.earlier, 0);
        let steps = folded(&session, page.read).held_steps(&second, MAIN_LANE);
        let ids: Vec<&str> = steps.iter().map(step_id).collect();
        assert_eq!(ids, [message.as_str()]);

        // The child's page of the earlier turn holds its compaction, ended.
        let page = read_steps(&store, &session, &first, "child-1", None, 50, 500)
            .await
            .unwrap()
            .unwrap();
        let steps = folded(&session, page.read).held_steps(&first, "child-1");
        let [StepDto::Compaction(kept)] = steps.as_slice() else {
            panic!("the child's compaction: {steps:?}");
        };
        assert_eq!(kept.id, opened);
        assert_eq!(
            kept.status,
            ariadne_api::trajectory::CompactionStatus::Completed
        );
        assert_eq!(
            store
                .first_subagent_events(&session, &message)
                .await
                .unwrap()
                .into_iter()
                .map(|(child, _)| child)
                .collect::<Vec<_>>(),
            ["child-1"],
            "the store names each subagent once"
        );
    }

    /// A turn with more than 20 errors holds the newest 20 in `attention`,
    /// loaded from their payloads, counts the rest in `attention_more`, and
    /// the steps route returns them (trajectory, "Count of the attention past
    /// the limits", "Error payloads of a read", "Turn whose whole does not
    /// fit").
    #[tokio::test]
    async fn a_turn_of_many_errors_holds_the_newest_twenty_and_counts_the_rest() {
        let (store, session, _dir) = session().await;
        let turn = prompt(&store, &session).await;
        commit(
            &store,
            &session,
            "agent_message",
            json!({"text": "Trying."}),
        )
        .await;
        for n in 0..30 {
            commit(
                &store,
                &session,
                "session.error",
                json!({"error": {"message": format!("boom {n}")}}),
            )
            .await;
        }

        let read = read_turns(&store, &session, None, 20, None, 30)
            .await
            .unwrap();
        assert!(read.loaded() <= 30);
        let fold = folded(&session, read);
        let shown = &fold.snapshot(0, 20, None).turns[0];
        assert_eq!(shown.id, turn);
        assert_eq!(
            shown.answer,
            vec![ariadne_api::trajectory::ContentBlockDto::Text {
                text: "Trying.".into()
            }]
        );
        let texts: Vec<String> = shown
            .attention
            .iter()
            .map(|step| match step {
                StepDto::Error(error) => error.text.clone(),
                other => panic!("{other:?}"),
            })
            .collect();
        let newest: Vec<String> = (10..30).rev().map(|n| format!("boom {n}")).collect();
        assert_eq!(texts, newest, "the newest twenty, newest first");
        assert_eq!(shown.attention_more, 10);

        let page = read_steps(&store, &session, &turn, MAIN_LANE, None, 50, 500)
            .await
            .unwrap()
            .unwrap();
        let fold = folded(&session, page.read);
        let errors = fold
            .held_steps(&turn, MAIN_LANE)
            .into_iter()
            .filter(|step| matches!(step, StepDto::Error(_)))
            .count();
        assert_eq!(errors, 30, "the steps route returns every error");
    }

    /// More waiting questions than the read loads: `attention` holds those
    /// it loaded, newest first, `attention_more` counts the rest, and the
    /// steps route returns them (trajectory, "Turn whose whole does not fit").
    #[tokio::test]
    async fn waiting_questions_past_the_limit_are_counted_and_paged() {
        let (store, session, _dir) = session().await;
        let turn = prompt(&store, &session).await;
        let mut questions = Vec::new();
        for n in 0..20 {
            questions.push(
                commit(
                    &store,
                    &session,
                    "question",
                    json!({"question": {"id": format!("q-{n}"), "message": format!("Which {n}?"),
                                        "schema": {}}}),
                )
                .await,
            );
        }

        let read = read_turns(&store, &session, None, 20, None, 6)
            .await
            .unwrap();
        assert!(read.loaded() <= 6, "{}", read.loaded());
        let fold = folded(&session, read);
        let shown = &fold.snapshot(0, 20, None).turns[0];
        let held: Vec<&str> = shown
            .attention
            .iter()
            .map(crate::trajectory::step_id)
            .collect();
        let newest: Vec<&str> = questions.iter().rev().take(5).map(String::as_str).collect();
        assert_eq!(held, newest, "the prompt and the five newest questions fit");
        assert_eq!(shown.attention_more, 15);

        let page = read_steps(&store, &session, &turn, MAIN_LANE, None, 50, 500)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(
            page.page, questions,
            "the steps route returns every question"
        );
    }

    /// A query for a lane no turn holds answers no turn, and does not fail.
    #[tokio::test]
    async fn a_query_for_a_subagent_the_session_never_had_is_empty() {
        let (store, session, _dir) = session().await;
        prompt(&store, &session).await;
        stop(&store, &session).await;

        let read = read_turns(&store, &session, None, 20, Some("nobody"), 500)
            .await
            .unwrap();
        let fold = folded(&session, read);
        let snapshot = fold.snapshot(0, 20, Some("nobody"));
        assert!(snapshot.turns.is_empty());
        assert!(!snapshot.has_older);
    }

    /// A page of a turn the next prompt cut short shows the turn closed as
    /// it was: its unfinished call interrupted, not pending (trajectory, "Close
    /// of a paged turn").
    #[tokio::test]
    async fn a_page_of_an_interrupted_turn_shows_its_call_interrupted() {
        let (store, session, _dir) = session().await;
        let turn = prompt(&store, &session).await;
        let open = commit(
            &store,
            &session,
            "pre_tool_use",
            json!({"acp": {"toolCallId": "c-1", "kind": "execute", "status": "pending"}}),
        )
        .await;
        prompt(&store, &session).await;

        let page = read_steps(&store, &session, &turn, MAIN_LANE, None, 10, 500)
            .await
            .unwrap()
            .unwrap();
        let fold = folded(&session, page.read);
        let held = fold.held_steps(&turn, MAIN_LANE);
        let [StepDto::ToolCall(call)] = held.as_slice() else {
            panic!("the one call: {held:?}");
        };
        assert_eq!(call.id, open);
        assert_eq!(
            call.status,
            ariadne_api::trajectory::ToolCallStatus::Interrupted
        );
    }

    /// A lifecycle note that came while no turn ran belongs to the next
    /// prompt's turn on every path: a steps page and a cold read hold it as
    /// the warm fold does (trajectory, "Lifecycle notes before the first
    /// prompt").
    #[tokio::test]
    async fn a_lifecycle_note_before_a_prompt_reads_with_that_turn() {
        let (store, session, _dir) = session().await;
        commit(&store, &session, "session_start", json!({})).await;
        let turn = prompt(&store, &session).await;

        let page = read_steps(&store, &session, &turn, MAIN_LANE, None, 10, 500)
            .await
            .unwrap()
            .unwrap();
        let held = folded(&session, page.read).held_steps(&turn, MAIN_LANE);
        assert_eq!(held.len(), 1, "{held:?}");

        let read = read_turns(&store, &session, None, 5, None, 500)
            .await
            .unwrap();
        let cold = folded(&session, read);
        assert_eq!(cold.held_steps(&turn, MAIN_LANE).len(), 1);
    }

    /// A warning before the first prompt opens a turn of its own, whose steps
    /// page exists, whatever lifecycle note came before it.
    #[tokio::test]
    async fn a_warning_before_the_first_prompt_has_a_steps_page() {
        let (store, session, _dir) = session().await;
        commit(&store, &session, "session_start", json!({})).await;
        let warning = commit(
            &store,
            &session,
            "notice",
            json!({"severity": "warning", "title": "Slow"}),
        )
        .await;
        let turn = prompt(&store, &session).await;

        let page = read_steps(&store, &session, &warning, MAIN_LANE, None, 10, 500)
            .await
            .unwrap()
            .expect("the warning's turn has a page");
        assert_eq!(
            folded(&session, page.read)
                .held_steps(&warning, MAIN_LANE)
                .len(),
            1
        );
        let page = read_steps(&store, &session, &turn, MAIN_LANE, None, 10, 500)
            .await
            .unwrap()
            .unwrap();
        let held = folded(&session, page.read).held_steps(&turn, MAIN_LANE);
        assert_eq!(held.len(), 1, "the prompt's turn holds the start: {held:?}");
    }

    /// A mode update between a startup note and a warning opens no turn, and
    /// a fold built before the first prompt still holds the startup note for
    /// it (trajectory, "Lifecycle notes before the first prompt").
    #[tokio::test]
    async fn a_quiet_event_opens_no_turn_and_a_cold_fold_keeps_the_startup_note() {
        let (store, first, _dir) = session().await;
        commit(&store, &first, "session_start", json!({})).await;
        commit(&store, &first, "mode_update", json!({})).await;
        let warning = commit(
            &store,
            &first,
            "notice",
            json!({"severity": "warning", "title": "Slow"}),
        )
        .await;
        let page = read_steps(&store, &first, &warning, MAIN_LANE, None, 10, 500)
            .await
            .unwrap();
        assert!(page.is_some(), "the warning's turn has a page");

        let (store, id, _dir) = session().await;
        commit(&store, &id, "session_start", json!({})).await;
        let read = read_turns(&store, &id, None, 5, None, 500).await.unwrap();
        let mut fold = folded(&id, read);
        let turn = prompt(&store, &id).await;
        for event in store
            .events_by_ids(std::slice::from_ref(&turn))
            .await
            .unwrap()
        {
            fold.apply(&crate::http::convert::event_dto(event), false);
        }
        let quiet = fold.held_steps(&turn, MAIN_LANE).len();
        assert_eq!(quiet, 1, "the prompt takes the startup note");
    }

    /// A subagent announced before the first prompt opens the turn the warm
    /// fold shows, and a plan before it reaches a snapshot with no turn
    /// (trajectory, "Seed of a subagent in a read", "Plan names in a read",
    /// "Page of a turn's steps").
    #[tokio::test]
    async fn a_cold_read_holds_a_subagent_and_a_plan_that_came_before_a_prompt() {
        let (store, id, _dir) = session().await;
        commit(&store, &id, "session_start", json!({})).await;
        let child = json!({"id": "child-1", "title": "explorer", "description": "Look"});
        let opened = commit(
            &store,
            &id,
            "subagent_update",
            json!({"subagent": child, "state": "running"}),
        )
        .await;
        let page = read_steps(&store, &id, &opened, MAIN_LANE, None, 10, 500)
            .await
            .unwrap();
        assert!(page.is_some(), "the announced turn has a steps page");
        let read = read_turns(&store, &id, None, 5, None, 500).await.unwrap();
        let snapshot = folded(&id, read).snapshot(0, 20, None);
        assert_eq!(snapshot.subagents.len(), 1);

        let (store, id, _dir) = session().await;
        commit(
            &store,
            &id,
            "plan_update",
            json!({"plan": {"type": "markdown", "plan_id": "p-1", "content": "# Plan"}}),
        )
        .await;
        let read = read_turns(&store, &id, None, 5, None, 500).await.unwrap();
        let snapshot = folded(&id, read).snapshot(0, 20, None);
        assert_eq!(snapshot.plans.len(), 1);
    }

    /// The newest turn's step window comes before the subagents of the
    /// read: many children do not take the running turn's last steps.
    #[tokio::test]
    async fn the_running_turns_window_comes_before_the_subagents() {
        let (store, session, _dir) = session().await;
        prompt(&store, &session).await;
        for n in 0..40 {
            let child = json!({"id": format!("child-{n}"), "title": "child"});
            commit(
                &store,
                &session,
                "subagent_update",
                json!({"subagent": child, "state": "running"}),
            )
            .await;
            commit(
                &store,
                &session,
                "subagent_update",
                json!({"subagent": child, "state": "completed"}),
            )
            .await;
        }
        let mut calls = Vec::new();
        for n in 0..50 {
            calls.push(call(&store, &session, &format!("c-{n}"), "read", "completed").await);
        }

        let read = read_turns(&store, &session, None, 20, None, 110)
            .await
            .unwrap();
        assert!(read.loaded() <= 110);
        let fold = folded(&session, read);
        let turn = &fold.snapshot(0, 20, None).turns[0];
        let ids: Vec<&str> = turn.steps.iter().map(crate::trajectory::step_id).collect();
        let expected: Vec<&str> = calls.iter().map(String::as_str).collect();
        assert_eq!(ids, expected, "the last fifty steps are the calls");
        assert_eq!(turn.activity.subagents, 40);
    }

    /// A question that waits in a turn behind more than twenty failed turns
    /// stays in the read, and its later answer finds it (trajectory, "Older
    /// turns with attention in a read").
    #[tokio::test]
    async fn a_question_behind_many_failed_turns_stays_in_the_read() {
        let (store, session, _dir) = session().await;
        let old = prompt(&store, &session).await;
        let question = commit(
            &store,
            &session,
            "question",
            json!({"question": {"id": "q-1", "message": "Which?", "schema": {}}}),
        )
        .await;
        stop(&store, &session).await;
        for _ in 0..21 {
            prompt(&store, &session).await;
            commit(
                &store,
                &session,
                "session.error",
                json!({"message": "boom"}),
            )
            .await;
        }
        prompt(&store, &session).await;

        let read = read_turns(&store, &session, None, 1, None, 500)
            .await
            .unwrap();
        let mut fold = folded(&session, read);
        let ops = fold.apply(
            &ariadne_api::events::AgentEventDto {
                id: "zzzz".into(),
                session_id: Some(session.clone()),
                task_id: None,
                kind: "question.resolved".into(),
                payload: json!({"question_id": "q-1", "action": "decline"}),
                summary: String::new(),
                created_at: "2026-11-27T00:00:00Z".into(),
            },
            true,
        );
        assert!(
            ops.iter().any(|op| matches!(op,
                TrajectoryOpDto::ItemUpsert { step: StepDto::Question(q) }
                    if q.id == question && q.turn_id == old && q.state == QuestionState::Declined)),
            "{ops:?}"
        );
    }

    /// A subagent's turns are chosen by its lane before the limit: a child
    /// that ran before many newer turns still shows (trajectory, "Subagent
    /// query of the trajectory").
    #[tokio::test]
    async fn a_subagent_query_chooses_the_turns_of_its_lane() {
        let (store, session, _dir) = session().await;
        let parent = prompt(&store, &session).await;
        let child = json!({"id": "child-1", "title": "explorer"});
        commit(
            &store,
            &session,
            "subagent_update",
            json!({"subagent": child, "state": "running"}),
        )
        .await;
        let read_call = commit(
            &store,
            &session,
            "pre_tool_use",
            json!({"subagent": child, "acp": {"toolCallId": "c-1", "kind": "read", "status": "pending"}}),
        )
        .await;
        stop(&store, &session).await;
        for _ in 0..21 {
            prompt(&store, &session).await;
            stop(&store, &session).await;
        }

        let read = read_turns(&store, &session, None, 20, Some("child-1"), 500)
            .await
            .unwrap();
        let fold = folded(&session, read);
        let snapshot = fold.snapshot(0, 20, Some("child-1"));
        let [turn] = snapshot.turns.as_slice() else {
            panic!("the child's one turn: {:?}", snapshot.turns);
        };
        assert_eq!(turn.id, parent);
        assert_eq!(crate::trajectory::step_id(&turn.steps[0]), read_call);
        assert!(!snapshot.has_older, "no older turn holds the child");
    }

    /// A page of a turn's steps loads the budget at most, many subagents or
    /// not, and counts what it leaves before it (trajectory, "Payload budget of
    /// a read").
    #[tokio::test]
    async fn a_page_of_steps_loads_the_budget_at_most() {
        let (store, session, _dir) = session().await;
        let turn = prompt(&store, &session).await;
        for n in 0..30 {
            let child = json!({"id": format!("child-{n}"), "title": "child"});
            commit(
                &store,
                &session,
                "subagent_update",
                json!({"subagent": child, "state": "running"}),
            )
            .await;
            commit(
                &store,
                &session,
                "subagent_update",
                json!({"subagent": child, "state": "completed"}),
            )
            .await;
        }

        let page = read_steps(&store, &session, &turn, MAIN_LANE, None, 50, 20)
            .await
            .unwrap()
            .unwrap();

        assert!(page.read.loaded() <= 20, "{}", page.read.loaded());
        assert_eq!(
            page.page.len(),
            9,
            "a prompt and nine subagents of two rows each"
        );
        assert_eq!(page.earlier, 21);
    }

    /// A warm fold that saw every event whole and a cold read hold the same
    /// `attention` and `attention_more`, and a turn update carries them too:
    /// the waiting limit holds on every path (trajectory, "Attention limits on
    /// every path").
    #[tokio::test]
    async fn a_warm_fold_and_a_cold_read_hold_the_same_attention() {
        let (store, session, _dir) = session().await;
        prompt(&store, &session).await;
        for n in 0..(super::ATTENTION_WAITS + 20) {
            commit(
                &store,
                &session,
                "question",
                json!({"question": {"id": format!("q-{n}"), "message": "Which?", "schema": {}}}),
            )
            .await;
        }

        let mut warm = scratch(&session);
        let mut last_ops = Vec::new();
        for event in store.list_session_events(&session).await.unwrap() {
            last_ops = warm.apply(&crate::http::convert::event_dto(event), true);
        }
        let cold = folded(
            &session,
            read_turns(&store, &session, None, 20, None, 500)
                .await
                .unwrap(),
        );

        let warm_turn = warm.snapshot(0, 20, None).turns[0].clone();
        let cold_turn = cold.snapshot(0, 20, None).turns[0].clone();
        assert_eq!(warm_turn.attention.len(), super::ATTENTION_WAITS);
        assert_eq!(warm_turn.attention_more, 20);
        assert_eq!(cold_turn.attention, warm_turn.attention);
        assert_eq!(cold_turn.attention_more, warm_turn.attention_more);
        let update = last_ops
            .iter()
            .find_map(|op| match op {
                TrajectoryOpDto::TurnUpsert { turn } => Some(turn),
                _ => None,
            })
            .expect("the last question updates its turn");
        assert_eq!(update.attention.len(), super::ATTENTION_WAITS);
        assert_eq!(update.attention_more, 20);
    }

    /// After a cold read, an answer to one of the 100 waiting steps that
    /// `attention` holds takes it out, and the hub's refill brings the next
    /// one in: the warm `attention` stays the one a new cold read holds
    /// (trajectory, "Refill of the attention").
    #[tokio::test]
    async fn an_answer_refills_the_attention_window_as_a_cold_read_holds_it() {
        let (store, session, _dir) = session().await;
        prompt(&store, &session).await;
        for n in 0..=super::ATTENTION_WAITS {
            commit(
                &store,
                &session,
                "question",
                json!({"question": {"id": format!("q-{n}"), "message": "Which?", "schema": {}}}),
            )
            .await;
        }
        let mut warm = folded(
            &session,
            read_turns(&store, &session, None, 20, None, 500)
                .await
                .unwrap(),
        );
        assert_eq!(warm.snapshot(0, 20, None).turns[0].attention_more, 1);

        let answer = store
            .create_event(NewAgentEvent {
                session_id: Some(session.clone()),
                task_id: None,
                kind: "question.resolved".into(),
                payload: json!({"question_id": format!("q-{}", super::ATTENTION_WAITS),
                                "action": "decline"}),
            })
            .await
            .unwrap();
        warm.apply(&crate::http::convert::event_dto(answer), true);
        let missing = warm.missing_attention();
        assert_eq!(missing.len(), 1, "the one question the window lacks");
        let mut ops = Vec::new();
        for event in store.events_by_ids(&missing).await.unwrap() {
            ops.extend(warm.fill(&crate::http::convert::event_dto(event)));
        }

        let cold = folded(
            &session,
            read_turns(&store, &session, None, 20, None, 500)
                .await
                .unwrap(),
        );
        let warm_turn = warm.snapshot(0, 20, None).turns[0].clone();
        let cold_turn = cold.snapshot(0, 20, None).turns[0].clone();
        assert_eq!(warm_turn.attention.len(), super::ATTENTION_WAITS);
        assert_eq!(warm_turn.attention_more, 0);
        assert_eq!(warm_turn.attention, cold_turn.attention);
        assert!(
            ops.iter().any(|op| matches!(op,
                TrajectoryOpDto::TurnUpsert { turn } if turn.attention.len() == super::ATTENTION_WAITS)),
            "the fill updates the turn"
        );
    }

    /// Five turns that each hold 100 waiting questions and 20 errors: each
    /// shown turn holds its whole `attention`, errors included, and the
    /// turns that do not fit are older, not short (trajectory, "Budget of the
    /// turn wholes").
    #[tokio::test]
    async fn each_shown_turn_holds_its_whole_attention_within_the_cap() {
        let (store, session, _dir) = session().await;
        for turn in 0..5 {
            prompt(&store, &session).await;
            for n in 0..super::ATTENTION_WAITS {
                commit(
                    &store,
                    &session,
                    "question",
                    json!({"question": {"id": format!("q-{turn}-{n}"), "message": "Which?",
                                        "schema": {}}}),
                )
                .await;
            }
            for _ in 0..20 {
                commit(
                    &store,
                    &session,
                    "session.error",
                    json!({"message": "boom"}),
                )
                .await;
            }
        }

        let read = read_turns(&store, &session, None, 20, None, 500)
            .await
            .unwrap();
        assert!(read.loaded() <= 500);
        let fold = folded(&session, read);
        let snapshot = fold.snapshot(0, 20, None);
        assert!(snapshot.has_older, "the oldest turns do not fit");
        assert!(!snapshot.turns.is_empty());
        for turn in &snapshot.turns {
            let errors = turn
                .attention
                .iter()
                .filter(|step| matches!(step, StepDto::Error(_)))
                .count();
            assert_eq!(errors, 20, "turn {}", turn.id);
            assert_eq!(turn.attention.len(), super::ATTENTION_WAITS + 20);
            assert_eq!(turn.attention_more, 0);
        }
    }

    /// Commit a turn of 30 warning notices, 10 info notices, a pin fallback
    /// and 5 compactions, each compaction with a later update, and answer
    /// the turn and the ids of its notice steps, oldest first.
    async fn noticed_turn(store: &Store, session: &str) -> (String, Vec<String>) {
        let turn = prompt(store, session).await;
        let mut notices = Vec::new();
        notices.push(commit(store, session, "session.pin_fallback", json!({})).await);
        for n in 0..30 {
            let severity = if n % 2 == 0 { "warning" } else { "error" };
            notices.push(
                commit(
                    store,
                    session,
                    "notice",
                    json!({"severity": severity, "title": format!("warn {n}")}),
                )
                .await,
            );
            if n % 3 == 0 {
                commit(
                    store,
                    session,
                    "notice",
                    json!({"severity": "info", "title": format!("info {n}")}),
                )
                .await;
            }
            if n % 6 == 5 {
                let id = format!("k-{n}");
                notices.push(
                    commit(
                        store,
                        session,
                        "compaction_update",
                        json!({"compaction_id": id, "status": "running"}),
                    )
                    .await,
                );
                commit(
                    store,
                    session,
                    "compaction_update",
                    json!({"compaction_id": id, "status": "completed",
                           "summary": format!("kept {n}")}),
                )
                .await;
            }
        }
        (turn, notices)
    }

    fn notice_ids(turn: &ariadne_api::trajectory::TurnDto) -> Vec<String> {
        turn.notices
            .iter()
            .map(|step| step_id(step).to_string())
            .collect()
    }

    /// A closed turn of more than 20 notices holds the newest 20, newest
    /// first, each compaction with its newest update; `notices_more` counts
    /// the rest, and no info note is in either. The steps route returns
    /// each notice under the same id (trajectory, "Step of a notice", "Step of
    /// a compaction").
    #[tokio::test]
    async fn a_turn_of_many_notices_holds_the_newest_twenty_and_counts_the_rest() {
        let (store, session, _dir) = session().await;
        let (turn, notices) = noticed_turn(&store, &session).await;
        stop(&store, &session).await;
        assert_eq!(notices.len(), 36);

        let fold = folded(
            &session,
            read_turns(&store, &session, None, 20, None, 500)
                .await
                .unwrap(),
        );
        let shown = fold.snapshot(0, 20, None).turns[0].clone();
        assert_eq!(shown.state, TurnState::Completed);
        let newest: Vec<String> = notices.iter().rev().take(20).cloned().collect();
        assert_eq!(
            notice_ids(&shown),
            newest,
            "the newest twenty, newest first"
        );
        assert_eq!(shown.notices_more, 16);
        assert!(shown.attention.is_empty(), "attention does not change");
        for step in &shown.notices {
            match step {
                StepDto::Note(note) => {
                    assert_eq!(
                        note.severity,
                        ariadne_api::trajectory::NoteSeverity::Warning
                    );
                }
                StepDto::Compaction(compaction) => {
                    assert_eq!(
                        compaction.status,
                        ariadne_api::trajectory::CompactionStatus::Completed
                    );
                    let n = compaction.compaction_id.trim_start_matches("k-");
                    assert_eq!(
                        compaction.summary,
                        vec![ariadne_api::trajectory::ContentBlockDto::Text {
                            text: format!("kept {n}")
                        }]
                    );
                }
                other => panic!("not a notice: {other:?}"),
            }
        }

        let page = read_steps(&store, &session, &turn, MAIN_LANE, None, 200, 500)
            .await
            .unwrap()
            .unwrap();
        let paged = folded(&session, page.read).held_steps(&turn, MAIN_LANE);
        let paged_ids: Vec<String> = paged
            .iter()
            .filter(|step| match step {
                StepDto::Note(note) => {
                    note.severity == ariadne_api::trajectory::NoteSeverity::Warning
                }
                StepDto::Compaction(_) => true,
                _ => false,
            })
            .map(|step| step_id(step).to_string())
            .collect();
        assert_eq!(paged_ids, notices, "the steps route returns each notice");
        for notice in &shown.notices {
            assert!(
                paged.contains(notice),
                "the same step under the same id: {notice:?}"
            );
        }
    }

    /// A running turn's `notices` are the same from a warm fold, a cold
    /// read and its `turn_upsert`; a cold read too small for the turn's
    /// whole is filled to the same window (trajectory, "Notice limit on every
    /// path").
    #[tokio::test]
    async fn a_warm_fold_and_a_cold_read_hold_the_same_notices() {
        let (store, session, _dir) = session().await;
        let (_, notices) = noticed_turn(&store, &session).await;

        let mut warm = scratch(&session);
        let mut last_ops = Vec::new();
        for event in store.list_session_events(&session).await.unwrap() {
            last_ops = warm.apply(&crate::http::convert::event_dto(event), true);
        }
        let cold = folded(
            &session,
            read_turns(&store, &session, None, 20, None, 500)
                .await
                .unwrap(),
        );
        let warm_turn = warm.snapshot(0, 20, None).turns[0].clone();
        let cold_turn = cold.snapshot(0, 20, None).turns[0].clone();
        assert_eq!(warm_turn.state, TurnState::Running);
        let newest: Vec<String> = notices.iter().rev().take(20).cloned().collect();
        assert_eq!(notice_ids(&warm_turn), newest);
        assert_eq!(warm_turn.notices_more, 16);
        assert_eq!(cold_turn.notices, warm_turn.notices);
        assert_eq!(cold_turn.notices_more, warm_turn.notices_more);
        let update = last_ops
            .iter()
            .find_map(|op| match op {
                TrajectoryOpDto::TurnUpsert { turn } => Some(turn),
                _ => None,
            })
            .expect("the last update changes its turn");
        assert_eq!(update.notices, warm_turn.notices);
        assert_eq!(update.notices_more, warm_turn.notices_more);

        // A read that holds only the prompt: the hub fills the notices in.
        let mut short = folded(
            &session,
            read_turns(&store, &session, None, 20, None, 1)
                .await
                .unwrap(),
        );
        let missing = short.missing_attention();
        assert!(!missing.is_empty(), "the window the short read lacks");
        for event in store.events_by_ids(&missing).await.unwrap() {
            short.fill(&crate::http::convert::event_dto(event));
        }
        let filled = short.snapshot(0, 20, None).turns[0].clone();
        assert_eq!(filled.notices, warm_turn.notices);
        assert_eq!(filled.notices_more, warm_turn.notices_more);
    }

    /// A turn of many more notices than the budget loads the budget at
    /// most, and counts every notice it does not hold (trajectory, "Count of
    /// the notices past the limit", "Payload budget of a read").
    #[tokio::test]
    async fn a_turn_of_many_notices_loads_the_budget_at_most() {
        let (store, session, _dir) = session().await;
        prompt(&store, &session).await;
        for n in 0..520 {
            commit(
                &store,
                &session,
                "notice",
                json!({"severity": "warning", "title": format!("warn {n}")}),
            )
            .await;
        }

        let read = read_turns(&store, &session, None, 20, None, 500)
            .await
            .unwrap();
        assert!(read.loaded() <= 500, "loaded {}", read.loaded());
        let shown = folded(&session, read).snapshot(0, 20, None).turns[0].clone();
        assert_eq!(shown.notices.len(), 20);
        assert_eq!(shown.notices_more, 500);
    }

    /// Turn A holds 520 warning notes, more than the payload budget, and
    /// opens a compaction, turn B
    /// completes it, and a subagent's lane is in A and C alone. A cold read
    /// of that lane skips B, and its notice of A shows B's newest update as
    /// the warm fold does, within the budget; so does a page of older turns
    /// whose cursor comes before that update (trajectory, "Change of a
    /// compaction in the notices", "Update from outside the shown turns", "Page
    /// of older turns", "Subagent query of the trajectory").
    #[tokio::test]
    async fn a_compaction_completed_in_a_skipped_turn_reads_as_a_warm_fold_does() {
        use ariadne_api::trajectory::{CompactionStatus, ContentBlockDto};
        let (store, session, _dir) = session().await;
        let child = json!({"id": "child-1"});
        let a = prompt(&store, &session).await;
        commit(
            &store,
            &session,
            "agent_message",
            json!({"subagent": child, "text": "A"}),
        )
        .await;
        for n in 0..520 {
            commit(
                &store,
                &session,
                "notice",
                json!({"severity": "warning", "title": format!("warn {n}")}),
            )
            .await;
        }
        let compaction = commit(
            &store,
            &session,
            "compaction_update",
            json!({"compaction_id": "k-1", "status": "running", "summary": "old"}),
        )
        .await;
        stop(&store, &session).await;
        let b = prompt(&store, &session).await;
        commit(
            &store,
            &session,
            "compaction_update",
            json!({"compaction_id": "k-1", "status": "completed", "summary": "new"}),
        )
        .await;
        stop(&store, &session).await;
        let c = prompt(&store, &session).await;
        commit(
            &store,
            &session,
            "agent_message",
            json!({"subagent": child, "text": "C"}),
        )
        .await;
        stop(&store, &session).await;

        let mut warm = scratch(&session);
        for event in store.list_session_events(&session).await.unwrap() {
            warm.apply(&crate::http::convert::event_dto(event), true);
        }
        let warm_a = warm.snapshot(0, 20, Some("child-1")).turns[0].clone();
        assert_eq!(warm_a.id, a);
        assert_eq!(warm_a.notices_more, 501);
        let completed = |turn: &ariadne_api::trajectory::TurnDto| {
            let [StepDto::Compaction(step), ..] = turn.notices.as_slice() else {
                panic!(
                    "the compaction is the newest notice: {:?}",
                    turn.notices.first()
                );
            };
            assert_eq!(step.id, compaction);
            assert_eq!(step.status, CompactionStatus::Completed);
            assert_eq!(
                step.summary,
                vec![ContentBlockDto::Text { text: "new".into() }]
            );
        };
        completed(&warm_a);

        let read = read_turns(&store, &session, None, 20, Some("child-1"), 500)
            .await
            .unwrap();
        assert!(read.loaded() <= 500, "loaded {}", read.loaded());
        let cold = folded(&session, read).snapshot(0, 20, Some("child-1"));
        let ids: Vec<&str> = cold.turns.iter().map(|turn| turn.id.as_str()).collect();
        assert_eq!(ids, [a.as_str(), c.as_str()], "the read skips B");
        assert_eq!(cold.turns[0].notices, warm_a.notices);
        assert_eq!(cold.turns[0].notices_more, warm_a.notices_more);

        let page = read_page(&store, &session, &b, 5, None, 500).await.unwrap();
        assert!(page.loaded() <= 500, "loaded {}", page.loaded());
        let paged = folded(&session, page).snapshot(0, 20, None);
        let ids: Vec<&str> = paged.turns.iter().map(|turn| turn.id.as_str()).collect();
        assert_eq!(ids, [a.as_str()], "the page ends at its cursor");
        assert_eq!(paged.turns[0].notices, warm_a.notices);
        assert_eq!(paged.turns[0].notices_more, warm_a.notices_more);
    }

    /// A turn of many messages and steps: a call and a message 25 times, an
    /// answered question among them, and a call id the agent opens twice.
    async fn a_long_turn(store: &Store, session: &str) {
        prompt(store, session).await;
        for n in 0..25 {
            call(store, session, &format!("c-{n}"), "read", "completed").await;
            commit(
                store,
                session,
                "agent_message",
                json!({"text": format!("m-{n}")}),
            )
            .await;
            if n == 3 {
                commit(
                    store,
                    session,
                    "question",
                    json!({"question": {"id": "q-1", "message": "Which?", "schema": {}}}),
                )
                .await;
                commit(
                    store,
                    session,
                    "question.resolved",
                    json!({"question_id": "q-1", "action": "accept", "content": {"pick": "a"}}),
                )
                .await;
            }
            if n == 22 {
                commit(
                    store,
                    session,
                    "question",
                    json!({"question": {"id": "q-2", "message": "Now?", "schema": {}}}),
                )
                .await;
                commit(
                    store,
                    session,
                    "pre_tool_use",
                    json!({"tool_name": "Read", "acp": {"toolCallId": "again", "kind": "read",
                                                        "status": "pending"}}),
                )
                .await;
                call(store, session, "again", "read", "completed").await;
            }
        }
    }

    /// A cold read and a warm fold of the same events give the same
    /// segments and the same `shown`, for a closed turn and for a running
    /// one, and a `turn_upsert` carries the same segments (trajectory, "Turn
    /// upsert").
    #[tokio::test]
    async fn a_warm_fold_and_a_cold_read_give_the_same_segments() {
        let (store, session, _dir) = session().await;
        a_long_turn(&store, &session).await;
        stop(&store, &session).await;
        a_long_turn(&store, &session).await;

        let mut warm = scratch(&session);
        let mut last_ops = Vec::new();
        for event in store.list_session_events(&session).await.unwrap() {
            last_ops = warm.apply(&crate::http::convert::event_dto(event), true);
        }
        let cold = folded(
            &session,
            read_turns(&store, &session, None, 20, None, 500)
                .await
                .unwrap(),
        );

        let warm = warm.snapshot(0, 20, None).turns;
        let cold = cold.snapshot(0, 20, None).turns;
        assert_eq!(cold.len(), 2);
        assert_eq!(warm[0].state, TurnState::Completed);
        assert_eq!(warm[1].state, TurnState::Running);
        for (warm, cold) in warm.iter().zip(&cold) {
            // The question after `m-22` has no run before it.
            assert_eq!(
                warm.segments.len(),
                1 + 20 + 18,
                "the lead, 20 entries, 18 runs"
            );
            assert_eq!(cold.segments, warm.segments);
            assert_eq!(warm.shown.len(), 20);
            assert_eq!(cold.shown, warm.shown);
        }
        let update = last_ops
            .iter()
            .find_map(|op| match op {
                TrajectoryOpDto::TurnUpsert { turn } => Some(turn),
                _ => None,
            })
            .expect("the last event changes its turn");
        assert_eq!(update.segments, warm[1].segments);
        assert!(update.shown.is_empty());
    }

    /// The steps route pages each run from the cursor of the run: the
    /// leading run with its messages and its questions, and the run before
    /// a message that still streams with no cursor (trajectory, "Cursor of a
    /// run").
    #[tokio::test]
    async fn the_steps_route_pages_each_run_from_its_cursor() {
        let (store, session, _dir) = session().await;
        a_long_turn(&store, &session).await;
        let turn = store.list_session_events(&session).await.unwrap()[0]
            .id
            .clone();
        let tail = call(&store, &session, "c-last", "read", "completed").await;
        let mut fold = folded(
            &session,
            read_turns(&store, &session, None, 20, None, 500)
                .await
                .unwrap(),
        );
        fold.apply(
            &ariadne_api::events::AgentEventDto {
                id: "live-chunk".into(),
                session_id: Some(session.clone()),
                task_id: None,
                kind: "agent_message_chunk".into(),
                payload: json!({"text": "Half", "item_id": "item-live"}),
                summary: String::new(),
                created_at: "2026-11-28T00:00:00Z".into(),
            },
            false,
        );
        let segments = fold.snapshot(0, 20, None).turns[0].segments.clone();
        assert_eq!(
            segments.last(),
            Some(&TurnSegmentDto::Message {
                id: "item-live".into()
            })
        );

        let runs: Vec<&RunSegmentDto> = segments
            .iter()
            .filter_map(|segment| match segment {
                TurnSegmentDto::Run(run) => Some(run),
                _ => None,
            })
            .collect();
        let lead = runs[0];
        assert!(lead.messages > 0 && lead.questions == 1, "{lead:?}");
        let last = runs[runs.len() - 1];
        assert_eq!(last.id, tail);
        assert_eq!(last.before, None, "the message after it is not stored");
        for run in runs {
            let page = read_steps(
                &store,
                &session,
                &turn,
                MAIN_LANE,
                run.before.as_deref(),
                run.steps as usize,
                500,
            )
            .await
            .unwrap()
            .expect("the turn exists");
            assert_eq!(page.page.len() as u64, run.steps, "{run:?}");
            assert_eq!(page.page[0], run.id, "{run:?}");
            let paged = folded(&session, page.read).held_steps(&turn, MAIN_LANE);
            let kinds = |message: bool| {
                paged
                    .iter()
                    .filter(|step| page.page.iter().any(|id| id == step_id(step)))
                    .filter(|step| match message {
                        true => matches!(step, StepDto::Message(_)),
                        false => matches!(step, StepDto::Question(_)),
                    })
                    .count() as u64
            };
            assert_eq!(kinds(true), run.messages, "{run:?}");
            assert_eq!(kinds(false), run.questions, "{run:?}");
        }
    }

    /// A step has one place in a warm snapshot, in the update that changed
    /// it last, in a page of the steps route and in a cold read, and the
    /// page gives the places in its order: the turn's (trajectory, "Same
    /// segments cold and warm", "Same place on every path").
    #[tokio::test]
    async fn a_step_has_one_place_in_a_snapshot_an_update_a_page_and_a_cold_read() {
        let (store, session, _dir) = session().await;
        a_long_turn(&store, &session).await;
        // A message id `<id>:output:<n>` sorts before every id of the turn.
        commit(
            &store,
            &session,
            "agent_message",
            json!({"text": "late", "item_id": "0:output:1"}),
        )
        .await;
        let tail = call(&store, &session, "c-tail", "read", "completed").await;
        let events = store.list_session_events(&session).await.unwrap();
        let turn = events[0].id.clone();

        let mut warm = scratch(&session);
        let mut updated = std::collections::HashMap::new();
        for event in events {
            for op in warm.apply(&crate::http::convert::event_dto(event), true) {
                if let TrajectoryOpDto::ItemUpsert { step } = op {
                    updated.insert(step_id(&step).to_string(), step.place());
                }
            }
        }
        let warm = warm.snapshot(0, 20, None).turns.remove(0);
        let cold = folded(
            &session,
            read_turns(&store, &session, None, 20, None, 500)
                .await
                .unwrap(),
        )
        .snapshot(0, 20, None)
        .turns
        .remove(0);
        let page = read_steps(&store, &session, &turn, MAIN_LANE, None, 200, 10_000)
            .await
            .unwrap()
            .expect("the turn exists");
        assert_eq!(page.earlier, 0, "one page holds the turn");
        let paged = folded(&session, page.read).held_steps(&turn, MAIN_LANE);
        let place = |id: &str| {
            paged
                .iter()
                .find(|step| step_id(step) == id)
                .unwrap_or_else(|| panic!("the page loads {id}"))
                .place()
        };
        let places: Vec<u64> = page
            .page
            .iter()
            .map(|id| place(id).expect("each step has a place"))
            .collect();
        assert!(
            places.windows(2).all(|pair| pair[0] < pair[1]),
            "the places sort in the page's order: {places:?}"
        );
        assert_eq!(page.page.last(), Some(&tail));
        assert_eq!(
            place("0:output:1"),
            Some(places[places.len() - 2]),
            "the message before the last call"
        );
        assert!(!warm.steps.is_empty() && !warm.shown.is_empty());
        for step in warm.steps.iter().chain(&warm.shown) {
            let id = step_id(step);
            assert_eq!(step.place(), place(id), "the snapshot and the page: {id}");
            assert_eq!(updated[id], place(id), "the update and the page: {id}");
        }
        assert_eq!(cold.steps, warm.steps, "a cold read gives the same steps");
        assert_eq!(cold.shown, warm.shown);
    }

    #[tokio::test]
    async fn every_read_keeps_a_closed_form_whole() {
        let (store, session, dir) = session().await;
        let turn = prompt(&store, &session).await;
        let schema = json!({"type":"object","properties":{
            "color":{"type":"string","title":"Color","description":"Choose","enum":["red","blue"]},
            "count":{"type":"integer","title":"Count"}}});
        let id = commit(
            &store,
            &session,
            "question",
            json!({"question":{"id":"q","message":"Choose","schema":schema}}),
        )
        .await;
        let answers = json!({"color":"blue","count":3});
        commit(
            &store,
            &session,
            "question.resolved",
            json!({"question_id":"q","action":"accept","content":answers}),
        )
        .await;
        stop(&store, &session).await;
        let mut warm = scratch(&session);
        let mut updated = None;
        for event in store.list_session_events(&session).await.unwrap() {
            for op in warm.apply(&crate::http::convert::event_dto(event), true) {
                if let TrajectoryOpDto::ItemUpsert {
                    step: StepDto::Question(q),
                } = op
                {
                    updated = Some(q);
                }
            }
        }
        let cold = folded(
            &session,
            read_turns(&store, &session, None, 20, None, 500)
                .await
                .unwrap(),
        );
        let page = read_steps(&store, &session, &turn, MAIN_LANE, None, 200, 10_000)
            .await
            .unwrap()
            .unwrap();
        let paged = folded(&session, page.read);
        // Restart the persistent store and reconstruct all trajectory state.
        store.close().await;
        drop(store);
        let reopened = Store::open(dir.path().join("test.db")).await.unwrap();
        let restarted = folded(
            &session,
            read_turns(&reopened, &session, None, 20, None, 500)
                .await
                .unwrap(),
        );
        for fold in [&warm, &cold, &paged, &restarted] {
            let steps = fold.held_steps(&turn, MAIN_LANE);
            let step = steps.iter().find(|s| step_id(s) == id).unwrap();
            let StepDto::Question(q) = step else {
                panic!("question")
            };
            assert_eq!(q, updated.as_ref().unwrap());
            assert_eq!(q.form.as_ref(), Some(&schema));
            assert_eq!(q.answers.as_ref(), Some(&answers));
        }
    }

    #[tokio::test]
    async fn a_cold_read_names_a_running_tool_before_the_steps_window() {
        let (store, session, _dir) = session().await;
        prompt(&store, &session).await;
        let old = call(&store, &session, "old", "read", "running").await;
        for n in 0..super::STEP_WINDOW {
            call(&store, &session, &format!("c{n}"), "read", "completed").await;
        }

        let read = read_turns(&store, &session, None, 20, None, super::READ_EVENTS)
            .await
            .unwrap();
        let snapshot = folded(&session, read).snapshot(0, 20, None);
        let turn = &snapshot.turns[0];
        assert!(!turn.steps.iter().any(|step| step_id(step) == old));
        assert_eq!(turn.newest_running_tool_title.as_deref(), Some("Edit"));
    }

    /// Twenty closed turns of 25 messages and 20 warnings each, read with
    /// the budget of a read: each turn the read shows holds its whole
    /// `shown`, the plan and the subagent load, and a warm snapshot of the
    /// same events chooses the same turns and gives the same snapshot, its
    /// segments, counts and times included (trajectory, "Budget of the turn
    /// wholes", "Segments of a turn", "Same turns cold and warm").
    #[tokio::test]
    async fn twenty_long_turns_show_whole_windows_within_the_budget() {
        let (store, session, _dir) = session().await;
        for turn in 0..20 {
            prompt(&store, &session).await;
            if turn == 19 {
                commit(
                    &store,
                    &session,
                    "plan_update",
                    json!({"plan": {"type": "items", "plan_id": "plan-1",
                                    "entries": [{"content": "a", "status": "pending"}]}}),
                )
                .await;
                commit(
                    &store,
                    &session,
                    "subagent_update",
                    json!({"subagent": {"id": "child-1", "title": "child"}, "state": "running"}),
                )
                .await;
            }
            for n in 0..25 {
                if n < 20 {
                    commit(
                        &store,
                        &session,
                        "notice",
                        json!({"severity": "warning", "title": format!("w-{n}")}),
                    )
                    .await;
                }
                commit(
                    &store,
                    &session,
                    "agent_message",
                    json!({"text": format!("m-{turn}-{n}")}),
                )
                .await;
            }
            stop(&store, &session).await;
        }

        let read = read_turns(&store, &session, None, 20, None, super::READ_EVENTS)
            .await
            .unwrap();
        assert!(read.loaded() <= super::READ_EVENTS, "{}", read.loaded());
        let cold = folded(&session, read).snapshot(0, 20, None);
        let mut warm = scratch(&session);
        for event in store.list_session_events(&session).await.unwrap() {
            warm.apply(&crate::http::convert::event_dto(event), true);
        }
        let warm = warm.snapshot(0, 20, None);

        // A turn's whole is its prompt, its 20 warnings and its 20 shown
        // messages: nine of them fit in the 400 rows of four fifths.
        assert_eq!(cold.turns.len(), 9);
        assert!(cold.has_older);
        for turn in &cold.turns {
            assert_eq!(turn.notices.len(), 20);
            assert_eq!(turn.shown.len(), 20, "{}", turn.id);
            let StepDto::Message(first) = &turn.shown[0] else {
                panic!("a message: {:?}", turn.shown[0]);
            };
            let ariadne_api::trajectory::ContentBlockDto::Text { text } = &first.content[0] else {
                panic!("a text: {:?}", first.content);
            };
            assert!(text.ends_with("-5"), "the sixth message leads: {text}");
        }
        assert_eq!(cold.plans.len(), 1, "the plan loads");
        assert_eq!(cold.subagents.len(), 1, "the subagent loads");
        assert_eq!(cold, warm, "a warm snapshot chooses and gives the same");
    }

    /// A leading run longer than a page of the steps route pages from its
    /// cursor, and on from the first step of each page, to its first step:
    /// every step once, in order, messages included (trajectory, "Page of a
    /// turn's steps", "Cursor of a run segment").
    #[tokio::test]
    async fn a_leading_run_longer_than_a_page_pages_on_from_each_page() {
        let (store, session, _dir) = session().await;
        let turn = prompt(&store, &session).await;
        let mut opened = Vec::new();
        for n in 0..230 {
            opened.push(call(&store, &session, &format!("c-{n}"), "read", "completed").await);
        }
        for n in 0..25 {
            opened.push(
                commit(
                    &store,
                    &session,
                    "agent_message",
                    json!({"text": format!("m-{n}")}),
                )
                .await,
            );
        }
        stop(&store, &session).await;
        let segments = folded(
            &session,
            read_turns(&store, &session, None, 20, None, 500)
                .await
                .unwrap(),
        )
        .snapshot(0, 20, None)
        .turns[0]
            .segments
            .clone();
        let TurnSegmentDto::Run(lead) = &segments[0] else {
            panic!("a leading run: {segments:?}");
        };
        assert_eq!((lead.steps, lead.messages), (235, 5));

        let mut paged: Vec<String> = Vec::new();
        let mut before = lead.before.clone();
        while (paged.len() as u64) < lead.steps {
            let left = lead.steps as usize - paged.len();
            let page = read_steps(
                &store,
                &session,
                &turn,
                MAIN_LANE,
                before.as_deref(),
                left.min(200),
                500,
            )
            .await
            .unwrap()
            .expect("the turn exists");
            assert!(!page.page.is_empty(), "a page holds steps");
            before = Some(page.page[0].clone());
            paged.splice(0..0, page.page);
        }
        assert_eq!(paged, opened[..235]);
        assert_eq!(paged[0], lead.id);
    }

    /// Twenty turns of 25 messages and 19 warnings, the newest running on
    /// with 20 answered questions, two rows each, and a last message; and
    /// a fold opened on a read of them, as a hub opens. It shows nine.
    async fn a_hub_of_costly_turns(store: &Store, session: &str) -> Fold {
        for turn in 0..20 {
            prompt(store, session).await;
            for n in 0..25 {
                if n < 19 {
                    commit(
                        store,
                        session,
                        "notice",
                        json!({"severity": "warning", "title": format!("w-{n}")}),
                    )
                    .await;
                }
                commit(
                    store,
                    session,
                    "agent_message",
                    json!({"text": format!("m-{turn}-{n}")}),
                )
                .await;
            }
            if turn < 19 {
                stop(store, session).await;
            }
        }
        for q in 0..20 {
            answered(store, session, &format!("q-{q}")).await;
        }
        commit(store, session, "agent_message", json!({"text": "last"})).await;

        let mut hub = scratch(session);
        read_turns(store, session, None, 50, None, super::READ_EVENTS)
            .await
            .unwrap()
            .fold_into(&mut hub, Vec::new());
        // 59 rows for the newest turn and 40 for each older one: nine fit
        // in the 400 rows of four fifths.
        assert_eq!(hub.snapshot(0, 20, None).turns.len(), 9);
        hub
    }

    /// A question and its answer.
    async fn answered(store: &Store, session: &str, id: &str) -> (String, String) {
        let asked = commit(
            store,
            session,
            "question",
            json!({"question": {"id": id, "message": "Which?", "schema": {}}}),
        )
        .await;
        let answer = commit(
            store,
            session,
            "question.resolved",
            json!({"question_id": id, "action": "accept", "content": {"pick": "a"}}),
        )
        .await;
        (asked, answer)
    }

    /// Apply the stored event `id` to `hub`, and reload, as a hub does. The
    /// ops are the reload's: the turns it loaded.
    async fn stored(store: &Store, hub: &mut Fold, id: &str) -> Vec<TrajectoryOpDto> {
        let event = store
            .events_by_ids(&[id.to_string()])
            .await
            .unwrap()
            .remove(0);
        hub.apply(&crate::http::convert::event_dto(event), true);
        super::reload(store, hub, 50, id).await.unwrap()
    }

    async fn message(store: &Store, session: &str, text: String) -> String {
        commit(store, session, "agent_message", json!({"text": text})).await
    }

    /// A fresh read of the newest 20 turns.
    async fn fresh(store: &Store, session: &str) -> ariadne_api::trajectory::TrajectorySnapshotDto {
        folded(
            session,
            read_turns(store, session, None, 20, None, super::READ_EVENTS)
                .await
                .unwrap(),
        )
        .snapshot(0, 20, None)
    }

    /// A hub opens on a read that holds its older turns by their heads
    /// alone. Later events make the newest turn cheaper, so an older turn
    /// now fits: the reload loads it whole, and the hub's snapshot is a
    /// fresh read's (trajectory, "Budget of the turn wholes", "Snapshot route",
    /// "Same turns cold and warm").
    #[tokio::test]
    async fn a_hub_loads_an_older_turn_that_later_events_let_fit() {
        let (store, session, _dir) = session().await;
        let mut hub = a_hub_of_costly_turns(&store, &session).await;

        let mut loaded = Vec::new();
        for n in 0..20 {
            let id = message(&store, &session, format!("later-{n}")).await;
            loaded.extend(stored(&store, &mut hub, &id).await);
        }
        let fresh = fresh(&store, &session).await;
        // The newest turn now shows 20 messages, 40 rows: ten turns fit.
        assert_eq!(fresh.turns.len(), 10);
        // The reload gives the loaded turn to a subscriber: its header,
        // then its shown steps (trajectory, "Turn that a later event lets
        // fit").
        let tenth = &fresh.turns[0];
        let header = loaded
            .iter()
            .position(
                |op| matches!(op, TrajectoryOpDto::TurnUpsert { turn } if turn.id == tenth.id),
            )
            .expect("the header is sent");
        for step in &tenth.shown {
            let item = loaded
                .iter()
                .position(
                    |op| matches!(op, TrajectoryOpDto::ItemUpsert { step: sent } if sent == step),
                )
                .expect("the shown step is sent");
            assert!(header < item, "the header comes before its steps");
        }
        assert_eq!(hub.snapshot(0, 20, None), fresh);
    }

    /// Events the store holds before the hub applies them keep no older
    /// turn out: the reload reads up to the hub's own last event, and a
    /// later event that lets the turn fit again finds it (trajectory, "Reload
    /// that sees what the hub has seen").
    #[tokio::test]
    async fn events_that_wait_to_reach_the_hub_keep_no_older_turn_out() {
        let (store, session, _dir) = session().await;
        let mut hub = a_hub_of_costly_turns(&store, &session).await;
        for n in 0..18 {
            let id = message(&store, &session, format!("later-{n}")).await;
            stored(&store, &mut hub, &id).await;
        }
        // The nineteenth message lets the tenth turn fit. A question and its
        // answer reach the store before the hub applies that message.
        let nineteenth = message(&store, &session, "later-18".into()).await;
        let (asked, answer) = answered(&store, &session, "q-late").await;
        stored(&store, &mut hub, &nineteenth).await;
        let at_nineteenth = folded(
            &session,
            super::read_turns_upto(&store, &session, &nineteenth, 20, None, super::READ_EVENTS)
                .await
                .unwrap(),
        )
        .snapshot(0, 20, None);
        assert_eq!(at_nineteenth.turns.len(), 10);
        assert_eq!(
            hub.snapshot(0, 20, None),
            at_nineteenth,
            "the hub is a read up to its own last event"
        );
        stored(&store, &mut hub, &asked).await;
        stored(&store, &mut hub, &answer).await;
        assert_eq!(hub.snapshot(0, 20, None), fresh(&store, &session).await);
        for n in 19..39 {
            let id = message(&store, &session, format!("later-{n}")).await;
            stored(&store, &mut hub, &id).await;
        }
        let fresh = fresh(&store, &session).await;
        assert_eq!(fresh.turns.len(), 10);
        assert_eq!(hub.snapshot(0, 20, None), fresh);
    }

    /// A reload that a read refused is not asked again for the same choice
    /// and the same live steps, and is asked again once a later event
    /// changes the choice (trajectory, "Refused reload").
    #[tokio::test]
    async fn a_refused_reload_waits_for_the_choice_to_change() {
        let (store, session, _dir) = session().await;
        let mut hub = a_hub_of_costly_turns(&store, &session).await;
        let apply = |hub: &mut Fold, event: ariadne_store::AgentEvent| {
            hub.apply(&crate::http::convert::event_dto(event), true);
        };
        for n in 0..19 {
            let id = message(&store, &session, format!("later-{n}")).await;
            apply(
                &mut hub,
                store.events_by_ids(&[id]).await.unwrap().remove(0),
            );
        }
        let wanted = hub.wants_reload(50).expect("the tenth turn fits");
        // A read that holds none of them refuses the ask.
        let blank = hub.blank();
        hub.reload_from(blank, &wanted, 50);
        assert_eq!(hub.wants_reload(50), None, "the same ask waits");

        // The question costs the newest turn a row more: the tenth turn no
        // longer fits, and the next fit is a new ask.
        let (asked, answer) = answered(&store, &session, "q-late").await;
        for id in [asked, answer] {
            apply(
                &mut hub,
                store.events_by_ids(&[id]).await.unwrap().remove(0),
            );
        }
        assert_eq!(hub.wants_reload(50), None, "nothing fits");
        for n in 19..39 {
            let id = message(&store, &session, format!("later-{n}")).await;
            apply(
                &mut hub,
                store.events_by_ids(&[id]).await.unwrap().remove(0),
            );
        }
        assert_eq!(hub.wants_reload(50), Some(wanted), "the ask comes again");
    }
}
