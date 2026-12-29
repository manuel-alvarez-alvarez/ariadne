//! The reads of the host under way. The loop takes keys, clicks and frames
//! while they run, and each read that ends is one event of the loop.

use std::collections::HashMap;

use futures_util::future::BoxFuture;
use futures_util::stream::FuturesUnordered;

use ariadne_api::sessions::QuestionDto;
use ariadne_api::trajectory::{StepDto, ToolCallDetailDto, TurnDto};

use super::{App, Host, Item, Lane, LoginReport, runs};
use crate::trajectory::step_id;

/// What one read of the host gave back, and what it was asked for.
pub(super) enum Read {
    Run(Item, Result<Vec<StepDto>, String>),
    Steps(String, Result<Vec<StepDto>, String>),
    /// The header of a lane, or its steps where the host reads no header.
    Lane(Lane, Result<LaneRead, String>),
    Detail(String, bool, Box<Result<ToolCallDetailDto, String>>),
    Questions(Result<Vec<QuestionDto>, String>),
    /// The paths of the `@` completion.
    Files(Result<Vec<String>, String>),
    LoginReport(Result<Option<LoginReport>, String>),
}

pub(super) enum LaneRead {
    Turn(Box<TurnDto>),
    Steps(Vec<StepDto>),
}

/// What a read is for. A read is taken only while it is the newest read
/// for its place.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum Asked {
    Run(Item),
    Steps(String),
    Lane(Lane),
    Detail(String, bool),
    Questions,
    Files,
    LoginReport,
}

impl Read {
    fn asked(&self) -> Asked {
        match self {
            Read::Run(item, _) => Asked::Run(item.clone()),
            Read::Steps(turn, _) => Asked::Steps(turn.clone()),
            Read::Lane(lane, _) => Asked::Lane(lane.clone()),
            Read::Detail(step, raw, _) => Asked::Detail(step.clone(), *raw),
            Read::Questions(_) => Asked::Questions,
            Read::Files(_) => Asked::Files,
            Read::LoginReport(_) => Asked::LoginReport,
        }
    }
}

/// The reads under way, each with its number.
pub(super) struct Reads<'a> {
    under_way: FuturesUnordered<BoxFuture<'a, (u64, Read)>>,
    /// The number of the newest read of each place.
    newest: HashMap<Asked, u64>,
    next: u64,
}

impl<'a> Reads<'a> {
    pub(super) fn new() -> Self {
        Self {
            under_way: FuturesUnordered::new(),
            newest: HashMap::new(),
            next: 0,
        }
    }

