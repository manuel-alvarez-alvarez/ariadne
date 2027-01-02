//! Server-sent domain events: the live view of everything the daemon changes.

use std::convert::Infallible;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use axum::extract::{Query, State};
use axum::response::sse::{Event, Sse};
use futures_util::stream::once;
use futures_util::{Stream, StreamExt};
use tracing::warn;

use futures_util::stream::BoxStream;
use tokio::sync::broadcast::error::RecvError;
use tokio::time::Instant;

use super::AppState;
use super::sse;
use crate::link::Entry;
use ariadne_api::stream::{DomainEvent, EventStreamQuery, HeartbeatDto, LinkDto, ResyncDto};

/// Subscribe to the live domain-event stream.
///
/// Every state change in the daemon — from HTTP calls, from the scheduler and
/// from agent activity alike — is published here. Each message carries a fresh
/// ULID `id`, the event kind as its `event` name, and the full updated DTO as
/// `data`, so clients patch their state without refetching.
///
/// Not every event is a database write. `task_branch_updated` is published by
/// the daemon's watch on each live task's branch ref, so a commit an agent
/// makes in its worktree — which changes nothing in the store — still says
/// that the task's diff (`GET /v1/tasks/{id}/diff`) is no longer the one you
/// hold. It carries the branch and the full sha of its new head.
///
/// There is **no replay or backfill**: the `id` is informational and
/// `Last-Event-ID` is ignored. On (re)connect, refetch the REST state you care
/// about and then follow the stream.
///
/// Besides the domain events there is a `heartbeat` event (a `HeartbeatDto`:
/// the daemon's `version` and its `started_at`), sent as the connection opens
/// and every 15 s an idle connection goes without one. It is a named event
/// rather than the SSE comment other streams keep alive with, because a
/// browser's `EventSource` never surfaces a comment: a client watches it to
/// tell a live daemon from a dead one, and a changed `started_at` to tell a
/// restarted daemon from the one it was talking to.
///
/// A source daemon names itself with `source`, its persistent daemon ID.
/// Its stream then also carries `source_post` frames (`SourcePostDto`): the
/// posts of worker agents to the orchestrator of that source
/// (posts-to-a-session). A post goes on the newest open stream of the source
/// alone, at once, and no stream gets it again.
///
/// A source daemon that sends `link=v1` opens a link stream (daemon-link). It
/// carries only the task, branch and session frames of the source's tasks,
/// `host_updated` and `host_deleted` of `local`, and the posts. Each such
/// frame has its ring position as `id`. With `after`, a position of the
/// current ring, the stream sends each later frame again. A `link` frame
/// (`LinkDto`) then says whether it did, and an idle stream sends a
/// `heartbeat` with its `cursor` at each host check.
///
/// A client that falls too far behind loses events. It is never left silently
/// stale: the daemon sends a final `resync` event (`{"missed": n}`) and closes
/// the connection, so an `EventSource` reconnects and takes the refetch path
/// above.
#[utoipa::path(get, path = "/v1/events/stream", tag = "events",
    params(EventStreamQuery),
    responses((status = 200,
        description = "SSE stream of domain events (text/event-stream). No replay on \
                       reconnect: refetch REST state first. A `heartbeat` event \
                       (HeartbeatDto) opens the connection and repeats every 15 idle \
                       seconds. A lagging client gets a final `resync` event (ResyncDto) \
                       and the connection is closed. `task_branch_updated` (TaskBranchDto) \
                       comes from the daemon's watch on the task branch rather than from a \
                       store write: it says a commit landed and the task's diff has moved. \
                       A stream with `source` also carries `source_post` (SourcePostDto). \
                       A stream with `link=v1` is a link stream: frames of the source's \
                       tasks only, positions as `id`, a replay from `after`, and a `link` \
                       frame (LinkDto).",
        content_type = "text/event-stream", body = DomainEvent)))]
