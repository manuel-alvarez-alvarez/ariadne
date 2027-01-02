//! Repository endpoints.

use std::path::{Path as FsPath, PathBuf};
use std::str::FromStr;

use axum::extract::{Path, State};
use axum::http::StatusCode;

use ariadne_api::repositories::{
    CloneRepositoryRequest, CreateRepositoryRequest, ForgeUpdate, RepositoryDto,
    UpdateRepositoryRequest,
};
use ariadne_core::{Landing, PermissionMode, SpecificationTool};
use ariadne_store::{NewRepository, RepositoryUpdate, SetForgeIntegration};

use super::AppState;
use super::convert::repository_dto;
use super::error::{ApiError, ApiResult, Json};
use super::permissions::ai_needs_the_model;
use crate::forge::{self, ForgeClient};
use crate::gitwt::{GitManager, NamedBase};

/// Create a repository.
#[utoipa::path(post, path = "/v1/repositories", tag = "repositories",
    request_body = CreateRepositoryRequest,
    responses(
        (status = 201, body = RepositoryDto),
        (status = 400, description = "not an absolute path, not a git work tree, \
                                      an unknown branch, a forge pin that is no catalog model, \
                                      or an option value that is not permitted"),
        (status = 409, description = "this path and base branch are already registered, \
                                      `ai` was asked for while the AI permission model is off, \
                                      or the forge integration cannot be enabled")
    ))]
pub(super) async fn create(
    State(state): State<AppState>,
    Json(req): Json<CreateRepositoryRequest>,
) -> ApiResult<(StatusCode, Json<RepositoryDto>)> {
    register(state, req, None).await
}

/// Register the checkout `req` names. Its forge is `known` where the caller
/// has verified it, else what the checkout's remote reads.
async fn register(
    state: AppState,
    req: CreateRepositoryRequest,
    known: Option<forge::Detected>,
) -> ApiResult<(StatusCode, Json<RepositoryDto>)> {
    let (landing, specification) = options(req.landing.as_deref(), req.specification.as_deref())?;
    if req.permission_mode == Some(PermissionMode::Ai) {
        ai_needs_the_model(&state).await?;
    }
    let path = repo_path(&req.path)?;
    let base_branch = resolve_base_branch(&path, req.base_branch.as_deref()).await?;
    let detected = match known {
        Some(known) => Some(known),
        None => forge::detect(&state.launcher.cfg, &path).await,
    };
    let row = forge::merged("", None, detected.as_ref());
    let row = forge_asked(&state, "", row, req.forge.as_ref()).await?;
    // One transaction: a forge the store refuses leaves no repository.
    let repository = state
        .store
        .create_repository_with_forge(
            NewRepository {
                auto_merge: req.auto_merge,
                default_workflow: req.default_workflow,
                path: req.path,
                base_branch,
                description: req.description,
                permission_mode: req.permission_mode,
                landing,
                specification,
            },
            row,
        )
        .await?;
    state.forge_poll.changed(&repository.id).await;
    Ok((StatusCode::CREATED, Json(repository_dto(repository))))
}

/// Clone a forge repository into `~/workspace/<name>` and register it.
///
/// A checkout of the same forge repository that is already at the
/// destination is registered, and nothing is cloned. Any other content there
/// refuses the request and stays as it is (hosts, "Other content at the
/// destination").
#[utoipa::path(post, path = "/v1/repositories/clone", tag = "repositories",
    request_body = CloneRepositoryRequest,
    responses(
        (status = 200, body = RepositoryDto, description = "the checkout was already registered on the branch"),
        (status = 201, body = RepositoryDto),
        (status = 400, description = "a name or URL that cannot be used, \
                                      a branch the checkout does not have, \
                                      or an option value that is not permitted"),
        (status = 409, description = "the destination holds other content, \
                                      a path on the way is no real directory, \
                                      or `gh` is not signed in to the forge host"),
        (status = 502, description = "Git could not clone from the remote")
    ))]