    pub(super) fn under_way(&mut self) -> &mut FuturesUnordered<BoxFuture<'a, (u64, Read)>> {
        &mut self.under_way
    }

    /// Start a read of each thing `app` asks the host for.
    pub(super) fn start<H: Host + Sync>(&mut self, app: &mut App, host: &'a H) {
        while let Some((item, run)) = app.run_loads.pop_front() {
            let Item::Run { turn, lane, .. } = &item else {
                continue;
            };
            let (turn, lane) = (turn.clone(), lane.clone());
            self.push(Asked::Run(item.clone()), async move {
                Read::Run(item, read_run(host, &turn, &lane, &run).await)
            });
        }
        while let Some(turn) = app.next_load() {
            self.push(Asked::Steps(turn.clone()), async move {
                let steps = host.steps(&turn).await;
                Read::Steps(turn, steps)
            });
        }
        while let Some(lane) = app.next_lane() {
            self.push(Asked::Lane(lane.clone()), async move {
                // A host that cannot read the header gives the steps of the
                // lane, and one that cannot read them leaves the subagent
                // with the live steps the view holds.
                let read = match host.lane_turn(&lane.0, &lane.1).await {
                    Ok(Some(turn)) => Ok(LaneRead::Turn(Box::new(turn))),
                    Ok(None) => Ok(LaneRead::Steps(
                        host.subagent_steps(&lane.0, &lane.1)
                            .await
                            .unwrap_or_default(),
                    )),
                    Err(reason) => Err(reason),
                };
                Read::Lane(lane, read)
            });
        }
        while let Some((step, raw)) = app.next_detail() {
            self.push(Asked::Detail(step.clone(), raw), async move {
                let detail = host.detail(&step, raw).await;
                Read::Detail(step, raw, Box::new(detail))
            });
        }
        if app.wants_questions() {
            self.push(Asked::Questions, async move {
                Read::Questions(host.questions().await)
            });
        }
        if let Some(query) = app.wants_files() {
            self.push(Asked::Files, async move {
                Read::Files(host.files(&query).await)
            });
        }
        if app.wants_login_report() {
            self.push(Asked::LoginReport, async move {
                Read::LoginReport(host.login_report().await)
            });
        }
    }

    fn push(&mut self, asked: Asked, read: impl std::future::Future<Output = Read> + Send + 'a) {
        let number = self.next;
        self.next += 1;
        self.newest.insert(asked, number);
        self.under_way
            .push(Box::pin(async move { (number, read.await) }));
    }

    /// The read numbered `number` ended. `None` where a newer read of its
    /// place started after it, or a reconnect came after it.
    pub(super) fn ended(&mut self, number: u64, read: Read) -> Option<Read> {
        let asked = read.asked();
        (self.newest.get(&asked) == Some(&number)).then(|| {
            self.newest.remove(&asked);
            read
        })
    }

    /// A snapshot replaced the view, and the console asks again for the
    /// runs, the lanes and the questions it read before it. The steps of a
    /// closed turn and a detail stay what they were.
    pub(super) fn reconnected(&mut self) {
        self.newest.retain(|asked, _| {
            matches!(
                asked,
                Asked::Steps(_) | Asked::Detail(..) | Asked::LoginReport
            )
        });
    }
}

/// The steps of `run`: the pages of its lane before its `before` cursor,
/// back to the page that holds its first step.
async fn read_run<H: Host>(
    host: &H,
    turn: &str,
    lane: &str,
    run: &ariadne_api::trajectory::RunSegmentDto,
) -> Result<Vec<StepDto>, String> {
    let mut before = run.before.clone();
    let mut steps = Vec::new();
    loop {
        let page = host.step_page(turn, before.clone(), lane, 200).await?;
        let first = page.steps.first().map(|step| step_id(step).to_string());
        // The page ends at the step before `before`, so the run opens in it
        // where its first step is there.
        let opens = page.steps.iter().position(|step| step_id(step) == run.id);
        let reached = opens.is_some() || first.is_none();
        let earlier = page.earlier_steps;
        let mut page = page.steps;
        steps.splice(0..0, page.split_off(opens.unwrap_or(0)));
        if reached || earlier == 0 {
            return Ok(steps);
        }
        if first == before {
            return Err("the steps cursor did not advance".to_string());
        }
        before = first;
    }
}

impl App {
    /// Take what a read of the host gave back.
    pub(super) fn took(&mut self, read: Read) {
        match read {
            Read::Run(item, result) => {
                self.runs.insert(item, runs::Read { result });
            }
            Read::Steps(turn, Ok(steps)) => self.steps_read(turn, steps),
            Read::Steps(_, Err(reason)) => self.failed(&reason),
            Read::Lane(lane, Ok(LaneRead::Turn(mut turn))) => {
                turn.lane = lane.1.clone();
                self.lane_turns.insert(lane.clone(), *turn);
                self.lane_arrived(&lane);
                self.settle_runs();
            }
            Read::Lane(lane, Ok(LaneRead::Steps(steps))) => self.lane_read(lane, steps),
            Read::Lane(_, Err(reason)) => self.failed(&reason),
            Read::Detail(step, raw, detail) => self.detail_read(step, raw, *detail),
            Read::Questions(Ok(questions)) => self.questions_read(questions),
            Read::LoginReport(report) => self.login_report_read(report),
            Read::Files(Ok(paths)) => {
                self.files = Some(paths);
                self.suggested = 0;
                self.scrolled.set(0);
            }
            Read::Files(Err(reason)) => self.say(&reason),
            Read::Questions(Err(reason)) => {
                self.question_failures += 1;
                self.asked_questions.clear();
                self.failed(&reason);
            }
        }
    }
}
