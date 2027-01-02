//! Which host can take a task that names none, and which one is the best
//! (hosts). [`super::placer`] chooses it when the task can start.

use std::cmp::Ordering;
use std::collections::HashMap;

use ariadne_api::hosts::{HostDto, HostKind, HostStatus, PressureLevel};
use ariadne_api::tasks::LOCAL_HOST;
use ariadne_store::{GoalStep, Repository, Store, StoreError, Task};
use futures_util::future::join_all;

use super::AppState;
use super::error::ApiError;
use super::source_tasks::{
    check_issue_support, check_named_base_support, check_title_support, worker_protocol,
};
use super::tasks::{check_host_models, far_client};

/// `refusals` as one text: each host with its reason. A reason that a host
/// gave in its own words may name no host.
pub(super) fn reasons(refusals: Vec<Refusal>) -> String {
    let reasons: Vec<String> = refusals
        .into_iter()
        .map(|r| format!("{}: {}", r.host, r.reason))
        .collect();
    reasons.join(". ")
}

/// A host that cannot take a task, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refusal {
    pub host: String,
    /// Why it is not eligible. The words of a far host may not name it.
    pub reason: String,
}

/// What a task needs of the host that takes it.
#[derive(Debug, Clone, Copy)]
pub struct Needs<'a> {
    pub repo: &'a Repository,
    /// The models it staffs.
    pub models: &'a [String],
    /// It has no goal.
    pub goal_less: bool,
    /// A task with a title of the daemon needs a far host that takes it.
    pub title_source: Option<&'a str>,
    /// The base branch that the task or its goal names, or the branch of the
    /// parent of a subtask.
    pub named_base: Option<&'a str>,
    /// It has a fan-out step, so this daemon alone can take it: each of its
    /// subtasks can then go to each host (hosts, "Task with a fan-out step
    /// and no host").
    pub local_only: bool,
    /// It came from an issue, which the host must tell its first agent.
    pub issue: bool,
}

/// The base that a draft of a subtask of `parent` names: the branch of the
/// parent, or the named base of a parent with none (hosts, "Base of a worker
/// draft").
pub(super) fn subtask_base(parent: &Task) -> Option<String> {
    match parent.branch.is_empty() {
        true => parent.base_branch.clone(),
        false => Some(parent.branch.clone()),
    }
}

/// The base that a draft of `task` names, and none where none is named.
pub(super) async fn named_base(store: &Store, task: &Task) -> Result<Option<String>, StoreError> {
    if let Some(parent) = store.parent_of(task).await? {
        return Ok(subtask_base(&parent));
    }
    if task.base_branch.is_some() {
        return Ok(task.base_branch.clone());
    }
    match &task.goal_id {
        Some(goal) => Ok(store.get_goal(goal).await?.base_branch),
        None => Ok(None),
    }
}

/// Whether the saved steps of `task` hold a fan-out step.
pub(super) async fn fans_out(store: &Store, task: &Task) -> Result<bool, StoreError> {
    let steps = store.task_steps(task).await?;
    Ok(steps.iter().any(GoalStep::fans_out))
}

/// Whether some host can run a task with `needs`, now or once its hold lifts:
/// `Ok(true)` where this daemon can, `Ok(false)` where only a far host can.
/// Where none can, the reason for each one.
pub(super) async fn runnable(
    state: &AppState,
    needs: Needs<'_>,
) -> Result<Result<bool, Vec<Refusal>>, StoreError> {
    let catalog = local_catalog(state).await?;
    let Err(reason) = local_capable(&catalog, needs.models) else {
        return Ok(Ok(true));
    };
    let mut hosts = state.hosts.list();
    hosts.retain(|host| host.kind != HostKind::Local);
    let verdicts = join_all(
        hosts
            .iter()
            .map(|host| far_capable(state, &host.name, needs)),
    )
    .await;
    let mut refusals = vec![Refusal {
        host: LOCAL_HOST.into(),
        reason,
    }];
    for (host, verdict) in hosts.into_iter().zip(verdicts) {
        match verdict {
            Ok(()) => return Ok(Ok(false)),
            Err(reason) => refusals.push(Refusal {
                host: host.name,
                reason,
            }),
        }
    }
    Ok(Err(refusals))
}