pub(super) async fn stream(
    State(state): State<AppState>,
    Query(q): Query<EventStreamQuery>,
) -> super::error::ApiResult<Sse<impl Stream<Item = Result<Event, Infallible>>>> {
    if q.task.is_some() && q.tree.is_some() {
        return Err(super::error::ApiError::bad_request(
            super::events::TASK_AND_TREE,
        ));
    }
    // The tasks of the tree as it stands, which grows with each subtask that
    // a later `task_created` names.
    let tree = match &q.tree {
        Some(id) => Some(std::sync::Mutex::new(
            state
                .store
                .tree_task_ids(id)
                .await?
                .into_iter()
                .collect::<std::collections::HashSet<String>>(),
        )),
        None => None,
    };
    let (goal, task) = (q.goal, q.task);
    // Open before the stream returns, so a post sent once the source holds
    // this stream finds it.
    let posts = q
        .source
        .as_deref()
        .map(|source| state.source_posts.open(source));
    // Not a `DomainEvent`: like `resync`, it describes the stream and the
    // daemon behind it, not a change in the daemon's state. No `id` either —
    // it is the same frame over and over, and one that never moves says
    // nothing an `EventSource` can use.
    let beat = sse::json_event("heartbeat", state.heartbeat());
    // Sent before the subscription is followed, so a client knows on open
    // which daemon it reached rather than 15 s later.
    let hello = once({
        let beat = beat.clone();
        async move { Ok(beat) }
    });
    let client = crate::metrics::EventStreamClient::open();
    let ended = Arc::new(AtomicBool::new(false));
    let resync_sent = ended.clone();
    let events: BoxStream<'static, Result<Event, Infallible>> = if q.link.as_deref() == Some("v1") {
        link_frames(
            &state,
            q.source.clone(),
            q.after.as_deref(),
            client,
            ended.clone(),
        )
        .boxed()
    } else {
        sse::follow(
            state.events.subscribe(),
            move |event| {
                // Held by the stream, so the follower is counted until it goes.
                let _ = &client;
                if let Some(tree) = &tree {
                    let mut tree = tree.lock().unwrap_or_else(|held| held.into_inner());
                    if let DomainEvent::TaskCreated(created) = &event.event
                        && created
                            .parent_id
                            .as_ref()
                            .is_some_and(|parent| tree.contains(parent))
                    {
                        tree.insert(created.id.clone());
                    }
                    if !event.task_id.as_ref().is_some_and(|id| tree.contains(id)) {
                        return None;
                    }
                }
                // Filtered out: keep waiting rather than end the stream.
                event
                    .matches(goal.as_deref(), task.as_deref())
                    .then(|| sse::identified_event(event.event.kind(), event.event.payload()))
            },
            move |missed| {
                // `resync` is the last frame: no post follows it.
                resync_sent.store(true, Ordering::SeqCst);
                warn!(missed, "event stream subscriber lagged; signalling resync");
                crate::metrics::record_events_resync();
                Some(sse::identified_event("resync", ResyncDto { missed }))
            },
        )
        .boxed()
    };
    let posts = futures_util::stream::unfold(posts, |posts| async move {
        let (open, mut rx) = posts?;
        let post = rx.recv().await?;
        let event = sse::identified_event("source_post", post);
        Some((Ok(event), Some((open, rx))))
    });
    let merged = with_posts(events, posts, ended);
    Ok(sse::respond_alive(hello.chain(merged), beat))
}

