//! The ring of a host's link streams (041, part A).
//!
//! The ring keeps the last [`RING`] bus events of this daemon, each at a
//! position `<boot>-<seq>`, so a source that reconnects with the position of
//! the last frame it applied gets the frames it missed. Agent events never go
//! in: they are the transcript, and no source follows it on a link stream.
//!
//! Each entry records what the filter of a link stream needs (rules 3 to 5):
//! the source of the task an event is about, or that it is this daemon's own
//! host. A session event of a source task is followed by a `task_updated`
//! entry of that task, as the store holds it then (rule 6), so the source
//! never reads the task for a session frame.

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};

use ariadne_api::stream::{DomainEvent, TaskUpdatedDto};
use ariadne_api::tasks::LOCAL_HOST;
use ariadne_core::id::new_id;
use ariadne_store::Store;
use tokio::sync::broadcast::{self, error::RecvError};
use tracing::warn;

use crate::bus::{BusEvent, EventBus};
use crate::http::convert::task_dto_of;

/// How many entries the ring keeps. Reason: twice the bus capacity of 1024
/// (012), so a stream that lags off the bus can still resume (rule 8).
pub(crate) const RING: usize = 2048;

/// Whom a task belongs to, for the filter of a link stream (rule 4).
#[derive(Debug, Clone, PartialEq, Eq)]
enum Source {
    /// A task of no source daemon: on no link stream.
    None,
    /// A legacy mirror task, which records no source: on every link stream.
    Legacy,
    /// A task whose remote context names this source daemon ID.
    Daemon(String),
}

impl Source {
    fn passes(&self, source: Option<&str>) -> bool {
        match self {
            Self::None => false,
            Self::Legacy => true,
            Self::Daemon(id) => source == Some(id.as_str()),
        }
    }
}

/// What the filter of a link stream sees of an entry.
#[derive(Debug, Clone)]
enum Scope {
    /// A task or session event of a task of this source (rule 3).
    Task(Source),
    /// `host_updated` or `host_deleted` of `local`: this daemon itself.
    Host,
    /// Any other event: on no link stream (rule 5).
    Never,
}

/// One ring entry.
#[derive(Debug)]
pub(crate) struct Entry {
    pub(crate) seq: u64,
    pub(crate) position: String,
    /// The event, where a link stream can carry it; `None` for an event that
    /// no link stream sends, whose position still counts.
    pub(crate) event: Option<DomainEvent>,
    scope: Scope,
}

impl Entry {
    /// Whether the link stream of `source` sends this entry.
    pub(crate) fn passes(&self, source: Option<&str>) -> bool {
        match &self.scope {
            Scope::Task(of) => of.passes(source),
            Scope::Host => true,
            Scope::Never => false,
        }
    }
}

/// What a live follower of the ring gets.
#[derive(Debug, Clone)]
pub(crate) enum Live {
    Entry(Arc<Entry>),
    /// The ring lost events and started a new boot: the follower must start
    /// over.
    Reset,
}

/// The ring as a new link stream finds it.
pub(crate) struct Snapshot {
    pub(crate) boot: String,
    /// The sequence number of the newest entry; 0 where the ring is empty.
    pub(crate) newest: u64,
    pub(crate) entries: Vec<Arc<Entry>>,
}

impl Snapshot {
    pub(crate) fn newest_position(&self) -> String {
        position(&self.boot, self.newest)
    }

    /// The sequence number after which to replay, where `after` names this
    /// boot and the ring still holds each entry after it (rule 8).
    pub(crate) fn resume_from(&self, after: Option<&str>) -> Option<u64> {
        let (boot, seq) = parse(after?)?;
        if boot != self.boot || seq > self.newest {
            return None;
        }
        let first = self.entries.first().map_or(self.newest + 1, |e| e.seq);
        (seq + 1 >= first).then_some(seq)
    }
}

/// A ring position: `<boot>-<seq>`.
pub(crate) fn position(boot: &str, seq: u64) -> String {
    format!("{boot}-{seq}")
}

/// The boot and sequence number of a position.
pub(crate) fn parse(position: &str) -> Option<(&str, u64)> {
    let (boot, seq) = position.rsplit_once('-')?;
    Some((boot, seq.parse().ok()?))
}

struct State {
    boot: String,
    seq: u64,
    entries: VecDeque<Arc<Entry>>,
}

/// The ring of this daemon. Cheap to clone: every clone is the same.
#[derive(Clone)]
pub struct Ring(Arc<Inner>);

struct Inner {
    state: Mutex<State>,
    live: broadcast::Sender<Live>,
}

impl Ring {
    /// A ring fed from `events` by a task of its own, from this call on.
    pub fn start(store: Store, events: &EventBus) -> Self {
        let ring = Self(Arc::new(Inner {
            state: Mutex::new(State {
                boot: new_id(),
                seq: 0,
                entries: VecDeque::with_capacity(RING),
            }),
            live: broadcast::Sender::new(RING),
        }));
        // Subscribed here, not in the task: no event falls before it.
        let rx = events.subscribe();
        tokio::spawn(pump(ring.clone(), store, rx));
        ring
    }

