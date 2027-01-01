//! Pull requests from each repository's last fetch (pull-requests), and the
//! requests Ariadne works on: fetched lists and reads stay in daemon memory
//! alone, and routes join them to what Ariadne keeps of a request it works on.
use super::{
    AppState,
    browse::Subject,
    caller::call_ctx,
    channel::unresolved,
    convert::{forge_pull_dto, pull_request_comment_dto, pull_request_dto_of},
    error::{ApiError, ApiResult, Json},
    explanations::pinned_diff,
};
use crate::base_fetch::BaseBranch;
use crate::forge::live::{self, Details, Live};
use crate::forge::pulls::{DraftComment, ReviewDraft};
use crate::forge::reads::{ReadKey, Turn, Wanted};
use crate::forge::{ForgeClient, PullRequestRef, pulls};
use crate::gitwt::DiffView;
use ariadne_api::browse::DiffQuery;
use ariadne_api::pull_requests::{
    AskBabysitRequest, AskReviewRequest, EscalateCommentRequest, PULL_REQUEST_PAGE_SIZE,
    PullRequestCommentDto, PullRequestCommentQuery, PullRequestDiffQuery, PullRequestDto,
    PullRequestListQuery, PullRequestMatchDto, PullRequestPageDto, ReplyCommentRequest,
    SubmitReviewRequest,
};
use ariadne_core::Seat;
use ariadne_core::models::ModelRank;
use ariadne_core::workflow::PrOperation;
use ariadne_store::{
    AgentSession, ExplanationSubject, ForgeIntegration, PrOperationEnd, PullRequest,
    PullRequestComment, PullRequestFilter, PullRequestRow, Repository, SessionFilter,
    StartPrOperation, TaskPullRequest,
};
use axum::{
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde::{Deserialize, Serialize};
use std::cmp::Reverse;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use utoipa::IntoParams;

/// One lock per pull request a reply posts to, lazily made on first use and
/// kept for the daemon's life.
#[derive(Clone, Default)]
pub struct ReplyLocks(Arc<Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>>);

impl ReplyLocks {
    /// Hold this pull request's reply lock until the guard drops: the once
    /// check a reply makes, and the forge call and the store write that
    /// follow it, run under it as one step.
    async fn hold(&self, pull_request_id: &str) -> tokio::sync::OwnedMutexGuard<()> {
        let lock = self
            .0
            .lock()
            .expect("reply locks")
            .entry(pull_request_id.to_string())
            .or_insert_with(|| Arc::new(tokio::sync::Mutex::new(())))
            .clone();
        lock.lock_owned().await
    }
}

fn forge_error(error: String) -> ApiError {
    ApiError::new(StatusCode::BAD_GATEWAY, "forge_error", error)
}
async fn integration(state: &AppState, id: &str) -> ApiResult<ForgeIntegration> {
    state
        .store
        .get_repository(id)
        .await?
        .forge
        .filter(|f| f.enabled)
        .ok_or_else(|| ApiError::conflict("the repository's forge integration is off"))
}
fn slug(forge: &ForgeIntegration) -> String {
    format!("{}/{}/{}", forge.host, forge.owner, forge.name)
}
fn client(state: &AppState, forge: &ForgeIntegration) -> ForgeClient {
    ForgeClient::for_repository(&state.launcher.cfg, forge)
}

/// Tell a client watching the stream that a route's own read, which the
/// poll never runs, changed what is held of this request: only where the
/// [`live::fingerprint`] moved from `before` to `after`, since a client reads
/// again on each announcement. [`live::LivePulls::set_fingerprinted`] and
/// [`live::LivePulls::mark_evidence_failed_fingerprinted`] take both under
/// the one lock of the write, so a read that raced past the same forge call
/// cannot be mistaken for it. `before` is `None` where nothing was held: a
/// change too, since the row's first read can create an attention item. The
/// poll's own dedup is dropped with it, so its next fetch is compared against
/// nothing rather than against a hash taken before this read.
async fn publish_change(state: &AppState, row: &PullRequestRow, before: Option<u64>, after: u64) {
    if before != Some(after) {
        if let Err(error) =
            crate::attention::pull_requests::items(&state.store, &state.launcher.live).await
        {
            tracing::warn!(%error, "cannot record pull request attention occurrences");
        }
        state.forge_poll.invalidate_pulls_dedup(&row.repository_id);
        state.events.pull_requests_changed(&row.repository_id);
    }
}

/// Read a request Ariadne works on off the forge now, and leave the read
/// where the fetch leaves its own (pull-requests): what a session asks for is
/// never an earlier read.
async fn read_now(state: &AppState, row: PullRequestRow) -> ApiResult<PullRequest> {
    // Captured before this read's own, slower network calls, so the
    // merge below knows which local addition, if any, is newer than this
    // read's own snapshot (`forge::live::LivePulls::generation`).
    let since = state.launcher.live.generation(&row.id);
    let wanted = state.launcher.live.reads.later();
    read_since(state, row, since, wanted).await
}

/// The details of request `number` off the forge, shared with each identical
/// read that runs at the same time (pull-requests).
async fn read_details(
    state: &AppState,
    forge: &ForgeIntegration,
    number: i64,
    id: Option<&str>,
    wanted: Wanted,
) -> Turn {
    let key = ReadKey {
        repository: slug(forge),
        number,
        login: forge.login.clone().unwrap_or_default(),
    };
    state
        .launcher
        .live
        .read_details(
            client(state, forge),
            key,
            crate::timeouts::Timeouts::default().forge_details,
            id,
            wanted,
        )
        .await
}

/// [`read_now`] for a caller that says which read it takes, and for one that
/// wrote to the forge first: `since` is the generation it captured before its
/// own local addition, so a read that the forge answers before it holds that
/// write does not drop the addition.
async fn read_since(
    state: &AppState,
    row: PullRequestRow,
    since: u64,
    wanted: Wanted,
) -> ApiResult<PullRequest> {
    let forge = integration(state, &row.repository_id).await?;
    let turn = read_details(state, &forge, row.number, Some(&row.id), wanted).await;
    // A shared read may have begun before `since` was captured: the older
    // generation of the two says what the read could not have seen.
    let since = since.min(turn.since);
    let read = turn
        .details
        .clone()
        .and_then(|details| match details.pull.number == row.number {
            true => Ok(details),
            false => Err("the forge returned another request number".into()),
        });
    let details = match read {
        Ok(details) => details,
        Err(error) => {
            // No new read to leave standing in its place: the cache's own
            // evidence, where it holds any, is no longer confirmed
            // current, the same as a failed detail fetch through the
            // poll's own path leaves it (`forge::live::LivePulls::set_pull_evidence_failed`).
            let moved = state
                .launcher
                .live
                .mark_evidence_failed_fingerprinted(&row.id);
            drop(turn);
            if let Some((before, after)) = moved {
                publish_change(state, &row, Some(before), after).await;
            }
            return Err(forge_error(error));
        }
    };
    // A detail read says nothing of whether the request still asks for my
    // review: preserve the last fetch's word. With no cached read, keep a
    // reviewer row asking until a fetch checks the list and timeline
    // (reviewing-a-request).
    let review_requested = state
        .launcher
        .live
        .get(&row.id)
        .map_or(row.role == "reviewer", |l| l.review_requested);
    let head_sha = details.pull.head_sha.clone();
    let (before, after) = state.launcher.live.set_details_fingerprinted(
        &row.id,
        details.pull,
        review_requested,
        since,
        Details {
            comments: details.comments,
            failed_checks: details.failed_checks,
            behind_base: details.behind_base,
            head_sha,
            ..Default::default()
        },
    );
    drop(turn);
    publish_change(state, &row, before, after).await;
    live::of_row(&state.store, &state.launcher.live, row)
        .await?
        .ok_or_else(|| ApiError::conflict("the request could not be read off the forge"))
}

/// A request Ariadne works on, as the last read found it, or read now where
/// nothing has read it yet.
pub(crate) async fn read_held(state: &AppState, row: PullRequestRow) -> ApiResult<PullRequest> {
    match live::of_row(&state.store, &state.launcher.live, row.clone()).await? {
        Some(pull) => Ok(pull),
        None => read_now(state, row).await,
    }
}

/// The open requests of the enabled repositories, answered from the last
/// fetch of each (pull-requests): every one, or with `role` and `requested` the
/// user's own or the ones that ask for their review, each with what Ariadne
/// keeps of it where it works on it. A repository with no fetch yet answers
/// none of its requests. With `task`, the request a task opened, which its
/// author keeps (workflows). `q` narrows every held request before the list is
/// cut into pages of [`PULL_REQUEST_PAGE_SIZE`], the most recently updated
/// first; `cursor` names the page after the one that sent it.
#[utoipa::path(get, path = "/v1/pull-requests", tag = "pull-requests", params(PullRequestListQuery), responses((status = 200, body = PullRequestPageDto), (status = 400), (status = 409)))]
pub(super) async fn list(
    State(state): State<AppState>,
    Query(q): Query<PullRequestListQuery>,
) -> ApiResult<Json<PullRequestPageDto>> {
    if q.role
        .as_deref()
        .is_some_and(|r| !matches!(r, "author" | "reviewer"))
    {
        return Err(ApiError::bad_request("role must be author or reviewer"));
    }
    let after = match q.cursor.as_deref() {
        Some(cursor) => Some(ListCursor::decode(cursor).ok_or_else(|| {
            ApiError::new(
                StatusCode::BAD_REQUEST,
                "invalid_cursor",
                "the cursor is not one this list sent",
            )
        })?),
        None => None,
    };
    let text = q.q.as_deref();
    if let Some(task) = q.task {
        let rows = state
            .store
            .list_pull_requests(PullRequestFilter {
                origin_task_id: Some(task),
                ..Default::default()
            })
            .await?;
        let mut dtos = Vec::with_capacity(rows.len());
        for row in rows {
            let pull = read_held(&state, row).await?;
            let dto = pull_request_dto_of(&state.store, pull).await?;
            let fields = [
                dto.title.as_str(),
                &dto.body,
                &dto.author_login,
                &dto.head_branch,
            ];
            if matches_text(text, dto.number, &fields) {
                dtos.push(dto);
            }
        }
        let (pull_requests, next_cursor) = page(
            dtos,
            |dto| list_key(&dto.updated_at, &dto.repository_id, dto.number),
            after,
        );
        return Ok(Json(PullRequestPageDto {
            pull_requests,
            next_cursor,
        }));
    }
    let forges = match &q.repo {
        Some(id) => vec![integration(&state, id).await?],
        None => state.store.enabled_forge_integrations().await?,
    };
    // Every held request the filters leave, before any is joined to its
    // row: only the requests of the page are.
    let mut held = Vec::new();
    for (index, forge) in forges.iter().enumerate() {
        // A repository with no fetch yet holds no list: its requests are
        // empty rather than read live (pull-requests).
        let pulls::Listed { open, requested } = state
            .launcher
            .live
            .list(&forge.repository_id, forge)
            .map(|listed| pulls::Listed {
                open: listed.open,
                requested: listed.requested,
            })
            .unwrap_or_default();
        for pull in open {
            let role = pulls::role(&pull.author_login, forge);
            let asks = requested.contains(&pull.number);
            let fields = [
                pull.title.as_str(),
                &pull.body,
                &pull.author_login,
                &pull.head_branch,
            ];
            if q.role.as_deref().is_some_and(|wanted| wanted != role)
                || q.requested.is_some_and(|wanted| wanted != asks)
                || !matches_text(text, pull.number, &fields)
            {
                continue;
            }
            held.push((index, pull, role, asks));
        }
    }
    let (held, next_cursor) = page(
        held,
        |(index, pull, _, _)| {
            list_key(&pull.updated_at, &forges[*index].repository_id, pull.number)
        },
        after,
    );
    let mut pull_requests = Vec::with_capacity(held.len());
    for (index, pull, role, asks) in held {
        let forge = &forges[index];
        let login = forge.login.clone().unwrap_or_default();
        let row = state
            .store
            .pull_request_by_number(&forge.repository_id, pull.number)
            .await?;
        pull_requests.push(match row {
            // Ariadne works on it: the list's read beside the details the
            // last detail read found.
            Some(row) => {
                let cached = state.launcher.live.get(&row.id);
                let details = cached.as_ref().and_then(|l| l.details.clone());
                let evidence_ok = cached.is_none_or(|l| l.evidence_ok);
                let read = Live::new(pull, asks, details, evidence_ok);
                let marks = state.store.pull_request_comment_marks(&row.id).await?;
                let view = live::view(row, &read, &marks, &login);
                pull_request_dto_of(&state.store, view).await?
            }
            None => forge_pull_dto(&forge.repository_id, pull, role, asks),
        });
    }
    Ok(Json(PullRequestPageDto {
        pull_requests,
        next_cursor,
    }))
}

/// Whether a request answers `text`: every word of it is in its number
/// (`#12`) or one of `fields`, ignoring case. No text answers every request.
/// The desktop's own filter of the list, moved here so it reaches every page.
fn matches_text(text: Option<&str>, number: i64, fields: &[&str]) -> bool {
    let haystack = format!("#{number}\n{}", fields.join("\n")).to_lowercase();
    text.unwrap_or_default()
        .to_lowercase()
        .split_whitespace()
        .all(|word| haystack.contains(word))
}

/// Where a request sorts in the list: the most recently updated first, then
/// by repository and number, so no two requests tie.
type ListKey = (Reverse<String>, String, i64);

fn list_key(updated_at: &str, repository_id: &str, number: i64) -> ListKey {
    (
        Reverse(updated_at.to_string()),
        repository_id.to_string(),
        number,
    )
}

/// The sort key of the last request of a page, as the client carries it
/// back: its fields under a base64url coat, which is all that makes it
/// opaque.
#[derive(Serialize, Deserialize)]
struct ListCursor {
    updated_at: String,
    repository_id: String,
    number: i64,
}

impl ListCursor {
    fn of((Reverse(updated_at), repository_id, number): ListKey) -> Self {
        Self {
            updated_at,
            repository_id,
            number,
        }
    }

    fn key(&self) -> ListKey {
        list_key(&self.updated_at, &self.repository_id, self.number)
    }

    fn encode(&self) -> String {
        URL_SAFE_NO_PAD.encode(serde_json::to_vec(self).expect("a cursor serializes"))
    }

    fn decode(cursor: &str) -> Option<Self> {
        let bytes = URL_SAFE_NO_PAD.decode(cursor).ok()?;
        serde_json::from_slice(&bytes).ok()
    }
}

/// The page of `items` after `after`, in list order, and the cursor of the
/// page after it where one is left.
fn page<T>(
    mut items: Vec<T>,
    key: impl Fn(&T) -> ListKey,
    after: Option<ListCursor>,
) -> (Vec<T>, Option<String>) {
    items.sort_by_cached_key(&key);
    if let Some(after) = after.map(|cursor| cursor.key()) {
        items.retain(|item| key(item) > after);
    }
    let more = items.len() > PULL_REQUEST_PAGE_SIZE;
    items.truncate(PULL_REQUEST_PAGE_SIZE);
    let next = more
        .then(|| items.last().map(|last| ListCursor::of(key(last)).encode()))
        .flatten();
    (items, next)
}

/// A request Ariadne works on, as the last fetch found it, or read off the
/// forge now where nothing has read it yet (pull-requests).
#[utoipa::path(get, path = "/v1/pull-requests/{id}", tag = "pull-requests", params(("id" = String, Path)), responses((status = 200, body = PullRequestDto), (status = 404), (status = 502)))]
pub(super) async fn get(
    State(state): State<AppState>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> ApiResult<Json<PullRequestDto>> {
    let row = state.store.get_pull_request(&id).await?;
    refuse_other_sessions(&state, &headers, &row).await?;
    let pull = read_held(&state, row).await?;
    Ok(Json(pull_request_dto_of(&state.store, pull).await?))
}

/// Read a request again behind the answer that gave its held read
/// (pull-requests). The read announces what it changed; a failure marks the
/// held evidence, as every failed read does.
fn refresh_behind(state: &AppState, row: PullRequestRow, wanted: Wanted) {
    let since = state.launcher.live.generation(&row.id);
    let state = state.clone();
    tokio::spawn(async move {
        let id = row.id.clone();
        if let Err(error) = read_since(&state, row, since, wanted).await {
            let error = error.body.error.message;
            tracing::warn!(pull_request = %id, %error, "cannot read the request again");
        }
    });
}

/// One open request of a repository (pull-requests): its own read, its checks
/// and its comments, with what Ariadne keeps of it where it works on it. What
/// the desktop's panel shows. Where the daemon holds a read of the request, the
/// route answers it at once and reads the forge behind the answer, and
/// `pull_requests_changed` says that the read found a change. With no held
/// read, and for a session, the route reads the forge before it answers.
#[utoipa::path(get, path = "/v1/repositories/{id}/pull-requests/{number}", tag = "pull-requests", params(("id" = String, Path), ("number" = i64, Path)), responses((status = 200, body = PullRequestDto), (status = 409), (status = 502)))]
pub(super) async fn get_by_number(
    State(state): State<AppState>,
    Path((id, number)): Path<(String, i64)>,
    headers: HeaderMap,
) -> ApiResult<Json<PullRequestDto>> {
    // A session never gets an earlier read, held or shared.
    let session = headers.contains_key(ariadne_api::SESSION_HEADER);
    let wanted = match session {
        true => state.launcher.live.reads.later(),
        false => state.launcher.live.reads.running(),
    };
    let row = state.store.pull_request_by_number(&id, number).await?;
    let forge = integration(&state, &id).await?;
    if let Some(row) = row {
        if !session
            && let Some(held) =
                live::of_row(&state.store, &state.launcher.live, row.clone()).await?
        {
            let dto = pull_request_dto_of(&state.store, held).await?;
            refresh_behind(&state, row, wanted);
            return Ok(Json(dto));
        }
        let since = state.launcher.live.generation(&row.id);
        let pull = read_since(&state, row, since, wanted).await?;
        return Ok(Json(pull_request_dto_of(&state.store, pull).await?));
    }
    let login = forge.login.clone().unwrap_or_default();
    let turn = read_details(&state, &forge, number, None, wanted).await;
    let details = turn.details.clone().map_err(forge_error)?;
    drop(turn);
    let role = pulls::role(&details.pull.author_login, &forge);
    let comments = live::answered(live::comments("", &details.comments, &[]), role, &login);
    let unanswered = live::waiting_threads(&comments, role, &login).len() as i64;
    let mut dto = forge_pull_dto(&id, details.pull, role, false);
    dto.unanswered_comments = unanswered;
    dto.behind_base = details.behind_base;
    dto.failed_checks = details
        .failed_checks
        .into_iter()
        .map(|c| ariadne_api::pull_requests::FailedCheckDto {
            name: c.name,
            url: c.url,
            conclusion: c.conclusion,
        })
        .collect();
    Ok(Json(dto))
}

#[derive(Debug, Default, Deserialize, IntoParams)]
pub(super) struct RefreshQuery {
    repo: Option<String>,
}
#[utoipa::path(post, path = "/v1/pull-requests/refresh", tag = "pull-requests", params(RefreshQuery), responses((status = 202), (status = 409)))]
pub(super) async fn refresh(
    State(state): State<AppState>,
    Query(q): Query<RefreshQuery>,
) -> ApiResult<StatusCode> {
    match q.repo {
        Some(id) => {
            integration(&state, &id).await?;
            state.forge_poll.wake(&id);
        }
        None => {
            for forge in state.store.enabled_forge_integrations().await? {
                state.forge_poll.wake(&forge.repository_id);
            }
        }
    }
    Ok(StatusCode::ACCEPTED)
}
#[derive(Debug, Default, Deserialize, IntoParams)]
pub(super) struct SearchQuery {
    #[serde(default)]
    q: String,
}
#[utoipa::path(get, path = "/v1/repositories/{id}/pull-requests/search", tag = "pull-requests", params(("id" = String, Path), SearchQuery), responses((status = 200, body = [PullRequestMatchDto]), (status = 409)))]
pub(super) async fn search(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Query(q): Query<SearchQuery>,
) -> ApiResult<Json<Vec<PullRequestMatchDto>>> {
    let forge = integration(&state, &id).await?;
    let rows = state
        .store
        .list_pull_requests(PullRequestFilter {
            repository_id: Some(id),
            ..Default::default()
        })
        .await?;
    // Answered from the last fetch's own open list (pull-requests): a
    // repository with no fetch yet matches nothing.
    let open = state
        .launcher
        .live
        .list(&forge.repository_id, &forge)
        .map(|listed| listed.open)
        .unwrap_or_default();
    let query = q.q.trim().trim_start_matches('#').to_lowercase();
    let mut result = Vec::new();
    for pull in open {
        if !(pull.title.to_lowercase().contains(&query)
            || pull.author_login.to_lowercase().contains(&query)
            || pull.number.to_string() == query)
        {
            continue;
        }
        let Some(reference) =
            PullRequestRef::parse(&pull.url, &forge).filter(|r| r.number == pull.number)
        else {
            return Err(forge_error(
                "the forge returned a request outside this repository".into(),
            ));
        };
        if pulls::role(&pull.author_login, &forge) == "author" {
            continue;
        }
        result.push(PullRequestMatchDto {
            number: reference.number,
            url: pull.url,
            title: pull.title,
            author_login: pull.author_login,
            tracked: rows.iter().any(|row| row.number == reference.number),
        });
    }
    Ok(Json(result))
}

/// The session a call came from, refused unless it is the request's own: a
/// request is answered for by the review session the daemon started on it
/// (reviewing-a-request), or, for a request a task opened, by the agent of that
/// task's current column, which keeps it (workflows).
async fn own_session(
    state: &AppState,
    headers: &HeaderMap,
    row: &PullRequestRow,
) -> ApiResult<AgentSession> {
    let ctx = call_ctx(&state.store, headers).await?;
    // An explainer reads the change and answers for nothing (explanations).
    if let Some(session) = &ctx.session
        && session.seat() == Some(Seat::Explainer)
    {
        return Err(ApiError::forbidden(format!(
            "session {} explains a change and does not watch pull request {}",
            session.id, row.id
        )));
    }
    if row.role == "author"
        && let Some(task_id) = row.origin_task_id.as_deref()
        && let Some(session) = ctx.session.as_ref()
        && session.task_id.as_deref() == Some(task_id)
    {
        let task = state.store.get_task(task_id).await?;
        super::steps::current_agent(state, &ctx, &task).await?;
        return Ok(session.clone());
    }
    match ctx.session {
        Some(session) if session.pull_request_id.as_deref() == Some(row.id.as_str()) => Ok(session),
        Some(session) => Err(ApiError::forbidden(format!(
            "session {} does not watch pull request {}",
            session.id, row.id
        ))),
        None => Err(ApiError::forbidden(format!(
            "only the session of pull request {} answers for it",
            row.id
        ))),
    }
}

/// A session that names a request other than its own is refused; the user
/// reads every request.
async fn refuse_other_sessions(
    state: &AppState,
    headers: &HeaderMap,
    row: &PullRequestRow,
) -> ApiResult<()> {
    match call_ctx(&state.store, headers).await?.session {
        Some(_) => own_session(state, headers, row).await.map(drop),
        None => Ok(()),
    }
}

/// The comments of a request Ariadne works on, read off the forge now, with
/// the marks beside them; with `unanswered_only`, the threads that wait on
/// the integration login.
#[utoipa::path(get, path = "/v1/pull-requests/{id}/comments", tag = "pull-requests",
    params(("id" = String, Path), PullRequestCommentQuery),
    responses((status = 200, body = [PullRequestCommentDto]), (status = 403), (status = 404), (status = 502)))]
