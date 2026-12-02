//! The push of the fleet state to each `ready` host (041, part C).
//!
//! One task for all hosts, started with the root of the hosts. It follows
//! the local bus for the changes that the fleet state holds, reads what it
//! holds at most once each `fleet_settle`, and pushes the newest content to
//! each `ready` host that has not taken it. A host gets a push on its
//! `ready` and after each change of the content, one each `fleet_settle` at
//! most. A failed push is tried again after `host_sync_retry`, doubled after
//! each failure up to 60 seconds. It changes no `sync.state`, and holds back
//! no other push: it shares nothing with the sync of `sync.rs`.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Duration;

use ariadne_api::fleet::{
    FLEET_STATE, FleetGoalDto, FleetHostDto, FleetSourceDto, FleetStateDto, FleetTaskDto,
};
use ariadne_api::stream::DomainEvent;
use ariadne_api::tasks::RemoteTaskProtocol;
use ariadne_client::{Client, ClientError};
use axum::http::StatusCode;
use tokio::sync::broadcast::{Receiver, error::RecvError};
use tokio::task::JoinSet;
use tokio::time::{Instant, sleep_until};
use tracing::warn;

use super::Hosts;
use crate::bus::BusEvent;

/// The most goals and the most tasks a fleet state holds (rule 46).
const MAX_GOALS: usize = 100;
const MAX_TASKS: usize = 500;
/// The longest a title is, in characters (rule 46).
const TITLE_CHARS: usize = 120;
/// The longest wait between two tries of one push.
const BACKOFF_CAP: Duration = Duration::from_secs(60);

/// What a fleet state holds but its revision and its receiver.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
struct Content {
    source: FleetSourceDto,
    hosts: Vec<FleetHostDto>,
    goals: Vec<FleetGoalDto>,
    tasks: Vec<FleetTaskDto>,
    truncated: bool,
}

/// The goals and tasks of the content, and what they cost to read.
struct Work {
    goals: Vec<FleetGoalDto>,
    tasks: Vec<FleetTaskDto>,
    truncated: bool,
}

/// What one push to one host ended in.
enum Ended {
    /// The host took this revision: the one the push carried.
    Sent(u64),
    /// The host does not take a fleet state: it has no part C.
    Unsupported,
    Failed(String),
}

/// What the task knows of one `ready` host.
struct Slot {
    endpoint: String,
    /// Which `ready` of the host this slot is: a push of an earlier one
    /// that ends late changes nothing.
    generation: u64,
    /// The client of this `ready`, shared by every push of it.
    client: Arc<Client>,
    /// The revision the host took last.
    sent: Option<u64>,
    in_flight: bool,
    unsupported: bool,
    failures: u32,
    /// The earliest start of the next push: a settle after the last one
    /// ended, or its retry after a failure.
    retry_at: Option<Instant>,
}

