//! The load of this daemon's own machine, and the hold it puts on new work
//! (hosts).
//!
//! The daemon samples its machine at each host check: CPU use, the 1-minute
//! load per logical core, memory used from the available memory, swap used, and
//! the free and total space of the volume that holds the Ariadne home. Each
//! metric gets a level against the global host limits. A CPU hold starts on
//! the mean of the samples of the last 30 seconds, since a build uses every
//! core for some seconds. The other holds start on one sample. A metric at `hold`
//! leaves it only after it stays below its hold level for the settle time,
//! so a load that moves about its limit does not start and stop work again
//! and again. While the worst level is `hold`, the scheduler starts no new
//! task and no next column (scheduler-attention-and-watchdogs).
//!
//! It also keeps when the daemon last started an agent, for the pacing of the
//! starts, and the limit on the agents at work
//! (scheduler-attention-and-watchdogs, "Starts that are paced", "Agents at
//! work").

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use ariadne_api::hosts::{
    HostLimitDto, HostLimitsDto, HostPressureDto, HostStatsDto, PressureLevel,
};
use tokio::sync::watch;
use tokio::time::Instant;

/// The latest sample of this daemon's machine, its pressure, and whether it
/// holds new work. One for each daemon, shared by every clone of its
/// [`crate::config::Config`].
pub struct HostLoad {
    state: Mutex<State>,
    /// Whether the machine holds new work: what the scheduler wakes on.
    held: watch::Sender<bool>,
    /// The number of samples so far: what paced work wakes on.
    samples: watch::Sender<u64>,
}

impl Default for HostLoad {
    fn default() -> Self {
        Self {
            state: Mutex::default(),
            held: watch::Sender::new(false),
            samples: watch::Sender::new(0),
        }
    }
}

impl std::fmt::Debug for HostLoad {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HostLoad").finish_non_exhaustive()
    }
}

#[derive(Default)]
struct State {
    stats: Option<HostStatsDto>,
    pressure: Option<HostPressureDto>,
    settle: Settle,
    cpu_window: CpuWindow,
    /// When the latest sample was recorded.
    sampled_at: Option<Instant>,
    /// When the daemon last started an agent for a task or a request.
    started_at: Option<Instant>,
}

/// What the next start waits for after the last one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Pace {
    /// The settle interval, which ends then.
    Interval(Instant),
    /// A load sample newer than the last start.
    Sample,
}

/// How much of the latest CPU use a CPU hold starts on.
const CPU_WINDOW: Duration = Duration::from_secs(30);

/// The time the first sample of a daemon stands for: one sample interval.
/// Its own reading is far shorter, but with that six samples cover less
/// than [`CPU_WINDOW`].
const CPU_FIRST_SPAN: Duration = Duration::from_secs(5);

/// One CPU sample of the window.
struct CpuSample {
    at: Instant,
    /// The time since the sample before it, which its use is measured over.
    span: Duration,
    percent: f64,
}

/// The CPU samples of the last [`CPU_WINDOW`].
#[derive(Default)]
struct CpuWindow(VecDeque<CpuSample>);

impl CpuWindow {
    /// Add the sample of `now`. Answers the mean of the window, or `None`
    /// while it cannot start a hold: the samples do not cover it yet, or
    /// this one is alone in it.
    fn push(&mut self, now: Instant, percent: f64) -> Option<f64> {
        let span = self
            .0
            .back()
            .map_or(CPU_FIRST_SPAN, |last| now.duration_since(last.at));
        self.0.push_back(CpuSample {
            at: now,
            span,
            percent,
        });
        while self
            .0
            .front()
            .is_some_and(|sample| now.duration_since(sample.at) >= CPU_WINDOW)
        {
            self.0.pop_front();
        }
        let covered: Duration = self.0.iter().map(|sample| sample.span).sum();
        (self.0.len() > 1 && covered >= CPU_WINDOW)
            .then(|| self.0.iter().map(|sample| sample.percent).sum::<f64>() / self.0.len() as f64)
    }
}

