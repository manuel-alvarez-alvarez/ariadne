//! Reads of the runs in a lane. Each read starts at the run's page cursor.

use ariadne_api::trajectory::{RunSegmentDto, StepDto, TurnDto, TurnSegmentDto};

use super::{App, Item, lane_of};

pub(super) struct Read {
    pub result: Result<Vec<StepDto>, String>,
}

impl App {
    /// Keep read steps current even when their fold is closed.
    pub(super) fn update_run_step(&mut self, step: &StepDto) {
        let turn = crate::trajectory::step_turn(step);
        let id = crate::trajectory::step_id(step);
        let lane = lane_of(step);
        for (item, read) in &mut self.runs {
            if let Item::Run {
                turn: held_turn,
                lane: held_lane,
                ..
            } = item
                && held_turn == turn
                && held_lane == lane
                && let Ok(steps) = &mut read.result
                && let Some(held) = steps
                    .iter_mut()
                    .find(|held| crate::trajectory::step_id(held) == id)
            {
                *held = step.clone();
            }
        }
        if let Some(steps) = self.lanes.get_mut(&(turn.to_string(), lane.to_string()))
            && let Some(held) = steps
                .iter_mut()
                .find(|held| crate::trajectory::step_id(held) == id)
        {
            *held = step.clone();
        }
        if let Some(held) = self
            .lane_turns
            .get_mut(&(turn.to_string(), lane.to_string()))
        {
            for kept in held.steps.iter_mut().chain(held.shown.iter_mut()) {
                if crate::trajectory::step_id(kept) == id {
                    *kept = step.clone();
                }
            }
        }
    }

    /// The steps the console read for the running turn, run by run, in the
    /// order of its runs: the calls before the window of its live steps.
    pub(super) fn read_steps_of_running_turn(&self) -> Vec<&StepDto> {
        let Some(turn) = self
            .turns()
            .iter()
            .rev()
            .find(|turn| turn.state == ariadne_api::trajectory::TurnState::Running)
        else {
            return Vec::new();
        };
        turn.segments
            .iter()
            .filter_map(|segment| match segment {
                TurnSegmentDto::Run(run) => self.runs.get(&Self::run_item(turn, run)),
                _ => None,
            })
            .filter_map(|read| read.result.as_ref().ok())
            .flatten()
            .chain(self.loaded.get(&turn.id).into_iter().flatten())
            .collect()
    }

    pub(super) fn run_item(turn: &TurnDto, run: &RunSegmentDto) -> Item {
        Item::Run {
            turn: turn.id.clone(),
            lane: turn.lane.clone(),
            first: run.id.clone(),
        }
    }

    pub(super) fn want_run(&self, turn: &TurnDto, run: &RunSegmentDto) -> bool {
        let item = Self::run_item(turn, run);
        self.open.contains(&item)
            // A run with a message or a question is read once it shows. A
            // run with a failed call is not: a closed run shows its handle only.
            || ((run.messages > 0 || run.questions > 0)
                && run.failed == 0
                && self.visible_runs.borrow().contains(&item))
    }

    pub(super) fn settle_runs(&mut self) {
        let mut wanted = Vec::new();
        for turn in self.turns().iter().chain(self.lane_turns.values()) {
            for segment in &turn.segments {
                if let TurnSegmentDto::Run(run) = segment
                    && self.want_run(turn, run)
                {
                    let item = Self::run_item(turn, run);
                    if self.asked_runs.get(&item) != Some(run) {
                        wanted.push((item, run.clone()));
                    }
                }
            }
        }
        for (item, run) in wanted {
            self.asked_runs.insert(item.clone(), run.clone());
            self.run_loads.push_back((item, run));
        }
    }

