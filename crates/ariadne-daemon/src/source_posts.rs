//! The open event streams of source daemons, on a worker (039).
//!
//! A worker has no call to its source: a post of a worker agent to the source
//! orchestrator goes out as a `source_post` frame on an event stream that the
//! source holds open here. Nothing holds a post for a later stream, so a
//! reconnect never delivers one again.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use ariadne_api::messages::{SourcePostDto, WatchdogPostDto, WatchdogQuestionDto};
use tokio::sync::mpsc;

/// A frame that goes out one time at most on a stream of a source.
#[derive(Debug, Clone)]
pub(crate) enum SourceFrame {
    Post(SourcePostDto),
    WatchdogPost(WatchdogPostDto),
    WatchdogQuestion(WatchdogQuestionDto),
}

struct Open {
    id: u64,
    /// Whether the source opened the stream with `watchdog=v1` (042 rule 85).
    watchdog: bool,
    tx: mpsc::UnboundedSender<SourceFrame>,
}

type Streams = HashMap<String, Vec<Open>>;

/// Each open stream of each source, by its daemon ID. Cheap to clone: every
/// clone is the same.
#[derive(Clone, Default)]
pub struct SourcePosts {
    streams: Arc<Mutex<Streams>>,
    next: Arc<AtomicU64>,
}

/// One open stream of a source. Its drop closes it.
pub(crate) struct OpenStream {
    posts: SourcePosts,
    source: String,
    id: u64,
}

impl Drop for OpenStream {
    fn drop(&mut self) {
        let mut streams = self.posts.streams.lock().unwrap();
        if let Some(open) = streams.get_mut(&self.source) {
            open.retain(|o| o.id != self.id);
            if open.is_empty() {
                streams.remove(&self.source);
            }
        }
    }
}

impl SourcePosts {
    /// Open a stream of `source`: the posts for it arrive on the receiver
    /// while the [`OpenStream`] lives.
    pub(crate) fn open(
        &self,
        source: &str,
        watchdog: bool,
    ) -> (OpenStream, mpsc::UnboundedReceiver<SourceFrame>) {
        let (tx, rx) = mpsc::unbounded_channel();
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        self.streams
            .lock()
            .unwrap()
            .entry(source.to_string())
            .or_default()
            .push(Open { id, watchdog, tx });
        let open = OpenStream {
            posts: self.clone(),
            source: source.to_string(),
            id,
        };
        (open, rx)
    }

    /// Whether `source` holds a stream open here.
    pub(crate) fn is_open(&self, source: &str) -> bool {
        self.streams
            .lock()
            .unwrap()
            .get(source)
            .is_some_and(|open| open.iter().any(|o| !o.tx.is_closed()))
    }

    /// Whether `source` holds a stream open here that takes the watchdog
    /// frames.
    pub(crate) fn takes_watchdog(&self, source: &str) -> bool {
        self.streams
            .lock()
            .unwrap()
            .get(source)
            .is_some_and(|open| open.iter().any(|o| o.watchdog && !o.tx.is_closed()))
    }

    /// Hand `post` to the newest open stream of `source`, and to that one
    /// alone, so the source gets it one time at most. `false` where no stream
    /// of the source is open.
    pub(crate) fn send(&self, source: &str, post: SourcePostDto) -> bool {
        self.hand(source, SourceFrame::Post(post), false)
    }

    /// As [`Self::send`] for a watchdog frame, which only a stream with
    /// `watchdog=v1` takes.
    pub(crate) fn send_watchdog(&self, source: &str, frame: SourceFrame) -> bool {
        self.hand(source, frame, true)
    }

    fn hand(&self, source: &str, frame: SourceFrame, watchdog: bool) -> bool {
        let streams = self.streams.lock().unwrap();
        let Some(open) = streams.get(source) else {
            return false;
        };
        let mut frame = frame;
        for o in open.iter().rev().filter(|o| o.watchdog || !watchdog) {
            match o.tx.send(frame) {
                Ok(()) => return true,
                Err(mpsc::error::SendError(back)) => frame = back,
            }
        }
        false
    }
}
