//! A change as a browsable tree, and one file of it
//! (http-api-event-stream-and-usage).

use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};

/// The files of a change: each one at the head, and each one deleted since
/// the base.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct WorktreeTreeDto {
    /// The commit the files are read at.
    pub head_sha: String,
    /// The merge base the changes are relative to. Git's empty tree where the
    /// head shares no commit with its base.
    pub base_sha: String,
    /// Sorted by path.
    pub entries: Vec<TreeEntryDto>,
}

/// One file of a [`WorktreeTreeDto`].
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct TreeEntryDto {
    /// A path that is not UTF-8, or starts with `"`, is quoted as Git quotes
    /// it: `"caf\351"`. Pass it back as it is.
    pub path: String,
    pub kind: TreeEntryKind,
    /// Null for a file the change leaves as it was.
    pub change: Option<TreeEntryChange>,
    /// The path a renamed file had at the base, else null.
    pub from_path: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum TreeEntryKind {
    File,
    Symlink,
    Submodule,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum TreeEntryChange {
    Added,
    Modified,
    Deleted,
    Renamed,
}

/// One file at the head of a change. A symlink's text is its target.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct FileContentsDto {
    pub path: String,
    pub head_sha: String,
    /// In bytes.
    pub size: u64,
    /// A NUL byte stands in the first 8000 bytes.
    pub binary: bool,
    /// The file is larger than 1 MiB.
    pub truncated: bool,
    /// Null where the file is binary or truncated. Bytes that are not UTF-8
    /// are replaced.
    pub text: Option<String>,
}

/// Query of `GET /v1/tasks/{id}/diff`.
#[derive(Debug, Clone, Default, Serialize, Deserialize, IntoParams)]
pub struct DiffQuery {
    /// Give `git diff --stat`, the changed files and their line counts,
    /// not the unified diff.
    pub stat: Option<bool>,
    /// Narrow the diff to this path, relative to the repository root.
    pub path: Option<String>,
}

/// Query of `GET /v1/tasks/{id}/files`.
#[derive(Debug, Clone, Default, Serialize, Deserialize, IntoParams)]
pub struct FileQuery {
    /// The file, relative to the repository root. Required.
    #[param(required = true)]
    pub path: Option<String>,
}