pub(super) async fn clone(
    State(state): State<AppState>,
    Json(req): Json<CloneRepositoryRequest>,
) -> ApiResult<(StatusCode, Json<RepositoryDto>)> {
    use crate::hosts::CloneRefusal;
    // Refused before the clone, which would stay behind a refused registration.
    options(req.landing.as_deref(), req.specification.as_deref())?;
    let repo = forge::Remote {
        host: req.forge_host.to_lowercase(),
        owner: req.owner.to_lowercase(),
        name: req.name.to_lowercase(),
    };
    let cfg = &state.launcher.cfg;
    // A host other than github.com is GitHub Enterprise only where `gh` is
    // signed in to it: without that, each later read of the forge would
    // drop the checkout's forge, and no repository would pair with it.
    if repo.host != "github.com"
        && ForgeClient::new(cfg, forge::ForgeKind::Github)
            .auth_status(&repo.host)
            .await
            .is_err()
    {
        return Err(ApiError::new(
            StatusCode::CONFLICT,
            "forge_signed_out",
            format!(
                "the forge CLI of this host is not signed in to {host}; run `gh auth login --hostname {host}` on this host, then retry",
                host = repo.host
            ),
        ));
    }
    let cloned = crate::hosts::clone_into_workspace(
        &cfg.native_home,
        &cfg.run_dir.join("clones"),
        &req,
        cfg.ssh_bin.as_deref(),
        state.hosts.timeouts(),
    )
    .await
    .map_err(|refusal| match refusal {
        CloneRefusal::Invalid(message) => ApiError::bad_request(message),
        CloneRefusal::Taken(message) => ApiError::conflict(message),
        CloneRefusal::Failed(message) => {
            ApiError::new(StatusCode::BAD_GATEWAY, "clone_failed", message)
        }
    })?;
    let path = cloned.path.display().to_string();
    // A checkout this host already registered on the branch keeps its
    // registration, and reads its forge again.
    if let Some(existing) = state
        .store
        .list_repositories()
        .await?
        .into_iter()
        .find(|r| r.path == path && r.base_branch == req.base_branch)
    {
        let repository = forge::redetect(&state.store, cfg, existing).await?;
        return Ok((StatusCode::OK, Json(repository_dto(repository))));
    }
    let known = forge::Detected {
        kind: forge::ForgeKind::Github,
        remote: cloned.remote,
        repo,
    };
    register(
        state,
        CreateRepositoryRequest {
            auto_merge: None,
            landing: req.landing,
            specification: req.specification,
            default_workflow: None,
            path,
            base_branch: Some(req.base_branch),
            description: None,
            permission_mode: None,
            forge: None,
        },
        Some(known),
    )
    .await
}

/// List repositories.
#[utoipa::path(get, path = "/v1/repositories", tag = "repositories",
    responses((status = 200, body = [RepositoryDto])))]
pub(super) async fn list(State(state): State<AppState>) -> ApiResult<Json<Vec<RepositoryDto>>> {
    let repositories = state.store.list_repositories().await?;
    Ok(Json(repositories.into_iter().map(repository_dto).collect()))
}

/// Get a repository.
#[utoipa::path(get, path = "/v1/repositories/{id}", tag = "repositories",
    params(("id" = String, Path, description = "repository id")),
    responses((status = 200, body = RepositoryDto), (status = 404)))]
pub(super) async fn get(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> ApiResult<Json<RepositoryDto>> {
    Ok(Json(repository_dto(state.store.get_repository(&id).await?)))
}

/// Update a repository.
#[utoipa::path(put, path = "/v1/repositories/{id}", tag = "repositories",
    request_body = UpdateRepositoryRequest,
    params(("id" = String, Path, description = "repository id")),
    responses(
        (status = 200, body = RepositoryDto),
        (status = 400, description = "not an absolute path, not a git work tree, \
                                      an unknown branch, a forge pin that is no catalog model, \
                                      or an option value that is not permitted"),
        (status = 404),
        (status = 409, description = "this path and base branch are already registered, \
                                      `ai` was asked for while the AI permission model is off, \
                                      or the forge integration cannot be enabled")
    ))]
