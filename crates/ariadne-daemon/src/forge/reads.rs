//! Identical detail reads of the forge that run at the same time share one
//! (pull-requests): a read goes to the forge and takes a second or more.
//!
//! The reads of one request run one after the other. A caller that waits for
//! its turn takes the last read where that one is new enough for it
//! ([`Wanted`]), and else runs its own, which the callers behind it can take.
//! Time is a counter of asks, starts and ends, not a clock.

use std::collections::HashMap;
use std::ops::Deref;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use tokio::sync::OwnedMutexGuard;

use super::pulls::ForgeDetails;

/// What makes two detail reads the same one.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct ReadKey {
    pub repository: String,
    pub number: i64,
    pub login: String,
}

/// One detail read of the forge, as every caller that shares it gets it.
#[derive(Debug)]
pub(crate) struct DetailRead {
    /// [`super::live::LivePulls::generation`] as the read began.
    pub since: u64,
    pub details: Result<ForgeDetails, String>,
}

/// Which reads a caller takes, fixed at the moment it asks.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Wanted {
    asked: u64,
    /// Only a read that began after the ask.
    later: bool,
}

struct Done {
    started: u64,
    ended: u64,
    read: Arc<DetailRead>,
}

/// Locked while its read runs and while a caller keeps what it found.
type Slot = Arc<tokio::sync::Mutex<Option<Done>>>;

#[derive(Clone, Default)]
pub struct DetailReads {
    ticks: Arc<AtomicU64>,
    slots: Arc<Mutex<HashMap<ReadKey, Slot>>>,
}

impl std::fmt::Debug for DetailReads {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DetailReads").finish_non_exhaustive()
    }
}

/// A caller's turn at one request's reads. No other caller gets the same or
/// a later read until this one drops, so what each one keeps of a read is
/// kept in the order the reads ran.
pub(crate) struct Turn {
    read: Arc<DetailRead>,
    held: OwnedMutexGuard<Option<Done>>,
}

impl Deref for Turn {
    type Target = DetailRead;

    fn deref(&self) -> &DetailRead {
        &self.read
    }
}

impl Drop for Turn {
    fn drop(&mut self) {
        // Only a caller that waits now can take this read: with none, the
        // slot holds it for nobody. The map and this turn hold the slot.
        if Arc::strong_count(OwnedMutexGuard::mutex(&self.held)) == 2 {
            *self.held = None;
        }
    }
}

fn tick(ticks: &AtomicU64) -> u64 {
    ticks.fetch_add(1, Ordering::SeqCst) + 1
}

impl DetailReads {
    /// A read that runs now, or a later one: what the desktop's panel takes.
    pub(crate) fn running(&self) -> Wanted {
        Wanted {
            asked: tick(&self.ticks),
            later: false,
        }
    }

    /// A read that begins after this call, so never an earlier one: what a
    /// session, a fetch and the read after a write take.
    pub(crate) fn later(&self) -> Wanted {
        Wanted {
            asked: tick(&self.ticks),
            later: true,
        }
    }

    /// How many callers are at a read now, the one that runs it included.
    /// A test waits for this before it lets a held read end.
    pub fn readers(&self) -> usize {
        let slots = self.slots.lock().expect("detail reads");
        // The map holds each slot once; each caller holds it once more.
        slots.values().map(|slot| Arc::strong_count(slot) - 1).sum()
    }

    /// The last read of `key` where `wanted` takes it, else `read`, run now.
    pub(crate) async fn read(
        &self,
        key: ReadKey,
        wanted: Wanted,
        read: impl Future<Output = DetailRead> + Send + 'static,
    ) -> Turn {
        let slot = self
            .slots
            .lock()
            .expect("detail reads")
            .entry(key)
            .or_default()
            .clone();
        let mut held = slot.lock_owned().await;
        if let Some(done) = held.as_ref() {
            let at = if wanted.later {
                done.started
            } else {
                done.ended
            };
            if at > wanted.asked {
                return Turn {
                    read: done.read.clone(),
                    held,
                };
            }
        }
        let ticks = self.ticks.clone();
        // A task of its own: a caller that goes away leaves the read running,
        // and the callers that wait for it still get its answer.
        tokio::spawn(async move {
            let started = tick(&ticks);
            let read = Arc::new(read.await);
            *held = Some(Done {
                started,
                ended: tick(&ticks),
                read: read.clone(),
            });
            Turn { read, held }
        })
        .await
        .expect("a detail read ends")
    }
}
