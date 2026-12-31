//! The images and files of console input (acp-runtime, "Attachments of console
//! input"), and the paths a console completes after `@`
//! (sessions-terminals-and-logs, "Files route for completion").
//!
//! Both read the working directory of the session's agent, so they run on
//! the daemon that runs the agent. A far session's calls are forwarded there
//! like every other (`super::source_sessions`).

use std::collections::BTreeSet;
use std::path::{Path as FilePath, PathBuf};

use agent_client_protocol::v1::schema as v1;
use axum::extract::{Path, Query, State};
use base64::Engine as _;
use tokio::io::AsyncReadExt as _;

use ariadne_api::sessions::{ConsoleFilesDto, ConsoleFilesQuery, InputAttachment};

use super::AppState;
use super::error::{ApiError, ApiResult, Json};
use crate::acp::MAX_STORED_BLOCK;

/// How many attachments one input carries.
const MAX_ATTACHMENTS: usize = 8;
/// The largest file whose text goes into the prompt.
const MAX_EMBEDDED: u64 = 256 * 1024;
/// The largest body of a console input: every attachment an image of
/// [`MAX_STORED_BLOCK`], and room for the text.
pub(super) const MAX_INPUT_BODY: usize = (MAX_ATTACHMENTS + 2) * MAX_STORED_BLOCK;
/// How many paths one completion lists.
const MAX_PATHS: usize = 50;

/// The content block of each attachment, as the session's agent supports it.
pub(super) async fn blocks(
    state: &AppState,
    session_id: &str,
    attachments: Vec<InputAttachment>,
) -> ApiResult<Vec<v1::ContentBlock>> {
    if attachments.is_empty() {
        return Ok(Vec::new());
    }
    if attachments.len() > MAX_ATTACHMENTS {
        return Err(ApiError::bad_request(format!(
            "an input takes at most {MAX_ATTACHMENTS} attachments"
        )));
    }
    let (cwd, capabilities) = state
        .launcher
        .acp
        .prompt_target(session_id)
        .map_err(|e| ApiError::conflict(e.to_string()))?;
    let capabilities = capabilities.ok_or_else(|| {
        ApiError::conflict("the agent still starts and takes no attachments yet; try again")
    })?;
    let mut blocks = Vec::new();
    for attachment in attachments {
        blocks.push(match attachment {
            InputAttachment::Image { .. } if !capabilities.image => {
                return Err(ApiError::conflict(
                    "the agent of this session takes no images",
                ));
            }
            InputAttachment::Image { mime_type, data } => image(mime_type, data)?,
            InputAttachment::File { path } => {
                file(&cwd, &path, capabilities.embedded_context).await?
            }
        });
    }
    Ok(blocks)
}

/// An image that the trajectory can store whole.
fn image(mime_type: String, data: String) -> ApiResult<v1::ContentBlock> {
    let refused = |reason: String| Err(ApiError::bad_request(reason));
    if !mime_type.starts_with("image/") {
        return refused(format!("{mime_type} is not an image type"));
    }
    if data.is_empty() {
        return refused("the image is empty".into());
    }
    if data.len() > MAX_STORED_BLOCK {
        return refused(format!(
            "the image is too large: its base64 takes {} bytes, and the limit is {MAX_STORED_BLOCK}",
            data.len()
        ));
    }
    if let Err(error) = base64::engine::general_purpose::STANDARD.decode(&data) {
        return refused(format!("the image data is not base64: {error}"));
    }
    Ok(v1::ContentBlock::Image(v1::ImageContent::new(
        data, mime_type,
    )))
}