pub(super) async fn comments(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Query(q): Query<PullRequestCommentQuery>,
    headers: HeaderMap,
) -> ApiResult<Json<Vec<PullRequestCommentDto>>> {
    let row = state.store.get_pull_request(&id).await?;
    refuse_other_sessions(&state, &headers, &row).await?;
    let pull = read_now(&state, row).await?;
    let comments = live::comments_of(&state.store, &state.launcher.live, &pull).await?;
    let comments = match q.unanswered_only.unwrap_or(false) {
        true => {
            let login = live::login_of(&state.store, &pull.repository_id).await?;
            live::waiting(
                &comments,
                live::comment_role(&pull.role, pull.babysit_asked),
                &login,
            )
        }
        false => comments,
    };
    Ok(Json(
        comments.into_iter().map(pull_request_comment_dto).collect(),
    ))
}

/// One comment of a request Ariadne works on, read off the forge now.
#[utoipa::path(get, path = "/v1/pull-requests/{id}/comments/{comment_id}", tag = "pull-requests",
    params(("id" = String, Path), ("comment_id" = String, Path)),
    responses((status = 200, body = PullRequestCommentDto), (status = 403), (status = 404), (status = 502)))]
pub(super) async fn comment(
    State(state): State<AppState>,
    Path((id, comment_id)): Path<(String, String)>,
    headers: HeaderMap,
) -> ApiResult<Json<PullRequestCommentDto>> {
    let row = state.store.get_pull_request(&id).await?;
    refuse_other_sessions(&state, &headers, &row).await?;
    let pull = read_now(&state, row).await?;
    let comment = find_comment(&state, &pull, &comment_id).await?;
    Ok(Json(pull_request_comment_dto(comment)))
}