    /// The ring now, and each later entry: taken under one lock, so no entry
    /// is in both and none falls between (rule 8).
    pub(crate) fn follow(&self) -> (Snapshot, broadcast::Receiver<Live>) {
        let state = self.0.state.lock().unwrap();
        let live = self.0.live.subscribe();
        let snapshot = Snapshot {
            boot: state.boot.clone(),
            newest: state.seq,
            entries: state.entries.iter().cloned().collect(),
        };
        (snapshot, live)
    }

    fn push(&self, event: DomainEvent, scope: Scope) {
        let mut state = self.0.state.lock().unwrap();
        state.seq += 1;
        let event = (!matches!(scope, Scope::Never)).then_some(event);
        let entry = Arc::new(Entry {
            seq: state.seq,
            position: position(&state.boot, state.seq),
            event,
            scope,
        });
        if state.entries.len() == RING {
            state.entries.pop_front();
        }
        state.entries.push_back(entry.clone());
        // Sent under the lock, so a follower sees the entries in order.
        let _ = self.0.live.send(Live::Entry(entry));
    }

    /// The ring lost events: no position of the old boot resumes, and each
    /// live follower starts over.
    fn reset(&self) {
        let mut state = self.0.state.lock().unwrap();
        state.boot = new_id();
        state.seq = 0;
        state.entries.clear();
        let _ = self.0.live.send(Live::Reset);
    }
}

async fn pump(ring: Ring, store: Store, mut rx: broadcast::Receiver<BusEvent>) {
    // The source of a task never changes once it has one.
    let mut sources: HashMap<String, Source> = HashMap::new();
    loop {
        let event = match rx.recv().await {
            Ok(event) => event,
            Err(RecvError::Lagged(missed)) => {
                warn!(
                    missed,
                    "the link ring lost events; each link stream starts over"
                );
                ring.reset();
                continue;
            }
            Err(RecvError::Closed) => return,
        };
        let session = matches!(
            event.event,
            DomainEvent::SessionCreated(_) | DomainEvent::SessionUpdated(_)
        );
        let scope = match &event.event {
            DomainEvent::AgentEvent(_) => continue,
            DomainEvent::TaskCreated(_)
            | DomainEvent::TaskUpdated(_)
            | DomainEvent::TaskBranchUpdated(_)
            | DomainEvent::SessionCreated(_)
            | DomainEvent::SessionUpdated(_) => match &event.task_id {
                Some(id) => Scope::Task(source_of(&store, &mut sources, id).await),
                None => Scope::Never,
            },
            DomainEvent::HostUpdated(host) | DomainEvent::HostDeleted(host)
                if host.name == LOCAL_HOST =>
            {
                Scope::Host
            }
            _ => Scope::Never,
        };
        let follow = match (&scope, &event.task_id) {
            (Scope::Task(source), Some(id)) if session && *source != Source::None => {
                Some((id.clone(), source.clone()))
            }
            _ => None,
        };
        ring.push(event.event, scope);
        // Rule 6: the task as the store holds it now, after its session.
        if let Some((id, source)) = follow {
            let task = match store.get_task(&id).await {
                Ok(task) => task_dto_of(&store, task).await,
                Err(error) => Err(error),
            };
            match task {
                Ok(task) => ring.push(
                    DomainEvent::TaskUpdated(TaskUpdatedDto {
                        task,
                        transition: None,
                    }),
                    Scope::Task(source),
                ),
                Err(error) => warn!(task = %id, %error, "cannot read the task of a session frame"),
            }
        }
    }
}

/// The source of task `id` (rule 4).
async fn source_of(store: &Store, sources: &mut HashMap<String, Source>, id: &str) -> Source {
    if let Some(source) = sources.get(id) {
        return source.clone();
    }
    let source = match store.remote_task_context(id).await {
        Ok(Some(context)) => Source::Daemon(context.source_daemon_id),
        _ => match store.get_task(id).await {
            Ok(task) if task.origin_task_id.is_some() => Source::Legacy,
            _ => Source::None,
        },
    };
    // A task of no source may still get one: it is read again next time.
    if source != Source::None {
        sources.insert(id.to_string(), source.clone());
    }
    source
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snapshot(newest: u64, first: Option<u64>) -> Snapshot {
        let entries = first
            .map(|first| {
                (first..=newest)
                    .map(|seq| {
                        Arc::new(Entry {
                            seq,
                            position: position("B", seq),
                            event: None,
                            scope: Scope::Never,
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();
        Snapshot {
            boot: "B".into(),
            newest,
            entries,
        }
    }

    #[test]
    fn a_cursor_resumes_only_in_its_boot_and_inside_the_ring() {
        let ring = snapshot(10, Some(5));
        assert_eq!(ring.resume_from(Some("B-4")), Some(4));
        assert_eq!(ring.resume_from(Some("B-10")), Some(10));
        assert_eq!(ring.resume_from(Some("B-3")), None, "entry 4 left the ring");
        assert_eq!(ring.resume_from(Some("A-4")), None, "another boot");
        assert_eq!(
            ring.resume_from(Some("B-11")),
            None,
            "a position not yet made"
        );
        assert_eq!(ring.resume_from(None), None);
        assert_eq!(snapshot(0, None).resume_from(Some("B-0")), Some(0));
    }
}
