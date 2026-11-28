//! Reads of the runs in a lane. Each read starts at the run's page cursor.

use ariadne_api::trajectory::{RunSegmentDto, StepDto, TurnDto, TurnSegmentDto};

use super::{App, Item, lane_of};

pub(super) struct Read {
    pub result: Result<Vec<StepDto>, String>,
}

impl App {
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
            || ((run.messages > 0 || run.questions > 0)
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

    pub(super) fn run_steps<'a>(
        &'a self,
        turn: &'a TurnDto,
        run: &RunSegmentDto,
    ) -> Vec<&'a StepDto> {
        let mut steps: Vec<&StepDto> = self
            .runs
            .get(&Self::run_item(turn, run))
            .and_then(|read| read.result.as_ref().ok())
            .map(|steps| steps.iter().collect())
            .unwrap_or_default();
        for live in turn.steps.iter().filter(|step| {
            let id = crate::trajectory::step_id(step);
            lane_of(step) == turn.lane
                && id >= run.id.as_str()
                && run.before.as_deref().is_none_or(|before| id < before)
        }) {
            if let Some(held) = steps
                .iter_mut()
                .find(|held| crate::trajectory::step_id(held) == crate::trajectory::step_id(live))
            {
                *held = live;
            } else {
                steps.push(live);
            }
        }
        steps.retain(|step| {
            let id = crate::trajectory::step_id(step);
            id >= run.id.as_str() && run.before.as_deref().is_none_or(|before| id < before)
        });
        steps.sort_by(|a, b| crate::trajectory::step_id(a).cmp(crate::trajectory::step_id(b)));
        steps
    }
}