/// A comment of `pull` by its forge id, as the last read found it, or as a
/// read now finds it where the last one does not hold it yet.
async fn find_comment(
    state: &AppState,
    pull: &PullRequest,
    comment_id: &str,
) -> ApiResult<PullRequestComment> {
    let held = live::comments_of(&state.store, &state.launcher.live, pull).await?;
    if let Some(comment) = held.into_iter().find(|c| c.id == comment_id) {
        return Ok(comment);
    }
    let row = state.store.get_pull_request(&pull.id).await?;
    let pull = read_now(state, row).await?;
    live::comments_of(&state.store, &state.launcher.live, &pull)
        .await?
        .into_iter()
        .find(|c| c.id == comment_id)
        .ok_or_else(|| {
            ariadne_store::StoreError::NotFound {
                entity: "pull_request_comment",
                id: comment_id.to_string(),
            }
            .into()
        })
}

/// Reply to one comment. The daemon posts the reply through the forge CLI,
/// marks it the review's where a review session posts it (reviewing-a-request),
/// and reads the request again.
#[utoipa::path(post, path = "/v1/pull-requests/{id}/comments/{comment_id}/reply", tag = "pull-requests",
    params(("id" = String, Path), ("comment_id" = String, Path)),
    request_body = ReplyCommentRequest,
    responses((status = 201, body = PullRequestCommentDto), (status = 403), (status = 404), (status = 409), (status = 502)))]
pub(super) async fn reply(
    State(state): State<AppState>,
    Path((id, comment_id)): Path<(String, String)>,
    headers: HeaderMap,
    Json(req): Json<ReplyCommentRequest>,
) -> ApiResult<(StatusCode, Json<serde_json::Value>)> {
    let row = state.store.get_pull_request(&id).await?;
    let session = own_session(&state, &headers, &row).await?;
    // A review session's reply is the review's, as its findings are. A
    // keeper session also carries `pull_request_id`, but it is not a
    // review: its reply is the keeping agent's own, as a task's column
    // agent's is.
    let from_review = session.seat() == Some(ariadne_core::Seat::Reviewer);
    // The forge never sees a trailer an agent's skill appends; a body of
    // nothing else is empty, same as a body given empty.
    let body = pulls::strip_trailers(req.body.trim());
    if body.is_empty() {
        return Err(ApiError::bad_request("a reply needs a body"));
    }
    // Held through the once check below, the forge call and the store
    // write, so a second reply racing this one for the same comment waits
    // here and then reads this reply's answer, not the state before it.
    let reply_lock = state.reply_locks.hold(&row.id).await;
    let pull = read_held(&state, row.clone()).await?;
    let comment = find_comment(&state, &pull, &comment_id).await?;
    let forge = integration(&state, &pull.repository_id).await?;
    let login = forge.login.clone().unwrap_or_default();
    // The keeping agent answers a defect in its own thread, an inline
    // review comment. In the conversation it answers once per comment of
    // the other side. It never answers its own side's comment. A
    // `from_review` comment, the review's own summary, counts as its own
    // side's. It never answers a comment the login's own side already
    // answered there. The seat check is the same one `report`'s `ready`
    // claim requires (`Seat::Agent`, never a reviewer session, per
    // needs-attention), or the keeper a request opened by hand carries instead
    // (babysitting-a-request-by-hand): a review session alone keeps its wider
    // reach, under its own name (reviewing-a-request).
    if !from_review && comment.kind != "review_comment" {
        let keeping_agent = session.seat() == Some(ariadne_core::Seat::Keeper)
            || (pull.origin_task_id.is_some() && session.seat() == Some(Seat::Agent));
        let unanswered_other_side = !comment.author_login.eq_ignore_ascii_case(&login)
            && !comment.from_review
            && !comment.answered;
        if !keeping_agent || !unanswered_other_side {
            return Err(ApiError::bad_request(
                "a conversation reply answers, once, a comment of the other side, from the \
                 request's own keeping agent",
            ));
        }
    }
    // A review's reply is signed as the review's (reviewing-a-request).
    let sent = match from_review {
        true => pulls::signed(&body, false),
        false => body.clone(),
    };
    let forge_id = client(&state, &forge)
        .reply(&slug(&forge), pull.number, &comment, &sent)
        .await
        .map_err(forge_error)?;
    if from_review {
        state
            .store
            .mark_review_comments(&pull.id, std::slice::from_ref(&forge_id))
            .await?;
    }
    let in_reply_to = match comment.kind.as_str() {
        "review_comment" => comment
            .in_reply_to
            .clone()
            .or(Some(comment.forge_id.clone())),
        _ => None,
    };
    let posted = PullRequestComment {
        id: forge_id.clone(),
        pull_request_id: pull.id.clone(),
        forge_id,
        thread_id: comment.thread_id.clone(),
        kind: match comment.kind.as_str() {
            "review_comment" => "review_comment",
            _ => "issue_comment",
        }
        .into(),
        author_login: login,
        author_is_bot: false,
        body: body.clone(),
        path: comment.path.clone(),
        line: comment.line,
        side: comment.side,
        outdated: comment.outdated,
        in_reply_to,
        created_at: chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
        answered: false,
        resolved: comment.resolved,
        told_at: None,
        from_review,
    };
    // Before the local addition below: the read after the reply must carry
    // the reply forward, not read its absence as a deletion.
    let since = state.launcher.live.generation(&pull.id);
    state.launcher.live.add_comments(
        &pull.id,
        &[ariadne_store::NewPullRequestComment {
            forge_id: posted.forge_id.clone(),
            thread_id: posted.thread_id.clone(),
            kind: posted.kind.clone(),
            author_login: posted.author_login.clone(),
            author_is_bot: false,
            body: posted.body.clone(),
            path: posted.path.clone(),
            line: posted.line,
            side: posted.side,
            outdated: posted.outdated,
            in_reply_to: posted.in_reply_to.clone(),
            created_at: posted.created_at.clone(),
            resolved: posted.resolved,
            from_review,
        }],
    );
    // The lock ends with the store write: a second reply need not wait on
    // the read below, and it reads this reply's answer all the same.
    drop(reply_lock);
    state.forge_poll.wake(&pull.repository_id);
    // A review's reply wakes the scheduler as it stands. Any other reply
    // wakes it on a fresh read, so a push the poll has not read yet is never
    // judged on the stale head (reviewing-a-request, "Wakes after a reply
    // read"). Where that read fails the poll woken above reads the request
    // itself, and the scheduler hears of it from there.
    let wanted = state.launcher.live.reads.later();
    if from_review || read_since(&state, row, since, wanted).await.is_ok() {
        state.notify_scheduler_pull_request(&pull.id);
    }
    Ok((
        StatusCode::CREATED,
        Json(serde_json::to_value(pull_request_comment_dto(posted)).expect("dto serializes")),
    ))
}