/// The frames of a link stream after its opening `heartbeat` (daemon-link,
/// "Frames of a link stream" to "No cursor on the opening heartbeat",
/// "Heartbeat of a link stream"): the replay from `after` where the ring still
/// holds it, the `link` frame, then each newer entry that the filter of
/// `source` passes. An idle stream sends a `heartbeat` with its cursor each
/// `host_check`.
fn link_frames(
    state: &AppState,
    source: Option<String>,
    after: Option<&str>,
    client: crate::metrics::EventStreamClient,
    ended: Arc<AtomicBool>,
) -> impl Stream<Item = Result<Event, Infallible>> + use<> {
    let (snapshot, live) = state.link.follow();
    let cursor = snapshot.newest_position();
    let resumed = snapshot.resume_from(after);
    let mut opening: Vec<Event> = Vec::new();
    if let Some(after) = resumed {
        opening.extend(
            snapshot
                .entries
                .iter()
                .filter(|entry| entry.seq > after && entry.passes(source.as_deref()))
                .filter_map(frame_of),
        );
    }
    opening.push(sse::json_event(
        "link",
        LinkDto {
            resumed: resumed.is_some(),
            cursor: cursor.clone(),
        },
    ));
    let beat = state.heartbeat();
    let idle = state.hosts.timeouts().host_check;
    let live = futures_util::stream::unfold(
        LiveLink {
            live,
            source,
            cursor,
            deadline: Instant::now() + idle,
            closing: false,
            _client: client,
            ended,
        },
        move |mut link| {
            let beat = beat.clone();
            async move {
                if link.closing {
                    return None;
                }
                loop {
                    let next = tokio::time::timeout_at(link.deadline, link.live.recv()).await;
                    let entry = match next {
                        Err(_) => {
                            link.deadline = Instant::now() + idle;
                            let beat = HeartbeatDto {
                                cursor: Some(link.cursor.clone()),
                                ..beat
                            };
                            return Some((Ok(sse::json_event("heartbeat", beat)), link));
                        }
                        Ok(Ok(entry)) => entry,
                        Ok(Err(RecvError::Lagged(_))) => {
                            // `resync` is the last frame: no post follows it.
                            link.ended.store(true, Ordering::SeqCst);
                            link.closing = true;
                            crate::metrics::record_events_resync();
                            let resync = sse::json_event("resync", ResyncDto { missed: 1 });
                            return Some((Ok(resync), link));
                        }
                        Ok(Err(RecvError::Closed)) => return None,
                    };
                    link.cursor = entry.position.clone();
                    if entry.passes(link.source.as_deref())
                        && let Some(frame) = frame_of(&entry)
                    {
                        link.deadline = Instant::now() + idle;
                        return Some((Ok(frame), link));
                    }
                }
            }
        },
    );
    futures_util::stream::iter(opening.into_iter().map(Ok)).chain(live)
}

/// What a live link stream holds between two frames.
struct LiveLink {
    live: tokio::sync::broadcast::Receiver<Arc<Entry>>,
    source: Option<String>,
    /// The newest position this stream sent or left out.
    cursor: String,
    /// When the stream sends a `heartbeat` if no frame goes before.
    deadline: Instant,
    closing: bool,
    /// Held by the stream, so the follower is counted until it goes.
    _client: crate::metrics::EventStreamClient,
    ended: Arc<AtomicBool>,
}

/// The frame of a ring entry, with its position as `id`.
fn frame_of(entry: &Arc<Entry>) -> Option<Event> {
    let event = entry.event.as_ref()?;
    Some(sse::positioned_event(
        &entry.position,
        event.kind(),
        event.payload(),
    ))
}

/// The domain events and the posts as one stream. The domain events end it,
/// and so does the flag `ended` once it is set: a post that is ready when the
/// last event goes out never follows it.
fn with_posts<T>(
    events: impl Stream<Item = T>,
    posts: impl Stream<Item = T>,
    ended: Arc<AtomicBool>,
) -> impl Stream<Item = T> {
    let events = events.map(Some).chain(once(async { None }));
    let posts = posts
        .take_while(move |_| std::future::ready(!ended.load(Ordering::SeqCst)))
        .map(Some);
    futures_util::stream::select(events, posts)
        .take_while(|frame| std::future::ready(frame.is_some()))
        .filter_map(std::future::ready)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_post_that_is_ready_never_follows_the_resync() {
        let ended = Arc::new(AtomicBool::new(false));
        let flag = ended.clone();
        let events = futures_util::stream::iter(["resync"]).inspect(move |_| {
            flag.store(true, Ordering::SeqCst);
        });
        // Ready only once the resync is out, as after a lag with a queued post.
        let waiting = ended.clone();
        let posts = once(async move {
            while !waiting.load(Ordering::SeqCst) {
                tokio::task::yield_now().await;
            }
            "source_post"
        });
        let frames: Vec<_> = with_posts(events, posts, ended).collect().await;
        assert_eq!(frames, ["resync"]);
    }
}
