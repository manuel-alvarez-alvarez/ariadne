//! Session pages for Ariadne work.
use crate::http::FarScope;
use crate::http::convert::session_entries;
use anyhow::Result;
use ariadne_api::sessions::{SessionEntryDto, SessionPageDto, SessionPageQuery};
use ariadne_core::Seat;
use ariadne_core::models::agent_of;
use ariadne_store::{
    AgentSession, SessionFilter, SessionKey, SessionPageFilter, SessionTitleFilter, Store,
};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use chrono::{DateTime, TimeDelta, Utc};
use serde::{Deserialize, Serialize};
use std::cmp::Reverse;
use std::path::{Path, PathBuf};
/// How far back the listing looks when no bound of the caller's own says
/// otherwise: a session nobody has touched in a week is history.
const DEFAULT_WINDOW_DAYS: i64 = 7;

#[derive(Debug)]
pub(crate) enum QueryError {
    /// A cursor this daemon did not write.
    InvalidCursor,
    /// A filter whose value cannot be read.
    InvalidFilter(String),
}

impl std::fmt::Display for QueryError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidCursor => write!(f, "the cursor is not one this daemon wrote"),
            Self::InvalidFilter(message) => write!(f, "{message}"),
        }
    }
}

/// The query of one listing request, read once: every value parsed, and the
/// page it asks for.
pub(crate) struct Filter {
    agent: Option<String>,
    goal: Option<String>,
    task: Option<String>,
    tree: Option<String>,
    pull_request: Option<String>,
    status: Option<ariadne_core::SessionStatus>,
    seat: Option<Seat>,
    attention: bool,
    dir: Option<PathBuf>,
    /// The lower bound on activity: the caller's own, or the default window.
    since: Option<DateTime<Utc>>,
    until: Option<DateTime<Utc>>,
    /// Lower-cased once, for the case-insensitive match.
    q: Option<String>,
    all: bool,
    limit: usize,
    after: Option<SortKey>,
}

impl Filter {
    pub(crate) fn parse(query: &SessionPageQuery) -> Result<Self, QueryError> {
        let bound = |name: &str, value: &Option<String>| match value {
            Some(value) => moment(value).map(Some).ok_or_else(|| {
                QueryError::InvalidFilter(format!("{name} is not RFC 3339: {value}"))
            }),
            None => Ok(None),
        };
        let dir = match &query.dir {
            Some(dir) if Path::new(dir).is_absolute() => Some(PathBuf::from(dir)),
            Some(dir) => {
                return Err(QueryError::InvalidFilter(format!(
                    "dir is not an absolute path: {dir}"
                )));
            }
            None => None,
        };
        let after = match &query.cursor {
            Some(cursor) => Some(Cursor::decode(cursor).ok_or(QueryError::InvalidCursor)?),
            None => None,
        };
        if query.task.is_some() && query.tree.is_some() {
            return Err(QueryError::InvalidFilter(
                "`task` and `tree` cannot both be set: `task` keeps one task, and `tree` \
                 keeps it with its subtasks"
                    .into(),
            ));
        }
        let all = query.all.unwrap_or(false);
        let since = bound("since", &query.since)?;
        let until = bound("until", &query.until)?;
        // The window the listing defaults to. A bound of the caller's own,
        // either way round, is the window they asked for, and `all` is none.
        let window = (!all && since.is_none() && until.is_none())
            .then(|| Utc::now() - TimeDelta::days(DEFAULT_WINDOW_DAYS));
        Ok(Self {
            agent: query.agent.clone(),
            goal: query.goal.clone(),
            task: query.task.clone(),
            tree: query.tree.clone(),
            pull_request: query.pull_request.clone(),
            status: query.status,
            seat: query.seat,
            attention: query.attention.unwrap_or(false),
            dir,
            since: since.or(window),
            until,
            q: query.q.as_ref().map(|q| q.to_lowercase()),
            all,
            limit: query.limit(),
            after: after.as_ref().map(Cursor::key),
        })
    }

    /// Whether the bounds keep a session last active then. A session whose
    /// activity cannot be read is outside every bound: nothing places it.
    fn within(&self, activity: Option<DateTime<Utc>>) -> bool {
        self.since
            .is_none_or(|since| activity.is_some_and(|at| at >= since))
            && self
                .until
                .is_none_or(|until| activity.is_some_and(|at| at <= until))
    }

    fn matches_agent(&self, agent_id: &str) -> bool {
        self.agent.as_ref().is_none_or(|agent| agent == agent_id)
    }

    fn matches_dir(&self, directory: Option<&str>) -> bool {
        self.dir.as_ref().is_none_or(|dir| {
            directory.is_some_and(|directory| Path::new(directory).starts_with(dir))
        })
    }

