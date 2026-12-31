//! The three reads of a change: its diff, the tree at its head and one file
//! of that head (http-api-event-stream-and-usage). Each reads commits by git
//! plumbing over a resolved [`Subject`], never a working file.

use std::collections::HashMap;
use std::path::PathBuf;

use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};

use ariadne_api::browse::{
    DiffQuery, FileContentsDto, FileQuery, TreeEntryChange, TreeEntryDto, TreeEntryKind,
    WorktreeTreeDto,
};
use ariadne_store::{ExplanationSubject, PullRequestRow};

use super::AppState;
use super::channel::{task_base, unresolved};
use super::error::{ApiError, ApiResult, Json};
use super::explanations::pinned_diff;
use super::pull_requests::{diff_path, let_go_change, read_change};
use crate::gitwt::{DiffView, EMPTY_TREE, path_bytes};

/// The largest file whose text is served.
const MAX_TEXT: u64 = 1024 * 1024;
/// A NUL in this many first bytes makes a file binary.
const SNIFFED: u64 = 8000;

/// A change to read: the commit `head`, against `base`, in the repository at
/// `dir`.
pub(super) struct Subject {
    pub(super) dir: PathBuf,
    /// A ref or a commit, or [`EMPTY_TREE`] where nothing came before.
    pub(super) base: String,
    /// A full commit sha.
    pub(super) head: String,
}

/// The change of a task: its branch against [`task_base`], or, once it is
/// merged, its merge commit against that commit's first parent — after the
/// merge the branch is contained in the base, and it can be gone. The task of
/// an operation on a request (reviewing-a-request,
/// babysitting-a-request-by-hand) cuts no branch: its change is the request's.
/// A read of one file needs no base, so it takes `with_base` false, and a
/// request's base is then neither read nor fetched.
pub(super) async fn task_subject(
    state: &AppState,
    id: &str,
    with_base: bool,
) -> ApiResult<Subject> {
    let task = state.store.get_task(id).await?;
    if let Some(link) = state.store.task_pull_request(id).await? {
        let row = state
            .store
            .pull_request_by_number(&link.repository_id, link.number)
            .await?;
        return match row {
            // A task's change is open to every caller, so none is named here:
            // the reads of a request refuse the sessions of another one.
            Some(row) => pull_subject(state, &HeaderMap::new(), &row, with_base).await,
            None => let_go_change(state, &link, with_base).await,
        };
    }
    let repo = state.store.get_repository(&task.repo_id).await?;
    let dir = PathBuf::from(&repo.path);
    let git = &state.launcher.git;

    let (base, head) = match &task.merge_commit {
        Some(merge_commit) => {
            let head = git
                .commit_id(&dir, merge_commit)
                .await
                .map_err(unresolved)?;
            (git.first_parent(&dir, &head).await, head)
        }
        None => {
            if !git
                .branch_exists(&dir, &task.branch)
                .await
                .map_err(unresolved)?
            {
                return Err(ApiError::conflict(format!(
                    "branch {} does not exist yet (task not started?)",
                    task.branch
                )));
            }
            let head = git
                .commit_id(&dir, &format!("refs/heads/{}", task.branch))
                .await
                .map_err(unresolved)?;
            (task_base(state, &repo, &task).await?, head)
        }
    };
    Ok(Subject { dir, base, head })
}

/// The change of a request, read where [`read_change`] finds it, against the
/// base its diff reads (reviewing-a-request). A read of one file needs no base,
/// so it takes `with_base` false and never fetches the remote.
async fn pull_subject(
    state: &AppState,
    headers: &HeaderMap,
    row: &PullRequestRow,
    with_base: bool,
) -> ApiResult<Subject> {
    let read = read_change(state, headers, row).await?;
    let base = match with_base {
        true => read.base(state, row).await?,
        false => String::new(),
    };
    Ok(Subject {
        dir: read.dir,
        base,
        head: read.head,
    })
}