/// Follow the bus and keep the fleet state of every `ready` host.
pub(super) async fn run(hosts: Hosts, mut events: Receiver<BusEvent>) {
    let settle = hosts.0.timeouts.fleet_settle;
    let base = hosts.0.timeouts.host_sync_retry;
    let mut slots: HashMap<String, Slot> = HashMap::new();
    let mut pushes: JoinSet<(String, u64, Ended)> = JoinSet::new();
    let mut work: Option<Work> = None;
    let mut current: Option<(Arc<Content>, u64)> = None;
    let mut dirty = true;
    // The hosts seen not `ready` since the last pass, whatever they are now.
    let mut left: HashSet<String> = HashSet::new();
    let mut generations = 0u64;
    let mut work_stale = true;
    let mut last_pass: Option<Instant> = None;
    loop {
        let now = Instant::now();
        let gap_over = last_pass.is_none_or(|at| now >= at + settle);
        let eligible = |slots: &HashMap<String, Slot>, revision: Option<u64>, at: Instant| {
            slots.values().any(|slot| {
                slot.sent != revision
                    && !slot.in_flight
                    && !slot.unsupported
                    && slot.retry_at.is_none_or(|retry| at >= retry)
            })
        };
        let revision_now = current.as_ref().map(|(_, revision)| *revision);
        if gap_over && (dirty || eligible(&slots, revision_now, now)) {
            last_pass = Some(now);
            if dirty {
                match read(&hosts, &mut work, work_stale).await {
                    Ok(content) => match revision_of(&hosts, &content, &current).await {
                        Ok(revision) => {
                            work_stale = false;
                            dirty = false;
                            if current.as_ref().is_none_or(|(held, _)| **held != content) {
                                current = Some((Arc::new(content), revision));
                            }
                        }
                        Err(error) => {
                            warn!(%error, "cannot keep the revision of the fleet state");
                        }
                    },
                    Err(error) => warn!(%error, "cannot read the fleet state"),
                }
            }
            reconcile(&hosts, &mut slots, &mut left, &mut generations);
            if let Some((content, revision)) = current.clone() {
                for (name, slot) in slots.iter_mut() {
                    if slot.sent == Some(revision)
                        || slot.in_flight
                        || slot.unsupported
                        || slot.retry_at.is_some_and(|at| now < at)
                    {
                        continue;
                    }
                    slot.in_flight = true;
                    let (name, generation, client) =
                        (name.clone(), slot.generation, slot.client.clone());
                    let state = FleetStateDto {
                        source: content.source.clone(),
                        revision,
                        you: name.clone(),
                        hosts: content.hosts.clone(),
                        goals: content.goals.clone(),
                        tasks: content.tasks.clone(),
                        truncated: content.truncated,
                    };
                    pushes.spawn(async move {
                        let ended = push(&client, &state).await;
                        (name, generation, ended)
                    });
                }
            }
        }
        // The next pass: after the gap, and after the earliest retry of a
        // host that has not taken the newest content.
        let revision_now = current.as_ref().map(|(_, revision)| *revision);
        let next_gap = last_pass.map_or(now, |at| at + settle);
        let waiting = slots
            .values()
            .filter(|slot| slot.sent != revision_now && !slot.in_flight && !slot.unsupported)
            .map(|slot| slot.retry_at.map_or(next_gap, |at| at.max(next_gap)))
            .min();
        let wake = match (dirty, waiting) {
            (true, Some(at)) => Some(at.min(next_gap)),
            (true, None) => Some(next_gap),
            (false, at) => at,
        };
        tokio::select! {
            event = events.recv() => match event {
                Ok(event) => note(&event.event, &mut dirty, &mut work_stale, &mut left),
                Err(RecvError::Lagged(_)) => {
                    // Events were lost, and with them any host that left
                    // `ready`: every host starts again, as at its `ready`.
                    // A host that took the content takes it twice, and the
                    // second push changes nothing there.
                    dirty = true;
                    work_stale = true;
                    slots.clear();
                }
                Err(RecvError::Closed) => return,
            },
            Some(done) = pushes.join_next(), if !pushes.is_empty() => {
                let Ok((name, generation, ended)) = done else { continue };
                let Some(slot) = slots.get_mut(&name) else { continue };
                if slot.generation != generation {
                    continue;
                }
                slot.in_flight = false;
                match ended {
                    Ended::Sent(sent) => {
                        slot.failures = 0;
                        // The next push to this host starts a settle after
                        // this one ended, so two pushes are never closer.
                        slot.retry_at = Some(Instant::now() + settle);
                        slot.sent = Some(sent);
                    }
                    Ended::Unsupported => slot.unsupported = true,
                    Ended::Failed(error) => {
                        warn!(host = %name, %error, "cannot push the fleet state");
                        let wait = base
                            .saturating_mul(2u32.saturating_pow(slot.failures))
                            .min(BACKOFF_CAP)
                            .max(settle);
                        slot.failures = slot.failures.saturating_add(1);
                        slot.retry_at = Some(Instant::now() + wait);
                    }
                }
            },
            () = async { match wake {
                Some(at) => sleep_until(at).await,
                None => std::future::pending().await,
            } } => {}
        }
    }
}

/// Mark what an event makes stale. Only a change of a goal, a task or a
/// host can change the content.
fn note(event: &DomainEvent, dirty: &mut bool, work_stale: &mut bool, left: &mut HashSet<String>) {
    match event {
        DomainEvent::GoalCreated(_)
        | DomainEvent::GoalUpdated(_)
        | DomainEvent::GoalDeleted(_)
        | DomainEvent::TaskCreated(_)
        | DomainEvent::TaskUpdated(_) => {
            *dirty = true;
            *work_stale = true;
        }
        // A task of no goal that was removed publishes only this.
        DomainEvent::AttentionChanged(_) => {
            *dirty = true;
            *work_stale = true;
        }
        DomainEvent::HostUpdated(host) => {
            *dirty = true;
            if super::ready_endpoint(host).is_none() {
                left.insert(host.name.clone());
            }
        }
        DomainEvent::HostDeleted(host) => {
            *dirty = true;
            left.insert(host.name.clone());
        }
        _ => {}
    }
}

/// Keep a slot for each `ready` host, and none for another. A host whose
/// endpoint moved starts again, as at its `ready`.
fn reconcile(
    hosts: &Hosts,
    slots: &mut HashMap<String, Slot>,
    left: &mut HashSet<String>,
    generations: &mut u64,
) {
    let mut ready = HashMap::new();
    for host in hosts.list() {
        if host.name == "local" {
            continue;
        }
        if let Some(endpoint) = super::ready_endpoint(&host) {
            ready.insert(host.name, endpoint);
        }
    }
    // A host that left `ready` since the last pass starts again at its next
    // `ready`, though it is `ready` at the same endpoint now.
    slots.retain(|name, slot| !left.contains(name) && ready.get(name) == Some(&slot.endpoint));
    left.clear();
    for (name, endpoint) in ready {
        slots.entry(name).or_insert_with(|| Slot {
            generation: {
                *generations += 1;
                *generations
            },
            client: Arc::new(super::client_for(&endpoint)),
            endpoint,
            sent: None,
            in_flight: false,
            unsupported: false,
            failures: 0,
            retry_at: None,
        });
    }
}