    fn matches_title(&self, title: Option<&str>) -> bool {
        self.q
            .as_ref()
            .is_none_or(|q| title.is_some_and(|title| title.to_lowercase().contains(q)))
    }

    /// The same filters as the store applies them to its own rows. `live` has
    /// the titles of the pull requests, which the store does not hold.
    fn of_store(&self, live: &crate::forge::live::LivePulls) -> SessionPageFilter {
        SessionPageFilter {
            rows: SessionFilter {
                goal_id: self.goal.clone(),
                task_id: self.task.clone(),
                tree_id: self.tree.clone(),
                pull_request_id: self.pull_request.clone(),
                status: self.status,
                live_only: self.live_only(),
                attention_only: self.attention,
            },
            agent: self.agent.clone(),
            seat: self.seat,
            dir: self.dir.clone(),
            since: self.since,
            until: self.until,
            title: self.q.as_ref().map(|q| SessionTitleFilter {
                text: q.clone(),
                pull_requests: live.titled(q),
            }),
        }
    }

    /// The far tasks whose sessions the listing reads off their workers: none
    /// without a goal, task or tree filter, and none for a pull
    /// request filter, which no far session matches.
    pub(crate) fn far_scope(&self) -> Option<FarScope<'_>> {
        let narrowed = self.goal.is_some() || self.task.is_some() || self.tree.is_some();
        (self.pull_request.is_none() && narrowed).then_some(FarScope {
            goal: self.goal.as_deref(),
            task: self.task.as_deref(),
            tree: self.tree.as_deref(),
        })
    }

    /// Whether a worker's row of a far task passes the filters a local row
    /// passes: the worker is asked for every row of the task.
    fn keeps_far(&self, entry: &SessionEntryDto) -> bool {
        let activity = entry
            .last_activity_at
            .as_deref()
            .or(entry.created_at.as_deref())
            .and_then(moment);
        self.matches_agent(&entry.agent_id)
            && self.seat.is_none_or(|seat| entry.seat == Some(seat))
            && self
                .status
                .is_none_or(|status| entry.status == Some(status))
            && (!self.live_only() || entry.status.is_some_and(|status| status.is_live()))
            && (!self.attention || entry.attention_reason.is_some())
            && self.matches_dir(entry.working_directory.as_deref())
            && self.within(activity)
            && self.matches_title(entry.title.as_deref())
    }

    /// Only live sessions, which is what the listing is for. A named status
    /// is that choice made precisely, and `all` is the history asked for.
    fn live_only(&self) -> bool {
        !self.all && self.status.is_none()
    }
}

/// The title `ariadne session ls` shows one session, read for that session
/// alone: the title of its row, and for a pull request session the request's
/// title with its URL beside it, as the CLI sets it.
pub(crate) async fn title_of(
    state: &crate::http::AppState,
    session: &AgentSession,
) -> Option<String> {
    let store = &state.store;
    // The request as `GET /v1/pull-requests/{id}` reads it: held, or read
    // off the forge where nothing has read it yet.
    let pull = match &session.pull_request_id {
        Some(id) => match store.get_pull_request(id).await {
            Ok(row) => crate::http::pull_requests::read_held(state, row).await.ok(),
            Err(_) => None,
        },
        None => None,
    };
    if let Some(pull) = &pull {
        return Some(format!("{} ({})", pull.title, pull.url));
    }
    if let Some(task) = &session.task_id
        && let Ok(task) = store.get_task(task).await
    {
        return Some(task.title);
    }
    let goal = session.goal_id.as_ref()?;
    store.get_goal(goal).await.ok().map(|goal| goal.title)
}

/// One row of the listing before the page is cut: what it takes to build the
/// entry, once the page is known.
enum Row {
    Ariadne(Box<AgentSession>),
    /// A worker's row of a far task, already under its `far~` id (hosts).
    Far(Box<SessionEntryDto>),
}

/// When a session was last active, for the order and the window: a row
/// nothing has been heard from is as old as the row itself.
fn activity_of(session: &AgentSession) -> String {
    session
        .last_activity_at
        .clone()
        .unwrap_or_else(|| session.created_at.clone())
}

/// The rows of the far tasks' sessions that the filters keep.
fn far_rows(filter: &Filter, far: Vec<SessionEntryDto>) -> Vec<(SortKey, Row)> {
    far.into_iter()
        .filter(|entry| filter.keeps_far(entry))
        .map(|entry| {
            let key = sort_key(
                &far_activity(&entry),
                entry.agent_id.clone(),
                entry.id.clone(),
            );
            (key, Row::Far(Box::new(entry)))
        })
        .collect()
}