/// The settle state of each metric, in the order of [`metrics`].
type Settle = [Holding; 5];

/// Whether one metric is at `hold`, and since when it is below its hold
/// level while it still is.
#[derive(Debug, Default, Clone, Copy)]
struct Holding {
    held: bool,
    below_since: Option<Instant>,
}

impl HostLoad {
    /// The latest sample and its pressure. Both are `None` before the first
    /// sample.
    pub fn latest(&self) -> (Option<HostStatsDto>, Option<HostPressureDto>) {
        let state = self.state.lock().unwrap();
        (state.stats.clone(), state.pressure)
    }

    /// The metrics that hold the machine, with their values, for example
    /// "memory 92 %". `None` while it holds no work.
    pub fn held_reason(&self) -> Option<String> {
        let state = self.state.lock().unwrap();
        held_reason(state.stats.as_ref(), state.pressure.as_ref())
    }

    /// Follow whether the machine holds new work.
    pub(crate) fn subscribe(&self) -> watch::Receiver<bool> {
        self.held.subscribe()
    }

    /// Follow the samples as they are recorded.
    pub(crate) fn subscribe_samples(&self) -> watch::Receiver<u64> {
        self.samples.subscribe()
    }

    /// The daemon started an agent for a task or a request at `now`.
    pub(crate) fn agent_started(&self, now: Instant) {
        self.state.lock().unwrap().started_at = Some(now);
    }

    /// What the next start waits for at `now`, with `settle` between two
    /// starts. `None` where it waits for nothing. A machine that nothing
    /// samples has no newer sample to wait for, so it paces nothing.
    pub(crate) fn pace(&self, settle: Duration, now: Instant) -> Option<Pace> {
        let state = self.state.lock().unwrap();
        let (sampled, started) = (state.sampled_at?, state.started_at?);
        let ends = started + settle;
        if now < ends {
            Some(Pace::Interval(ends))
        } else if sampled <= started {
            Some(Pace::Sample)
        } else {
            None
        }
    }

    /// The most agents at work on this machine, with `set` from the
    /// settings: 0 is no limit, and `None` follows the cores of the latest
    /// sample. `None` where there is no limit.
    pub(crate) fn agent_limit(&self, set: Option<u32>) -> Option<usize> {
        let limit = match set {
            Some(0) => return None,
            Some(limit) => limit,
            None => default_agent_limit(self.state.lock().unwrap().stats.as_ref()?.cores),
        };
        Some(limit as usize)
    }

    /// Keep `stats` as the latest sample, with its pressure against `limits`
    /// at `now`. A CPU hold starts on the mean of the CPU use of the last
    /// [`CPU_WINDOW`], and any other hold on this sample. A metric at `hold` stays there until it has been below its
    /// hold level for `settle`. Answers whether the stats, the pressure or
    /// the hold changed.
    pub fn record(
        &self,
        stats: HostStatsDto,
        limits: &HostLimitsDto,
        settle: Duration,
        now: Instant,
    ) -> bool {
        let changed = {
            let mut state = self.state.lock().unwrap();
            let before = state.settle;
            let cpu_mean = state.cpu_window.push(now, stats.cpu_percent);
            let pressure = pressure(&stats, cpu_mean, limits, &mut state.settle, settle, now);
            log_holds(&stats, cpu_mean, limits, &before, &state.settle);
            let changed = state.stats.as_ref() != Some(&stats) || state.pressure != Some(pressure);
            state.stats = Some(stats);
            state.pressure = Some(pressure);
            state.sampled_at = Some(now);
            changed
        };
        let held = self.held_reason().is_some();
        self.held
            .send_if_modified(|was| std::mem::replace(was, held) != held);
        self.samples.send_modify(|samples| *samples += 1);
        changed
    }
}

/// [`HostPressureDto::held_reason`] where there is a sample.
pub(crate) fn held_reason(
    stats: Option<&HostStatsDto>,
    pressure: Option<&HostPressureDto>,
) -> Option<String> {
    pressure?.held_reason(stats?)
}