/// The text of the file at `path` under `cwd` where `embed` allows it and it
/// is text of at most [`MAX_EMBEDDED`], else a link to it.
async fn file(cwd: &FilePath, path: &str, embed: bool) -> ApiResult<v1::ContentBlock> {
    let unread =
        |error: std::io::Error| ApiError::bad_request(format!("cannot read {path}: {error}"));
    let root = tokio::fs::canonicalize(cwd).await.map_err(unread)?;
    let target = tokio::fs::canonicalize(root.join(path))
        .await
        .map_err(unread)?;
    let Ok(inside) = target.strip_prefix(&root) else {
        return Err(ApiError::bad_request(format!(
            "{path} is outside the working directory of the session"
        )));
    };
    // The agent knows its directory by the path it was started in.
    let uri = url::Url::from_file_path(cwd.join(inside))
        .map_err(|()| ApiError::bad_request(format!("{path} has no file URI")))?;
    let metadata = tokio::fs::metadata(&target).await.map_err(unread)?;
    if embed && metadata.is_file() && metadata.len() <= MAX_EMBEDDED {
        let mut bytes = Vec::new();
        // The file can grow after its size was read.
        tokio::fs::File::open(&target)
            .await
            .map_err(unread)?
            .take(MAX_EMBEDDED + 1)
            .read_to_end(&mut bytes)
            .await
            .map_err(unread)?;
        if bytes.len() as u64 <= MAX_EMBEDDED
            && !bytes.contains(&0)
            && let Ok(text) = String::from_utf8(bytes)
        {
            return Ok(v1::ContentBlock::Resource(v1::EmbeddedResource::new(
                v1::EmbeddedResourceResource::TextResourceContents(v1::TextResourceContents::new(
                    text, uri,
                )),
            )));
        }
    }
    let size = metadata
        .is_file()
        .then(|| i64::try_from(metadata.len()).ok())
        .flatten();
    Ok(v1::ContentBlock::ResourceLink(
        v1::ResourceLink::new(path, uri).size(size),
    ))
}

/// The paths in the working directory of a session that match a query, for
/// `@` completion: the files that Git does not ignore, and their
/// directories.
#[utoipa::path(get, path = "/v1/sessions/{id}/console/files", tag = "sessions",
    operation_id = "console_files",
    params(("id" = String, Path, description = "session id"), ConsoleFilesQuery),
    responses((status = 200, body = ConsoleFilesDto), (status = 404),
        (status = 409, description = "No agent runs for the session")))]
pub(super) async fn files(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Query(query): Query<ConsoleFilesQuery>,
) -> ApiResult<Json<ConsoleFilesDto>> {
    state.store.get_session(&id).await?;
    let conflict = |error: anyhow::Error| ApiError::conflict(format!("{error:#}"));
    let (cwd, _) = state.launcher.acp.prompt_target(&id).map_err(conflict)?;
    let files = state
        .launcher
        .git
        .checkout_files(&cwd)
        .await
        .map_err(conflict)?;
    let paths = tokio::task::spawn_blocking(move || matching(&cwd, files, &query.query))
        .await
        .map_err(|error| conflict(error.into()))?;
    Ok(Json(ConsoleFilesDto { paths }))
}

/// The best [`MAX_PATHS`] of `files` and their directories that contain
/// `query`: a name that starts with it, then a name that contains it, then
/// the rest, and a short path before a long one. A path that an input would
/// refuse is left out.
fn matching(cwd: &FilePath, files: Vec<String>, query: &str) -> Vec<String> {
    let Ok(root) = cwd.canonicalize() else {
        return Vec::new();
    };
    let mut paths = BTreeSet::new();
    for file in files {
        for (end, _) in file.match_indices('/') {
            paths.insert(file[..=end].to_string());
        }
        paths.insert(file);
    }
    let query = query.to_lowercase();
    let mut ranked: Vec<(usize, usize, String)> = paths
        .into_iter()
        .filter_map(|path| {
            let lower = path.to_lowercase();
            let name = lower.trim_end_matches('/').rsplit('/').next()?;
            let rank = match name.find(&query) {
                Some(0) => 0,
                Some(_) => 1,
                None if lower.contains(&query) => 2,
                None => return None,
            };
            Some((rank, path.len(), path))
        })
        .collect();
    ranked.sort();
    ranked
        .into_iter()
        .map(|(_, _, path)| path)
        .filter(|path| {
            let target: std::io::Result<PathBuf> = root.join(path).canonicalize();
            target.is_ok_and(|target| target.starts_with(&root))
        })
        .take(MAX_PATHS)
        .collect()
}
