//! Goal DTOs.

use ariadne_core::GoalStatus;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::repositories::RepositoryDto;
use crate::usage::TokenUsageDto;

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct GoalDto {
    /// The workflow every task of the goal runs on, chosen when the goal was
    /// created.
    pub workflow: String,
    /// The columns of that workflow as they were when the goal was created:
    /// a later edit of the catalog reaches later goals alone.
    #[serde(default)]
    #[schema(required = true)]
    pub steps: Vec<crate::workflows::WorkflowStepDto>,
    pub id: String,
    pub title: String,
    /// Where the title came from when the user omitted it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title_source: Option<String>,
    pub description: String,
    pub issue_url: Option<String>,
    pub status: GoalStatus,
    /// Whether this goal has an orchestrator for its lifetime.
    pub orchestrated: bool,
    /// The goal on the daemon that supplies tasks, or null for a local goal.
    #[serde(default)]
    pub linked: Option<LinkedGoalDto>,
    /// What the orchestrator runs on, `<agent>:<model>`: the registry agent
    /// and, after the `:`, the model of it.
    #[schema(example = "claude-acp:claude-opus-5")]
    pub model: String,
    /// The reasoning effort that model is run at, pinned like `model`. None =
    /// whatever the agent runs it at on its own.
    #[schema(example = "high")]
    pub effort: Option<String>,
    /// The registered repository of the goal, as it stands now.
    pub repository: RepositoryDto,
    /// The base in effect: the base branch that the create of the goal named,
    /// else the base branch of `repository` as it stands now. Empty only from
    /// a daemon of an older release, which sends none.
    #[serde(default)]
    #[schema(required = true, example = "main")]
    pub base_branch: String,
    /// What the agents of this goal have spent between them.
    pub usage: GoalUsageDto,
    pub created_at: String,
    pub updated_at: String,
}

/// The origin of a goal that receives tasks from another daemon.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct LinkedGoalDto {
    pub origin_goal_id: String,
}

/// What a goal cost, by the seat that spent it, and by the agent of every
/// column of every task under it.
#[derive(Debug, Clone, Default, Serialize, Deserialize, ToSchema)]
pub struct GoalUsageDto {
    /// Every session of the goal summed, the orchestrator's included.
    pub total: TokenUsageDto,
    /// The orchestrator's sessions, which belong to no task.
    pub orchestrator: TokenUsageDto,
    /// One entry per agent of every task of the goal that has a session,
    /// task by task and column by column.
    #[serde(default)]
    #[schema(required = true)]
    pub agents: Vec<crate::tasks::AgentUsageDto>,
}

/// Body of `POST /v1/goals/{id}/complete`: the orchestrator says the goal is
/// done. Its call, not the user's, and it carries nothing — every task being
/// finished or cancelled is the whole of the argument, and the daemon checks
/// that itself.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CompleteGoalRequest {}

/// What a daemon sends to make the goal of its far task on this one (hosts).
/// Nobody else creates a goal: each piece of work is a task (`POST /v1/tasks`).
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateGoalRequest {
    /// The goal of the daemon that sends the work. The goal made here is
    /// active, receives tasks and has no local orchestrator. Where an `active` goal linked to the same origin goal exists, the
    /// answer is `200` with that goal.
    pub linked: LinkedGoalDto,
    /// The workflow every task of the goal runs on, a name of the catalog
    /// (`GET /v1/workflows`). Omitted = the repository's default.
    /// It cannot change once the goal is created.
    #[serde(default)]
    pub workflow: Option<String>,
    /// Omit or leave blank to start with a title from the description.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub issue_url: Option<String>,
    /// Id of a registered repository (`POST /v1/repositories`).
    pub repository_id: String,
    /// The branch every task of the goal starts from and lands on, one that
    /// the checkout has. Omitted or null = the base branch of the repository,
    /// as it is at each use. It cannot change once the goal is created.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schema(example = "feature/search")]
    pub base_branch: Option<String>,
    /// What the orchestrator runs on, `<agent>:<model>` — the id of an agent
    /// in the ACP registry and, after the `:`, the model of it:
    /// `codex-acp:gpt-5.3-codex`, `opencode:ollama/llama3:8b`. Required —
    /// a model is required, and no agent default stands in for one. The model
    /// half is free text, handed to that agent as typed; a string naming no
    /// registry agent is refused, and so are the empty string and the word
    /// "default".
    #[schema(example = "codex-acp:gpt-5.3-codex")]
    pub model: String,
    /// The reasoning effort to run that model at, one of the efforts `GET
    /// /v1/models` lists for it; anything else is refused. Omitted (or
    /// "default") = whatever the agent runs the model at.
    #[serde(default)]
    #[schema(example = "high")]
    pub effort: Option<String>,
}

/// Replace a provisional title with the owning agent's title.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct SetTitleRequest {
    pub title: String,
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::GoalDto;
    use crate::tasks::TaskDto;

    /// A daemon of an older release sends no base in effect. The goal has the
    /// base of its repository to show, and the task has none
    /// (http-api-event-stream-and-usage, "Absent base branch of an older
    /// daemon").
    #[test]
    fn a_goal_and_a_task_of_an_older_daemon_decode() {
        let usage = serde_json::to_value(crate::usage::TokenUsageDto::default()).unwrap();
        let goal: GoalDto = serde_json::from_value(json!({
            "workflow": "develop-review-land", "id": "goal", "title": "Goal",
            "description": "", "issue_url": null, "status": "active", "orchestrated": true,
            "model": "stub:model", "effort": null,
            "repository": {"id": "repo", "path": "/src/alpha", "base_branch": "main",
                "description": null, "default_workflow": "develop-review-land",
                "auto_merge": false, "permission_mode": "ask", "forge": null,
                "created_at": "then", "updated_at": "then"},
            "usage": {"total": usage, "orchestrator": usage, "agents": []},
            "created_at": "then", "updated_at": "then"
        }))
        .unwrap();
        assert_eq!(goal.base_branch, "");
        assert_eq!(goal.repository.base_branch, "main");

        let task: TaskDto = serde_json::from_value(json!({
            "step": null, "id": "task", "goal_id": "goal", "repo_id": "repo", "title": "Task",
            "description": "", "status": "pending", "agents": [], "depends_on": [],
            "branch": "task", "worktree_path": null, "stalled": false, "merge_commit": null,
            "pr_url": null, "reason": null, "usage": {"total": usage, "agents": []},
            "created_at": "then", "updated_at": "then"
        }))
        .unwrap();
        assert_eq!(task.base_branch, "");
    }
}