/// The text a task carries while it waits on a held host.
pub(crate) fn waiting_reason(held: &str) -> String {
    format!("Waiting: host {} is over capacity ({held})", machine_name())
}

/// The text a task carries while it waits for the pacing of the starts.
pub(crate) fn paced_reason() -> String {
    format!(
        "Waiting: host {} starts one agent at a time",
        machine_name()
    )
}

/// The text a task carries while the host has `limit` agents at work.
pub(crate) fn limit_reason(limit: usize) -> String {
    format!(
        "Waiting: host {} is at its agent limit ({limit})",
        machine_name()
    )
}

/// The agent limit of a machine with `cores` logical cores: half of them,
/// and at least 2, so a small machine still runs two tasks side by side.
fn default_agent_limit(cores: u32) -> u32 {
    (cores / 2).max(2)
}

/// The short name of this machine, as `hostname -s` gives it.
fn machine_name() -> &'static str {
    static NAME: OnceLock<String> = OnceLock::new();
    NAME.get_or_init(|| {
        sysinfo::System::host_name()
            .ok()
            .and_then(|name| name.split('.').next().map(str::to_string))
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| "local".into())
    })
}

/// Which values of a metric reach one of its levels.
#[derive(Clone, Copy)]
enum Reach {
    /// A value at or over the level.
    AtOrOver,
    /// A value over the level.
    Over,
    /// A value under the level.
    Under,
}

impl Reach {
    fn reaches(self, value: f64, level: Option<f64>) -> bool {
        level.is_some_and(|level| match self {
            Self::AtOrOver => value >= level,
            Self::Over => value > level,
            Self::Under => value < level,
        })
    }
}

/// A gibibyte, the unit of the swap and disk limits.
const GIB: u64 = 1024 * 1024 * 1024;

/// Each metric of `stats` with its limits and which values reach them, in
/// the order of the fields of [`HostPressureDto`] after `level`.
fn metrics(stats: &HostStatsDto, limits: &HostLimitsDto) -> [(f64, HostLimitDto, Reach); 5] {
    let gb = |bytes: u64| bytes as f64 / GIB as f64;
    [
        (stats.cpu_percent, limits.cpu_percent, Reach::AtOrOver),
        (stats.load_per_core, limits.load_per_core, Reach::AtOrOver),
        (
            stats.memory_used_percent,
            limits.memory_percent,
            Reach::AtOrOver,
        ),
        (gb(stats.swap_used_bytes), limits.swap_used_gb, Reach::Over),
        (gb(stats.disk_free_bytes), limits.disk_free_gb, Reach::Under),
    ]
}

/// Where the CPU use is in [`metrics`].
const CPU: usize = 0;

/// The settings key of each metric, in the order of [`metrics`].
const METRICS: [&str; 5] = [
    "cpu_percent",
    "load_per_core",
    "memory_percent",
    "swap_used_gb",
    "disk_free_gb",
];

/// Log each metric whose hold started or lifted with this sample. A CPU hold
/// that starts gives the mean it started on.
fn log_holds(
    stats: &HostStatsDto,
    cpu_mean: Option<f64>,
    limits: &HostLimitsDto,
    before: &Settle,
    after: &Settle,
) {
    for (index, (value, limit, _)) in metrics(stats, limits).into_iter().enumerate() {
        let (metric, hold) = (METRICS[index], limit.hold);
        match (before[index].held, after[index].held) {
            (false, true) => {
                let value = cpu_mean.filter(|_| index == CPU).unwrap_or(value);
                tracing::warn!(metric, value, ?hold, "the host hold started");
            }
            (true, false) => {
                tracing::info!(metric, value, ?hold, "the host hold lifted");
            }
            _ => {}
        }
    }
}