pub(super) async fn update(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(req): Json<UpdateRepositoryRequest>,
) -> ApiResult<Json<RepositoryDto>> {
    let (landing, specification) = options(req.landing.as_deref(), req.specification.as_deref())?;
    let current = state.store.get_repository(&id).await?;
    if req.permission_mode == Some(PermissionMode::Ai) {
        ai_needs_the_model(&state).await?;
    }
    // Only re-validated when the checkout or the branch actually moves: a
    // description edit has no business failing because the repo sits on a
    // disk that is not mounted right now.
    let base_branch = match (&req.path, &req.base_branch) {
        (None, None) => None,
        (path, branch) => {
            let raw = path.as_deref().unwrap_or(&current.path);
            let fs_path = repo_path(raw)?;
            let branch = branch.as_deref().unwrap_or(&current.base_branch);
            Some(resolve_base_branch(&fs_path, Some(branch)).await?)
        }
    };
    // The forge is read again on every edit: the remote may have moved since
    // the last one, and a moved path is another checkout altogether.
    let checkout = repo_path(req.path.as_deref().unwrap_or(&current.path))?;
    let detected = forge::detect(&state.launcher.cfg, &checkout).await;
    let row = forge::merged(&id, current.forge.as_ref(), detected.as_ref());
    let row = forge_asked(&state, &id, row, req.forge.as_ref()).await?;
    // One transaction: a forge the store refuses leaves the repository as
    // it was.
    let write = forge::change(&current, row);
    let repository = state
        .store
        .update_repository_with_forge(
            &id,
            RepositoryUpdate {
                auto_merge: req.auto_merge,
                default_workflow: req.default_workflow,
                path: req.path,
                base_branch,
                description: req.description.map(|d| match d.is_empty() {
                    true => None,
                    false => Some(d),
                }),
                permission_mode: req.permission_mode,
                landing,
                specification,
            },
            write,
        )
        .await?;
    forge::hooks::remove_replaced(
        &state.launcher.cfg,
        current.forge.as_ref(),
        repository.forge.as_ref(),
    )
    .await;
    // A disabled integration ends the work on its requests: the fetch's
    // sync wakes the scheduler for each (pull-requests).
    state.forge_poll.changed(&id).await;
    Ok(Json(repository_dto(repository)))
}

/// Delete a repository.
#[utoipa::path(delete, path = "/v1/repositories/{id}", tag = "repositories",
    params(("id" = String, Path, description = "repository id")),
    responses((status = 204), (status = 404)))]
