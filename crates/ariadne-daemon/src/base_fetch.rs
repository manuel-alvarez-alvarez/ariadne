//! One recent fetch of a base branch, shared by the reads of pull requests
//! (pull-requests): a fetch goes to the forge and takes a second or more.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::{Result, anyhow};
use tokio::time::Instant;

use crate::timeouts::Timeouts;

/// The fetches held, one for each repository, remote and base branch.
#[derive(Clone)]
pub struct BaseFetches {
    reuse: Duration,
    slots: Arc<Mutex<HashMap<BaseBranch, Slot>>>,
}

/// What one fetch is of. Every worktree of a repository shares its refs, so
/// one fetch serves them all.
#[derive(Clone, PartialEq, Eq, Hash)]
pub(crate) struct BaseBranch {
    pub repository_id: String,
    pub remote: String,
    pub base: String,
}

/// Locked while its fetch runs, so the reads of one branch wait for it.
type Slot = Arc<tokio::sync::Mutex<Option<Fetched>>>;

struct Fetched {
    at: Instant,
    /// What the fetch answered, a failure as its whole message.
    answer: Result<Option<String>, String>,
}

impl Fetched {
    fn answer(&self) -> Result<Option<String>> {
        self.answer.clone().map_err(|e| anyhow!(e))
    }
}

impl Default for BaseFetches {
    fn default() -> Self {
        Self::new(Timeouts::default().base_fetch_reuse)
    }
}

impl BaseFetches {
    /// Fetches that stand for `reuse` from the moment each one ends.
    pub fn new(reuse: Duration) -> Self {
        Self {
            reuse,
            slots: Arc::default(),
        }
    }

    /// How many reads are at a fetch now, the one that runs it included.
    /// A test waits for this before it lets a held fetch end.
    pub fn readers(&self) -> usize {
        let slots = self.slots.lock().expect("base fetches");
        // The map holds each slot once; each read holds it once more.
        slots.values().map(|slot| Arc::strong_count(slot) - 1).sum()
    }