/// The level of each metric of `stats` against `limits` at `now`, with the
/// settle time of a metric that leaves `hold` kept in `held`. A CPU hold
/// starts on `cpu_mean`, the mean of [`CpuWindow::push`].
fn pressure(
    stats: &HostStatsDto,
    cpu_mean: Option<f64>,
    limits: &HostLimitsDto,
    held: &mut Settle,
    settle: Duration,
    now: Instant,
) -> HostPressureDto {
    let mut levels = [PressureLevel::Ok; 5];
    for (index, (value, limit, reach)) in metrics(stats, limits).into_iter().enumerate() {
        let holding = &mut held[index];
        let start = match index {
            CPU => cpu_mean,
            _ => Some(value),
        };
        let starts = start.is_some_and(|start| reach.reaches(start, limit.hold));
        // A held metric stays on its latest sample, also for the CPU.
        if (holding.held && reach.reaches(value, limit.hold)) || (!holding.held && starts) {
            *holding = Holding {
                held: true,
                below_since: None,
            };
        } else if holding.held {
            let since = *holding.below_since.get_or_insert(now);
            if now.duration_since(since) >= settle {
                *holding = Holding::default();
            }
        }
        levels[index] = if holding.held {
            PressureLevel::Hold
        } else if reach.reaches(value, limit.warn) {
            PressureLevel::Warn
        } else {
            PressureLevel::Ok
        };
    }
    let [cpu, load, memory, swap, disk] = levels;
    HostPressureDto {
        level: levels.into_iter().max().unwrap_or_default(),
        cpu,
        load,
        memory,
        swap,
        disk,
    }
}

/// The CPU counters of a machine. Each read gives the CPU use since the
/// read before it, or since boot for the first read.
pub(crate) trait CpuCounters: Send {
    /// Read the counters again.
    fn read(&mut self);
    /// The CPU use in percent between the last two reads.
    fn percent(&self) -> f64;
    /// The logical cores the counters cover, or 0 where unknown.
    fn cores(&self) -> usize;
}

impl CpuCounters for sysinfo::System {
    fn read(&mut self) {
        self.refresh_cpu_usage();
    }

    fn percent(&self) -> f64 {
        f64::from(self.global_cpu_usage())
    }

    fn cores(&self) -> usize {
        self.cpus().len()
    }
}

/// What samples this machine: CPU counters kept from one sample to the
/// next, since CPU use is the difference between two reads of them.
pub(crate) struct Sampler {
    cpu: Option<Box<dyn CpuCounters>>,
    system: Option<sysinfo::System>,
    root: PathBuf,
    /// When the baseline CPU read was taken, until the first sample.
    baseline: Option<std::time::Instant>,
}

impl Sampler {
    /// A sampler of this machine, with the disk of the volume of `root`.
    pub(crate) fn new(root: &Path) -> Self {
        let cpu = sysinfo::System::new()
            .ok()
            .map(|system| Box::new(system) as Box<dyn CpuCounters>);
        Self::with_cpu(root, cpu)
    }

    /// A sampler that reads `cpu`. It reads the counters once as the
    /// baseline of the first sample, so that sample is not the use since
    /// boot.
    fn with_cpu(root: &Path, mut cpu: Option<Box<dyn CpuCounters>>) -> Self {
        if let Some(cpu) = cpu.as_mut() {
            cpu.read();
        }
        Self {
            cpu,
            system: sysinfo::System::new().ok(),
            root: root.to_path_buf(),
            baseline: Some(std::time::Instant::now()),
        }
    }