pub(super) async fn delete(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> ApiResult<StatusCode> {
    let previous = state.store.get_repository(&id).await?;
    state.store.delete_repository(&id).await?;
    forge::hooks::remove_replaced(&state.launcher.cfg, previous.forge.as_ref(), None).await;
    Ok(StatusCode::NO_CONTENT)
}

/// The two options of a repository that a request names, or the refusal of a
/// value that is not permitted, which names each permitted one.
fn options(
    landing: Option<&str>,
    specification: Option<&str>,
) -> ApiResult<(Option<Landing>, Option<SpecificationTool>)> {
    Ok((
        option("landing", landing, &Landing::ALL.map(|v| v.as_str()))?,
        option(
            "specification",
            specification,
            &SpecificationTool::ALL.map(|v| v.as_str()),
        )?,
    ))
}

fn option<T: FromStr>(name: &str, value: Option<&str>, permitted: &[&str]) -> ApiResult<Option<T>> {
    value
        .map(|value| {
            value.parse().map_err(|_| {
                ApiError::bad_request(format!(
                    "unknown {name} `{value}`: use `{}`",
                    permitted.join("` or `")
                ))
            })
        })
        .transpose()
}

/// Whatever git says about a checkout the caller named is a bad request:
/// they gave the path, and the answer is about the path.
pub(super) fn bad(e: impl std::fmt::Display) -> ApiError {
    ApiError::bad_request(e.to_string())
}

/// An absolute path, the first of the checks goal creation makes before it
/// writes a repo down.
pub(super) fn repo_path(raw: &str) -> Result<PathBuf, ApiError> {
    let path = PathBuf::from(raw);
    if !path.is_absolute() {
        return Err(ApiError::bad_request(format!(
            "repo path must be absolute: {raw}"
        )));
    }
    Ok(path)
}

/// The base branch to store: the given one once it is known to the repository,
/// or the repo's current branch when none was given.
///
/// A freshly `git init`ed repository is registered like any other. Its branch
/// is unborn — HEAD names it and no ref exists yet — so the branch the caller
/// asks for counts as known when it is the one HEAD is on, and the first task
/// to commit is what gives the repository its first commit.
async fn resolve_base_branch(path: &FsPath, branch: Option<&str>) -> Result<String, ApiError> {
    let git = GitManager;
    git.validate_repo(path).await.map_err(bad)?;
    match branch {
        Some(b) => {
            if !git.is_valid_branch_name(path, b).await.map_err(bad)? {
                return Err(ApiError::bad_request(format!(
                    "{b} is not a valid branch name"
                )));
            }
            let known = git.branch_exists(path, b).await.map_err(bad)?
                || git.current_branch(path).await.ok().as_deref() == Some(b);
            if !known {
                return Err(ApiError::bad_request(format!(
                    "branch {b} does not exist in {}",
                    path.display()
                )));
            }
            Ok(b.to_string())
        }
        None => git.current_branch(path).await.map_err(bad),
    }
}

/// Refuse a named base that is no branch name
/// (repositories-branches-and-worktrees, "Check of a named base").
pub(super) async fn valid_base(
    state: &AppState,
    repo: &ariadne_store::Repository,
    base: &str,
) -> ApiResult<()> {
    let git = &state.launcher.git;
    let named = git
        .is_valid_branch_name(FsPath::new(&repo.path), base)
        .await
        .map_err(bad)?;
    if !named {
        return Err(ApiError::bad_request(format!(
            "\"{base}\" is not a valid branch name"
        )));
    }
    Ok(())
}

/// The named base that a create in `repo` can start from: made where the
/// checkout lacks it, and pushed where the forge integration is on and the
/// remote lacks it too (repositories-branches-and-worktrees). The caller
/// makes each other check of the create first, and gives the base back to
/// [`GitManager::drop_base`] where the create is refused after all.
pub(super) async fn take_base(
    state: &AppState,
    repo: &ariadne_store::Repository,
    base: &str,
) -> ApiResult<NamedBase> {
    let remote = repo.forge.as_ref().map_or("origin", |f| f.remote.as_str());
    let push = repo.forge.as_ref().is_some_and(|f| f.enabled);
    let path = FsPath::new(&repo.path);
    state
        .launcher
        .git
        .take_base(path, base, &repo.base_branch, remote, push)
        .await
        .map_err(|e| {
            ApiError::conflict(format!(
                "cannot use the base branch {base} in {}: {e:#}",
                repo.path
            ))
        })
}

/// The forge row a request leaves: `detected` — the remote as it reads now,
/// over what the row keeps — with the request's change on top. Refused
/// before anything is written: a pin that is no catalog model with 400, and
/// with 409 an enable the forge's CLI cannot back, or one another row of the
/// same forge repository already holds.
async fn forge_asked(
    state: &AppState,
    repo_id: &str,
    detected: Option<SetForgeIntegration>,
    update: Option<&ForgeUpdate>,
) -> ApiResult<Option<SetForgeIntegration>> {
    let Some(update) = update.filter(|u| {
        u.enabled.is_some() || u.webhook.is_some() || u.poll_interval_minutes.is_some()
    }) else {
        return Ok(detected);
    };
    if let Some(Some(minutes)) = update.poll_interval_minutes
        && !(1..=60).contains(&minutes)
    {
        return Err(ApiError::bad_request(format!(
            "poll_interval_minutes must be from 1 to 60, not {minutes}"
        )));
    }
    let Some(mut row) = detected else {
        return Err(ApiError::new(
            StatusCode::CONFLICT,
            "forge_unavailable",
            "this checkout has no forge remote to integrate with: Ariadne reads \
             `origin`, or the only remote where there is no `origin`",
        ));
    };
    match update.enabled {
        Some(true) if !row.enabled => {
            state
                .store
                .forge_enabled_elsewhere(repo_id, &row.host, &row.owner, &row.name)
                .await?;
            let client = ForgeClient::new(&state.launcher.cfg, row.kind);
            let refused = |message: String| {
                ApiError::new(StatusCode::CONFLICT, "forge_unauthenticated", message)
            };
            client.auth_status(&row.host).await.map_err(refused)?;
            row.login = Some(client.whoami(&row.host).await.map_err(refused)?);
            row.enabled = true;
        }
        Some(false) => {
            row.enabled = false;
            row.login = None;
        }
        _ => {}
    }
    if let Some(webhook) = update.webhook {
        row.webhook_enabled = webhook;
    }
    if let Some(minutes) = update.poll_interval_minutes {
        row.poll_interval_minutes = minutes.map(i64::from);
    }
    Ok(Some(row))
}