    /// The answer of the last fetch of `branch` while it stands, else of
    /// `fetch`, which runs once however many reads ask at the same time.
    pub(crate) async fn get(
        &self,
        branch: BaseBranch,
        fetch: impl Future<Output = Result<Option<String>>> + Send + 'static,
    ) -> Result<Option<String>> {
        let slot = self
            .slots
            .lock()
            .expect("base fetches")
            .entry(branch)
            .or_default()
            .clone();
        let mut held = slot.lock_owned().await;
        if let Some(fetched) = held.as_ref().filter(|f| f.at.elapsed() < self.reuse) {
            return fetched.answer();
        }
        // A task of its own: a read that goes away leaves the fetch running,
        // and the reads that wait for it still get its answer.
        tokio::spawn(async move {
            let answer = fetch.await.map_err(|e| format!("{e:#}"));
            held.insert(Fetched {
                at: Instant::now(),
                answer,
            })
            .answer()
        })
        .await?
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use tokio::sync::watch;

    use super::*;

    fn branch(repository: &str, remote: &str, base: &str) -> BaseBranch {
        BaseBranch {
            repository_id: repository.into(),
            remote: remote.into(),
            base: base.into(),
        }
    }

    fn main_branch() -> BaseBranch {
        branch("r1", "origin", "main")
    }

    /// A fetch that counts itself, and answers its own number.
    fn counted(count: &Arc<AtomicUsize>) -> impl Future<Output = Result<Option<String>>> + use<> {
        let count = count.clone();
        async move { Ok(Some((count.fetch_add(1, Ordering::SeqCst) + 1).to_string())) }
    }

    /// [`counted`], holding until `open` says so.
    fn gated(
        count: &Arc<AtomicUsize>,
        mut open: watch::Receiver<bool>,
    ) -> impl Future<Output = Result<Option<String>>> + use<> {
        let fetch = counted(count);
        async move {
            let answer = fetch.await;
            open.wait_for(|open| *open).await?;
            answer
        }
    }

    /// [`gated`], then failing.
    fn unreachable(
        count: &Arc<AtomicUsize>,
        open: watch::Receiver<bool>,
    ) -> impl Future<Output = Result<Option<String>>> + use<> {
        let fetch = gated(count, open);
        async move {
            fetch.await?;
            Err(anyhow!("no route").context("cannot fetch"))
        }
    }

    /// Wait until `readers` reads are at a fetch.
    async fn arrived(fetches: &BaseFetches, readers: usize) {
        while fetches.readers() < readers {
            tokio::task::yield_now().await;
        }
    }

    #[tokio::test(start_paused = true)]
    async fn a_fetch_stands_for_30_seconds() {
        let fetches = BaseFetches::default();
        let count = Arc::new(AtomicUsize::new(0));
        let read = async || fetches.get(main_branch(), counted(&count)).await.unwrap();

        assert_eq!(read().await.as_deref(), Some("1"));
        tokio::time::advance(Duration::from_millis(29_999)).await;
        assert_eq!(read().await.as_deref(), Some("1"));
        assert_eq!(count.load(Ordering::SeqCst), 1);

        tokio::time::advance(Duration::from_millis(1)).await;
        assert_eq!(read().await.as_deref(), Some("2"));
        assert_eq!(count.load(Ordering::SeqCst), 2);
    }

    #[tokio::test(start_paused = true)]
    async fn each_repository_remote_and_base_has_a_fetch_of_its_own() {
        let fetches = BaseFetches::default();
        let count = Arc::new(AtomicUsize::new(0));
        for branch in [
            main_branch(),
            branch("r2", "origin", "main"),
            branch("r1", "upstream", "main"),
            branch("r1", "origin", "next"),
            main_branch(),
        ] {
            fetches.get(branch, counted(&count)).await.unwrap();
        }
        assert_eq!(count.load(Ordering::SeqCst), 4);
    }

    #[tokio::test]
    async fn a_read_that_goes_away_leaves_its_fetch_to_the_reads_that_wait() {
        let fetches = BaseFetches::default();
        let count = Arc::new(AtomicUsize::new(0));
        let (open, gate) = watch::channel(false);
        let start = |fetch| {
            let fetches = fetches.clone();
            tokio::spawn(async move { fetches.get(main_branch(), fetch).await.unwrap() })
        };

        let first = start(gated(&count, gate.clone()));
        while count.load(Ordering::SeqCst) == 0 {
            tokio::task::yield_now().await;
        }
        first.abort();
        assert!(first.await.unwrap_err().is_cancelled());
        let waiting = [
            start(gated(&count, gate.clone())),
            start(gated(&count, gate.clone())),
            start(gated(&count, gate)),
        ];
        // The fetch of the read that went away, and the three that wait.
        arrived(&fetches, 4).await;
        open.send(true).unwrap();

        for read in waiting {
            assert_eq!(read.await.unwrap().as_deref(), Some("1"));
        }
        assert_eq!(count.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn a_failed_fetch_answers_every_read_that_waits_and_each_later_one_of_its_time() {
        let fetches = BaseFetches::default();
        let count = Arc::new(AtomicUsize::new(0));
        let (open, gate) = watch::channel(false);
        let waiting = [(); 3].map(|()| {
            let fetches = fetches.clone();
            let fetch = unreachable(&count, gate.clone());
            tokio::spawn(async move { fetches.get(main_branch(), fetch).await })
        });
        arrived(&fetches, 3).await;
        open.send(true).unwrap();

        let mut answers = Vec::new();
        for read in waiting {
            answers.push(read.await.unwrap());
        }
        answers.push(fetches.get(main_branch(), unreachable(&count, gate)).await);
        for answer in answers {
            assert_eq!(
                format!("{:#}", answer.unwrap_err()),
                "cannot fetch: no route"
            );
        }
        assert_eq!(count.load(Ordering::SeqCst), 1);
    }
}
