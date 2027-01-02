//! Post DTOs: what one agent posts to the live session of another
//! (posts-to-a-session).

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

/// Body of `POST /v1/tasks/{id}/posts`: text for the live session of another
/// agent, with no stored row. The sender is the session header's.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct PostToSessionRequest {
    /// `orchestrator`, or the column of a staffed agent of the task.
    pub to: String,
    pub body: String,
}

/// Answer of `POST /v1/tasks/{id}/posts` and of
/// `POST /v1/remote-tasks/{id}/posts`: when the post arrives, read off its
/// recipient at the moment the daemon queued it (posts-to-a-session, "arrives
/// of a receipt").
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct PostReceiptDto {
    pub arrives: PostArrival,
    /// What holds the turn of the recipient open until someone answers it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub waits_on: Option<PostWait>,
    /// One sentence for the sender: when the post arrives, and that a
    /// second post of the same body is of no use.
    pub note: String,
}

/// When a post arrives in the session of its recipient.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum PostArrival {
    /// The recipient is between turns: the post is its next turn now.
    Now,
    /// The recipient is in a turn: the post arrives when that turn ends.
    AfterTurn,
    /// The daemon that queued the post did not say, or no daemon queued it
    /// yet: a post to the orchestrator of the source, or to an older worker.
    Unknown,
}

/// What holds the turn of a recipient open, so that a post waits behind it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum PostWait {
    /// An open question of the recipient to the user.
    Question,
    /// A permission request of the recipient that waits for an answer.
    Permission,
}

impl PostReceiptDto {
    /// The receipt of a post whose arrival the daemon cannot read.
    pub fn unknown(note: impl Into<String>) -> Self {
        Self {
            arrives: PostArrival::Unknown,
            waits_on: None,
            note: note.into(),
        }
    }
}

/// Body of `POST /v1/remote-tasks/{id}/posts`: a post of the source
/// orchestrator to a column of a worker-protocol task on this worker.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct RemotePostRequest {
    /// The persistent daemon ID of the source that sends the post.
    pub source_daemon_id: String,
    /// The column of a staffed agent of the task.
    pub to: String,
    /// The body of the post, or of the dropped post when `dropped` is set.
    pub body: String,
    /// Set when this is a notice that the source dropped the post in `body`
    /// of a worker agent to its orchestrator: the reason. The worker puts a
    /// notice into the session, not a post, and asks for no answer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dropped: Option<String>,
}

/// The `source_post` frame of `GET /v1/events/stream?source=…`: a post of a
/// worker agent to the orchestrator of its parent on the source. The worker
/// sends it on one open stream of that source, live, and never again.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct SourcePostDto {
    pub id: String,
    pub task_id: String,
    /// The column of the sender.
    pub column: String,
    pub body: String,
}