/// Resolve the thread of one comment, once a push fixed what it found
/// (reviewing-a-request). Only a review session resolves, and only a thread it
/// opened under the integration login: the threads of anyone else stay open for
/// the person who wrote them.
#[utoipa::path(post, path = "/v1/pull-requests/{id}/comments/{comment_id}/resolve", tag = "pull-requests",
    params(("id" = String, Path), ("comment_id" = String, Path)),
    responses((status = 200, body = PullRequestCommentDto), (status = 403), (status = 404), (status = 409), (status = 502)))]
pub(super) async fn resolve(
    State(state): State<AppState>,
    Path((id, comment_id)): Path<(String, String)>,
    headers: HeaderMap,
) -> ApiResult<(StatusCode, Json<serde_json::Value>)> {
    let row = state.store.get_pull_request(&id).await?;
    let session = own_session(&state, &headers, &row).await?;
    if session.seat() != Some(ariadne_core::Seat::Reviewer) {
        return Err(ApiError::forbidden(format!(
            "only the review session of pull request {} resolves a thread",
            row.id
        )));
    }
    let pull = read_held(&state, row).await?;
    let mut comment = find_comment(&state, &pull, &comment_id).await?;
    let forge = integration(&state, &pull.repository_id).await?;
    let login = forge.login.clone().unwrap_or_default();
    let opened_by_me = live::comments_of(&state.store, &state.launcher.live, &pull)
        .await?
        .into_iter()
        .find(|c| c.thread_id == comment.thread_id)
        .is_some_and(|first| first.author_login.eq_ignore_ascii_case(&login));
    if !opened_by_me {
        return Err(ApiError::forbidden(format!(
            "thread {} was not opened by {login}: its author resolves it",
            comment.thread_id
        )));
    }
    if !comment.resolved {
        client(&state, &forge)
            .resolve(&slug(&forge), pull.number, &comment)
            .await
            .map_err(forge_error)?;
        comment.resolved = true;
    }
    // The thread reads resolved now, and stays resolved across a poll that
    // began before this call. What it holds, a reply that poll read
    // included, is told: no `thread reply` round follows on a thread the
    // review closed (reviewing-a-request).
    state
        .launcher
        .live
        .resolve_thread(&pull.id, &comment.thread_id);
    let told: Vec<String> = live::comments_of(&state.store, &state.launcher.live, &pull)
        .await?
        .into_iter()
        .filter(|c| c.thread_id == comment.thread_id)
        .map(|c| c.id)
        .collect();
    state
        .store
        .mark_reviewer_told_comments(&pull.id, &told)
        .await?;
    state.forge_poll.wake(&pull.repository_id);
    state.notify_scheduler_pull_request(&pull.id);
    Ok((
        StatusCode::OK,
        Json(
            serde_json::to_value(pull_request_comment_dto(comment))
                .expect("PullRequestCommentDto serializes"),
        ),
    ))
}

/// Escalate the thread of one comment to a human (pull-requests): the keeping
/// agent and the reviewer disagree, and a person settles it on the forge. The
/// request's keeping agent escalates any comment: the current column agent of
/// the task that opened it (`Seat::Agent`), or the keeper of a request kept by
/// hand (`Seat::Keeper`, babysitting-a-request-by-hand). Its review session
/// (`Seat::Reviewer`, reviewing-a-request) escalates only a comment the review
/// posted alone: a `from_review` comment of the integration login. The daemon
/// marks the comment and raises a `pull_request` attention item for its thread
/// (needs-attention), the same whichever seat escalated. It calls no forge and
/// posts nothing: the comment is looked up in the last read alone.
#[utoipa::path(post, path = "/v1/pull-requests/{id}/comments/{comment_id}/escalate", tag = "pull-requests",
    params(("id" = String, Path), ("comment_id" = String, Path)),
    request_body = EscalateCommentRequest,
    responses((status = 200, body = PullRequestCommentDto), (status = 400), (status = 403), (status = 404)))]
pub(super) async fn escalate(
    State(state): State<AppState>,
    Path((id, comment_id)): Path<(String, String)>,
    headers: HeaderMap,
    Json(req): Json<EscalateCommentRequest>,
) -> ApiResult<Json<PullRequestCommentDto>> {
    let row = state.store.get_pull_request(&id).await?;
    let session = own_session(&state, &headers, &row).await?;
    // `own_session` lets an `Agent` seat through only as the current column
    // agent of the task that opened the row, and a `Keeper` only as the
    // keeper of this row. A reviewer of the same row passes it too, and is
    // held to its own comments below.
    let keeping_agent = match session.seat() {
        Some(ariadne_core::Seat::Agent) => {
            row.origin_task_id.is_some() && session.task_id == row.origin_task_id
        }
        Some(ariadne_core::Seat::Keeper) => session.pull_request_id.as_deref() == Some(&row.id),
        _ => false,
    };
    let reviewer = session.seat() == Some(ariadne_core::Seat::Reviewer);
    if !keeping_agent && !reviewer {
        return Err(ApiError::forbidden(format!(
            "only the keeping agent of pull request {} escalates a thread",
            row.id
        )));
    }
    let reason = req.reason.trim();
    if reason.is_empty() {
        return Err(ApiError::bad_request("an escalation needs a reason"));
    }
    let pull = live::of_row(&state.store, &state.launcher.live, row)
        .await?
        .ok_or_else(|| ariadne_store::StoreError::NotFound {
            entity: "pull_request_comment",
            id: comment_id.clone(),
        })?;
    let thread = live::comments_of(&state.store, &state.launcher.live, &pull).await?;
    let mut comment = thread
        .iter()
        .find(|c| c.id == comment_id)
        .cloned()
        .ok_or_else(|| ariadne_store::StoreError::NotFound {
            entity: "pull_request_comment",
            id: comment_id.clone(),
        })?;
    if reviewer && !keeping_agent {
        let forge = integration(&state, &pull.repository_id).await?;
        let login = forge.login.clone().unwrap_or_default();
        if !comment.from_review || !comment.author_login.eq_ignore_ascii_case(&login) {
            return Err(ApiError::forbidden(format!(
                "a review session escalates only a comment its own review posted on pull request {}",
                pull.id
            )));
        }
    }
    // The thread's newest comment now: a reply made before this call does not
    // settle the escalation, only a comment after it does.
    let after = thread
        .iter()
        .filter(|c| c.thread_id == comment.thread_id)
        .map(|c| c.created_at.as_str())
        .max()
        .unwrap_or_default();
    let mark = state
        .store
        .escalate_comment(&pull.id, &comment.forge_id, reason, after)
        .await?;
    comment.told_at = mark.told_at;
    Ok(Json(pull_request_comment_dto(comment)))
}

/// Whether `text` reads as a commit sha, whole or abbreviated: what a
/// reviewer session names a head by, and nothing git would read as an
/// option.
fn is_sha(text: &str) -> bool {
    (4..=64).contains(&text.len()) && text.bytes().all(|b| b.is_ascii_hexdigit())
}

/// The change of the request (reviewing-a-request): `git diff <base>...<head>`,
/// or `git diff <since>..<head>` where `since` is given, read where
/// [`read_change`] finds it. The base is the remote's copy of the base branch
/// where the checkout holds one, else the local branch. The request's explainer
/// reads the whole change as its explanation started on it (explanations).
#[utoipa::path(get, path = "/v1/pull-requests/{id}/diff", tag = "pull-requests",
    params(("id" = String, Path), PullRequestDiffQuery),
    responses((status = 200, content_type = "text/plain", body = String), (status = 400), (status = 403), (status = 404), (status = 409), (status = 502)))]
pub(super) async fn diff(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Query(q): Query<PullRequestDiffQuery>,
    headers: HeaderMap,
) -> ApiResult<String> {
    let row = state.store.get_pull_request(&id).await?;
    let explained = DiffQuery {
        stat: q.stat,
        path: q.path.clone(),
    };
    let subject = ExplanationSubject::PullRequest(row.id.clone());
    if let Some(diff) = pinned_diff(&state, &headers, &subject, &explained).await? {
        return Ok(diff);
    }
    let read = read_change(&state, &headers, &row).await?;
    let git = &state.launcher.git;
    let failed = |e: anyhow::Error| ApiError::conflict(format!("{e:#}"));
    let view = DiffView {
        stat: q.stat.unwrap_or(false),
        path: diff_path(q.path.as_deref())?.map(str::as_bytes),
        quoted: false,
    };
    if let Some(since) = q.since.as_deref() {
        if !is_sha(since) || !git.has_commit(&read.dir, since).await.map_err(failed)? {
            return Err(ApiError::bad_request(format!(
                "{since} names no commit of the repository"
            )));
        }
        if !git
            .is_ancestor(&read.dir, since, &read.head)
            .await
            .map_err(failed)?
        {
            return Err(ApiError::bad_request(format!(
                "{since} is not an ancestor of the current head: review the full diff"
            )));
        }
        return git
            .diff_since(&read.dir, since, &read.head, view)
            .await
            .map_err(failed);
    }
    let base = read.base(&state, &row).await?;
    git.diff_view(&read.dir, &base, &read.head, view)
        .await
        .map_err(failed)
}

