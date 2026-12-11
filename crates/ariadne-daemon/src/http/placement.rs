//! Placement of a new task that pins no host (037): the daemon picks the
//! best eligible host.

use std::cmp::Ordering;
use std::collections::HashMap;

use ariadne_api::hosts::{HostDto, HostKind, HostStatus, PressureLevel};
use ariadne_api::tasks::LOCAL_HOST;
use ariadne_store::{Repository, StoreError};
use futures_util::future::join_all;

use super::AppState;
use super::error::ApiError;
use super::source_tasks::worker_protocol;
use super::tasks::{check_host, far_client};

/// A host that cannot take a task, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refusal {
    pub host: String,
    /// Why it is not eligible. The words of a far host may not name it.
    pub reason: String,
}

/// The host for a new task of `repo` that staffs `models`, with no goal
/// where `goal_less`, among the hosts that `exclude` does not name: `local` or a host name. Where no host is
/// eligible, the reason for each one.
///
/// A caller that saves the task on the host holds [`AppState::placement`]
/// from before this call until the task is saved.
pub async fn place_task(
    state: &AppState,
    repo: &Repository,
    models: &[String],
    goal_less: bool,
    exclude: &[String],
) -> Result<Result<String, Vec<Refusal>>, StoreError> {
    let mut hosts = state.hosts.list();
    hosts.retain(|host| !exclude.contains(&host.name));
    let local = local_catalog(state).await?;
    let verdicts = join_all(
        hosts
            .iter()
            .map(|host| eligible(state, host, repo, models, goal_less, &local)),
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
/// one speaks the protocol of far tasks.
async fn eligible(
    state: &AppState,
    host: &HostDto,
    repo: &Repository,
    models: &[String],
    goal_less: bool,
    local: &HashMap<String, bool>,
) -> Result<(), String> {
    let name = &host.name;
    if host.status == HostStatus::Ready && host.held {
        let why = host.held_reason.as_deref().unwrap_or("over capacity");
        return Err(format!("host {name} is held: {why}"));
    }
    if host.kind != HostKind::Local {
        let far = async {
            check_host(state, name, repo, models, true).await?;
            worker_protocol(state, name, &far_client(state, name)?, goal_less).await?;
            Ok::<_, ApiError>(())
        };
        return far.await.map_err(|error| error.body.error.message);
    }
    // This daemon holds its own repositories, so its catalog is what is left.
    for model in models {
        match local.get(model) {
            None => return Err(format!("host {name} does not list the model {model}")),
            Some(false) => return Err(format!("host {name} has the model {model} turned off")),
            Some(true) => {}
        }
    }
    Ok(())
}

/// An eligible host, with what ranks it.
#[derive(Debug)]
struct Candidate {
    name: String,
    pressure: PressureLevel,
    /// The tasks this daemon placed on the host that have not ended.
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