/// The content of the fleet state now.
async fn read(
    hosts: &Hosts,
    work: &mut Option<Work>,
    stale: bool,
) -> Result<Content, ariadne_store::StoreError> {
    let store = &hosts.0.store;
    if stale || work.is_none() {
        let read = store.fleet_work(MAX_GOALS, MAX_TASKS).await?;
        *work = Some(Work {
            goals: read
                .goals
                .iter()
                .map(|goal| FleetGoalDto {
                    id: goal.id.clone(),
                    title: cut(&goal.title),
                    status: goal.status(),
                })
                .collect(),
            tasks: read
                .tasks
                .iter()
                .map(|task| FleetTaskDto {
                    id: task.id.clone(),
                    goal_id: task.goal_id.clone(),
                    title: cut(&task.title),
                    status: task.status(),
                    host: task.host.clone().unwrap_or_else(|| "local".into()),
                })
                .collect(),
            truncated: read.truncated,
        });
    }
    let work = work.as_ref().expect("the work was just read");
    Ok(Content {
        source: FleetSourceDto {
            daemon_id: store.daemon_id().await?,
            version: env!("CARGO_PKG_VERSION").into(),
        },
        hosts: hosts
            .list()
            .into_iter()
            .map(|host| FleetHostDto {
                held_reason: held_metrics(&host),
                name: host.name,
                kind: host.kind,
                status: host.status,
                color: host.color,
                held: host.held,
                pressure: host.pressure.map(|pressure| pressure.level),
                sync_state: host.sync.state,
            })
            .collect(),
        goals: work.goals.clone(),
        tasks: work.tasks.clone(),
        truncated: work.truncated,
    })
}

/// Why a host is held, by the names of its metrics and no value: a value
/// is a raw load figure, which the fleet state does not carry (rule 44).
fn held_metrics(host: &ariadne_api::hosts::HostDto) -> Option<String> {
    host.held
        .then(|| host.pressure.as_ref().and_then(|p| p.held_metrics()))
        .flatten()
}

/// A title of at most [`TITLE_CHARS`] characters.
fn cut(title: &str) -> String {
    title.chars().take(TITLE_CHARS).collect()
}

/// The revision of `content`: the one held where the content is the same,
/// else the next one, written to the store.
async fn revision_of(
    hosts: &Hosts,
    content: &Content,
    current: &Option<(Arc<Content>, u64)>,
) -> Result<u64, ariadne_store::StoreError> {
    if let Some((held, revision)) = current
        && **held == *content
    {
        return Ok(*revision);
    }
    let text = serde_json::to_string(content).expect("the content serializes");
    hosts.0.store.fleet_revision(&text).await
}

/// One push: ask whether the host takes a fleet state, then send it.
async fn push(client: &Client, state: &FleetStateDto) -> Ended {
    match client
        .get_json::<RemoteTaskProtocol>("/v1/remote-tasks/protocol")
        .await
    {
        Ok(protocol) if protocol.capabilities.iter().any(|c| c == FLEET_STATE) => {}
        Ok(_) => return Ended::Unsupported,
        Err(ClientError::Api { status, .. }) if status == StatusCode::NOT_FOUND => {
            return Ended::Unsupported;
        }
        Err(error) => return Ended::Failed(error.to_string()),
    }
    match client
        .put_json::<serde_json::Value, _>("/v1/fleet", state)
        .await
    {
        Ok(_) => Ended::Sent(state.revision),
        Err(ClientError::Api { status, .. }) if status == StatusCode::NOT_FOUND => {
            Ended::Unsupported
        }
        Err(error) => Ended::Failed(error.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ariadne_api::hosts::{
        HostDto, HostKind, HostPressureDto, HostStatus, HostSyncDto, PressureLevel,
    };

    fn held_host(pressure: HostPressureDto, reason: &str) -> HostDto {
        HostDto {
            name: "far".into(),
            color: None,
            kind: HostKind::Direct,
            endpoint: None,
            status: HostStatus::Ready,
            error: None,
            remote: None,
            sync: HostSyncDto::in_sync(),
            stats: None,
            pressure: Some(pressure),
            held: true,
            held_reason: Some(reason.into()),
        }
    }

    #[test]
    fn a_held_reason_names_the_metrics_and_no_value() {
        let pressure = HostPressureDto {
            level: PressureLevel::Hold,
            cpu: PressureLevel::Ok,
            load: PressureLevel::Ok,
            memory: PressureLevel::Hold,
            swap: PressureLevel::Ok,
            disk: PressureLevel::Hold,
        };
        let host = held_host(pressure, "memory 92 %, disk 1.5 GB free");
        assert_eq!(held_metrics(&host).as_deref(), Some("memory, disk"));
        // A host that is not held gives no reason, whatever it carries.
        let mut open = host.clone();
        open.held = false;
        assert_eq!(held_metrics(&open), None);
    }
}