/// Where a read of a request's change takes its commits: the repository
/// itself, which holds what every worktree of it commits and outlives them.
pub(super) struct ReadAt {
    pub(super) dir: PathBuf,
    /// A full commit sha.
    pub(super) head: String,
    /// Whether the head is that of a live session: its base is fetched first.
    live: bool,
    /// Whether a session reads. One that works on the request is refused
    /// rather than shown the change against a base that is not the forge's.
    by_session: bool,
}

impl ReadAt {
    /// The commit the change parted from its base at: a base brought current
    /// from the remote for a live session, else the one the repository holds.
    pub(super) async fn base(&self, state: &AppState, row: &PullRequestRow) -> ApiResult<String> {
        let pull = match read_held(state, row.clone()).await {
            Ok(pull) => Some(pull),
            Err(error) if self.live && self.by_session => {
                return Err(range_unknown(row, &error.body.error.message));
            }
            Err(_) => None,
        };
        let current = match &pull {
            Some(pull) if self.live => match change_base(state, &self.dir, pull).await {
                Ok(base) => Some(base),
                Err(error) if self.by_session => {
                    return Err(range_unknown(row, &error.body.error.message));
                }
                Err(_) => None,
            },
            _ => None,
        };
        let base = match current {
            Some(base) => base,
            None => held_base(state, &self.dir, row, pull.as_ref()).await?,
        };
        proven_base(state, &self.dir, row, &base, &self.head).await
    }
}

/// The commit range of a request cannot be told, though the request is there
/// to read: no conflict, which says that no commit of it is held
/// (reviewing-a-request).
fn range_unknown(row: &PullRequestRow, why: &str) -> ApiError {
    range_unknown_of(&row.id, why)
}

/// [`range_unknown`] for a request named by `name`, its id or its URL.
fn range_unknown_of(name: &str, why: &str) -> ApiError {
    ApiError::new(
        StatusCode::BAD_GATEWAY,
        "range_unknown",
        format!("the commit range of pull request {name} is not known: {why}"),
    )
}

/// The commit `head` parted from `base` at. A request always has one, so a
/// checkout that shows none is shallow, and the whole tree is not the change.
pub(super) async fn proven_base(
    state: &AppState,
    dir: &std::path::Path,
    row: &PullRequestRow,
    base: &str,
    head: &str,
) -> ApiResult<String> {
    common_commit(state, dir, &row.id, base, head).await
}

/// [`proven_base`] for a request named by `name`, its id or its URL.
async fn common_commit(
    state: &AppState,
    dir: &std::path::Path,
    name: &str,
    base: &str,
    head: &str,
) -> ApiResult<String> {
    state
        .launcher
        .git
        .merge_base(dir, base, head)
        .await
        .ok_or_else(|| {
            range_unknown_of(
                name,
                &format!(
                    "the repository holds no common commit of its head {head} and its base {base}"
                ),
            )
        })
}

/// Where the request's change is read (reviewing-a-request). A session that
/// names the request reads its own worktree, and a session of another request
/// is refused. A call with no session reads the worktree of the live reviewer,
/// else of the live keeper, else one that an ended session left on disk. With
/// no such worktree the commits of the request are read in the repository
/// itself.
pub(super) async fn read_change(
    state: &AppState,
    headers: &HeaderMap,
    row: &PullRequestRow,
) -> ApiResult<ReadAt> {
    refuse_other_sessions(state, headers, row).await?;
    let caller = call_ctx(&state.store, headers).await?.session;
    let by_session = caller.is_some();
    let sessions = match caller {
        Some(session) => vec![session],
        None => request_sessions(state, row).await?,
    };
    let mut found = None;
    for session in &sessions {
        if let Some(dir) = session_worktree(session)
            && let Some(head) = readable_head(state, &dir).await
        {
            found = Some((head, session.status().is_live()));
            break;
        }
    }
    let repo = state.store.get_repository(&row.repository_id).await?;
    let (head, live) = match found {
        Some(found) => found,
        None => (held_commits(state, row, &repo).await?, false),
    };
    let dir = PathBuf::from(&repo.path);
    Ok(ReadAt {
        dir,
        head,
        live,
        by_session,
    })
}

/// The head of the checkout at `dir`, where it still is one: a cleanup can
/// take its files, or its registration, and leave the directory. Git would
/// then answer for a repository around it.
pub(super) async fn readable_head(state: &AppState, dir: &std::path::Path) -> Option<String> {
    if !dir.join(".git").exists() {
        return None;
    }
    state.launcher.git.checkout_head(dir).await.ok()
}

/// The sessions whose worktree shows the request's change, the first one to
/// read first: live before ended, and the reviewer before the keeper.
async fn request_sessions(state: &AppState, row: &PullRequestRow) -> ApiResult<Vec<AgentSession>> {
    // The reviewer or keeper session of the request, and the agent of the
    // task that opened it, which keeps it with no request of its own
    // (workflows).
    let mut sessions = state
        .store
        .list_sessions(SessionFilter {
            pull_request_id: Some(row.id.clone()),
            ..Default::default()
        })
        .await?;
    if row.role == "author"
        && let Some(task_id) = row.origin_task_id.clone()
    {
        let task = state.store.get_task(&task_id).await?;
        let current = state.store.current_column_agent(&task).await?;
        let task_sessions = state
            .store
            .list_sessions(SessionFilter {
                task_id: Some(task_id),
                ..Default::default()
            })
            .await?;
        // Only the agent of the current column keeps it (workflows), not a
        // session of an earlier column.
        sessions.extend(task_sessions.into_iter().filter(|session| {
            session.seat() == Some(Seat::Agent)
                && session.task_agent_id.is_some()
                && session.task_agent_id.as_deref() == current.as_ref().map(|a| a.id.as_str())
        }));
    }
    // An explainer reads the change and keeps nothing (explanations).
    sessions.retain(|session| session.seat() != Some(Seat::Explainer));
    sessions.sort_by_key(|session| {
        (
            !session.status().is_live(),
            session.seat() != Some(Seat::Reviewer),
        )
    });
    Ok(sessions)
}

/// The newest commit of the request that `repo` holds: its
/// head, else a head a session was told of or reviewed, else the branch of
/// the task that opened it. A branch name alone proves no commit of the
/// request: another change can have used it. The forge need not answer where
/// Ariadne kept a commit. Nothing is fetched, except the head of a merged
/// request of which the repository holds the merge: a squash and a rebase
/// look the same there, so the merge does not say what range landed.
async fn held_commits(
    state: &AppState,
    row: &PullRequestRow,
    repo: &Repository,
) -> ApiResult<String> {
    let dir = PathBuf::from(&repo.path);
    let pull = read_held(state, row.clone()).await;
    let git = &state.launcher.git;
    let mut none = ApiError::conflict(format!(
        "the repository holds no commit of pull request {}",
        row.id
    ));
    if let Ok(pull) = &pull
        && let Some(merge) = &pull.merge_sha
        && !git
            .has_commit(&dir, &pull.head_sha)
            .await
            .map_err(unresolved)?
        && git.has_commit(&dir, merge).await.map_err(unresolved)?
        && let Err(error) = state.launcher.fetch_merged_head(pull, repo).await
    {
        none = range_unknown(
            row,
            &format!("the repository holds its merge and not its head: {error:#}"),
        );
    }
    let branch = match &row.origin_task_id {
        Some(id) => Some(state.store.get_task(id).await?.branch),
        None => None,
    };
    let heads = [
        pull.as_ref().ok().map(|pull| pull.head_sha.clone()),
        row.told_head_sha.clone(),
        row.told_keeper_head_sha.clone(),
        row.reviewed_sha.clone(),
        branch.map(|branch| format!("refs/heads/{branch}")),
    ];
    for head in heads.into_iter().flatten() {
        if git.has_commit(&dir, &head).await.map_err(unresolved)? {
            return git.commit_id(&dir, &head).await.map_err(unresolved);
        }
    }
    // With no answer of the forge, no commit held can be told for its own.
    Err(match pull {
        Ok(_) => none,
        Err(error) => range_unknown(row, &error.body.error.message),
    })
}

/// The change of a request Ariadne let go of, as its merge or a stop leaves
/// it: only the operation's task still names the request, so the forge says
/// what its head and base are. A head the repository no longer holds is
/// fetched from the ref the forge keeps for it.
pub(super) async fn let_go_change(
    state: &AppState,
    link: &TaskPullRequest,
    with_base: bool,
) -> ApiResult<Subject> {
    let unknown = |error: ApiError| range_unknown_of(&link.url, &error.body.error.message);
    let forge = integration(state, &link.repository_id)
        .await
        .map_err(unknown)?;
    let wanted = state.launcher.live.reads.running();
    let turn = read_details(state, &forge, link.number, None, wanted).await;
    let pull = turn
        .details
        .clone()
        .map_err(|why| range_unknown_of(&link.url, &why))?
        .pull;
    drop(turn);
    let repo = state.store.get_repository(&link.repository_id).await?;
    let dir = PathBuf::from(&repo.path);
    let git = &state.launcher.git;
    let head = &pull.head_sha;
    if !git.has_commit(&dir, head).await.map_err(unresolved)? {
        git.fetch_pull_head(&dir, &forge.remote, link.number)
            .await
            .map_err(|error| range_unknown_of(&link.url, &format!("{error:#}")))?;
        if !git.has_commit(&dir, head).await.map_err(unresolved)? {
            let why = format!("{} does not hold its head {head}", forge.remote);
            return Err(range_unknown_of(&link.url, &why));
        }
    }
    let base = match with_base {
        true => {
            let merge = pull.merge_sha.as_deref();
            let base = current_base(state, &dir, &repo, &pull.base_branch, merge)
                .await
                .map_err(unknown)?;
            common_commit(state, &dir, &link.url, &base, head).await?
        }
        false => String::new(),
    };
    Ok(Subject {
        dir,
        base,
        head: pull.head_sha,
    })
}

/// The `path` of a diff query, where it is a path inside the repository:
/// not blank, not absolute, and with no `..` part.
pub(super) fn diff_path(path: Option<&str>) -> ApiResult<Option<&str>> {
    let Some(path) = path else { return Ok(None) };
    let bad = path.trim().is_empty()
        || std::path::Path::new(path).is_absolute()
        || path.starts_with(['/', '\\'])
        || path.split(['/', '\\']).any(|part| part == "..");
    if bad {
        return Err(ApiError::bad_request(format!(
            "{path:?} is not a path inside the repository"
        )));
    }
    Ok(Some(path))
}