/// The host for a task with `needs`, among the hosts that `exclude` does not
/// name: `local` or a host name. Where no host is eligible, the reason for
/// each one.
///
/// A caller that gives the task the host holds [`AppState::placement`] from
/// before this call until the task has it.
pub async fn place_task(
    state: &AppState,
    needs: Needs<'_>,
    exclude: &[String],
) -> Result<Result<String, Vec<Refusal>>, StoreError> {
    let mut hosts = state.hosts.list();
    hosts.retain(|host| !exclude.contains(&host.name));
    let local = local_catalog(state).await?;
    let verdicts = join_all(
        hosts
            .iter()
            .map(|host| eligible(state, host, needs, &local)),
    )
    .await;
    let active = state.store.active_tasks_by_host().await?;
    let mut candidates = Vec::new();
    let mut refusals = Vec::new();
    for (host, verdict) in hosts.into_iter().zip(verdicts) {
        match verdict {
            Ok(()) => candidates.push(Candidate::new(host, &active)),
            Err(reason) => refusals.push(Refusal {
                host: host.name,
                reason,
            }),
        }
    }
    Ok(match candidates.into_iter().min_by(Candidate::rank) {
        Some(best) => Ok(best.name),
        None => Err(refusals),
    })
}

/// The models of this daemon's own catalog, each with whether it is on.
async fn local_catalog(state: &AppState) -> Result<HashMap<String, bool>, StoreError> {
    let off = state.store.disabled_models().await?;
    Ok(state
        .agent_registry
        .models()
        .await
        .into_iter()
        .map(|model| {
            let on = !off.contains(&model.id);
            (model.id, on)
        })
        .collect())
}

/// Whether `host` can take the task: it is `ready`, it is not held, it holds
/// a checkout of the repository, it lists each model, turned on, and a far
/// one speaks the protocol of far tasks, takes moved ones and takes the
/// `title_source`, the named base and the issue of the task.
async fn eligible(
    state: &AppState,
    host: &HostDto,
    needs: Needs<'_>,
    local: &HashMap<String, bool>,
) -> Result<(), String> {
    let name = &host.name;
    if host.status == HostStatus::Ready && host.held {
        // The metrics without their values, which move with each sample: a
        // task that waits keeps one reason while the hold is the same.
        let metrics = host.pressure.and_then(|p| p.held_metrics());
        let why = metrics.as_deref().unwrap_or("over capacity");
        return Err(format!("host {name} is held: {why}"));
    }
    match host.kind {
        HostKind::Local => local_capable(local, needs.models),
        HostKind::Direct | HostKind::Ssh => far_capable(state, name, needs).await,
    }
}

/// [`eligible`] for this daemon, whatever its hold. It holds its own
/// repositories, so its `catalog` is what is left.
fn local_capable(catalog: &HashMap<String, bool>, models: &[String]) -> Result<(), String> {
    for model in models {
        match catalog.get(model) {
            None => return Err(format!("host local does not list the model {model}")),
            Some(false) => return Err(format!("host local has the model {model} turned off")),
            Some(true) => {}
        }
    }
    Ok(())
}

/// [`eligible`] for far host `name`, whatever its hold.
async fn far_capable(state: &AppState, name: &str, needs: Needs<'_>) -> Result<(), String> {
    if needs.local_only {
        return Err(format!(
            "a task with a fan-out step runs on a far host only where its create names one, \
             as `{name}`"
        ));
    }
    let far = async {
        check_host_models(state, name, needs.repo, needs.models, true).await?;
        let client = far_client(state, name)?;
        let protocol = worker_protocol(state, name, &client, needs.goal_less).await?;
        super::moves::check_takes_moves(name, &protocol)?;
        check_named_base_support(name, &protocol, needs.named_base.is_some())?;
        check_title_support(name, &protocol, needs.title_source)?;
        check_issue_support(name, &protocol, needs.issue)
    };
    far.await
        .map_err(|error: ApiError| error.body.error.message)
}