    /// The steps of a run, in the order the daemon gave them. A run holds
    /// the steps from its first to the one before its `before` step. Step ids
    /// do not sort by time, so only the place of a step in the lane decides.
    pub(super) fn run_steps<'a>(
        &'a self,
        turn: &'a TurnDto,
        run: &RunSegmentDto,
    ) -> Vec<&'a StepDto> {
        let read: Vec<&StepDto> = self
            .runs
            .get(&Self::run_item(turn, run))
            .and_then(|read| read.result.as_ref().ok())
            .map(|steps| steps.iter().collect())
            .unwrap_or_default();
        let mut steps = within(read, run);
        let lane: Vec<&StepDto> = turn
            .steps
            .iter()
            .filter(|step| lane_of(step) == turn.lane)
            .collect();
        let previous = turn
            .segments
            .iter()
            .position(|segment| matches!(segment, TurnSegmentDto::Run(held) if held.id == run.id))
            .and_then(|at| at.checked_sub(1))
            .and_then(|at| match &turn.segments[at] {
                TurnSegmentDto::Message { id } | TurnSegmentDto::Question { id } => {
                    Some(id.as_str())
                }
                TurnSegmentDto::Run(_) => None,
            });
        let known: Vec<_> = lane
            .iter()
            .copied()
            .chain(turn.shown.iter())
            .chain(steps.iter().copied())
            .collect();
        let place = |id: &str| {
            known
                .iter()
                .find(|step| crate::trajectory::step_id(step) == id)
                .and_then(|step| step.place())
        };
        let start = place(&run.id)
            .or_else(|| previous.and_then(place).map(|p| p + 1))
            .or_else(|| previous.is_none().then_some(0));
        let end = run.before.as_deref().and_then(place);
        if let Some(start) = start
            && (run.before.is_none() || end.is_some())
            && known.iter().all(|step| step.place().is_some())
        {
            let mut ordered = std::collections::BTreeMap::new();
            for step in steps.iter().copied().chain(lane.iter().copied()) {
                let p = step.place().expect("known places");
                if p >= start && end.is_none_or(|end| p < end) {
                    ordered.insert(p, step);
                }
            }
            return ordered.into_values().collect();
        }
        // A running turn appends a step that its snapshot lacks, so a late
        // update of an older tool lands at the tail. A step that another run
        // of this lane has read in its own range belongs to that run.
        let elsewhere = |id: &str| {
            turn.segments.iter().any(|segment| {
                let TurnSegmentDto::Run(other) = segment else {
                    return false;
                };
                other.id != run.id
                    && self
                        .runs
                        .get(&Self::run_item(turn, other))
                        .and_then(|read| read.result.as_ref().ok())
                        .is_some_and(|read| {
                            within(read.iter().collect(), other)
                                .iter()
                                .any(|step| crate::trajectory::step_id(step) == id)
                        })
            })
        };
        let mut anchor = None;
        for live in within_live(lane, run, previous) {
            let id = crate::trajectory::step_id(live);
            let held = steps
                .iter()
                .any(|held| crate::trajectory::step_id(held) == id);
            if !held && elsewhere(id) {
                continue;
            }
            match steps
                .iter()
                .position(|held| crate::trajectory::step_id(held) == id)
            {
                Some(at) => {
                    steps[at] = live;
                    anchor = Some(at);
                }
                None => match anchor {
                    Some(at) => {
                        steps.insert(at + 1, live);
                        anchor = Some(at + 1);
                    }
                    None => {
                        steps.push(live);
                        anchor = Some(steps.len() - 1);
                    }
                },
            }
        }
        steps
    }
}

/// The steps of `run` in a read of the lane: from the step that opens it to
/// the one before its `before` step.
fn within<'a>(steps: Vec<&'a StepDto>, run: &RunSegmentDto) -> Vec<&'a StepDto> {
    let place = |id: &str| {
        steps
            .iter()
            .position(|step| crate::trajectory::step_id(step) == id)
    };
    let start = place(&run.id).unwrap_or(0);
    let end = match run.before.as_deref().and_then(place) {
        Some(end) if end >= start => end,
        _ => steps.len(),
    };
    steps[start..end].to_vec()
}

/// The live steps of `run`. They are the tail of the turn, so a run that
/// opens before them takes the steps after the segment that precedes it.
fn within_live<'a>(
    steps: Vec<&'a StepDto>,
    run: &RunSegmentDto,
    previous: Option<&str>,
) -> Vec<&'a StepDto> {
    let place = |id: &str| {
        steps
            .iter()
            .position(|step| crate::trajectory::step_id(step) == id)
    };
    let start = match (place(&run.id), previous.and_then(place)) {
        (Some(start), _) => start,
        (None, Some(before)) => before + 1,
        (None, None) => 0,
    };
    let end = match run.before.as_deref() {
        None => steps.len(),
        Some(before) => match place(before) {
            Some(end) => end,
            // The step that ends the run is outside the live tail, and so is
            // the run, unless it opens inside the tail.
            None if place(&run.id).is_some() => steps.len(),
            None => return Vec::new(),
        },
    };
    steps[start.min(end)..end].to_vec()
}