/// The worktree `session` runs in, where it has one that still exists.
fn session_worktree(session: &AgentSession) -> Option<std::path::PathBuf> {
    session
        .worktree_path
        .as_deref()
        .map(std::path::PathBuf::from)
        .filter(|path| path.is_dir())
}

/// The whole change of `pull`, `git diff <base>...HEAD` in `worktree`.
async fn change_diff(
    state: &AppState,
    worktree: &std::path::Path,
    pull: &PullRequest,
    view: DiffView<'_>,
) -> ApiResult<String> {
    let base = change_base(state, worktree, pull).await?;
    let failed = |e: anyhow::Error| ApiError::conflict(format!("{e:#}"));
    state
        .launcher
        .git
        .diff_view(worktree, &base, "HEAD", view)
        .await
        .map_err(failed)
}

/// What the merge commit `merge` landed on, where the repository at `dir`
/// holds it. The base branch holds the head of a merged request too, so it
/// is no base to read the change against.
async fn landed_on(
    state: &AppState,
    dir: &std::path::Path,
    merge: &str,
) -> ApiResult<Option<String>> {
    let git = &state.launcher.git;
    Ok(
        match git.has_commit(dir, merge).await.map_err(unresolved)? {
            true => Some(git.first_parent(dir, merge).await),
            false => None,
        },
    )
}

/// Fetch `base` from `remote` in the checkout at `dir`, or take the answer of
/// a recent read that did (pull-requests).
async fn shared_base_fetch(
    state: &AppState,
    dir: &std::path::Path,
    repository_id: &str,
    remote: &str,
    base: &str,
) -> anyhow::Result<Option<String>> {
    let branch = BaseBranch {
        repository_id: repository_id.into(),
        remote: remote.into(),
        base: base.into(),
    };
    let (git, dir) = (state.launcher.git.clone(), dir.to_path_buf());
    let (remote, base) = (remote.to_string(), base.to_string());
    let fetch = async move { git.fetch_remote_base(&dir, &remote, &base).await };
    state.base_fetches.get(branch, fetch).await
}

/// The ref the change of `pull` is read against in `worktree`: the remote's
/// copy of the base branch where the checkout holds one, else the local
/// branch. The remote is fetched first, unless a recent read did
/// (pull-requests). A merged request is read against what its merge landed on.
pub(super) async fn change_base(
    state: &AppState,
    worktree: &std::path::Path,
    pull: &PullRequest,
) -> ApiResult<String> {
    let repo = state.store.get_repository(&pull.repository_id).await?;
    let merge = pull.merge_sha.as_deref();
    current_base(state, worktree, &repo, &pull.base_branch, merge).await
}

/// [`change_base`] of a request onto `base_branch` that `merge` landed, where
/// one did.
async fn current_base(
    state: &AppState,
    worktree: &std::path::Path,
    repo: &Repository,
    base_branch: &str,
    merge: Option<&str>,
) -> ApiResult<String> {
    let git = &state.launcher.git;
    let failed = |e: anyhow::Error| ApiError::conflict(format!("{e:#}"));
    let remote = repo
        .forge
        .as_ref()
        .map_or_else(|| "origin".to_string(), |forge| forge.remote.clone());
    // The full ref: a local branch named `<remote>/<base>` would win the short name.
    let tracking = format!("refs/remotes/{remote}/{base_branch}");
    let fetched = shared_base_fetch(state, worktree, &repo.id, &remote, base_branch).await;
    if let Some(merge) = merge
        && let Some(base) = landed_on(state, worktree, merge).await?
    {
        return Ok(base);
    }
    Ok(match fetched {
        Ok(Some(_)) => tracking,
        Ok(None) => match git.has_commit(worktree, &tracking).await.map_err(failed)? {
            true => tracking,
            false => base_branch.to_string(),
        },
        Err(e) => match git.has_commit(worktree, &tracking).await.map_err(failed)? {
            true => tracking,
            false => return Err(failed(e)),
        },
    })
}

/// The base of the request as the repository at `dir` holds it, or what the
/// merge of a merged one landed on. Only a repository with
/// no copy of the base branch fetches one. With no `pull`, the forge did not
/// answer: a task opens its request onto its base in effect, and the
/// base of any other is not known. No other base stands in for one that
/// cannot be had: the read is refused and says why.
pub(super) async fn held_base(
    state: &AppState,
    dir: &std::path::Path,
    row: &PullRequestRow,
    pull: Option<&PullRequest>,
) -> ApiResult<String> {
    let git = &state.launcher.git;
    let repo = state.store.get_repository(&row.repository_id).await?;
    let (branch, merge) = match (pull, &row.origin_task_id) {
        (Some(pull), _) => (pull.base_branch.clone(), pull.merge_sha.clone()),
        (None, Some(id)) => {
            let task = state.store.get_task(id).await?;
            (
                state.store.task_base_branch(&task).await?,
                task.merge_commit,
            )
        }
        (None, None) => {
            return Err(range_unknown(
                row,
                "the forge does not answer what its base is",
            ));
        }
    };
    if let Some(merge) = merge
        && let Some(base) = landed_on(state, dir, &merge).await?
    {
        return Ok(base);
    }
    let remote = repo
        .forge
        .map_or_else(|| "origin".to_string(), |forge| forge.remote);
    for base in [
        format!("refs/remotes/{remote}/{branch}"),
        format!("refs/heads/{branch}"),
    ] {
        if git.has_commit(dir, &base).await.map_err(unresolved)? {
            return Ok(base);
        }
    }
    let why = match shared_base_fetch(state, dir, &repo.id, &remote, &branch).await {
        Ok(Some(base)) => return Ok(base),
        Ok(None) => format!("it has no remote {remote}"),
        Err(error) => format!("{error:#}"),
    };
    Err(range_unknown(
        row,
        &format!("the repository does not hold its base {branch}, and cannot fetch it: {why}"),
    ))
}

/// Post one round of a review of a request, in the user's name
/// (reviewing-a-request): only its new findings, as one review of inline
/// comments, each led by its priority. There is no summary of any kind. A round
/// with an empty body and no finding is quiet: it records the reviewed revision
/// and posts nothing. `request_changes` stands on a P0 or P1 finding, new or
/// still open. Any other event is refused, an approval above all: the user
/// gives every approval. What it posted is marked as the review's.
#[utoipa::path(post, path = "/v1/pull-requests/{id}/reviews", tag = "pull-requests",
    params(("id" = String, Path)),
    request_body = SubmitReviewRequest,
    responses((status = 201, body = [PullRequestCommentDto]), (status = 400), (status = 403), (status = 404), (status = 409), (status = 502)))]