impl Subject {
    /// `git diff base...head`, narrowed by `query`.
    pub(super) async fn diff(&self, state: &AppState, query: &DiffQuery) -> ApiResult<String> {
        let path = task_path(query.path.as_deref())?;
        let view = DiffView {
            stat: query.stat.unwrap_or(false),
            path: path.as_deref(),
            quoted: true,
        };
        state
            .launcher
            .git
            .diff_view(&self.dir, &self.base, &self.head, view)
            .await
            .map_err(unresolved)
    }

    async fn tree(self, state: &AppState) -> ApiResult<WorktreeTreeDto> {
        let git = &state.launcher.git;
        let base_sha = git
            .merge_base(&self.dir, &self.base, &self.head)
            .await
            .unwrap_or_else(|| EMPTY_TREE.to_string());
        let mut changes: HashMap<String, _> = git
            .changed_paths(&self.dir, &self.base, &self.head)
            .await
            .map_err(unresolved)?
            .into_iter()
            .map(|change| (change.path.clone(), change))
            .collect();
        let files = git
            .tree_files(&self.dir, &self.head)
            .await
            .map_err(unresolved)?;
        let mut entries: Vec<TreeEntryDto> = files
            .into_iter()
            .map(|file| {
                let change = changes.remove(&file.path);
                TreeEntryDto {
                    kind: kind(&file.mode),
                    change: change.as_ref().map(|change| match change.status {
                        'A' => TreeEntryChange::Added,
                        'R' => TreeEntryChange::Renamed,
                        _ => TreeEntryChange::Modified,
                    }),
                    from_path: change.and_then(|change| change.from_path),
                    path: file.path,
                }
            })
            .collect();
        // What no file at the head answered for is gone.
        entries.extend(
            changes
                .into_values()
                .filter(|change| change.status == 'D')
                .map(|change| TreeEntryDto {
                    kind: kind(&change.old_mode),
                    change: Some(TreeEntryChange::Deleted),
                    from_path: None,
                    path: change.path,
                }),
        );
        entries.sort_by(|a, b| a.path.cmp(&b.path));
        Ok(WorktreeTreeDto {
            head_sha: self.head,
            base_sha,
            entries,
        })
    }

    async fn file(self, state: &AppState, path: Option<&str>) -> ApiResult<FileContentsDto> {
        let Some(wanted) = task_path(path)? else {
            return Err(ApiError::bad_request("path is required"));
        };
        let git = &state.launcher.git;
        let file = git
            .tree_entry(&self.dir, &self.head, &wanted)
            .await
            .map_err(unresolved)?;
        // A directory or a submodule has no contents of its own.
        let Some(file) = file.filter(|file| file.is_blob()) else {
            return Err(ApiError::new(
                StatusCode::NOT_FOUND,
                "not_found",
                format!(
                    "{:?} names no file at {}",
                    path.unwrap_or_default(),
                    self.head
                ),
            ));
        };
        let size = git
            .blob_size(&self.dir, &file.oid)
            .await
            .map_err(unresolved)?;
        let truncated = size > MAX_TEXT;
        let bytes = git
            .blob_start(&self.dir, &file.oid, if truncated { SNIFFED } else { size })
            .await
            .map_err(unresolved)?;
        let binary = bytes.iter().take(SNIFFED as usize).any(|byte| *byte == 0);
        let text = (!binary && !truncated).then(|| String::from_utf8_lossy(&bytes).into_owned());
        Ok(FileContentsDto {
            path: file.path,
            head_sha: self.head,
            size,
            binary,
            truncated,
            text,
        })
    }
}

/// The file name a task's `path` query stands for: a name is quoted as the
/// tree lists it (http-api-event-stream-and-usage), and is checked as the path
/// it stands for.
fn task_path(path: Option<&str>) -> ApiResult<Option<Vec<u8>>> {
    let Some(path) = path else { return Ok(None) };
    let bytes = path_bytes(path);
    // No file name holds a NUL, and no argument to Git can.
    if bytes.contains(&0) {
        return Err(ApiError::bad_request(format!(
            "{path:?} is not a path inside the repository"
        )));
    }
    diff_path(Some(&String::from_utf8_lossy(&bytes)))?;
    Ok(Some(bytes))
}