/// An eligible host, with what ranks it.
#[derive(Debug)]
struct Candidate {
    name: String,
    pressure: PressureLevel,
    /// The tasks of this daemon that run on the host or are free to start.
    active: u64,
    /// The logical cores; 1 for a host that sends no stats.
    cores: u64,
    /// The CPU use in %; infinite for a host that sends no stats.
    cpu_percent: f64,
}

impl Candidate {
    fn new(host: HostDto, active: &HashMap<String, u64>) -> Self {
        let stored = match host.kind {
            HostKind::Local => LOCAL_HOST,
            HostKind::Direct | HostKind::Ssh => &host.name,
        };
        Self {
            pressure: host.pressure.map(|p| p.level).unwrap_or_default(),
            active: active.get(stored).copied().unwrap_or(0),
            cores: host.stats.as_ref().map_or(1, |s| u64::from(s.cores.max(1))),
            cpu_percent: host.stats.map_or(f64::INFINITY, |s| s.cpu_percent),
            name: host.name,
        }
    }

    /// Less is better: fewer active tasks per core, then less pressure, then
    /// less CPU use, then the name.
    fn rank(&self, other: &Self) -> Ordering {
        (self.active * other.cores)
            .cmp(&(other.active * self.cores))
            .then_with(|| self.pressure.cmp(&other.pressure))
            .then_with(|| self.cpu_percent.total_cmp(&other.cpu_percent))
            .then_with(|| self.name.cmp(&other.name))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn candidate(
        name: &str,
        pressure: PressureLevel,
        active: u64,
        cores: u64,
        cpu_percent: f64,
    ) -> Candidate {
        Candidate {
            name: name.into(),
            pressure,
            active,
            cores,
            cpu_percent,
        }
    }

    fn best(candidates: Vec<Candidate>) -> String {
        candidates.into_iter().min_by(Candidate::rank).unwrap().name
    }

    #[test]
    fn a_host_that_warns_with_fewer_tasks_per_core_ranks_before_a_calm_one() {
        // 0 tasks on 64 cores is fewer per core than 9 on 1, whatever the pressure.
        let hosts = vec![
            candidate("a", PressureLevel::Warn, 0, 64, 0.0),
            candidate("b", PressureLevel::Ok, 9, 1, 20.0),
        ];
        assert_eq!(best(hosts), "a");
    }

    #[test]
    fn a_calm_host_ranks_before_a_warning_one_with_equal_tasks_per_core() {
        // Both hold 0.25 tasks per core. The lower CPU use is on the warning
        // host, so only the pressure can put the calm host first.
        let hosts = vec![
            candidate("a", PressureLevel::Warn, 1, 4, 10.0),
            candidate("b", PressureLevel::Ok, 2, 8, 60.0),
        ];
        assert_eq!(best(hosts), "b");
    }

    #[test]
    fn the_fewest_active_tasks_per_core_rank_before_the_cpu_use() {
        // 3 tasks on 16 cores are fewer per core than 1 task on 4.
        let hosts = vec![
            candidate("a", PressureLevel::Ok, 1, 4, 10.0),
            candidate("b", PressureLevel::Ok, 3, 16, 70.0),
        ];
        assert_eq!(best(hosts), "b");
    }

    #[test]
    fn the_lowest_cpu_use_breaks_a_tie_and_then_the_name() {
        let loaded = vec![
            candidate("a", PressureLevel::Ok, 2, 8, 60.0),
            candidate("b", PressureLevel::Ok, 1, 4, 20.0),
        ];
        assert_eq!(best(loaded), "b");
        let even = vec![
            candidate("b", PressureLevel::Ok, 0, 4, 20.0),
            candidate("a", PressureLevel::Ok, 0, 8, 20.0),
        ];
        assert_eq!(best(even), "a");
    }
}