pub(super) async fn submit_review(
    State(state): State<AppState>,
    Path(id): Path<String>,
    headers: HeaderMap,
    Json(req): Json<SubmitReviewRequest>,
) -> ApiResult<(StatusCode, Json<serde_json::Value>)> {
    let row = state.store.get_pull_request(&id).await?;
    let session = own_session(&state, &headers, &row).await?;
    if let Some(result) = req.result.as_deref() {
        if !matches!(result, "no_changes_required" | "findings" | "incomplete")
            || req.reviewed_sha.as_deref().is_none_or(str::is_empty)
        {
            return Err(ApiError::bad_request(
                "an explicit result needs a reviewed_sha and a valid result",
            ));
        }
        if result == "no_changes_required" && !req.comments.is_empty() {
            return Err(ApiError::bad_request(
                "a clean result cannot carry findings",
            ));
        }
    }
    let asked = match req.event.as_str() {
        "request_changes" => true,
        "comment" => false,
        other => {
            return Err(ApiError::bad_request(format!(
                "a review is request_changes or comment, not {other}: the user gives every approval"
            )));
        }
    };
    if row.role != "reviewer" && !row.review_asked {
        return Err(ApiError::conflict(
            "only a request Ariadne reviews takes a review",
        ));
    }
    // A forge takes no change request on a request of its own author's: the
    // review of a request of mine is a comment, whatever it found
    // (reviewing-a-request).
    let request_changes = asked && row.role == "reviewer";
    let req_has_blocker = req
        .comments
        .iter()
        .any(|c| matches!(c.priority.as_str(), "P0" | "P1"));
    let mut comments = Vec::with_capacity(req.comments.len());
    for comment in req.comments {
        if !matches!(comment.priority.as_str(), "P0" | "P1" | "P2") {
            return Err(ApiError::bad_request(format!(
                "a priority is P0, P1 or P2, not {}",
                comment.priority
            )));
        }
        // The forge never sees a trailer an agent's skill appends; a body
        // of nothing else is empty, same as a body given empty.
        let finding_body = pulls::strip_trailers(comment.body.trim());
        if comment.path.trim().is_empty()
            || comment.line < 1
            || comment.title.trim().is_empty()
            || finding_body.is_empty()
        {
            return Err(ApiError::bad_request(
                "a comment needs a path, a line from 1, a title and a body",
            ));
        }
        // Each finding opens on its priority and its title, then says what
        // goes wrong and how to fix it.
        comments.push(DraftComment {
            path: comment.path,
            line: comment.line,
            body: pulls::signed(
                &format!(
                    "**[{}] {}**\n\n{}",
                    comment.priority,
                    comment.title.trim(),
                    finding_body
                ),
                false,
            ),
        });
    }
    // An empty body with no finding is a quiet round: it has nothing new to
    // say, so it records the reviewed revision and posts nothing
    // (reviewing-a-request). It reads nothing from the forge, so a forge that
    // fails or a cold cache cannot keep the revision from being stored.
    if req.body.is_empty() && comments.is_empty() && !asked {
        // A session with no worktree left reviewed the head it was told of.
        let reviewed_sha = match session_worktree(&session) {
            Some(worktree) => Some(
                state
                    .launcher
                    .git
                    .checkout_head(&worktree)
                    .await
                    .map_err(|e| ApiError::conflict(format!("{e:#}")))?,
            ),
            None => row.told_head_sha.clone(),
        };
        if let Some(reviewed_sha) = reviewed_sha {
            record_review_result(
                &state,
                &row.id,
                &reviewed_sha,
                req.reviewed_sha.as_deref(),
                req.result.as_deref(),
            )
            .await?;
            state
                .store
                .set_pull_request_reviewed(&row.id, &reviewed_sha)
                .await?;
        }
        state.notify_scheduler_pull_request(&row.id);
        return Ok((StatusCode::CREATED, Json(serde_json::json!([]))));
    }
    let pull = read_held(&state, row).await?;
    // A finding sits on a line the change shows, on its new side: a forge
    // takes an inline comment nowhere else — GitHub refuses it on a
    // submitted review. Checked against the
    // same diff `get_diff` answers, before anything reaches the forge, so
    // the reviewer learns which line to correct; a session with no
    // worktree left has no diff to check against and goes on unchecked.
    if let Some(worktree) = session_worktree(&session).filter(|_| !comments.is_empty()) {
        let shown = pulls::ShownLines::parse(
            &change_diff(&state, &worktree, &pull, DiffView::default()).await?,
        );
        let off: Vec<String> = comments
            .iter()
            .filter(|c| !shown.shows(&c.path, c.line))
            .map(|c| match shown.ranges(&c.path) {
                Some(ranges) if ranges.is_empty() => format!(
                    "the diff shows no line {} of {}; the file has no new-side lines",
                    c.line, c.path
                ),
                Some(ranges) => format!(
                    "the diff shows no line {} of {}; it shows new-side lines {ranges}",
                    c.line, c.path
                ),
                None => format!(
                    "the diff shows no line {} of {}; the path is not in the diff",
                    c.line, c.path
                ),
            })
            .collect();
        if !off.is_empty() {
            return Err(ApiError::bad_request(format!(
                "a finding sits on a line the change shows, numbered as get_diff shows it \
                 on its new side: {}",
                off.join("; ")
            )));
        }
    }
    // The round reviewed the checkout, not the live forge head: a push
    // fetched since starts no round, so the two can differ
    // (reviewing-a-request). A session with no worktree left falls back to the
    // head it read.
    let reviewed_sha = match session_worktree(&session) {
        Some(worktree) => state
            .launcher
            .git
            .checkout_head(&worktree)
            .await
            .map_err(|e| ApiError::conflict(format!("{e:#}")))?,
        None => pull.head_sha.clone(),
    };
    if req.result.is_some() && req.reviewed_sha.as_deref() != Some(reviewed_sha.as_str()) {
        return Err(ApiError::conflict(
            "the result must name the reviewed checkout commit",
        ));
    }
    let forge = integration(&state, &pull.repository_id).await?;
    let login = forge.login.clone().unwrap_or_default();
    // A change request has a P0 or P1 finding on a changed line, either
    // from this round or still active from an earlier round.
    let open_blocker = live::comments_of(&state.store, &state.launcher.live, &pull)
        .await?
        .iter()
        .any(|c| {
            c.from_review
                && !c.resolved
                && (c.body.starts_with("**[P0]") || c.body.starts_with("**[P1]"))
        });
    if asked && !req_has_blocker && !open_blocker {
        return Err(ApiError::bad_request(
            "a change request carries each P0 or P1 finding as an inline comment on its line",
        ));
    }
    let forge_client = client(&state, &forge);
    let mut posted = forge_client
        .submit_review(
            &slug(&forge),
            pull.number,
            &ReviewDraft {
                request_changes,
                head_sha: reviewed_sha.clone(),
                body: if req.body.is_empty() {
                    req.body
                } else {
                    pulls::signed(&req.body, false)
                },
                comments,
            },
            &login,
        )
        .await
        .map_err(forge_error)?;
    state
        .store
        .set_pull_request_reviewed(&pull.id, &reviewed_sha)
        .await?;
    record_review_result(
        &state,
        &pull.id,
        &reviewed_sha,
        req.reviewed_sha.as_deref(),
        req.result.as_deref(),
    )
    .await?;
    // The findings are the review's the moment the forge holds them.
    hold_review_comments(&state, &pull.id, &mut posted).await?;
    let ids: Vec<String> = posted.iter().map(|c| c.forge_id.clone()).collect();
    let views = live::comments(&pull.id, &posted, &[]);
    let answered: Vec<PullRequestCommentDto> = ids
        .iter()
        .filter_map(|id| views.iter().find(|c| &c.id == id).cloned())
        .map(pull_request_comment_dto)
        .collect();
    state.forge_poll.wake(&pull.repository_id);
    state.notify_scheduler_pull_request(&pull.id);
    Ok((
        StatusCode::CREATED,
        Json(serde_json::to_value(answered).expect("comments serialize")),
    ))
}

/// Mark what a review posted as the review's, and hold it beside the last
/// read until the next fetch reads it back (reviewing-a-request): posted under
/// the user's login, yet on a request of their own the task's author answers
/// it.
async fn hold_review_comments(
    state: &AppState,
    pull_request_id: &str,
    posted: &mut [ariadne_store::NewPullRequestComment],
) -> ApiResult<()> {
    if posted.is_empty() {
        return Ok(());
    }
    let ids: Vec<String> = posted.iter().map(|c| c.forge_id.clone()).collect();
    state
        .store
        .mark_review_comments(pull_request_id, &ids)
        .await?;
    for comment in posted.iter_mut() {
        comment.from_review = true;
    }
    state.launcher.live.add_comments(pull_request_id, posted);
    Ok(())
}

/// Ask Ariadne to review any open request on the model the user picks,
/// or stop asking (reviewing-a-request). Authorship and GitHub review
/// assignments do not restrict the ask. Asking starts one staffed task for the
/// review, with no goal and no orchestrator, in one `review` column that
/// Ariadne fixes: the model must be ranked inside that column's band, else 400.
/// Asking again keeps the open task and moves its pin and skills. The session
/// waits while the request is a draft. A review of the user's own request posts
/// as a comment; other reviews may request changes. The task finishes when the
/// request merges, and fails if the request closes. Stopping cancels the task
/// and ends only the reviewer session, keeping any task or keeper that also
/// works on the request.
#[utoipa::path(put, path = "/v1/repositories/{id}/pull-requests/{number}/ariadne-review", tag = "pull-requests",
    params(("id" = String, Path), ("number" = i64, Path)),
    request_body = AskReviewRequest,
    responses((status = 200, body = PullRequestDto), (status = 400), (status = 404), (status = 409), (status = 502)))]
pub(super) async fn ask_review(
    State(state): State<AppState>,
    Path((id, number)): Path<(String, i64)>,
    Json(req): Json<AskReviewRequest>,
) -> ApiResult<Json<PullRequestDto>> {
    let forge = integration(&state, &id).await?;
    let pull = client(&state, &forge)
        .pull_request(&slug(&forge), number)
        .await
        .map_err(forge_error)?;
    if pull.number != number {
        return Err(forge_error(
            "the forge returned another request number".into(),
        ));
    }
    let role = pulls::role(&pull.author_login, &forge);
    // One start or stop at a time on a request, and no scheduler pass reads
    // the half of one (reviewing-a-request).
    let _operation = state.store.pr_operation_lock(&id, number).await;
    let row = state.store.pull_request_by_number(&id, number).await?;
    let _admission = state.launcher.cfg.portable.admission.read().await;
    if req.asked {
        let existing = state
            .store
            .active_pr_task(&id, number, PrOperation::Review)
            .await?;
        if !state
            .launcher
            .cfg
            .portable
            .allows_task(existing.as_ref().map_or("", |task| task.id.as_str()))
        {
            return Err(ApiError::conflict("worker maintenance blocks new work"));
        }
    }
    let pin = match req.asked {
        false => None,
        true => {
            if pull.state != "open" {
                return Err(ApiError::conflict(format!(
                    "the request is {}: Ariadne reviews an open request",
                    pull.state
                )));
            }
            let Some(model) = req.model.as_deref().filter(|m| !m.trim().is_empty()) else {
                return Err(ApiError::bad_request(
                    "a review runs on a model: pick one, as agent:model",
                ));
            };
            let pin = super::pins::chosen(
                &state.store,
                &state.agent_registry,
                Some(model),
                req.effort.as_deref(),
            )
            .await?;
            check_operation_band(&state, &id, number, PrOperation::Review, &pin.model).await?;
            // Each a skill a task agent is staffed on
            // (skills-and-staffed-agents); `pr-reviewer` is loaded anyway, so
            // it is not stored twice.
            let mut skills: Vec<String> = Vec::new();
            for name in &req.skills {
                if name == ariadne_store::defaults::PR_REVIEWER_SKILL || skills.contains(name) {
                    continue;
                }
                let skill = state.store.get_skill(name).await?;
                if skill.seat() != ariadne_store::SkillSeat::Task
                    || name == ariadne_store::defaults::PR_BABYSIT_SKILL
                {
                    return Err(ApiError::bad_request(format!(
                        "skill {name} is no reviewer's to load"
                    )));
                }
                skills.push(name.clone());
            }
            Some((pin, skills))
        }
    };
    let row = match (row, &pin) {
        (Some(row), _) => row,
        // Asking starts the work on the request.
        (None, Some(_)) => {
            pulls::start_work(&state.store, &forge, &pull, None)
                .await
                .map_err(forge_error)?
                .0
        }
        // Nothing works on it, so there is no asking to stop; a review task
        // a stop left open is ended all the same.
        (None, None) => {
            end_operation_task(&state, &id, number, PrOperation::Review).await?;
            return Ok(Json(forge_pull_dto(&id, pull, role, false)));
        }
    };
    // The review is one staffed task with no goal (reviewing-a-request).
    // Starting keeps the open task where one is, so a repeat only moves its pin
    // and skills; the task exists before the ask is written, so a scheduler
    // pass that reads the ask finds its owner. A stop writes the ask first, so
    // no pass starts a session for a review that is going away.
    let row = match &pin {
        Some((pin, skills)) => {
            state
                .store
                .clear_pull_request_review_result(&row.id)
                .await?;
            state
                .store
                .start_pr_operation(StartPrOperation {
                    operation: PrOperation::Review,
                    repository_id: id.clone(),
                    number,
                    url: pull.url.clone(),
                    title: pull.title.clone(),
                    pin: pin.clone(),
                    skills: skills.clone(),
                })
                .await?;
            state
                .store
                .set_pull_request_review_asked(&row.id, Some((pin, skills.as_slice())))
                .await?
        }
        None => {
            let row = state
                .store
                .set_pull_request_review_asked(&row.id, None)
                .await?;
            end_operation_task(&state, &id, number, PrOperation::Review).await?;
            row
        }
    };
    // Starting a session does not assign a review on the forge. Preserve
    // the last observed assignment until the next fetch confirms it.
    let review_requested = state
        .launcher
        .live
        .get(&row.id)
        .is_some_and(|live| live.review_requested);
    state
        .launcher
        .live
        .set_pull(&row.id, pull.clone(), review_requested);
    // The session is the scheduler's to start, and the details its news is
    // read from the fetch's.
    state.forge_poll.wake(&row.repository_id);
    state.notify_scheduler_pull_request(&row.id);
    let view = read_held(&state, row).await?;
    Ok(Json(pull_request_dto_of(&state.store, view).await?))
}