/// What a tree entry's file mode says it is.
fn kind(mode: &str) -> TreeEntryKind {
    match mode {
        "120000" => TreeEntryKind::Symlink,
        "160000" => TreeEntryKind::Submodule,
        _ => TreeEntryKind::File,
    }
}

/// Diff of the task branch against its base (`git diff base...branch`), or,
/// once the task is merged, the diff its merge commit brought into the base.
/// A task that reviews or babysits a pull request answers the request's diff.
/// The task's explainer reads the change as its explanation started on it.
#[utoipa::path(get, path = "/v1/tasks/{id}/diff", tag = "tasks",
    params(("id" = String, Path, description = "task id"), DiffQuery),
    responses((status = 200, content_type = "text/plain", body = String), (status = 400), (status = 403), (status = 404), (status = 409), (status = 502)))]
pub(super) async fn diff(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Query(query): Query<DiffQuery>,
    headers: HeaderMap,
) -> ApiResult<String> {
    let subject = ExplanationSubject::Task(id.clone());
    if let Some(diff) = pinned_diff(&state, &headers, &subject, &query).await? {
        return Ok(diff);
    }
    task_subject(&state, &id, true)
        .await?
        .diff(&state, &query)
        .await
}

/// The files at the head of the task's change, and the ones it deleted.
#[utoipa::path(get, path = "/v1/tasks/{id}/tree", tag = "tasks",
    params(("id" = String, Path, description = "task id")),
    responses((status = 200, body = WorktreeTreeDto), (status = 404), (status = 409), (status = 502)))]
pub(super) async fn tree(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> ApiResult<Json<WorktreeTreeDto>> {
    let subject = task_subject(&state, &id, true).await?;
    Ok(Json(subject.tree(&state).await?))
}

/// One file at the head of the task's change.
#[utoipa::path(get, path = "/v1/tasks/{id}/files", tag = "tasks",
    params(("id" = String, Path, description = "task id"), FileQuery),
    responses((status = 200, body = FileContentsDto), (status = 400), (status = 404), (status = 409), (status = 502)))]
pub(super) async fn file(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Query(query): Query<FileQuery>,
) -> ApiResult<Json<FileContentsDto>> {
    let subject = task_subject(&state, &id, false).await?;
    Ok(Json(subject.file(&state, query.path.as_deref()).await?))
}

/// The files at the head of a request's change, and the ones it deleted.
#[utoipa::path(get, path = "/v1/pull-requests/{id}/tree", tag = "pull-requests",
    params(("id" = String, Path, description = "pull request id")),
    responses((status = 200, body = WorktreeTreeDto), (status = 403), (status = 404), (status = 409), (status = 502)))]
pub(super) async fn pull_request_tree(
    State(state): State<AppState>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> ApiResult<Json<WorktreeTreeDto>> {
    let row = state.store.get_pull_request(&id).await?;
    let subject = pull_subject(&state, &headers, &row, true).await?;
    Ok(Json(subject.tree(&state).await?))
}

/// One file at the head of a request's change.
#[utoipa::path(get, path = "/v1/pull-requests/{id}/files", tag = "pull-requests",
    params(("id" = String, Path, description = "pull request id"), FileQuery),
    responses((status = 200, body = FileContentsDto), (status = 400), (status = 403), (status = 404), (status = 409), (status = 502)))]
pub(super) async fn pull_request_file(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Query(query): Query<FileQuery>,
    headers: HeaderMap,
) -> ApiResult<Json<FileContentsDto>> {
    let row = state.store.get_pull_request(&id).await?;
    let subject = pull_subject(&state, &headers, &row, false).await?;
    Ok(Json(subject.file(&state, query.path.as_deref()).await?))
}