    /// One sample. It blocks: run it off the async runtime. The first one
    /// waits until the baseline is sysinfo's minimum CPU interval old.
    pub(crate) fn sample(&mut self) -> HostStatsDto {
        if let Some(baseline) = self.baseline.take() {
            std::thread::sleep(
                sysinfo::MINIMUM_CPU_UPDATE_INTERVAL.saturating_sub(baseline.elapsed()),
            );
        }
        let (cpu_percent, cpus) = match self.cpu.as_mut() {
            Some(cpu) => {
                cpu.read();
                (cpu.percent(), cpu.cores())
            }
            None => (0.0, 0),
        };
        let (memory_total, memory_available, swap_used) = match self.system.as_mut() {
            Some(system) => {
                system.refresh_memory();
                (
                    system.total_memory(),
                    system.available_memory(),
                    system.used_swap(),
                )
            }
            None => (0, 0, 0),
        };
        let cores = match cpus {
            0 => std::thread::available_parallelism().map_or(1, usize::from),
            cpus => cpus,
        };
        let load = sysinfo::System::load_average().map_or(0.0, |load| load.one);
        let (disk_free, disk_total) = rustix::fs::statvfs(&self.root).map_or((0, 0), |disk| {
            (
                disk.f_bavail.saturating_mul(disk.f_frsize),
                disk.f_blocks.saturating_mul(disk.f_frsize),
            )
        });
        let memory_used_percent = match memory_total {
            0 => 0.0,
            total => 100.0 * total.saturating_sub(memory_available) as f64 / total as f64,
        };
        HostStatsDto {
            sampled_at: chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
            cpu_percent,
            load_per_core: load / cores as f64,
            cores: u32::try_from(cores).unwrap_or(u32::MAX),
            memory_used_percent,
            memory_total_bytes: memory_total,
            memory_available_bytes: memory_available,
            swap_used_bytes: swap_used,
            disk_free_bytes: disk_free,
            disk_total_bytes: disk_total,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A sample whose load per core is 5.0: the default levels do not check
    /// the load, so it never moves a level.
    fn stats(memory: f64, cpu: f64, disk_free_gb: u64, swap_gb: u64) -> HostStatsDto {
        HostStatsDto {
            sampled_at: "2026-11-29T10:00:00Z".into(),
            cpu_percent: cpu,
            load_per_core: 5.0,
            cores: 8,
            memory_used_percent: memory,
            memory_total_bytes: 16 * GIB,
            memory_available_bytes: 2 * GIB,
            swap_used_bytes: swap_gb * GIB,
            disk_free_bytes: disk_free_gb * GIB,
            disk_total_bytes: 500 * GIB,
        }
    }

    fn levels(stats: &HostStatsDto) -> HostPressureDto {
        pressure(
            stats,
            Some(stats.cpu_percent),
            &HostLimitsDto::default(),
            &mut Settle::default(),
            Duration::ZERO,
            Instant::now(),
        )
    }

    /// The default warn levels: memory 85 %, CPU 80 %, disk free under
    /// 20 GB and swap over 1 GB. The load has none, so 5.0 per core is `ok`.
    #[test]
    fn the_default_warn_levels_are_memory_85_cpu_80_disk_20_gb_and_swap_1_gb() {
        use PressureLevel::{Ok, Warn};
        let calm = levels(&stats(84.0, 79.9, 21, 0));
        assert_eq!(
            [
                calm.level,
                calm.cpu,
                calm.load,
                calm.memory,
                calm.swap,
                calm.disk
            ],
            [Ok; 6]
        );
        let warned = levels(&stats(85.0, 80.0, 19, 2));
        assert_eq!(
            [
                warned.level,
                warned.cpu,
                warned.load,
                warned.memory,
                warned.swap,
                warned.disk
            ],
            [Warn, Warn, Ok, Warn, Warn, Warn]
        );
    }

    /// Swap warns only over 1 GB: exactly 1 GB is `ok`, and one byte more
    /// warns.
    #[test]
    fn swap_warns_only_over_1_gb() {
        let mut at = stats(50.0, 30.0, 100, 1);
        assert_eq!(levels(&at).swap, PressureLevel::Ok);
        at.swap_used_bytes += 1;
        assert_eq!(levels(&at).swap, PressureLevel::Warn);
    }

    /// The default hold levels: memory 95 %, CPU 90 % and disk free under
    /// 5 GB. Swap has no hold level, so 64 GB of it warns only. The load has
    /// no hold level, so 5.0 per core holds nothing.
    #[test]
    fn the_default_hold_levels_are_memory_95_cpu_90_and_disk_5_gb() {
        use PressureLevel::{Hold, Ok, Warn};
        let memory = levels(&stats(95.0, 30.0, 100, 64));
        assert_eq!(
            (
                memory.level,
                memory.memory,
                memory.swap,
                memory.cpu,
                memory.load
            ),
            (Hold, Hold, Warn, Ok, Ok)
        );
        let cpu = levels(&stats(50.0, 90.0, 100, 0));
        assert_eq!((cpu.level, cpu.cpu, cpu.load), (Hold, Hold, Ok));
        assert_eq!(
            cpu.held_reason(&stats(50.0, 93.4, 100, 0)).as_deref(),
            Some("cpu 93 %")
        );
        let busy = levels(&stats(50.0, 89.9, 100, 0));
        assert_eq!((busy.level, busy.cpu), (Warn, Warn));
        let disk = levels(&stats(50.0, 30.0, 4, 0));
        assert_eq!((disk.level, disk.disk), (Hold, Hold));
        assert_eq!(
            disk.held_reason(&stats(50.0, 30.0, 4, 0)).as_deref(),
            Some("disk 4.0 GB free")
        );
        assert_eq!(
            memory.held_reason(&stats(96.0, 30.0, 100, 64)).as_deref(),
            Some("memory 96 %")
        );
    }

    /// A metric leaves `hold` only once it has stayed below its hold level
    /// for the settle time. A return over the level starts the wait again.
    #[test]
    fn a_metric_leaves_hold_only_after_the_settle_time_below_its_level() {
        let load = HostLoad::default();
        let limits = HostLimitsDto::default();
        let settle = Duration::from_secs(60);
        let start = Instant::now();
        let at = |secs: u64| start + Duration::from_secs(secs);
        let held = load.subscribe();

        assert!(load.record(stats(95.0, 30.0, 100, 0), &limits, settle, at(0)));
        assert_eq!(load.held_reason().as_deref(), Some("memory 95 %"));
        assert!(*held.borrow());

        load.record(stats(70.0, 30.0, 100, 0), &limits, settle, at(10));
        assert_eq!(load.latest().1.unwrap().memory, PressureLevel::Hold);
        load.record(stats(95.0, 30.0, 100, 0), &limits, settle, at(50));
        load.record(stats(70.0, 30.0, 100, 0), &limits, settle, at(60));
        load.record(stats(70.0, 30.0, 100, 0), &limits, settle, at(119));
        assert_eq!(
            load.held_reason().as_deref(),
            Some("memory 70 %"),
            "the wait started again at 60 s"
        );

        load.record(stats(70.0, 30.0, 100, 0), &limits, settle, at(120));
        let pressure = load.latest().1.unwrap();
        assert_eq!(
            (pressure.level, pressure.memory),
            (PressureLevel::Ok, PressureLevel::Ok)
        );
        assert_eq!(load.held_reason(), None);
        assert!(!*held.borrow());
    }

    /// The holds that start when `cpu` is replayed, one sample each 5 s, on
    /// the default limits.
    fn replayed_holds(cpu: &[f64]) -> usize {
        let load = HostLoad::default();
        let start = Instant::now();
        let mut holds = 0;
        for (index, cpu) in (0..).zip(cpu) {
            let was = load.held_reason().is_some();
            load.record(
                stats(50.0, *cpu, 100, 0),
                &HostLimitsDto::default(),
                Duration::from_secs(60),
                start + Duration::from_secs(5 * index),
            );
            holds += usize::from(!was && load.held_reason().is_some());
        }
        holds
    }

    /// A CPU hold starts on the mean of 30 s: one sample at 100 % among five
    /// at 20 % starts none, wherever it comes, and six at 95 % start one.
    #[test]
    fn a_cpu_hold_starts_on_the_mean_of_30_seconds_not_on_one_sample() {
        for spike in 0..6 {
            let mut cpu = [20.0; 6];
            cpu[spike] = 100.0;
            assert_eq!(replayed_holds(&cpu), 0, "the spike is sample {spike}");
        }
        assert_eq!(replayed_holds(&[95.0; 6]), 1);
        assert_eq!(replayed_holds(&[95.0; 5]), 0, "25 s of samples");
    }

    /// A sample that is alone in its 30 s, because the samples before it are
    /// old, starts no CPU hold.
    #[test]
    fn a_sample_after_a_gap_starts_no_cpu_hold() {
        let load = HostLoad::default();
        let start = Instant::now();
        for (secs, cpu) in [(0, 20.0), (5, 20.0), (65, 100.0)] {
            load.record(
                stats(50.0, cpu, 100, 0),
                &HostLimitsDto::default(),
                Duration::from_secs(60),
                start + Duration::from_secs(secs),
            );
        }
        assert_eq!(load.held_reason(), None);
    }

    /// The 30 s are covered by the time each sample itself stands for, not
    /// by the latest interval: two samples 15 s apart cover 20 s, and five
    /// samples over 31 s cover them with one late sample among them.
    #[test]
    fn uneven_samples_cover_30_seconds_by_their_own_intervals() {
        let held_after = |samples: &[(u64, f64)]| {
            let load = HostLoad::default();
            let start = Instant::now();
            for &(secs, cpu) in samples {
                load.record(
                    stats(50.0, cpu, 100, 0),
                    &HostLimitsDto::default(),
                    Duration::from_secs(60),
                    start + Duration::from_secs(secs),
                );
            }
            load.held_reason()
        };
        assert_eq!(held_after(&[(0, 95.0), (15, 95.0)]), None);
        let late = [
            (0, 20.0),
            (5, 20.0),
            (16, 100.0),
            (21, 100.0),
            (26, 100.0),
            (31, 100.0),
            (36, 100.0),
        ];
        assert_eq!(held_after(&late).as_deref(), Some("cpu 100 %"));
    }

    /// The next start waits for the interval, then for a sample newer than
    /// the last start. A machine that nothing samples paces nothing.
    #[test]
    fn a_start_waits_for_the_interval_and_a_newer_sample() {
        let load = HostLoad::default();
        let limits = HostLimitsDto::default();
        let settle = Duration::from_secs(30);
        let start = Instant::now();
        let at = |secs: u64| start + Duration::from_secs(secs);
        let sample = |secs| {
            load.record(stats(50.0, 30.0, 100, 0), &limits, Duration::ZERO, at(secs));
        };
        load.agent_started(at(0));
        assert_eq!(load.pace(settle, at(1)), None, "no sample was ever taken");

        sample(1);
        assert_eq!(load.pace(settle, at(1)), Some(Pace::Interval(at(30))));
        assert_eq!(load.pace(settle, at(29)), Some(Pace::Interval(at(30))));
        assert_eq!(load.pace(settle, at(30)), None);

        load.agent_started(at(40));
        assert_eq!(load.pace(settle, at(70)), Some(Pace::Sample));
        sample(71);
        assert_eq!(load.pace(settle, at(71)), None);
    }

    /// The default limit is half of the cores, and at least 2. A set limit
    /// wins, and 0 is no limit.
    #[test]
    fn the_default_agent_limit_is_half_of_the_cores_and_at_least_2() {
        let load = HostLoad::default();
        assert_eq!(load.agent_limit(None), None, "the cores are not known yet");
        assert_eq!(load.agent_limit(Some(3)), Some(3));
        for (cores, limit) in [(1, 2), (4, 2), (8, 4), (16, 8)] {
            let mut sample = stats(50.0, 30.0, 100, 0);
            sample.cores = cores;
            load.record(
                sample,
                &HostLimitsDto::default(),
                Duration::ZERO,
                Instant::now(),
            );
            assert_eq!(load.agent_limit(None), Some(limit), "{cores} cores");
        }
        assert_eq!(load.agent_limit(Some(3)), Some(3));
        assert_eq!(load.agent_limit(Some(0)), None);
    }

    /// What a subscriber of the test wrote.
    #[derive(Clone, Default)]
    struct Lines(std::sync::Arc<Mutex<Vec<u8>>>);

    impl std::io::Write for Lines {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(bytes);
            Ok(bytes.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    /// Each start and each lift of a hold is one log line with the metric and
    /// its value. A sample that changes no hold logs nothing.
    #[test]
    fn each_start_and_lift_of_a_hold_is_logged_with_its_metric_and_value() {
        let lines = Lines::default();
        let writer = lines.clone();
        let subscriber = tracing_subscriber::fmt()
            .with_ansi(false)
            .with_writer(move || writer.clone())
            .finish();
        tracing::subscriber::with_default(subscriber, || {
            let load = HostLoad::default();
            let start = Instant::now();
            let samples = [96.0, 96.0, 96.0, 96.0, 96.0, 84.0, 95.0, 41.0, 40.0];
            for (index, cpu) in (0..).zip(samples) {
                load.record(
                    stats(50.0, cpu, 100, 0),
                    &HostLimitsDto::default(),
                    Duration::ZERO,
                    start + Duration::from_secs(5 * index),
                );
            }
        });
        let logged = String::from_utf8(lines.0.lock().unwrap().clone()).unwrap();
        let logged: Vec<&str> = logged.lines().collect();
        assert_eq!(logged.len(), 2, "{logged:?}");
        assert!(logged[0].contains("the host hold started"), "{logged:?}");
        assert!(logged[0].contains("metric=\"cpu_percent\" value=94"));
        assert!(logged[1].contains("the host hold lifted"), "{logged:?}");
        assert!(logged[1].contains("metric=\"cpu_percent\" value=41"));
    }

    /// A real sample of this machine has its cores and memory, and the disk
    /// of the volume it names.
    #[test]
    fn a_sample_reads_the_cores_the_memory_and_the_disk_of_the_home() {
        let home = tempfile::tempdir().unwrap();
        let mut sampler = Sampler::new(home.path());
        let sample = sampler.sample();
        assert!(sample.cores >= 1);
        assert!(sample.memory_total_bytes > 0);
        assert!(sample.memory_available_bytes <= sample.memory_total_bytes);
        assert!((0.0..=100.0).contains(&sample.memory_used_percent));
        assert!(sample.disk_total_bytes > 0);
        assert!(sample.disk_free_bytes <= sample.disk_total_bytes);
        assert!(chrono::DateTime::parse_from_rfc3339(&sample.sampled_at).is_ok());
    }

    /// Counters that give busy and idle ticks since boot, one pair a read.
    struct Ticks {
        reads: std::vec::IntoIter<(u64, u64)>,
        last: (u64, u64),
        percent: f64,
    }

    impl CpuCounters for Ticks {
        fn read(&mut self) {
            let (busy, idle) = self.reads.next().unwrap();
            let (last_busy, last_idle) = self.last;
            let total = (busy - last_busy) + (idle - last_idle);
            self.percent = 100.0 * (busy - last_busy) as f64 / total as f64;
            self.last = (busy, idle);
        }

        fn percent(&self) -> f64 {
            self.percent
        }

        fn cores(&self) -> usize {
            4
        }
    }

    /// The first sample measures the CPU from the read at the start, not
    /// from boot: 950 of 1000 ticks busy since boot, then 10 of 1000 busy.
    #[test]
    fn the_first_sample_measures_the_cpu_from_the_baseline_not_from_boot() {
        let home = tempfile::tempdir().unwrap();
        let ticks = Ticks {
            reads: vec![(950, 50), (960, 1040)].into_iter(),
            last: (0, 0),
            percent: 0.0,
        };
        let mut sampler = Sampler::with_cpu(home.path(), Some(Box::new(ticks)));
        let sample = sampler.sample();
        assert_eq!(sample.cpu_percent, 1.0);
        assert_eq!(sample.cores, 4);
    }
}