/// Cancel the open task of an operation on a request, where the user
/// stopped the operation.
async fn end_operation_task(
    state: &AppState,
    repository_id: &str,
    number: i64,
    operation: PrOperation,
) -> ApiResult<()> {
    state
        .store
        .end_pr_operation(
            repository_id,
            number,
            operation,
            PrOperationEnd::Cancelled,
            &format!("the user stopped the {}", operation.as_str()),
        )
        .await?;
    Ok(())
}

/// Refuse a model outside the capability band of an operation's column: the
/// band of the open task's snapshot, else of the column Ariadne fixes for
/// the operation. A model the user has not ranked has no band to be in.
async fn check_operation_band(
    state: &AppState,
    repository_id: &str,
    number: i64,
    operation: PrOperation,
    model: &str,
) -> ApiResult<()> {
    let fixed = ariadne_store::defaults::pr_operation_step(operation);
    let band: Vec<ModelRank> = match state
        .store
        .active_pr_task(repository_id, number, operation)
        .await?
    {
        Some(task) => state
            .store
            .task_steps(&task)
            .await?
            .first()
            .and_then(|step| serde_json::from_str(&step.ranks).ok())
            .unwrap_or_default(),
        None => fixed.ranks,
    };
    let ranks = state.store.model_ranks().await?;
    let rank = match state.agent_registry.gateway_of(model).await? {
        Some(_) => Some(ModelRank::Local),
        None => ranks.get(model).copied(),
    };
    if band.is_empty() || rank.is_some_and(|rank| band.contains(&rank)) {
        return Ok(());
    }
    let allowed: Vec<&str> = band.iter().map(|rank| rank.as_str()).collect();
    let verb = match operation {
        PrOperation::Review => "a review",
        PrOperation::Babysit => "a babysit",
    };
    Err(ApiError::bad_request(format!(
        "model {model} is {}: the {} column allows {} for {verb}",
        rank.map_or("unranked", |rank| rank.as_str()),
        fixed.id,
        allowed.join(", ")
    )))
}

/// Ask Ariadne to keep any open request by hand on the model the user
/// picks, or stop asking (babysitting-a-request-by-hand), regardless of its
/// author. Asking starts one staffed task for the babysit, with no goal and no
/// orchestrator, in one `babysit` column that Ariadne fixes: the model must be
/// ranked inside that column's band, else 400. Asking again keeps the open task
/// and moves its pin and skills. A request a task already keeps is refused to
/// avoid competing keepers. The task finishes when the request merges and fails
/// on close. Stopping cancels the task and ends only the keeper session,
/// preserving an asked review. Pushes use the head repository and remain
/// subject to its permissions.
#[utoipa::path(put, path = "/v1/repositories/{id}/pull-requests/{number}/ariadne-babysit", tag = "pull-requests",
    params(("id" = String, Path), ("number" = i64, Path)),
    request_body = AskBabysitRequest,
    responses((status = 200, body = PullRequestDto), (status = 400), (status = 404), (status = 409), (status = 502)))]
pub(super) async fn ask_babysit(
    State(state): State<AppState>,
    Path((id, number)): Path<(String, i64)>,
    Json(req): Json<AskBabysitRequest>,
) -> ApiResult<Json<PullRequestDto>> {
    let forge = integration(&state, &id).await?;
    let pull = client(&state, &forge)
        .pull_request(&slug(&forge), number)
        .await
        .map_err(forge_error)?;
    if pull.number != number {
        return Err(forge_error(
            "the forge returned another request number".into(),
        ));
    }
    let role = pulls::role(&pull.author_login, &forge);
    // One start or stop at a time on a request, and no scheduler pass reads
    // the half of one (babysitting-a-request-by-hand).
    let _operation = state.store.pr_operation_lock(&id, number).await;
    let row = state.store.pull_request_by_number(&id, number).await?;
    if row.as_ref().is_some_and(|row| row.origin_task_id.is_some()) {
        return Err(ApiError::conflict("a task already keeps this request"));
    }
    let _admission = state.launcher.cfg.portable.admission.read().await;
    if req.asked {
        let existing = state
            .store
            .active_pr_task(&id, number, PrOperation::Babysit)
            .await?;
        if !state
            .launcher
            .cfg
            .portable
            .allows_task(existing.as_ref().map_or("", |task| task.id.as_str()))
        {
            return Err(ApiError::conflict("worker maintenance blocks new work"));
        }
    }
    let pin = match req.asked {
        false => None,
        true => {
            if pull.state != "open" {
                return Err(ApiError::conflict(format!(
                    "the request is {}: Ariadne keeps an open request",
                    pull.state
                )));
            }
            let Some(model) = req.model.as_deref().filter(|m| !m.trim().is_empty()) else {
                return Err(ApiError::bad_request(
                    "a keeper session runs on a model: pick one, as agent:model",
                ));
            };
            let pin = super::pins::chosen(
                &state.store,
                &state.agent_registry,
                Some(model),
                req.effort.as_deref(),
            )
            .await?;
            check_operation_band(&state, &id, number, PrOperation::Babysit, &pin.model).await?;
            // Each a skill a task agent is staffed on
            // (skills-and-staffed-agents); `pr-babysit` is loaded anyway, so it
            // is not stored twice.
            let mut skills: Vec<String> = Vec::new();
            for name in &req.skills {
                if name == ariadne_store::defaults::PR_BABYSIT_SKILL || skills.contains(name) {
                    continue;
                }
                let skill = state.store.get_skill(name).await?;
                if skill.seat() != ariadne_store::SkillSeat::Task {
                    return Err(ApiError::bad_request(format!(
                        "skill {name} is no keeper's to load"
                    )));
                }
                skills.push(name.clone());
            }
            Some((pin, skills))
        }
    };
    let row = match (row, &pin) {
        (Some(row), _) => row,
        // Asking starts the work on the request.
        (None, Some(_)) => {
            pulls::start_work(&state.store, &forge, &pull, None)
                .await
                .map_err(forge_error)?
                .0
        }
        // Nothing works on it, so there is no asking to stop; a babysit task
        // a stop left open is ended all the same.
        (None, None) => {
            end_operation_task(&state, &id, number, PrOperation::Babysit).await?;
            return Ok(Json(forge_pull_dto(&id, pull, role, false)));
        }
    };
    // The babysit is one staffed task with no goal
    // (babysitting-a-request-by-hand). Starting keeps the open task where one
    // is, so a repeat only moves its pin and skills; the task exists before the
    // ask is written, so a scheduler pass that reads the ask finds its owner. A
    // stop writes the ask first, so no pass starts a session for a babysit that
    // is going away.
    let row = match &pin {
        Some((pin, skills)) => {
            state
                .store
                .start_pr_operation(StartPrOperation {
                    operation: PrOperation::Babysit,
                    repository_id: id.clone(),
                    number,
                    url: pull.url.clone(),
                    title: pull.title.clone(),
                    pin: pin.clone(),
                    skills: skills.clone(),
                })
                .await?;
            state
                .store
                .set_pull_request_babysit_asked(&row.id, Some((pin, skills.as_slice())))
                .await?
        }
        None => {
            let row = state
                .store
                .set_pull_request_babysit_asked(&row.id, None)
                .await?;
            end_operation_task(&state, &id, number, PrOperation::Babysit).await?;
            row
        }
    };
    let review_requested = state
        .launcher
        .live
        .get(&row.id)
        .is_some_and(|live| live.review_requested);
    state
        .launcher
        .live
        .set_pull(&row.id, pull.clone(), review_requested);
    state.forge_poll.wake(&row.repository_id);
    state.notify_scheduler_pull_request(&row.id);
    let view = read_held(&state, row).await?;
    Ok(Json(pull_request_dto_of(&state.store, view).await?))
}

#[utoipa::path(post, path = "/v1/repositories/{id}/pull-requests/{number}/review-round", tag = "pull-requests",
    params(("id" = String, Path), ("number" = i64, Path)),
    responses((status = 202), (status = 409)))]
pub(super) async fn review_round(
    State(state): State<AppState>,
    Path((id, number)): Path<(String, i64)>,
) -> ApiResult<StatusCode> {
    let _operation = state.store.pr_operation_lock(&id, number).await;
    let row = state.store.pull_request_by_number(&id, number).await?;
    let row = row
        .filter(|row| row.review_asked)
        .ok_or_else(|| ApiError::conflict("no review is asked on this request"))?;
    state
        .store
        .clear_pull_request_review_result(&row.id)
        .await?;
    state.launcher.live.ask_review_round(&row.id);
    state.notify_scheduler_pull_request(&row.id);
    Ok(StatusCode::ACCEPTED)
}

/// Ask the current keeper to read the request again now.
#[utoipa::path(post, path = "/v1/repositories/{id}/pull-requests/{number}/keeper-turn", tag = "pull-requests",
    params(("id" = String, Path), ("number" = i64, Path)),
    responses((status = 202), (status = 409)))]
pub(super) async fn keeper_turn(
    State(state): State<AppState>,
    Path((id, number)): Path<(String, i64)>,
) -> ApiResult<StatusCode> {
    let row = state
        .store
        .pull_request_by_number(&id, number)
        .await?
        .filter(|row| row.babysit_asked || row.origin_task_id.is_some())
        .ok_or_else(|| ApiError::conflict("nobody keeps this request"))?;
    if let Some(task) = &row.origin_task_id {
        let task = state.store.get_task(task).await?;
        if task.status().is_terminal() || task.status() == ariadne_core::TaskStatus::Failed {
            return Err(ApiError::conflict("nobody keeps this request"));
        }
    }
    state.launcher.live.ask_keeper_turn(&row.id);
    state.notify_scheduler_pull_request(&row.id);
    Ok(StatusCode::ACCEPTED)
}

async fn record_review_result(
    state: &AppState,
    id: &str,
    checkout: &str,
    claimed: Option<&str>,
    result: Option<&str>,
) -> ApiResult<()> {
    if let Some(result) = result {
        if claimed != Some(checkout) {
            return Err(ApiError::conflict(
                "the result must name the reviewed checkout commit",
            ));
        }
        state
            .store
            .set_pull_request_review_result(id, checkout, result)
            .await?;
    }
    Ok(())
}