/// [`activity_of`] for a worker's row.
fn far_activity(entry: &SessionEntryDto) -> String {
    entry
        .last_activity_at
        .clone()
        .or_else(|| entry.created_at.clone())
        .unwrap_or_default()
}

/// A row of this daemon at its place in the listing.
fn own_row(session: AgentSession) -> (SortKey, Row) {
    let agent_id = agent_of(&session.model).to_string();
    let key = sort_key(&activity_of(&session), agent_id, session.id.clone());
    (key, Row::Ariadne(Box::new(session)))
}

/// One page of sessions, newest activity first, from just after the
/// cursor's row. `far` holds the worker rows of the far tasks in the
/// filter's scope, which sort and page with the local rows.
///
/// The store filters, sorts, counts and cuts the local rows, so no local row
/// beyond the page is loaded. The first rows of the merged listing are among
/// the first local rows and the far rows.
///
/// The cursor is a keyset over the sort key, so a page cut from a newer
/// listing continues from the same row rather than the same offset.
pub(crate) async fn page(
    store: &Store,
    live: &crate::forge::live::LivePulls,
    filter: &Filter,
    far: Vec<SessionEntryDto>,
) -> Result<SessionPageDto> {
    let after = filter
        .after
        .as_ref()
        .map(|(activity, agent_id, id)| SessionKey {
            activity: activity.0,
            agent_id: agent_id.clone(),
            id: id.clone(),
        });
    let wanted = filter.of_store(live);
    // One row past the page says whether another page follows.
    let local = store
        .session_page(&wanted, after.as_ref(), filter.limit + 1)
        .await?;
    let mut rows = far_rows(filter, far);
    let total = local.total + rows.len();
    if let Some(after) = &filter.after {
        rows.retain(|(key, _)| key > after);
    }
    rows.extend(local.sessions.into_iter().map(own_row));
    rows.sort_by(|left, right| left.0.cmp(&right.0));
    let more = rows.len() > filter.limit;
    rows.truncate(filter.limit);
    let next_cursor = rows
        .last()
        .filter(|_| more)
        .map(|(key, row)| Cursor::of(key, row).encode());

    let own = rows.iter().filter_map(|(_, row)| match row {
        Row::Ariadne(session) => Some((**session).clone()),
        Row::Far(_) => None,
    });
    // A row that `q` kept shows the title that `q` matched, though the
    // request has another one since.
    let pull_title = |id: &str| match &wanted.title {
        Some(matched) => matched.pull_requests.get(id).cloned(),
        None => live.title(id),
    };
    let daemon_id = store.daemon_id().await?;
    let mut own = session_entries(own.collect(), &local.parts, &daemon_id, pull_title).into_iter();
    let sessions = rows
        .into_iter()
        .filter_map(|(_, row)| match row {
            Row::Ariadne(_) => own.next(),
            Row::Far(entry) => Some(*entry),
        })
        .collect();
    Ok(SessionPageDto {
        sessions,
        next_cursor,
        total,
        unreachable_hosts: Vec::new(),
    })
}

/// The order of the listing: last activity, newest first — a session whose
/// activity cannot be read comes last — then agent id, then session id.
type SortKey = (Reverse<Option<DateTime<Utc>>>, String, String);

fn sort_key(activity: &str, agent_id: String, id: String) -> SortKey {
    (Reverse(moment(activity)), agent_id, id)
}

fn moment(value: &str) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(value)
        .ok()
        .map(|at| at.with_timezone(&Utc))
}

/// The sort key of the last row of a page, as the client carries it back:
/// its fields under a base64url coat, which is all that makes it opaque.
#[derive(Serialize, Deserialize)]
struct Cursor {
    last_activity_at: String,
    agent_id: String,
    id: String,
}

impl Cursor {
    /// The moment comes off the row, word for word, rather than off the key:
    /// an agent that dates a session finer than a millisecond would lose that
    /// much of it to being formatted again, and the next page would skip the
    /// rows inside the millisecond it landed in.
    fn of(key: &SortKey, row: &Row) -> Self {
        Self {
            last_activity_at: match row {
                Row::Ariadne(session) => activity_of(session),
                Row::Far(entry) => far_activity(entry),
            },
            agent_id: key.1.clone(),
            id: key.2.clone(),
        }
    }

    fn key(&self) -> SortKey {
        sort_key(
            &self.last_activity_at,
            self.agent_id.clone(),
            self.id.clone(),
        )
    }

    fn encode(&self) -> String {
        URL_SAFE_NO_PAD.encode(serde_json::to_vec(self).expect("a cursor serializes"))
    }

    fn decode(cursor: &str) -> Option<Self> {
        let bytes = URL_SAFE_NO_PAD.decode(cursor).ok()?;
        serde_json::from_slice(&bytes).ok()
    }
}
