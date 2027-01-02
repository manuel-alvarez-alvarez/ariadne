//! The tools themselves: what each one takes, and the request it makes.
//!
//! The parameter types are the wire contract — `schemars` derives the JSON
//! schema an agent reads from them, and the `#[tool]` descriptions are what it
//! chooses between — so a rename here is a rename an agent sees.
//!
//! Every tool is the same three steps: name the endpoint, send the request,
//! answer with what came back. Only the endpoint differs, and the ones that
//! depend on the session rather than on the arguments go through
//! [`AriadneMcp::task_path`].

use futures_util::future::try_join_all;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::{CallToolResult, ContentBlock};
use rmcp::{ErrorData as McpError, schemars, tool, tool_router};

use ariadne_api::explanations::{AnchorDto, AnchorSide, StepDto, SubmitExplanationRequest};
use ariadne_api::goals::{CompleteGoalRequest, SetTitleRequest};
use ariadne_api::plan_documents::{PlanDocumentDto, SavePlanDocumentRequest};
use ariadne_api::pull_requests::{
    EscalateCommentRequest, ReplyCommentRequest, ReviewCommentRequest, SubmitReviewRequest,
};
use ariadne_api::sessions::SwitchSessionRequest;
use ariadne_api::skills::{SkillDto, SkillSeat};
use ariadne_api::tasks::{
    AgentAssignment, CompleteStepRequest, CreateStandaloneTaskRequest, CreateTaskRequest,
    FailStepRequest, MoveTaskRequest, OpenPullRequestRequest, TaskListQuery, TaskRowDto,
    TransitionRequest, UpdateTaskRequest,
};
use ariadne_core::TaskStatus;

use super::{AriadneMcp, json_result, to_mcp_err};

// ---------- tool parameter types ----------

#[derive(serde::Deserialize, schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
pub(super) struct Empty {}

#[derive(serde::Deserialize, schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
pub(super) struct TaskIdOpt {
    /// Task id. Omit it for your own task.
    pub task_id: Option<String>,
}

/// One agent an orchestrator staffs on one workflow column.
#[derive(serde::Deserialize, schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
pub(super) struct AgentReq {
    /// The workflow column this agent works in.
    pub step: String,
    /// What it runs on, `<agent>:<model>` as `list_models` spells it.
    pub model: String,
    /// An `efforts[].id` `list_models` lists for that model. Omit it for the
    /// default effort.
    pub effort: Option<String>,
    /// The skills this agent loads. Omit them to use the column's own skills.
    pub skills: Option<Vec<String>>,
    /// What to tell this agent beyond the task. Omit it where the task says
    /// everything.
    pub brief: Option<String>,
}

#[derive(serde::Deserialize, schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
pub(super) struct CreateTaskReq {
    /// One line that names the task's outcome.
    pub title: String,
    /// The ticket, with the sections your skill names, in order.
    pub description: String,
    /// The agents that work the workflow columns, one for each column. Staff
    /// no agent on a column with a session: the agent of the column it names
    /// works it.
    pub agents: Vec<AgentReq>,
    /// Ids of the tasks that must merge before this one starts.
    pub depends_on: Option<Vec<String>>,
    /// Repository id. Defaults to the repository of the goal.
    pub repo_id: Option<String>,
    /// Omit it to let the daemon pick the host when the task can start. Pass `local` or the `name`
    /// of a `ready` host only where the task must run there.
    pub host: Option<String>,
}

#[derive(serde::Deserialize, schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
pub(super) struct UpdateTaskReq {
    /// The task to edit, as `list_tasks` gives it.
    pub task_id: String,
    /// A new title. Omit it to keep the title.
    pub title: Option<String>,
    /// A new ticket. Omit it to keep the ticket.
    pub description: Option<String>,
    /// Replaces the whole staffing: one agent for each column. Staff no agent
    /// on a column with a session: the agent of the column it names works it.
    /// A model is required; `default` as an effort resets it.
    pub agents: Option<Vec<AgentReq>>,
    /// The ids of the tasks that must merge first. This list replaces the
    /// whole list.
    pub depends_on: Option<Vec<String>>,
}

#[derive(serde::Deserialize, schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
pub(super) struct WritePlanReq {
    /// The whole plan document, in Markdown. It replaces the last revision.
    pub text: String,
    /// The `revision` your text starts from: the last one you read or wrote.
    /// Pass 0 for the first document.
    pub base_revision: i64,
}

/// The one task a supervising tool acts on, by id.
#[derive(serde::Deserialize, schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
pub(super) struct TaskId {
    /// Task id, as `list_tasks` gives it.
    pub task_id: String,
}

#[derive(serde::Deserialize, schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
pub(super) struct MoveTaskReq {
    /// Task id, as `list_tasks` gives it.
    pub task_id: String,
    /// A host `name` from `list_hosts`, or `local`. Omit it to let the
    /// daemon pick the best other host.
    pub host: Option<String>,
}

#[derive(serde::Deserialize, schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
pub(super) struct SwitchSessionReq {
    /// The session to switch, the `session_id` beside an agent on `get_task`.
    pub session_id: String,
    /// What to run it on, `<agent>:<model>`, from `list_models`. A model is
    /// required, so `default` is refused.
    pub model: String,
    /// An `efforts[].id` `list_models` lists for that model. Omit it for the
    /// default effort.
    pub effort: Option<String>,
}

#[derive(serde::Deserialize, schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
pub(super) struct ListModelsReq {
    /// Filter: an `agent_id` as `list_models` gives it.
    pub agent_id: Option<String>,
    /// A host `name` from `list_hosts`. Omit it for the models of this
    /// daemon's own host.
    pub host: Option<String>,
}

#[derive(serde::Deserialize, schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
pub(super) struct FailTaskReq {
    /// Why you cannot do the task as written.
    pub reason: String,
}

#[derive(serde::Deserialize, schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
pub(super) struct CompleteStepReq {
    /// The column report.
    pub reason: String,
    /// The base branch merge sha. Pass it only where the last column needs it.
    pub merge_commit: Option<String>,
    /// True where the work is on the base branch already and nothing is
    /// left to land. Name the base commit that holds it in `reason`.
    pub no_change: Option<bool>,
}

#[derive(serde::Deserialize, schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
pub(super) struct FailStepReq {
    /// The return report.
    pub reason: String,
}

#[derive(serde::Deserialize, schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
pub(super) struct OpenPullRequestReq {
    /// The title, in the repository's commit conventions.
    pub title: String,
    /// The body: the repository's pull request template, filled in. With no
    /// template, three sections: Why, What changed, How to test.
    pub body: String,
}

#[derive(serde::Deserialize, schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
pub(super) struct GetDiffReq {
    /// On a pull request, the sha to read the diff from. Omit it for the
    /// whole change.
    pub since: Option<String>,
    /// Give the changed files and their line counts (`git diff --stat`), not
    /// the diff.
    pub stat: Option<bool>,
    /// Read the diff of this one path, relative to the repository root.
    pub path: Option<String>,
}

#[derive(serde::Deserialize, schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
pub(super) struct PostToSessionReq {
    /// Who to post to: `orchestrator`, or a column id from `get_task`.
    pub to: String,
    /// The task it is about. Omit it for your own task.
    pub task_id: Option<String>,
    /// The whole post. Write it so that the recipient needs no follow-up question.
    pub body: String,
}

#[derive(serde::Deserialize, schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
pub(super) struct ListCommentsReq {
    /// List only the threads that wait on your answer.
    pub unanswered_only: Option<bool>,
}

#[derive(serde::Deserialize, schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
pub(super) struct ReplyCommentReq {
    /// The `id` of the comment, as the news or `list_comments` gives it.
    pub comment_id: String,
    /// What you changed, or why the code stays.
    pub body: String,
}

#[derive(serde::Deserialize, schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
pub(super) struct EscalateCommentReq {
    /// The `id` of the comment, as the news or `list_comments` gives it:
    /// `rc-<n>` or `ic-<n>`.
    pub comment_id: String,
    /// Why a human must settle the thread, in one short sentence.
    pub reason: String,
}

#[derive(serde::Deserialize, schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
pub(super) struct GetCommentReq {
    /// The `id` of the comment, as the news or `list_comments` gives it.
    pub comment_id: String,
}

#[derive(serde::Deserialize, schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
pub(super) struct ResolveThreadReq {
    /// The `id` of a comment of the thread, as `list_comments` gives it.
    pub comment_id: String,
}

/// The two events a review takes. The user gives every approval.
#[derive(Clone, Copy, Debug, serde::Deserialize, schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
#[serde(rename_all = "snake_case")]
pub(super) enum ReviewEvent {
    RequestChanges,
    Comment,
}

impl ReviewEvent {
    fn as_str(self) -> &'static str {
        match self {
            ReviewEvent::RequestChanges => "request_changes",
            ReviewEvent::Comment => "comment",
        }
    }
}

/// The rank: P0 is a critical risk to behavior, data or security.
/// P1 is a proven defect, an unmet requirement or a rule violation.
/// P2 is an optional improvement.
#[derive(Clone, Copy, Debug, serde::Deserialize, schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
pub(super) enum Priority {
    P0,
    P1,
    P2,
}

#[derive(serde::Deserialize, schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
pub(super) struct ReviewFinding {
    /// The file, from the root of the worktree.
    pub path: String,
    /// The line of the defect in the new version of the file: one the
    /// diff shows, numbered as `get_diff` shows it on its new side. A line
    /// the diff does not show is refused.
    pub line: i64,
    /// A short title of the defect, in a few words. The title goes here
    /// only: the daemon posts it as `**[Pn] Title**`.
    pub title: String,
    /// What goes wrong: the input and the failure it causes. Then how to
    /// fix it. Repeat no title in it. Name no local file in it, such as a
    /// file under `/tmp` or the worktree path.
    pub body: String,
    pub priority: Priority,
}

#[derive(serde::Deserialize, schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
pub(super) struct SubmitReviewReq {
    /// The exact commit reviewed by this round.
    pub reviewed_sha: String,
    /// no_changes_required only after completion without active findings; otherwise findings or incomplete.
    pub result: String,
    /// `comment` for every round of the `pr-reviewer` skill.
    pub event: ReviewEvent,
    /// Start with `Reviewed <sha>.` on its own line.
    /// Add one short prose paragraph on the defects.
    /// End with one sentence on whether the author must change the code.
    /// Write no bullet, no table and no line per finding or check.
    #[serde(default)]
    pub body: String,
    /// One inline comment per new finding, on the line of the defect.
    #[serde(default)]
    pub comments: Vec<ReviewFinding>,
}

/// The side of the change that the lines of an anchor are on.
#[derive(serde::Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
#[schemars(crate = "rmcp::schemars")]
pub(super) enum SideReq {
    /// The file before the change.
    Old,
    /// The file after the change.
    New,
}

/// The lines of one changed file that a step is about.
#[derive(serde::Deserialize, schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
pub(super) struct AnchorReq {
    /// A file of the change, as `get_diff` names it, from the repository root.
    pub path: String,
    /// The first line, from 1.
    pub start_line: u32,
    /// The last line. It is the first line again for one line.
    pub end_line: u32,
    pub side: SideReq,
}

impl AnchorReq {
    fn into_dto(self) -> AnchorDto {
        AnchorDto {
            path: self.path,
            start_line: self.start_line,
            end_line: self.end_line,
            side: match self.side {
                SideReq::Old => AnchorSide::Old,
                SideReq::New => AnchorSide::New,
            },
        }
    }
}

/// One step of the walkthrough.
#[derive(serde::Deserialize, schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
pub(super) struct ExplanationStepReq {
    /// What the step is about, in a few words.
    pub title: String,
    /// What this part of the change does, and why. Write it in Markdown.
    pub body: String,
    /// The lines the step explains. Leave it empty for a step on the whole change.
    #[serde(default)]
    pub anchors: Vec<AnchorReq>,
}

#[derive(serde::Deserialize, schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
pub(super) struct SubmitExplanationReq {
    /// The steps, in reading order. Give one step or more.
    pub steps: Vec<ExplanationStepReq>,
}

// ---------- helpers ----------

/// One agent an orchestrator staffed on a column, as the API takes it.
/// Omitted skills tell the daemon to use the skills the goal copied from
/// that column.
fn assignment(agent: AgentReq) -> AgentAssignment {
    AgentAssignment {
        step: Some(agent.step),
        skills: agent.skills.unwrap_or_default(),
        model: agent.model,
        effort: agent.effort,
        brief: agent.brief,
    }
}

/// The staffing of a task as the API takes it, refused where an agent names
/// `default` as its model: a model is required, and there is nothing to
/// clear one to. The same word as an effort travels as it was written, since
/// the daemon is what knows it runs the model at the CLI's own.
fn staffing(agents: Vec<AgentReq>) -> Result<Vec<AgentAssignment>, McpError> {
    if agents.is_empty() {
        return Err(McpError::invalid_params(
            "a task needs `agents`, one for each column of the workflow",
            None,
        ));
    }
    if let Some(agent) = agents.iter().find(|a| a.model == "default") {
        return Err(McpError::invalid_params(
            format!(
                "`default` is no model for column {} — a model is required, so name one from \
                 `list_models`",
                agent.step
            ),
            None,
        ));
    }
    Ok(agents.into_iter().map(assignment).collect())
}

/// The catalog narrowed to one agent, or all of it, and always to the
/// models an agent can actually be staffed on. Entries pass through as the
/// daemon wrote them: what a model is called and what it can be run at is the
/// daemon's answer, not this file's.
///
/// A model the user turned off is dropped rather than shown as off. The
/// catalog is what an orchestrator sizes from, and an entry it is told about
/// is one it will pin sooner or later — which the daemon then refuses, in the
/// middle of a plan, over a choice nobody could have made differently.
/// One URL path segment: every byte but an unreserved one is escaped.
fn path_segment(raw: &str) -> String {
    raw.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

fn of_agent(models: Vec<serde_json::Value>, agent_id: Option<String>) -> Vec<serde_json::Value> {
    models
        .into_iter()
        .filter(|m| m["enabled"] != serde_json::Value::Bool(false))
        .filter(|m| match &agent_id {
            Some(id) => m["agent_id"] == serde_json::Value::String(id.clone()),
            None => true,
        })
        .collect()
}

/// A catalog entry with what its rank means beside the rank, so the reader
/// need not know the ladder to choose by it. An entry with no rank, or with
/// a rank this build does not know, stays as it is.
fn with_rank_meaning(mut model: serde_json::Value) -> serde_json::Value {
    let rank = model["rank"]
        .as_str()
        .and_then(|rank| rank.parse::<ariadne_core::models::ModelRank>().ok());
    if let (Some(rank), Some(entry)) = (rank, model.as_object_mut()) {
        entry.insert("rank_meaning".into(), rank.meaning().into());
    }
    model
}

/// The acknowledgement of a write on a task: where the task now stands.
fn task_ack(task: &serde_json::Value) -> serde_json::Value {
    serde_json::json!({"id": task["id"], "status": task["status"], "step": task["step"]})
}

/// The acknowledgement of `create_task` and `update_task`: the task's
/// standing, and what each agent of it was staffed with.
fn task_staffing_ack(task: &serde_json::Value) -> serde_json::Value {
    let mut ack = task_ack(task);
    ack["agents"] = task["agents"]
        .as_array()
        .map(|agents| {
            agents
                .iter()
                .map(|a| {
                    serde_json::json!({
                        "step": a["step"],
                        "model": a["model"],
                        "effort": a["effort"],
                        "skills": a["skills"],
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    ack
}

/// The acknowledgement of `create_task`: [`task_staffing_ack`] with the host.
/// A task that names no host gets one when it can start.
fn created_ack(task: &serde_json::Value) -> serde_json::Value {
    let mut ack = task_staffing_ack(task);
    ack["host"] = match task["host_pending"].as_bool() {
        Some(true) => serde_json::Value::Null,
        _ => task["host"].clone(),
    };
    ack
}

fn pull_request_ack(task: &serde_json::Value) -> serde_json::Value {
    let mut ack = task_ack(task);
    ack["pr_url"] = task["pr_url"].clone();
    ack
}

/// A result about the plan document. Not `json_result`: it drops an empty
/// array, and a document with no problems must still say so.
fn plan_result(plan: serde_json::Value) -> Result<CallToolResult, McpError> {
    Ok(CallToolResult::success(vec![ContentBlock::text(
        plan.to_string(),
    )]))
}

fn goal_ack(goal: &serde_json::Value) -> serde_json::Value {
    serde_json::json!({"id": goal["id"], "status": goal["status"]})
}

#[derive(serde::Deserialize, schemars::JsonSchema)]
pub(super) struct TitleReq {
    title: String,
}

#[tool_router(vis = "pub(super)")]
impl AriadneMcp {
    #[tool(
        description = "Replace the title Ariadne made from the description of your goal or standalone task."
    )]
    async fn set_title(
        &self,
        Parameters(req): Parameters<TitleReq>,
    ) -> Result<CallToolResult, McpError> {
        let path = if self.seat == super::McpSeat::Orchestrator {
            format!("/v1/goals/{}/title", self.goal()?)
        } else {
            self.task_path(None, "/title")?
        };
        let work = self
            .put(&path, &SetTitleRequest { title: req.title })
            .await?;
        json_result(serde_json::json!({"id": work["id"], "title": work["title"]}))
    }

    #[tool(
        description = "Read one task: its title, description, status, column, branch, dependencies, `pr_url` and `reason`. Each agent gives its `id`, column, model, skills and `session_id`. `goal_steps` gives each column's ranks and gate. Omit `task_id` for your own task."
    )]
    async fn get_task(
        &self,
        Parameters(req): Parameters<TaskIdOpt>,
    ) -> Result<CallToolResult, McpError> {
        self.task_with_steps(req.task_id).await
    }

    #[tool(
        description = "Complete your column. Put the column report in `reason`:\n- the outcome, in one line\n- the revision you checked\n- each check, its command and result\n- each assumption you made\n- each open concern\nFifteen lines at most. The last column ends the task. End your turn after this call."
    )]
    async fn complete_step(
        &self,
        Parameters(req): Parameters<CompleteStepReq>,
    ) -> Result<CallToolResult, McpError> {
        let task = self
            .post(
                &self.task_path(None, "/step/complete")?,
                &CompleteStepRequest {
                    reason: req.reason,
                    merge_commit: req.merge_commit,
                    no_change: req.no_change.unwrap_or(false),
                },
            )
            .await?;
        json_result(task_ack(&task))
    }

    #[tool(
        description = "Fail your column, and send the task back one column. Put the return report in `reason`: each must-fix finding, with its file, its failure and the fix wanted. A fail on the first column fails the task. End your turn after this call."
    )]
    async fn fail_step(
        &self,
        Parameters(req): Parameters<FailStepReq>,
    ) -> Result<CallToolResult, McpError> {
        let task = self
            .post(
                &self.task_path(None, "/step/fail")?,
                &FailStepRequest { reason: req.reason },
            )
            .await?;
        json_result(task_ack(&task))
    }

    // ---- orchestrator ----

    #[tool(
        description = "Create one task in the active goal, with one agent per column. A goal in planning refuses it. Staff no agent on a column with a session. Write `title` and `description` as the ticket your skill lays out. Returns `id`, `status`, `step`, `host` and the staffing. A null `host` is chosen at the start."
    )]
    async fn create_task(
        &self,
        Parameters(req): Parameters<CreateTaskReq>,
    ) -> Result<CallToolResult, McpError> {
        let agents = staffing(req.agents)?;
        if self.orchestrates_task() {
            // The session gives the parent, and the daemon gives the step:
            // the one that the parent is on (mcp-tool-surface, "create_task
            // creates a subtask").
            let task = self
                .post(
                    "/v1/tasks",
                    &CreateStandaloneTaskRequest {
                        title: Some(req.title),
                        description: req.description,
                        repo_id: req.repo_id,
                        parent_id: self.task_id.clone(),
                        parent_step: None,
                        depends_on: req.depends_on.unwrap_or_default(),
                        workflow: None,
                        issue_url: None,
                        agents,
                        host: req.host,
                        base_branch: None,
                    },
                )
                .await?;
            return json_result(created_ack(&task));
        }
        let path = format!("/v1/goals/{}/tasks", self.goal()?);
        let task = self
            .post(
                &path,
                &CreateTaskRequest {
                    title: req.title,
                    description: req.description,
                    repo_id: req.repo_id,
                    agents,
                    depends_on: req.depends_on.unwrap_or_default(),
                    host: req.host,
                    origin_task_id: None,
                },
            )
            .await?;
        json_result(created_ack(&task))
    }

    #[tool(
        description = "Edit a task that is pending, ready or failed: its `title`, `description`, `agents` or `depends_on`. Each field you pass replaces the whole value. Staff no agent on a column with a session. Returns the task's `id`, `status`, `step` and each agent's staffing."
    )]
    async fn update_task(
        &self,
        Parameters(req): Parameters<UpdateTaskReq>,
    ) -> Result<CallToolResult, McpError> {
        let agents = req.agents.map(staffing).transpose()?;
        let body = UpdateTaskRequest {
            title: req.title,
            description: req.description,
            agents,
            depends_on: req.depends_on,
        };
        let path = format!("/v1/tasks/{}", req.task_id);
        let task: serde_json::Value = self
            .client
            .patch_json(&path, &body)
            .await
            .map_err(to_mcp_err)?;
        json_result(task_staffing_ack(&task))
    }

    #[tool(
        description = "List the agents and models an agent can run on. Each entry gives:\n- its `id`, `<agent>:<model>`, and its agent's description\n- `efforts`, each an id and what it buys, one `default`\n- `rank`, from `fast` up to `flagship`, or `local`; no rank, no field\n- `rank_meaning`, the work that rank is for"
    )]
    async fn list_models(
        &self,
        Parameters(req): Parameters<ListModelsReq>,
    ) -> Result<CallToolResult, McpError> {
        // The catalog is the union and takes no filter, so an agent narrows
        // what it answered rather than what was asked for.
        let path = match &req.host {
            Some(host) => format!("/v1/hosts/{}/models", path_segment(host)),
            None => "/v1/models".to_string(),
        };
        let models: Vec<serde_json::Value> = self.get(&path).await?;
        let models = of_agent(models, req.agent_id)
            .into_iter()
            .map(with_rank_meaning)
            .collect();
        json_result(serde_json::Value::Array(models))
    }

    #[tool(
        description = "List the hosts a task can run on, in order. Each entry gives `name`, `status`, `sync.state` and `sync.missing_repositories`. Only a `ready` host runs a task. It also gives `stats`, `pressure` (`ok`, `warn` or `hold`), `held` and `held_reason`. A held host starts no new task."
    )]
    async fn list_hosts(
        &self,
        Parameters(_): Parameters<Empty>,
    ) -> Result<CallToolResult, McpError> {
        let hosts: Vec<serde_json::Value> = self.get("/v1/hosts").await?;
        // Not `json_result`: it drops an empty array, and a host with none
        // missing must still say so.
        let hosts: Vec<serde_json::Value> = hosts
            .into_iter()
            .map(|host| {
                serde_json::json!({
                    "name": host["name"],
                    "status": host["status"],
                    "sync": {
                        "state": host["sync"]["state"],
                        "missing_repositories": host["sync"]["missing_repositories"]
                            .as_array()
                            .cloned()
                            .unwrap_or_default(),
                    },
                    "stats": host["stats"],
                    "pressure": host["pressure"]["level"],
                    "held": host["held"].as_bool().unwrap_or(false),
                    "held_reason": host["held_reason"],
                })
            })
            .collect();
        Ok(CallToolResult::success(vec![ContentBlock::text(
            serde_json::Value::Array(hosts).to_string(),
        )]))
    }

    #[tool(
        description = "List the skills an agent can load: each one's `name` and one-line `summary`. Pass a name in an agent's `skills` on `create_task`."
    )]
    async fn list_skills(
        &self,
        Parameters(_): Parameters<Empty>,
    ) -> Result<CallToolResult, McpError> {
        let skills: Vec<SkillDto> = self.get("/v1/skills").await?;
        // The name and the one line about it, and nothing else. The whole
        // `SKILL.md` of every skill is what an orchestrator used to read to
        // staff one agent — tens of thousands of characters per call, none of
        // which it chooses between. The agent staffed on the skill is the one
        // that reads the document.
        //
        // A skill with no document, shipped or written, is left out: an old
        // staffing on it keeps its row (skills-and-staffed-agents, "Dropped row
        // that an unfinished task loads"), but staffing a new agent on it would hand
        // that agent an empty document to read.
        json_result(serde_json::Value::Array(
            skills
                .into_iter()
                .filter(|skill| skill.seat == SkillSeat::Task && !skill.document.trim().is_empty())
                .map(|skill| serde_json::json!({"name": skill.name, "summary": skill.summary}))
                .collect(),
        ))
    }

    #[tool(
        description = "Read the goal's plan document. Returns the last `revision`, its `author`, `text` and `problems`, each with `line` and `message`. Revision 0 means that no document exists yet. `approved_revision` is the one that the user approved."
    )]
    async fn read_plan(
        &self,
        Parameters(_): Parameters<Empty>,
    ) -> Result<CallToolResult, McpError> {
        let plan: PlanDocumentDto = self.get(&self.plan_path()?).await?;
        plan_result(serde_json::json!({
            "revision": plan.revision,
            "author": plan.author,
            "approved_revision": plan.approved_revision,
            "problems": plan.problems,
            "text": plan.text,
        }))
    }

    #[tool(
        description = "Save the whole plan document as a new revision. Returns the new `revision` and its `problems`, each with `line` and `message`. A document with problems is saved, but the user cannot approve it. An old `base_revision` is refused."
    )]
    async fn write_plan(
        &self,
        Parameters(req): Parameters<WritePlanReq>,
    ) -> Result<CallToolResult, McpError> {
        let plan: PlanDocumentDto = self
            .client
            .put_json(
                &self.plan_path()?,
                &SavePlanDocumentRequest {
                    text: req.text,
                    base_revision: req.base_revision,
                },
            )
            .await
            .map_err(to_mcp_err)?;
        plan_result(serde_json::json!({
            "revision": plan.revision,
            "problems": plan.problems,
        }))
    }

    #[tool(
        description = "List every task of the goal as a summary. The result has `goal_steps`, the goal columns once, and `tasks`. Each task gives its `id`, `title`, `status`, `step`, `depends_on`, `branch`, `pr_url`, `reason`, `stalled` and `agents`. No description and no usage. Use `get_task` to read one task."
    )]
    async fn list_tasks(
        &self,
        Parameters(_): Parameters<Empty>,
    ) -> Result<CallToolResult, McpError> {
        // The agent of a fan-out step reads the subtasks of its own task.
        let of = match self.orchestrates_task() {
            true => TaskListQuery {
                parent: self.task_id.clone(),
                ..TaskListQuery::default()
            },
            false => TaskListQuery {
                goal: Some(self.goal()?.to_owned()),
                ..TaskListQuery::default()
            },
        };
        let rows: Vec<TaskRowDto> = self.client.all_tasks(&of).await.map_err(to_mcp_err)?;
        // A row holds no agents, so each task is read whole.
        let paths: Vec<String> = rows
            .iter()
            .map(|row| format!("/v1/tasks/{}", row.id))
            .collect();
        let mut tasks: Vec<serde_json::Value> = Vec::with_capacity(paths.len());
        for paths in paths.chunks(READS_AT_ONCE) {
            tasks.extend(try_join_all(paths.iter().map(|path| self.get(path))).await?);
        }
        let tasks: Vec<serde_json::Value> = tasks.iter().map(task_summary).collect();
        if self.orchestrates_task() {
            return json_result(serde_json::json!({"tasks": tasks}));
        }
        let goal: serde_json::Value = self.get(&format!("/v1/goals/{}", self.goal()?)).await?;
        json_result(serde_json::json!({"goal_steps": goal["steps"], "tasks": tasks}))
    }

    #[tool(
        description = "Start a failed task again from its first column. Rewrite it first with `update_task` where its ticket caused the failure. A task with a column nobody staffs is refused. A task waits for each unfinished dependency. Returns the task's `id`, `status` and `step`."
    )]
    async fn retry_task(
        &self,
        Parameters(req): Parameters<TaskId>,
    ) -> Result<CallToolResult, McpError> {
        let path = format!("/v1/tasks/{}/retry", req.task_id);
        let task = self.post(&path, &serde_json::json!({})).await?;
        json_result(task_ack(&task))
    }

    #[tool(
        description = "Move a pending, ready or failed task with no running agent to another host. It keeps its ticket, agents and dependencies, and its column starts again there. Returns `id`, `host` and `status`. A refusal changes nothing. A `move_pending` error: the move ends when the old host answers."
    )]
    async fn move_task(
        &self,
        Parameters(req): Parameters<MoveTaskReq>,
    ) -> Result<CallToolResult, McpError> {
        let path = format!("/v1/tasks/{}/move", path_segment(&req.task_id));
        let task = self
            .post(&path, &MoveTaskRequest { host: req.host })
            .await?;
        json_result(serde_json::json!({
            "id": task["id"],
            "host": task["host"],
            "status": task["status"],
        }))
    }

    #[tool(
        description = "Give a task up for good. Use it where the goal no longer needs the task, or where nothing you can rewrite would make it work. Returns the task's `id`, `status` and `step`."
    )]
    async fn cancel_task(
        &self,
        Parameters(req): Parameters<TaskId>,
    ) -> Result<CallToolResult, McpError> {
        let path = format!("/v1/tasks/{}/cancel", req.task_id);
        let task = self.post(&path, &serde_json::json!({})).await?;
        json_result(task_ack(&task))
    }

    #[tool(
        description = "Move a session to another `model`, by the `session_id` beside its agent on `get_task`. Another agent starts a new session on its briefing, its column's last return whole, a handoff and a resume. The same agent keeps the conversation and tells an idle session to go on."
    )]
    async fn switch_session(
        &self,
        Parameters(req): Parameters<SwitchSessionReq>,
    ) -> Result<CallToolResult, McpError> {
        if req.model == "default" {
            return Err(McpError::invalid_params(
                "`default` is no model — a model is required, so name one from \
                 `list_models`",
                None,
            ));
        }
        let path = format!("/v1/sessions/{}/switch", req.session_id);
        json_result(
            self.post(
                &path,
                &SwitchSessionRequest {
                    model: req.model,
                    effort: req.effort,
                },
            )
            .await?,
        )
    }

    #[tool(
        description = "End the goal. Call it once every task is finished or cancelled and the goal is met. Ariadne refuses it while any task is still going. Returns the goal's `id` and `status`."
    )]
    async fn complete_goal(
        &self,
        Parameters(_): Parameters<Empty>,
    ) -> Result<CallToolResult, McpError> {
        let path = format!("/v1/goals/{}/complete", self.goal()?);
        let goal = self.post(&path, &CompleteGoalRequest {}).await?;
        json_result(goal_ack(&goal))
    }

    // ---- agent ----

    #[tool(
        description = "Give the task up, because nobody can do it as written. Write why in `reason`: the user reads only that. Returns the task's `id`, `status` and `step`. End your turn after this call."
    )]
    async fn fail_task(
        &self,
        Parameters(req): Parameters<FailTaskReq>,
    ) -> Result<CallToolResult, McpError> {
        let reason = req.reason.trim();
        if reason.is_empty() {
            return Err(McpError::invalid_params(
                "fail_task needs a reason: it is all the user is told about the task",
                None,
            ));
        }
        let task = self
            .transition(TaskStatus::Failed, Some(reason.to_string()))
            .await?;
        json_result(task_ack(&task))
    }

    #[tool(
        description = "Open the pull or merge request your task lands by, after you push the branch. Ariadne runs the forge CLI and returns the URL with the task's `id`, `status` and `step`. A second call on the same task returns that URL again and opens nothing."
    )]
    async fn open_pull_request(
        &self,
        Parameters(req): Parameters<OpenPullRequestReq>,
    ) -> Result<CallToolResult, McpError> {
        let path = self.task_path(None, "/pull-request")?;
        let task = self
            .post(
                &path,
                &OpenPullRequestRequest {
                    title: req.title,
                    body: req.body,
                },
            )
            .await?;
        json_result(pull_request_ack(&task))
    }

    #[tool(
        description = "Read the diff of the task branch against its base branch, as unified diff text. On a pull request, read the request's diff instead; `since` narrows it to the commits after that sha. For a large diff, set `stat` for the changed files. Then pass `path` to read one file."
    )]
    async fn get_diff(
        &self,
        Parameters(req): Parameters<GetDiffReq>,
    ) -> Result<CallToolResult, McpError> {
        // A task's diff is always the whole change.
        let (mut path, since) = match self.pull_request_id {
            Some(_) => (self.pull_request_path("/diff").await?, req.since),
            None => (self.task_path(None, "/diff")?, None),
        };
        let query = serde_urlencoded::to_string(
            [
                ("since", since),
                ("stat", req.stat.filter(|stat| *stat).map(|s| s.to_string())),
                ("path", req.path),
            ]
            .into_iter()
            .filter_map(|(key, value)| value.map(|value| (key, value)))
            .collect::<Vec<_>>(),
        )
        .map_err(|e| McpError::invalid_params(e.to_string(), None))?;
        if !query.is_empty() {
            path.push('?');
            path.push_str(&query);
        }
        // Plain-text endpoint: no JSON decoding.
        let diff = self.client.get_text(&path).await.map_err(to_mcp_err)?;
        Ok(CallToolResult::success(vec![ContentBlock::text(diff)]))
    }

    // ---- the request a task opened ----

    #[tool(
        description = "Read your pull request off the forge now, with its description and branches. It gives `state`, `draft`, `head_sha`, `role`, `checks`, `failed_checks` and `behind_base`. It also gives your worktree, the repository path and your login. On a task, call it only after `open_pull_request`."
    )]
    async fn get_pull_request(
        &self,
        Parameters(_): Parameters<Empty>,
    ) -> Result<CallToolResult, McpError> {
        let mut pull: serde_json::Value = self.get(&self.pull_request_path("").await?).await?;
        let repository_path = format!(
            "/v1/repositories/{}",
            pull["repository_id"].as_str().unwrap_or_default()
        );
        let session_path = format!("/v1/sessions/{}", self.session_id);
        let (repository, session): (serde_json::Value, serde_json::Value) =
            tokio::try_join!(self.get(&repository_path), self.get(&session_path))?;
        pull["worktree_path"] = session["worktree_path"].clone();
        pull["repository_path"] = repository["path"].clone();
        pull["login"] = repository["forge"]["login"].clone();
        json_result(pull)
    }

    #[tool(
        description = "List the comments of your pull request, read off the forge now. Each gives its `id`, `thread_id`, `author_login`, `body`, `path`, `line`, `answered` and `resolved`. Set `unanswered_only` for the threads that wait on your answer."
    )]
    async fn list_comments(
        &self,
        Parameters(req): Parameters<ListCommentsReq>,
    ) -> Result<CallToolResult, McpError> {
        let mut path = self.pull_request_path("/comments").await?;
        if req.unanswered_only.unwrap_or(false) {
            path.push_str("?unanswered_only=true");
        }
        json_result(self.get::<serde_json::Value>(&path).await?)
    }

    #[tool(
        description = "Read one comment of your pull request off the forge now, by its `comment_id`. It gives the same fields as `list_comments`."
    )]
    async fn get_comment(
        &self,
        Parameters(req): Parameters<GetCommentReq>,
    ) -> Result<CallToolResult, McpError> {
        let path = self
            .pull_request_path(&format!("/comments/{}", req.comment_id))
            .await?;
        json_result(self.get::<serde_json::Value>(&path).await?)
    }

    #[tool(
        description = "Reply once to one comment of your pull request, by its `comment_id`. Ariadne posts `body` on the forge."
    )]
    async fn reply_comment(
        &self,
        Parameters(req): Parameters<ReplyCommentReq>,
    ) -> Result<CallToolResult, McpError> {
        let body = req.body.trim();
        if body.is_empty() {
            return Err(McpError::invalid_params("a reply needs a body", None));
        }
        let path = self
            .pull_request_path(&format!("/comments/{}/reply", req.comment_id))
            .await?;
        let answer = self
            .post(
                &path,
                &ReplyCommentRequest {
                    body: body.to_string(),
                },
            )
            .await?;
        json_result(answer)
    }

    #[tool(
        description = "Escalate a disputed thread of the pull request to the user, by the `comment_id` of a comment in it. Give a short `reason`. Ariadne posts nothing on the forge. The user sees the thread in Needs attention until a human answers or resolves it."
    )]
    async fn escalate_comment(
        &self,
        Parameters(req): Parameters<EscalateCommentReq>,
    ) -> Result<CallToolResult, McpError> {
        let reason = req.reason.trim();
        if reason.is_empty() {
            return Err(McpError::invalid_params(
                "an escalation needs a reason",
                None,
            ));
        }
        let path = self
            .pull_request_path(&format!("/comments/{}/escalate", req.comment_id))
            .await?;
        let answer = self
            .post(
                &path,
                &EscalateCommentRequest {
                    reason: reason.to_string(),
                },
            )
            .await?;
        json_result(answer)
    }

    #[tool(
        description = "Resolve one thread you opened, by the `comment_id` of a comment in it. Do it after you verify the fix at the current head. Ariadne resolves it on the forge."
    )]
    async fn resolve_thread(
        &self,
        Parameters(req): Parameters<ResolveThreadReq>,
    ) -> Result<CallToolResult, McpError> {
        let path = self
            .pull_request_path(&format!("/comments/{}/resolve", req.comment_id))
            .await?;
        json_result(self.post(&path, &serde_json::json!({})).await?)
    }

    // ---- pull request reviewer ----

    #[tool(
        description = "Post one round with its body and new inline findings. Supply result and reviewed_sha explicitly. Call once a round; after an off-diff refusal, fix it and call again. With nothing new, send an empty `body` and no `comments`: nothing is posted. Use `resolve_thread` to resolve a thread."
    )]
    async fn submit_review(
        &self,
        Parameters(req): Parameters<SubmitReviewReq>,
    ) -> Result<CallToolResult, McpError> {
        let comments = req
            .comments
            .into_iter()
            .map(|c| ReviewCommentRequest {
                path: c.path,
                line: c.line,
                title: c.title,
                body: c.body,
                priority: format!("{:?}", c.priority),
            })
            .collect();
        let answer = self
            .post(
                &self.pull_request_path("/reviews").await?,
                &SubmitReviewRequest {
                    result: Some(req.result),
                    reviewed_sha: Some(req.reviewed_sha),
                    event: req.event.as_str().to_string(),
                    body: req.body,
                    comments,
                },
            )
            .await?;
        json_result(answer)
    }

    // ---- explainer ----

    #[tool(
        description = "Submit the walkthrough of the change, once. Give the steps in reading order. After a refusal, correct what it names and call again. Then stop: Ariadne ends the session after this turn."
    )]
    async fn submit_explanation(
        &self,
        Parameters(req): Parameters<SubmitExplanationReq>,
    ) -> Result<CallToolResult, McpError> {
        let id = self
            .explanation_id
            .as_deref()
            .ok_or_else(|| McpError::invalid_params("this session explains no change", None))?;
        let steps = req
            .steps
            .into_iter()
            .map(|step| StepDto {
                title: step.title,
                body: step.body,
                anchors: step.anchors.into_iter().map(AnchorReq::into_dto).collect(),
            })
            .collect();
        let answer = self
            .put(
                &format!("/v1/explanations/{id}"),
                &SubmitExplanationRequest { steps },
            )
            .await?;
        // The steps are the caller's own words: only where it stands is news.
        json_result(serde_json::json!({ "status": answer["status"] }))
    }

    // ---- everyone ----

    #[tool(
        description = "Post text into the live session of the orchestrator or of the agent of the current column. It also reaches a task on another host, but no legacy mirror. Post a question, an answer, or a blocker report only. Send no thanks or plans. After a question, end your turn. The answer arrives as a new turn."
    )]
    async fn post_to_session(
        &self,
        Parameters(req): Parameters<PostToSessionReq>,
    ) -> Result<CallToolResult, McpError> {
        let body = req.body.trim();
        if body.is_empty() {
            return Err(McpError::invalid_params("a post needs a body", None));
        }
        let path = self.task_path(req.task_id, "/posts")?;
        let request = ariadne_api::messages::PostToSessionRequest {
            to: req.to,
            body: body.to_string(),
        };
        let receipt = match self
            .client
            .request::<serde_json::Value, _>(http::Method::POST, &path, Some(&request))
            .await
        {
            Ok(receipt) => receipt,
            // A daemon of an older build queues the post and answers no body.
            Err(ariadne_client::ClientError::Decode(_)) => serde_json::json!({}),
            Err(error) => return Err(to_mcp_err(error)),
        };
        let mut result = serde_json::json!({"posted": true});
        for field in ["arrives", "waits_on", "note"] {
            if let Some(value) = receipt.get(field) {
                result[field] = value.clone();
            }
        }
        json_result(result)
    }
}

/// How many tasks `list_tasks` reads at a time.
const READS_AT_ONCE: usize = 8;

/// The fields of a task that `list_tasks` keeps.
fn task_summary(task: &serde_json::Value) -> serde_json::Value {
    let mut summary = serde_json::Map::new();
    for key in [
        "id",
        "title",
        "status",
        "step",
        "depends_on",
        "branch",
        "pr_url",
        "reason",
        "stalled",
        "agents",
    ] {
        summary.insert(key.into(), task[key].clone());
    }
    summary.into()
}

impl AriadneMcp {
    /// Read a task with its saved remote columns or its local goal columns.
    async fn task_with_steps(&self, named: Option<String>) -> Result<CallToolResult, McpError> {
        let mut task: serde_json::Value = self.get(&self.task_path(named, "")?).await?;
        task["goal_steps"] = if task["goal_id"].is_null() {
            task["steps"].clone()
        } else if let Some(steps) = task.pointer("/execution_context/workflow/steps") {
            steps.clone()
        } else {
            let goal: serde_json::Value = self
                .get(&format!(
                    "/v1/goals/{}",
                    task["goal_id"].as_str().unwrap_or_default()
                ))
                .await?;
            goal["steps"].clone()
        };
        if let Some(task) = task.as_object_mut() {
            for key in ["usage", "created_at", "updated_at"] {
                task.remove(key);
            }
        }
        json_result(task)
    }

    /// Move this session's own task, which is the only one a column's agent
    /// may move: the one status an agent reaches outside a step call is
    /// `failed`.
    async fn transition(
        &self,
        to: TaskStatus,
        reason: Option<String>,
    ) -> Result<serde_json::Value, McpError> {
        self.post(
            &self.task_path(None, "/transitions")?,
            &TransitionRequest {
                to,
                reason,
                merge_commit: None,
            },
        )
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use ariadne_client::Client;

    use crate::commands::mcp::McpSeat;
    use crate::commands::mcp::tests::{
        recording_daemon, recording_daemon_answering, recording_daemon_answering_in_turn,
        recording_no_content_daemon, server_at,
    };

    #[tokio::test]
    async fn set_title_sends_the_title_to_the_session_subject() {
        for (seat, path, id) in [
            (McpSeat::Orchestrator, "/v1/goals/01GOAL/title", "01GOAL"),
            (McpSeat::Agent, "/v1/tasks/01TASK/title", "01TASK"),
        ] {
            let (endpoint, seen) = recording_daemon_answering_in_turn(vec![
                serde_json::json!({"id": id, "title": "Sort the results"}).to_string(),
            ])
            .await;
            let mut mcp = server_at(
                seat.clone(),
                Client::resolve(Some(&endpoint), None).with_session("01SESSION"),
            );
            if seat == McpSeat::Agent {
                mcp.goal_id = None;
            }
            let answer = mcp
                .set_title(Parameters(TitleReq {
                    title: "Sort the results".into(),
                }))
                .await
                .unwrap();
            let ContentBlock::Text(text) = &answer.content[0] else {
                panic!("a text answer");
            };
            assert_eq!(
                serde_json::from_str::<serde_json::Value>(&text.text).unwrap(),
                serde_json::json!({"id": id, "title": "Sort the results"})
            );
            let seen = seen.lock().unwrap();
            assert_eq!(seen.len(), 1);
            assert_eq!(seen[0].method, "PUT");
            assert_eq!(seen[0].path, path);
            assert_eq!(
                serde_json::from_str::<serde_json::Value>(&seen[0].body).unwrap(),
                serde_json::json!({"title": "Sort the results"})
            );
        }
    }

    /// An explainer reads the diff of its task, narrowed as it asks, and puts
    /// its steps to the explanation its environment names (explanations).
    #[tokio::test]
    async fn the_explainers_tools_read_its_change_and_put_its_steps() {
        let (endpoint, seen) =
            recording_daemon_answering(r#"{"status":"done","steps":[{"title":"t"}]}"#).await;
        let mcp = server_at(
            McpSeat::Explainer,
            Client::resolve(Some(&endpoint), None).with_session("01SESSION"),
        );
        mcp.get_diff(Parameters(GetDiffReq {
            since: None,
            stat: Some(true),
            path: Some("src/lib.rs".into()),
        }))
        .await
        .unwrap();
        let steps = serde_json::json!({ "steps": [{
            "title": "The parser",
            "body": "It reads a list.",
            "anchors": [{ "path": "src/lib.rs", "start_line": 3, "end_line": 9, "side": "new" }],
        }, {
            "title": "The old call",
            "body": "It is gone.",
            "anchors": [{ "path": "src/old.rs", "start_line": 1, "end_line": 1, "side": "old" }],
        }] });
        let answer = mcp
            .submit_explanation(Parameters(serde_json::from_value(steps.clone()).unwrap()))
            .await
            .unwrap();
        let ContentBlock::Text(text) = &answer.content[0] else {
            panic!("a text answer");
        };
        assert_eq!(text.text, r#"{"status":"done"}"#, "no step is echoed");

        let seen = seen.lock().unwrap();
        assert_eq!(
            seen[0].path,
            "/v1/tasks/01TASK/diff?stat=true&path=src%2Flib.rs"
        );
        assert_eq!(
            (seen[1].method.as_str(), seen[1].path.as_str()),
            ("PUT", "/v1/explanations/01EXPLANATION")
        );
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&seen[1].body).unwrap(),
            steps
        );
    }

    /// `escalate_comment` posts its reason to the escalate route of the
    /// comment, on the request the keeper keeps (pull-requests).
    #[tokio::test]
    async fn escalating_a_comment_posts_its_reason_to_the_escalate_route() {
        let (endpoint, seen) = recording_daemon().await;
        let mcp = server_at(
            McpSeat::PullRequestKeeper,
            Client::resolve(Some(&endpoint), None).with_session("01SESSION"),
        );
        mcp.escalate_comment(Parameters(EscalateCommentReq {
            comment_id: "rc-7".into(),
            reason: " The reviewer wants a rename I refused. ".into(),
        }))
        .await
        .unwrap();
        let err = mcp
            .escalate_comment(Parameters(EscalateCommentReq {
                comment_id: "rc-7".into(),
                reason: "  ".into(),
            }))
            .await
            .expect_err("an empty reason");
        assert!(err.message.contains("reason"), "{}", err.message);
        let seen = seen.lock().unwrap();
        assert_eq!(seen.len(), 1, "the empty reason reaches no route");
        assert_eq!(seen[0].method, "POST");
        assert_eq!(
            seen[0].path,
            "/v1/pull-requests/01PR/comments/rc-7/escalate"
        );
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&seen[0].body).unwrap(),
            serde_json::json!({"reason": "The reviewer wants a rename I refused."})
        );
    }

    /// The request tools of a column's agent reach the routes of the request
    /// its task opened (workflows): each call finds that request through the
    /// ledger, then reads it with the worktree, repository path and login
    /// beside it, lists its comments, posts one reply, and reports.
    #[tokio::test]
    async fn the_agents_request_tools_call_the_routes_of_the_request_its_task_opened() {
        let found = r#"{"pull_requests":[{"id":"01PR"}],"next_cursor":null}"#.to_string();
        let row = r#"{"id":"01PR","repository_id":"01R","path":"/repos/widgets","forge":{"login":"me"},"worktree_path":"/wt/task"}"#.to_string();
        let (endpoint, seen) = recording_daemon_answering_in_turn(vec![
            found.clone(),
            row.clone(),
            row.clone(),
            row,
            "[]".into(),
            "{}".into(),
            "{}".into(),
        ])
        .await;
        let mcp = server_at(
            McpSeat::Agent,
            Client::resolve(Some(&endpoint), None).with_session("01SESSION"),
        );
        let read = mcp
            .get_pull_request(Parameters(Empty {}))
            .await
            .expect("read the request");
        let ContentBlock::Text(text) = &read.content[0] else {
            panic!("the request came back as something other than text");
        };
        let read: serde_json::Value = serde_json::from_str(&text.text).expect("json");
        assert_eq!(read["worktree_path"], "/wt/task");
        assert_eq!(read["repository_path"], "/repos/widgets");
        assert_eq!(read["login"], "me");
        mcp.list_comments(Parameters(ListCommentsReq {
            unanswered_only: Some(true),
        }))
        .await
        .expect("list the comments");
        mcp.reply_comment(Parameters(ReplyCommentReq {
            comment_id: "01C".into(),
            body: "Renamed it.".into(),
        }))
        .await
        .expect("reply");

        let seen = seen.lock().expect("lock").clone();
        let mut calls: Vec<(String, String)> = seen
            .iter()
            .map(|s| (s.method.clone(), s.path.clone()))
            .collect();
        // The repository and the session are read at the same time, so
        // their order is not fixed.
        calls[2..4].sort();
        let find = (
            "GET".to_string(),
            "/v1/pull-requests?task=01TASK&role=author".to_string(),
        );
        assert_eq!(
            calls,
            [
                find.clone(),
                ("GET".into(), "/v1/pull-requests/01PR".into()),
                ("GET".into(), "/v1/repositories/01R".into()),
                ("GET".into(), "/v1/sessions/01SESSION".into()),
                (
                    "GET".into(),
                    "/v1/pull-requests/01PR/comments?unanswered_only=true".into()
                ),
                (
                    "POST".into(),
                    "/v1/pull-requests/01PR/comments/01C/reply".into()
                ),
            ]
        );
        let reply: serde_json::Value = serde_json::from_str(&seen[5].body).expect("json");
        assert_eq!(reply, serde_json::json!({"body": "Renamed it."}));
    }

    /// The first lookup that finds the request keeps its id, so a later
    /// request tool makes no lookup. Every read of the request stays live.
    #[tokio::test]
    async fn a_found_request_id_is_kept_and_no_later_tool_looks_it_up() {
        let found = r#"{"pull_requests":[{"id":"01PR"}],"next_cursor":null}"#.to_string();
        let (endpoint, seen) =
            recording_daemon_answering_in_turn(vec![found, "[]".into(), "[]".into()]).await;
        let mcp = server_at(
            McpSeat::Agent,
            Client::resolve(Some(&endpoint), None).with_session("01SESSION"),
        );
        for _ in 0..2 {
            mcp.list_comments(Parameters(ListCommentsReq {
                unanswered_only: None,
            }))
            .await
            .expect("list the comments");
        }
        let paths: Vec<String> = seen
            .lock()
            .expect("lock")
            .iter()
            .map(|s| s.path.clone())
            .collect();
        assert_eq!(
            paths,
            [
                "/v1/pull-requests?task=01TASK&role=author",
                "/v1/pull-requests/01PR/comments",
                "/v1/pull-requests/01PR/comments",
            ]
        );
    }

    /// A daemon that answers neither the repository read nor the session read
    /// until both have arrived, each on a connection of its own.
    async fn daemon_holding_two_reads_until_both_arrive() -> String {
        use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind");
        let endpoint = format!("http://{}", listener.local_addr().expect("addr"));
        let both = std::sync::Arc::new(tokio::sync::Barrier::new(2));
        tokio::spawn(async move {
            while let Ok((mut socket, _)) = listener.accept().await {
                let both = both.clone();
                tokio::spawn(async move {
                    let mut raw = Vec::new();
                    let mut buf = [0u8; 1024];
                    while !raw.windows(4).any(|w| w == b"\r\n\r\n") {
                        match socket.read(&mut buf).await {
                            Ok(0) | Err(_) => return,
                            Ok(n) => raw.extend_from_slice(&buf[..n]),
                        }
                    }
                    let text = String::from_utf8_lossy(&raw);
                    let path = text.split_whitespace().nth(1).unwrap_or_default();
                    let answer = if path.starts_with("/v1/pull-requests?") {
                        r#"{"pull_requests":[{"id":"01PR"}],"next_cursor":null}"#
                    } else if path == "/v1/pull-requests/01PR" {
                        r#"{"id":"01PR","repository_id":"01R"}"#
                    } else {
                        both.wait().await;
                        if path.starts_with("/v1/repositories/") {
                            r#"{"path":"/repos/widgets","forge":{"login":"me"}}"#
                        } else {
                            r#"{"worktree_path":"/wt/task"}"#
                        }
                    };
                    let response = format!(
                        "HTTP/1.1 200 OK\r\nconnection: close\r\ncontent-type: application/json\r\ncontent-length: {}\r\n\r\n{answer}",
                        answer.len()
                    );
                    let _ = socket.write_all(response.as_bytes()).await;
                });
            }
        });
        endpoint
    }

    /// The repository and the session reads of `get_pull_request` are both
    /// under way before either one is answered.
    #[tokio::test]
    async fn the_repository_and_session_reads_start_before_either_is_answered() {
        let endpoint = daemon_holding_two_reads_until_both_arrive().await;
        let mcp = server_at(
            McpSeat::Agent,
            Client::resolve(Some(&endpoint), None).with_session("01SESSION"),
        );
        // Read one after the other, the first read is never answered, and the
        // client's own request timeout ends the call with an error.
        let read = mcp
            .get_pull_request(Parameters(Empty {}))
            .await
            .expect("both reads reach the daemon before either is answered");
        let ContentBlock::Text(text) = &read.content[0] else {
            panic!("the request came back as something other than text");
        };
        let read: serde_json::Value = serde_json::from_str(&text.text).expect("json");
        assert_eq!(read["worktree_path"], "/wt/task");
        assert_eq!(read["repository_path"], "/repos/widgets");
    }

    /// A lookup that finds no request keeps nothing: the next call looks up
    /// again.
    #[tokio::test]
    async fn a_lookup_that_finds_no_request_is_made_again() {
        let (endpoint, seen) =
            recording_daemon_answering(r#"{"pull_requests":[],"next_cursor":null}"#).await;
        let mcp = server_at(
            McpSeat::Agent,
            Client::resolve(Some(&endpoint), None).with_session("01SESSION"),
        );
        for _ in 0..2 {
            mcp.list_comments(Parameters(ListCommentsReq {
                unanswered_only: None,
            }))
            .await
            .expect_err("no request yet");
        }
        assert_eq!(seen.lock().expect("lock").len(), 2);
    }

    /// An agent whose task opened no request yet is told to open one, and
    /// no request route is called.
    #[tokio::test]
    async fn an_agent_with_no_request_is_told_to_open_one() {
        let (endpoint, seen) = recording_daemon_answering("[]").await;
        let mcp = server_at(
            McpSeat::Agent,
            Client::resolve(Some(&endpoint), None).with_session("01SESSION"),
        );
        let refused = mcp
            .list_comments(Parameters(ListCommentsReq {
                unanswered_only: None,
            }))
            .await
            .expect_err("no request yet");
        assert!(
            refused.message.contains("`open_pull_request`"),
            "{refused:?}"
        );
        assert_eq!(seen.lock().expect("lock").len(), 1);
    }

    /// The tools of a reviewer pull request session reach the routes of its
    /// own request (reviewing-a-request): the diff from a sha, one review with
    /// its findings and their priorities, the report of the reviewed sha, the
    /// resolve of a thread it opened and the escalation of one.
    #[tokio::test]
    async fn the_pull_request_reviewer_tools_call_the_routes_of_the_sessions_request() {
        let (endpoint, seen) = recording_daemon().await;
        let mcp = server_at(
            McpSeat::PullRequestReviewer,
            Client::resolve(Some(&endpoint), None).with_session("01SESSION"),
        );
        mcp.get_diff(Parameters(GetDiffReq {
            since: Some("abc".into()),
            stat: None,
            path: None,
        }))
        .await
        .expect("read the diff");
        mcp.get_diff(Parameters(GetDiffReq {
            since: None,
            stat: Some(true),
            path: Some("-a b&c.rs".into()),
        }))
        .await
        .expect("read the filtered diff");
        mcp.submit_review(Parameters(SubmitReviewReq {
            result: "findings".into(),
            reviewed_sha: "abc".into(),
            event: ReviewEvent::RequestChanges,
            body: "One P0.".into(),
            comments: vec![ReviewFinding {
                path: "src/lib.rs".into(),
                line: 3,
                title: "An empty list panics".into(),
                body: "An empty list panics.".into(),
                priority: Priority::P0,
            }],
        }))
        .await
        .expect("post the review");
        mcp.resolve_thread(Parameters(ResolveThreadReq {
            comment_id: "01C".into(),
        }))
        .await
        .expect("resolve");
        mcp.escalate_comment(Parameters(EscalateCommentReq {
            comment_id: "rc-9".into(),
            reason: "The author refused the finding twice.".into(),
        }))
        .await
        .expect("escalate");

        let seen = seen.lock().expect("lock").clone();
        let calls: Vec<(String, String)> = seen
            .iter()
            .map(|s| (s.method.clone(), s.path.clone()))
            .collect();
        assert_eq!(
            calls,
            [
                ("GET".into(), "/v1/pull-requests/01PR/diff?since=abc".into()),
                (
                    "GET".into(),
                    "/v1/pull-requests/01PR/diff?stat=true&path=-a+b%26c.rs".into()
                ),
                ("POST".into(), "/v1/pull-requests/01PR/reviews".into()),
                (
                    "POST".into(),
                    "/v1/pull-requests/01PR/comments/01C/resolve".into()
                ),
                (
                    "POST".into(),
                    "/v1/pull-requests/01PR/comments/rc-9/escalate".into()
                ),
            ]
        );
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&seen[4].body).expect("json"),
            serde_json::json!({"reason": "The author refused the finding twice."})
        );
        let review: serde_json::Value = serde_json::from_str(&seen[2].body).expect("json");
        assert_eq!(
            review,
            serde_json::json!({"result": "findings", "reviewed_sha": "abc", "event": "request_changes", "body": "One P0.", "comments": [
                {"path": "src/lib.rs", "line": 3, "title": "An empty list panics",
                 "body": "An empty list panics.", "priority": "P0"}
            ]})
        );
    }

    /// Every refusal a tool builds, and every result string it writes rather
    /// than passing the daemon's own JSON back, is Simplified Technical
    /// English (prompts-and-simplified-technical-english, "Simplified Technical
    /// English of shipped texts"): the same two rules the session rules and the
    /// tool descriptions hold to. This covers every local check a tool makes
    /// before it calls the daemon — `staffing` and `addressee` included — not
    /// only the ones the daemon itself refuses.
    #[tokio::test]
    async fn every_refusal_and_result_string_is_simplified_technical_english() {
        use ariadne_store::defaults::ste;

        fn agent_at(endpoint: &str) -> AriadneMcp {
            server_at(
                McpSeat::Agent,
                Client::resolve(Some(endpoint), None).with_session("01SESSION"),
            )
        }

        let mut texts: Vec<(&str, String)> = Vec::new();

        let (endpoint, _seen) = recording_daemon().await;
        let err = orchestrator_at(&endpoint)
            .switch_session(Parameters(SwitchSessionReq {
                session_id: "01SESSION2".into(),
                model: "default".into(),
                effort: None,
            }))
            .await
            .expect_err("default is no model");
        texts.push(("switch_session's refusal", err.message.to_string()));

        let (endpoint, _seen) = recording_daemon().await;
        let err = agent_at(&endpoint)
            .fail_task(Parameters(FailTaskReq { reason: "".into() }))
            .await
            .expect_err("a failure with no reason");
        texts.push(("fail_task's refusal", err.message.to_string()));

        let (endpoint, _seen) = recording_daemon().await;
        let err = agent_at(&endpoint)
            .reply_comment(Parameters(ReplyCommentReq {
                comment_id: "01C".into(),
                body: "".into(),
            }))
            .await
            .expect_err("an empty reply");
        texts.push(("reply_comment's refusal", err.message.to_string()));

        let (endpoint, _seen) = recording_daemon_answering(r#"{"pending": true}"#).await;
        let answer = server_at(
            McpSeat::PullRequestReviewer,
            Client::resolve(Some(&endpoint), None).with_session("01SESSION"),
        )
        .submit_review(Parameters(SubmitReviewReq {
            result: "findings".into(),
            reviewed_sha: "abc".into(),
            event: ReviewEvent::Comment,
            body: "One P1.".into(),
            comments: vec![],
        }))
        .await
        .expect("a pending review");
        let ContentBlock::Text(text) = &answer.content[0] else {
            panic!("the answer came back as something other than text");
        };
        texts.push(("submit_review's pending result", text.text.clone()));

        let (endpoint, _seen) = recording_daemon().await;
        let err = orchestrator_at(&endpoint)
            .create_task(Parameters(CreateTaskReq {
                title: "T".into(),
                description: "D".into(),
                agents: vec![],
                depends_on: None,
                repo_id: None,
                host: None,
            }))
            .await
            .expect_err("a task with no agents");
        texts.push(("staffing's empty refusal", err.message.to_string()));

        let (endpoint, _seen) = recording_daemon().await;
        let err = orchestrator_at(&endpoint)
            .create_task(Parameters(CreateTaskReq {
                title: "T".into(),
                description: "D".into(),
                agents: vec![AgentReq {
                    step: "develop".into(),
                    model: "default".into(),
                    effort: None,
                    skills: None,
                    brief: None,
                }],
                depends_on: None,
                repo_id: None,
                host: None,
            }))
            .await
            .expect_err("default is no model for a column");
        texts.push(("staffing's default-model refusal", err.message.to_string()));

        for (name, text) in texts {
            for sentence in ste::sentences(&text) {
                let words = sentence.split_whitespace().count();
                assert!(
                    words <= ste::MAX_WORDS,
                    "{name} runs a sentence of {words} words: {sentence}"
                );
            }
            assert_eq!(ste::banned_word(&text), None, "{name}: {text}");
        }
    }

    /// The orchestrator is never offered a model it cannot staff an agent on.
    ///
    /// A disabled entry is dropped rather than shown as off: the catalog is
    /// what a plan is sized from, and an entry an orchestrator is told about
    /// is one it pins sooner or later — which the daemon then refuses, in the
    /// middle of a plan, over a choice nobody could have made differently.
    #[test]
    fn the_catalog_an_agent_sees_holds_only_the_models_it_can_be_staffed_on() {
        let catalog = vec![
            serde_json::json!({"id": "claude-agent-acp:a", "agent_id": "claude-agent-acp", "enabled": true}),
            serde_json::json!({"id": "claude-agent-acp:b", "agent_id": "claude-agent-acp", "enabled": false}),
            serde_json::json!({"id": "codex-acp:c", "agent_id": "codex-acp", "enabled": true}),
        ];
        let ids = |models: Vec<serde_json::Value>| -> Vec<String> {
            models
                .into_iter()
                .map(|m| m["id"].as_str().unwrap().to_string())
                .collect()
        };

        assert_eq!(
            ids(of_agent(catalog.clone(), None)),
            ["claude-agent-acp:a", "codex-acp:c"]
        );
        assert_eq!(
            ids(of_agent(catalog.clone(), Some("claude-agent-acp".into()))),
            ["claude-agent-acp:a"],
            "and narrowing to an agent does not bring back what is off"
        );

        // An entry from a daemon that says nothing about it is offered: an
        // older daemon serves no `enabled` at all, and a catalog that went
        // empty against one would leave nothing to staff.
        let older =
            vec![serde_json::json!({"id": "codex-acp:gpt-5.6-sol", "agent_id": "codex-acp"})];
        assert_eq!(ids(of_agent(older, None)), ["codex-acp:gpt-5.6-sol"]);
    }

    /// The schema of one tool, as the agent reading the listing gets it.
    fn tool_schema(name: &str) -> serde_json::Value {
        let tool = AriadneMcp::tool_router()
            .list_all()
            .into_iter()
            .find(|t| t.name == name)
            .unwrap_or_else(|| panic!("no {name} tool"));
        serde_json::to_value(&tool.input_schema).expect("schema")
    }

    /// A description is read on every tool listing, of every session: it says
    /// what the tool is for and what the agent has to decide, and stops there.
    /// The long ones were a second copy of a field's own doc.
    #[test]
    fn no_tool_is_described_at_length() {
        const CAP: usize = 300;
        for tool in AriadneMcp::tool_router().list_all() {
            let described = tool.description.as_deref().unwrap_or_default();
            assert!(
                described.len() <= CAP,
                "{} is described in {} characters, over the {CAP}",
                tool.name,
                described.len()
            );
        }
    }

    /// `submit_review` names the quiet submit, so a round with nothing new
    /// to say gives an empty body and no findings (reviewing-a-request, "Quiet
    /// round").
    #[test]
    fn submit_review_names_the_quiet_submit() {
        let description = AriadneMcp::tool_router()
            .list_all()
            .into_iter()
            .find(|tool| tool.name == "submit_review")
            .and_then(|tool| tool.description)
            .expect("the submit_review description");
        assert!(description.contains("an empty `body` and no `comments`"));
        assert!(description.contains("nothing is posted"));
    }

    /// `submit_review` lets a round retry after an off-diff refusal
    /// (reviewing-a-request).
    #[test]
    fn submit_review_allows_a_retry_after_an_off_diff_refusal() {
        let description = AriadneMcp::tool_router()
            .list_all()
            .into_iter()
            .find(|tool| tool.name == "submit_review")
            .and_then(|tool| tool.description)
            .expect("the submit_review description");
        assert!(description.contains("after an off-diff refusal, fix it and call again"));
        assert!(!description.contains("Call once every round"));
    }

    /// `complete_step` defines the column report: five fields, in order, and
    /// a line cap. `fail_step` defines the return report: a must-fix finding
    /// with its file, its failure and the fix wanted.
    #[test]
    fn complete_step_and_fail_step_define_their_reports() {
        let tool = |name: &str| {
            AriadneMcp::tool_router()
                .list_all()
                .into_iter()
                .find(|tool| tool.name == name)
                .and_then(|tool| tool.description)
                .unwrap_or_else(|| panic!("no {name} description"))
        };

        let complete = tool("complete_step");
        let mut at = 0;
        for field in [
            "the outcome",
            "the revision",
            "each check",
            "each assumption",
            "each open concern",
        ] {
            let found = complete[at..]
                .find(field)
                .unwrap_or_else(|| panic!("complete_step has no \"{field}\" after {at}"));
            at += found + field.len();
        }
        assert!(
            complete.contains("Fifteen lines at most."),
            "complete_step and the line cap"
        );
        let no_change = AriadneMcp::tool_router()
            .list_all()
            .into_iter()
            .find(|tool| tool.name == "complete_step")
            .and_then(|tool| {
                tool.input_schema["properties"]["no_change"]["description"]
                    .as_str()
                    .map(|text| text.split_whitespace().collect::<Vec<_>>().join(" "))
            })
            .expect("complete_step has a no_change field");
        assert!(
            no_change.contains("nothing is left to land")
                && no_change.contains("Name the base commit that holds it"),
            "complete_step and a task with nothing to land: {no_change}"
        );

        let fail = tool("fail_step");
        for rule in [
            "must-fix finding",
            "its file",
            "its failure",
            "the fix wanted",
        ] {
            assert!(fail.contains(rule), "fail_step and \"{rule}\"");
        }
    }

    /// An orchestrator server against a daemon that records what it is sent.
    fn orchestrator_at(endpoint: &str) -> AriadneMcp {
        server_at(
            McpSeat::Orchestrator,
            Client::resolve(Some(endpoint), None).with_session("01SESSION"),
        )
    }

    /// What a plan tool answered, as JSON.
    fn answered(result: Result<CallToolResult, McpError>) -> serde_json::Value {
        let result = result.expect("the call");
        let ContentBlock::Text(text) = &result.content[0] else {
            panic!("the plan came back as something other than text");
        };
        serde_json::from_str(&text.text).expect("the plan is json")
    }

    /// The document of the goal, whole, with each problem at its line.
    #[tokio::test]
    async fn the_plan_is_read_with_its_revision_and_its_problems() {
        let (endpoint, seen) = recording_daemon_answering(
            r##"{"goal_id":"01GOAL","revision":2,"text":"# Plan","author":"user","created_at":"","approved_revision":null,"problems":[{"line":3,"message":"no tasks"}]}"##,
        )
        .await;

        let mcp = orchestrator_at(&endpoint);
        let plan = answered(mcp.read_plan(Parameters(Empty {})).await);

        assert_eq!(
            plan,
            serde_json::json!({
                "revision": 2, "author": "user", "approved_revision": null,
                "problems": [{"line": 3, "message": "no tasks"}], "text": "# Plan",
            })
        );
        let seen = seen.lock().expect("lock").clone();
        assert_eq!(seen[0].method, "GET");
        assert_eq!(seen[0].path, "/v1/goals/01GOAL/plan");
    }

    /// The save names the revision it is based on, and returns the new one
    /// with its problems. An empty list is there: it says the plan is ready.
    #[tokio::test]
    async fn the_plan_is_written_on_its_base_revision() {
        for problems in [
            serde_json::json!([]),
            serde_json::json!([{"line": 7, "message": "no `Repository:`"}]),
        ] {
            let document = serde_json::json!({
                "goal_id": "01GOAL", "revision": 3, "text": "# Plan",
                "author": "orchestrator", "created_at": "",
                "approved_revision": null, "problems": problems,
            });
            let (endpoint, seen) =
                recording_daemon_answering_in_turn(vec![document.to_string()]).await;

            let mcp = orchestrator_at(&endpoint);
            let req = WritePlanReq {
                text: "# Plan".into(),
                base_revision: 2,
            };
            let written = answered(mcp.write_plan(Parameters(req)).await);

            assert_eq!(
                written,
                serde_json::json!({"revision": 3, "problems": problems})
            );
            let seen = seen.lock().expect("lock").clone();
            assert_eq!(seen[0].method, "PUT");
            assert_eq!(seen[0].path, "/v1/goals/01GOAL/plan");
            let sent: serde_json::Value = serde_json::from_str(&seen[0].body).expect("a body");
            assert_eq!(
                sent,
                serde_json::json!({"text": "# Plan", "base_revision": 2})
            );
        }
    }

    /// The skill catalog staffs task agents, so the orchestrator's own
    /// playbook and the skills of the sessions the daemon starts itself stay
    /// out of this list even though the API lists them for edits.
    ///
    /// And an entry is a name and the one line about the skill, and nothing
    /// else. The document is what the agent staffed on the skill reads; an
    /// orchestrator choosing between skills reads the line, so a catalog that
    /// carried every `SKILL.md` spent tens of thousands of characters on what
    /// nobody chooses between.
    #[tokio::test]
    async fn the_skill_catalog_excludes_orchestrator_only_skills() {
        let (endpoint, seen) = recording_daemon_answering(
            r#"[
                {"name":"orchestration","seat":"orchestrator","summary":"Plan a goal.","document":"","document_is_default":true,"builtin":true,"created_at":"","updated_at":""},
                {"name":"pr-reviewer","seat":"pull_request","summary":"Review.","document":"Review\n\nA document.","document_is_default":true,"builtin":true,"created_at":"","updated_at":""},
                {"name":"explainer","seat":"explainer","summary":"Explain.","document":"Explain\n\nA document.","document_is_default":true,"builtin":true,"created_at":"","updated_at":""},
                {"name":"pr-babysit","seat":"task","summary":"Keep a request.","document":"Babysit\n\nA document.","document_is_default":true,"builtin":true,"created_at":"","updated_at":""},
                {"name":"coding","seat":"task","summary":"Write code.","document":"Coding\n\nThe whole document of the skill.","document_is_default":true,"builtin":true,"created_at":"","updated_at":""}
            ]"#,
        )
        .await;

        let answered = orchestrator_at(&endpoint)
            .list_skills(Parameters(Empty {}))
            .await
            .expect("list skills");

        let seen = seen.lock().expect("lock").clone();
        assert_eq!(seen.len(), 1, "{seen:?}");
        assert_eq!(seen[0].method, "GET");
        assert_eq!(seen[0].path, "/v1/skills");
        let ContentBlock::Text(text) = &answered.content[0] else {
            panic!("the skill catalog came back as something other than text");
        };
        let skills: Vec<serde_json::Value> =
            serde_json::from_str(&text.text).expect("the skill catalog is json");
        assert_eq!(
            skills,
            vec![
                serde_json::json!({"name": "pr-babysit", "summary": "Keep a request."}),
                serde_json::json!({"name": "coding", "summary": "Write code."}),
            ],
            "the catalog is a name and a summary per task skill, and nothing else"
        );
    }

    /// `pull-request` left the catalog (skills-and-staffed-agents), so an old
    /// staffing on it reads as a row with no document
    /// (skills-and-staffed-agents, "Dropped row that an unfinished task loads"): the
    /// catalog leaves it out rather than staff a fresh agent on an empty
    /// document, while a skill that still has one, shipped or written, still
    /// lists. A document of blank space only reads the same as no document:
    /// `create_skill` and `set_skill_document` take it, so the catalog, not the
    /// store, is what keeps a new agent from staffing on it.
    #[tokio::test]
    async fn the_skill_catalog_excludes_a_skill_with_no_document() {
        let (endpoint, _seen) = recording_daemon_answering(
            r#"[
                {"name":"pull-request","seat":"task","summary":"pull-request","document":"","document_is_default":false,"builtin":true,"created_at":"","updated_at":""},
                {"name":"blank","seat":"task","summary":"blank","document":"   \n","document_is_default":false,"builtin":false,"created_at":"","updated_at":""},
                {"name":"coding","seat":"task","summary":"Write code.","document":"Coding\n\nThe whole document of the skill.","document_is_default":true,"builtin":true,"created_at":"","updated_at":""},
                {"name":"api-design","seat":"task","summary":"Design the API.","document":"API Design\n\nThe whole document a user wrote for it.","document_is_default":false,"builtin":false,"created_at":"","updated_at":""}
            ]"#,
        )
        .await;

        let answered = orchestrator_at(&endpoint)
            .list_skills(Parameters(Empty {}))
            .await
            .expect("list skills");

        let ContentBlock::Text(text) = &answered.content[0] else {
            panic!("the skill catalog came back as something other than text");
        };
        let skills: Vec<serde_json::Value> =
            serde_json::from_str(&text.text).expect("the skill catalog is json");
        assert_eq!(
            skills,
            vec![
                serde_json::json!({"name": "coding", "summary": "Write code."}),
                serde_json::json!({"name": "api-design", "summary": "Design the API."}),
            ],
            "a skill with no document, or a blank one, is left out; one with a shipped \
             document and one with a written document of its own both still list"
        );
    }

    /// Opening a request posts the title and the body to the task's own
    /// pull-request endpoint, which is where the daemon runs the forge CLI:
    /// the tool carries only what the agent cannot read off the task or the
    /// repository itself.
    #[tokio::test]
    async fn opening_a_pull_request_posts_the_title_and_the_body() {
        let (endpoint, seen) = recording_daemon().await;
        let mcp = server_at(
            McpSeat::Agent,
            Client::resolve(Some(&endpoint), None).with_session("01SESSION"),
        );
        mcp.open_pull_request(Parameters(OpenPullRequestReq {
            title: "feat(cli): add the repo inspect command".into(),
            body: "## Summary\n- adds `ariadne repo inspect`".into(),
        }))
        .await
        .expect("open the pull request");

        let seen = seen.lock().expect("lock").clone();
        assert_eq!(seen.len(), 1, "{seen:?}");
        assert_eq!(seen[0].method, "POST");
        assert_eq!(seen[0].path, "/v1/tasks/01TASK/pull-request");
        let sent: serde_json::Value = serde_json::from_str(&seen[0].body).expect("json");
        assert_eq!(
            sent,
            serde_json::json!({
                "title": "feat(cli): add the repo inspect command",
                "body": "## Summary\n- adds `ariadne repo inspect`",
            })
        );
    }

    /// Giving a task up moves it to `failed` with the reason on it, which is
    /// all the user is ever told; a reason with nothing in it is refused here
    /// rather than recorded, since a failed task saying nothing says nothing.
    #[tokio::test]
    async fn giving_a_task_up_records_the_reason_on_it() {
        let (endpoint, seen) = recording_daemon().await;
        let mcp = server_at(
            McpSeat::Agent,
            Client::resolve(Some(&endpoint), None).with_session("01SESSION"),
        );
        mcp.fail_task(Parameters(FailTaskReq {
            reason: "the crate it names was deleted upstream".into(),
        }))
        .await
        .expect("fail the task");

        let seen = seen.lock().expect("lock").clone();
        assert_eq!(seen.len(), 1, "{seen:?}");
        assert_eq!(seen[0].method, "POST");
        assert_eq!(seen[0].path, "/v1/tasks/01TASK/transitions");
        let sent: serde_json::Value = serde_json::from_str(&seen[0].body).expect("json");
        assert_eq!(sent["to"], serde_json::json!("failed"));
        assert_eq!(
            sent["reason"],
            serde_json::json!("the crate it names was deleted upstream")
        );

        for empty in ["", "  \n "] {
            let (endpoint, seen) = recording_daemon().await;
            let mcp = server_at(
                McpSeat::Agent,
                Client::resolve(Some(&endpoint), None).with_session("01SESSION"),
            );
            let err = mcp
                .fail_task(Parameters(FailTaskReq {
                    reason: empty.into(),
                }))
                .await
                .expect_err("a failure with no reason");
            assert!(err.message.contains("needs a reason"), "{}", err.message);
            assert!(seen.lock().expect("lock").is_empty());
        }
    }

    /// The agent of a fan-out step has the orchestrator seat and works for no
    /// goal. It lists the task tools and the two step calls, and no plan call
    /// (mcp-tool-surface, "create_task creates a subtask"). The orchestrator
    /// of a goal keeps its tools.
    #[tokio::test]
    async fn the_orchestrator_lists_the_step_calls() {
        let names = |mcp: &AriadneMcp| -> Vec<String> {
            mcp.listed_tools()
                .into_iter()
                .map(|tool| tool.name.to_string())
                .collect()
        };
        let mut mcp = server_at(
            McpSeat::Orchestrator,
            Client::resolve(Some("http://127.0.0.1:1"), None),
        );
        let of_goal = names(&mcp);
        assert!(
            of_goal.iter().any(|name| name == "write_plan"),
            "{of_goal:?}"
        );
        assert!(
            !of_goal.iter().any(|name| name == "complete_step"),
            "{of_goal:?}"
        );

        mcp.goal_id = None;
        let of_task = names(&mcp);
        for call in ["create_task", "list_tasks", "complete_step", "fail_step"] {
            assert!(
                of_task.iter().any(|name| name == call),
                "{call}: {of_task:?}"
            );
        }
        for call in ["read_plan", "write_plan", "complete_goal", "fail_task"] {
            assert!(
                !of_task.iter().any(|name| name == call),
                "{call}: {of_task:?}"
            );
        }
    }

    /// `create_task` of the agent of a fan-out step creates a subtask of its
    /// own task: the session gives the parent (mcp-tool-surface, "create_task
    /// creates a subtask").
    #[tokio::test]
    async fn the_orchestrator_of_a_task_creates_a_subtask_of_it() {
        let (endpoint, seen) =
            recording_daemon_answering(r#"{"id":"01SUB","host":"local","host_pending":true}"#)
                .await;
        let mut mcp = server_at(
            McpSeat::Orchestrator,
            Client::resolve(Some(&endpoint), None).with_session("01SESSION"),
        );
        mcp.goal_id = None;
        let result = mcp
            .create_task(Parameters(CreateTaskReq {
                title: "Add the index".into(),
                description: "Objective: add the index.".into(),
                agents: vec![AgentReq {
                    step: "develop".into(),
                    model: "stub:test-model".into(),
                    effort: None,
                    skills: None,
                    brief: None,
                }],
                depends_on: Some(vec!["01OTHER".into()]),
                repo_id: None,
                host: None,
            }))
            .await
            .expect("create");
        let seen = seen.lock().expect("lock");
        assert_eq!(seen.len(), 1);
        assert_eq!(seen[0].path, "/v1/tasks");
        let body: serde_json::Value = serde_json::from_str(&seen[0].body).expect("a JSON body");
        assert_eq!(body["parent_id"], "01TASK");
        assert_eq!(body["depends_on"], serde_json::json!(["01OTHER"]));
        assert!(body.get("workflow").is_none_or(serde_json::Value::is_null));
        // The daemon places it at its start, so the answer names no host.
        let ack: serde_json::Value =
            serde_json::from_str(&result.content[0].as_text().unwrap().text).unwrap();
        assert_eq!(ack["id"], "01SUB");
        assert!(ack.get("host").is_none_or(serde_json::Value::is_null));
    }

    #[tokio::test]
    async fn reading_a_remote_task_uses_its_saved_columns_without_reading_a_goal() {
        let (endpoint, seen) = recording_daemon_answering(r#"{"goal_id":"source-goal","execution_context":{"workflow":{"steps":[{"id":"saved-column","gate":"committed"}]}}}"#).await;
        let mcp = server_at(
            McpSeat::Agent,
            Client::resolve(Some(&endpoint), None).with_session("01SESSION"),
        );
        let result = mcp
            .get_task(Parameters(TaskIdOpt { task_id: None }))
            .await
            .unwrap();
        let body: serde_json::Value =
            serde_json::from_str(&result.content[0].as_text().unwrap().text).unwrap();
        assert_eq!(
            body["goal_steps"],
            serde_json::json!([{"id":"saved-column","gate":"committed"}])
        );
        let seen = seen.lock().unwrap();
        assert_eq!(seen.len(), 1);
        assert_eq!(seen[0].path, "/v1/tasks/01TASK");
    }

    #[tokio::test]
    async fn reading_a_goal_less_task_uses_its_saved_columns_without_reading_a_goal() {
        let (endpoint, seen) = recording_daemon_answering(r#"{"goal_id":null,"workflow":"solo","steps":[{"id":"saved-column","gate":"committed"}]}"#).await;
        let mcp = server_at(
            McpSeat::Agent,
            Client::resolve(Some(&endpoint), None).with_session("01SESSION"),
        );
        let result = mcp
            .get_task(Parameters(TaskIdOpt { task_id: None }))
            .await
            .unwrap();
        let body: serde_json::Value =
            serde_json::from_str(&result.content[0].as_text().unwrap().text).unwrap();
        assert_eq!(
            body["goal_steps"],
            serde_json::json!([{"id":"saved-column","gate":"committed"}])
        );
        let seen = seen.lock().unwrap();
        assert_eq!(seen.len(), 1);
        assert_eq!(seen[0].path, "/v1/tasks/01TASK");
    }

    /// Reading a task also reads its goal so the copied workflow columns sit
    /// beside the task and its agents.
    #[tokio::test]
    async fn reading_a_task_also_reads_its_goal_columns() {
        let (endpoint, seen) = recording_daemon_answering(r#"{"goal_id":"01GOAL"}"#).await;
        let mcp = server_at(
            McpSeat::Agent,
            Client::resolve(Some(&endpoint), None).with_session("01SESSION"),
        );
        mcp.get_task(Parameters(TaskIdOpt { task_id: None }))
            .await
            .expect("read the task");

        let seen = seen.lock().expect("lock").clone();
        assert_eq!(seen.len(), 2, "{seen:?}");
        assert_eq!(seen[0].method, "GET");
        assert_eq!(seen[0].path, "/v1/tasks/01TASK");
        assert_eq!(seen[1].method, "GET");
        assert_eq!(seen[1].path, "/v1/goals/01GOAL");
    }

    /// `list_tasks` asks for its goal's tasks with `goal`, reads the goal
    /// columns once, and keeps a summary of each task.
    #[tokio::test]
    async fn listing_tasks_gives_the_goal_columns_once_and_task_summaries() {
        let task = r#"{"id":"01T","goal_id":"01GOAL","repo_id":"01R","title":"t","description":"d","status":"running","step":"develop","depends_on":["01D"],"branch":"b","worktree_path":"/w","pr_url":"https://x/1","reason":"why","stalled":true,"merge_commit":"abc","agents":[{"step":"develop","id":"01A","skills":["coding"],"model":"m","effort":"high","brief":"br","session_id":"01S"}],"usage":{"total":{}},"created_at":"x","updated_at":"y"}"#;
        let (endpoint, seen) = recording_daemon_answering_in_turn(vec![
            r#"{"tasks":[{"id":"01T","title":"t","status":"in_progress","branch":"b","usage":{"input_tokens":0,"cached_input_tokens":0,"output_tokens":0},"created_at":"x","updated_at":"y"}],"daemon_id":"d","next_cursor":null,"total":1}"#.into(),
            task.into(),
            r#"{"steps":[{"id":"develop"}]}"#.into(),
        ])
        .await;
        let mcp = server_at(
            McpSeat::Orchestrator,
            Client::resolve(Some(&endpoint), None).with_session("01SESSION"),
        );
        let result = mcp.list_tasks(Parameters(Empty {})).await.expect("list");

        let seen = seen.lock().expect("lock").clone();
        let paths: Vec<&str> = seen.iter().map(|call| call.path.as_str()).collect();
        assert_eq!(
            paths,
            [
                "/v1/tasks?goal=01GOAL&limit=200",
                "/v1/tasks/01T",
                "/v1/goals/01GOAL"
            ]
        );
        let body: serde_json::Value =
            serde_json::from_str(&result.content[0].as_text().unwrap().text).unwrap();
        assert_eq!(
            body,
            serde_json::json!({
                "goal_steps": [{"id": "develop"}],
                "tasks": [{
                    "id": "01T",
                    "title": "t",
                    "status": "running",
                    "step": "develop",
                    "depends_on": ["01D"],
                    "branch": "b",
                    "pr_url": "https://x/1",
                    "reason": "why",
                    "stalled": true,
                    "agents": [{"step":"develop","id":"01A","skills":["coding"],"model":"m","effort":"high","brief":"br","session_id":"01S"}]
                }]
            })
        );
    }

    /// `get_task` keeps the goal columns and every other field, and drops
    /// usage and timestamps.
    #[tokio::test]
    async fn reading_a_task_drops_usage_and_timestamps() {
        let (endpoint, _) = recording_daemon_answering_in_turn(vec![
            r#"{"id":"01T","goal_id":"01GOAL","repo_id":"01R","title":"t","description":"d","status":"running","step":"develop","depends_on":["01D"],"branch":"b","worktree_path":"/w","pr_url":null,"reason":null,"stalled":false,"merge_commit":null,"agents":[{"step":"develop","id":"01A"}],"usage":{"total":{}},"created_at":"x","updated_at":"y"}"#.into(),
            r#"{"steps":[{"id":"develop"}]}"#.into(),
        ])
        .await;
        let mcp = server_at(
            McpSeat::Agent,
            Client::resolve(Some(&endpoint), None).with_session("01SESSION"),
        );
        let result = mcp
            .get_task(Parameters(TaskIdOpt { task_id: None }))
            .await
            .unwrap();
        let body: serde_json::Value =
            serde_json::from_str(&result.content[0].as_text().unwrap().text).unwrap();
        assert_eq!(
            body,
            serde_json::json!({
                "id": "01T", "goal_id": "01GOAL", "repo_id": "01R", "title": "t",
                "description": "d", "status": "running", "step": "develop",
                "depends_on": ["01D"], "branch": "b", "worktree_path": "/w",
                "stalled": false,
                "agents": [{"step": "develop", "id": "01A"}],
                "goal_steps": [{"id": "develop"}]
            })
        );
    }

    /// `post_to_session` posts the three parameters to the posts route of the
    /// task, its own where none is named, and its description permits a
    /// question, an answer or a blocker report and tells the sender to end
    /// its turn after a question (posts-to-a-session).
    #[tokio::test]
    async fn post_to_session_posts_to_the_posts_route_and_says_to_end_the_turn() {
        let (endpoint, seen) = recording_no_content_daemon().await;
        let mut mcp = server_at(
            McpSeat::Agent,
            Client::resolve(Some(&endpoint), None).with_session("01SESSION"),
        );
        mcp.task_id = Some("01T".into());
        mcp.post_to_session(Parameters(PostToSessionReq {
            to: "review".into(),
            task_id: None,
            body: " Is the bound a limit? ".into(),
        }))
        .await
        .expect("post_to_session");
        mcp.post_to_session(Parameters(PostToSessionReq {
            to: "orchestrator".into(),
            task_id: Some("01OTHER".into()),
            body: "  ".into(),
        }))
        .await
        .expect_err("an empty body");
        let seen = seen.lock().unwrap();
        assert_eq!(seen.len(), 1, "the empty body reaches no route");
        assert_eq!(
            (seen[0].method.as_str(), seen[0].path.as_str()),
            ("POST", "/v1/tasks/01T/posts")
        );
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&seen[0].body).unwrap(),
            serde_json::json!({"to": "review", "body": "Is the bound a limit?"})
        );
        let description = AriadneMcp::tool_router()
            .list_all()
            .into_iter()
            .find(|tool| tool.name == "post_to_session")
            .and_then(|tool| tool.description)
            .expect("the post_to_session tool");
        assert!(description.contains("question, an answer, or a blocker report only"));
        assert!(description.contains("After a question, end your turn."));
    }

    /// `post_to_session` hands the sender the receipt of the daemon: when the
    /// post arrives, what holds it, and the note. A daemon that answers no
    /// body still reads as posted (posts-to-a-session, "Receipt of a post").
    #[tokio::test]
    async fn post_to_session_returns_when_the_post_arrives() {
        let (endpoint, _) = recording_daemon_answering(
            r#"{"arrives":"after_turn","waits_on":"question","note":"Do not post it again."}"#,
        )
        .await;
        let mut mcp = server_at(
            McpSeat::Orchestrator,
            Client::resolve(Some(&endpoint), None).with_session("01SESSION"),
        );
        mcp.task_id = Some("01T".into());
        let result = mcp
            .post_to_session(Parameters(PostToSessionReq {
                to: "develop".into(),
                task_id: None,
                body: "The answers.".into(),
            }))
            .await
            .expect("post_to_session");
        let ContentBlock::Text(text) = &result.content[0] else {
            panic!("the answer came back as something other than text");
        };
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&text.text).expect("json"),
            serde_json::json!({
                "posted": true,
                "arrives": "after_turn",
                "waits_on": "question",
                "note": "Do not post it again."
            })
        );
    }

    /// What an orchestrator may write per agent is the schema an agent reads,
    /// and it is one staffing object per column: the column, what the agent
    /// knows, and what it runs on. An agent that still sent the old author
    /// and reviewer fields, or a landing, would have staffed nothing at all,
    /// so those must be gone rather than merely ignored.
    #[test]
    fn the_task_tools_take_agents_alone() {
        for tool in ["create_task", "update_task"] {
            let schema = tool_schema(tool);
            let props = schema["properties"].as_object().expect("properties");
            assert!(props.contains_key("agents"), "{tool} takes no agents");
            for gone in [
                "authors",
                "author",
                "reviewers",
                "author_model",
                "author_effort",
                "model",
                "effort",
                "landing",
            ] {
                assert!(!props.contains_key(gone), "{tool} still takes {gone}");
            }
            let agent = schema["$defs"]["AgentReq"]["properties"]
                .as_object()
                .unwrap_or_else(|| panic!("{tool} has no agent object"));
            for field in ["step", "skills", "model", "effort", "brief"] {
                assert!(agent.contains_key(field), "{tool}: no agent {field}");
            }
            assert!(
                schema
                    .get("$defs")
                    .is_none_or(|defs| defs.get("LandingReq").is_none()),
                "{tool} still defines a landing"
            );
        }
    }

    /// A pin the orchestrator named is the pin the daemon is asked for, column
    /// by column: whatever this passes on is what the task is cut at, and a
    /// field quietly left out here is a task running on something nobody
    /// chose.
    #[tokio::test]
    async fn a_created_task_is_pinned_to_what_the_orchestrator_named() {
        let (endpoint, seen) = recording_daemon().await;
        orchestrator_at(&endpoint)
            .create_task(Parameters(CreateTaskReq {
                title: "Pin the effort".into(),
                description: "Beside the model.".into(),
                agents: vec![
                    AgentReq {
                        step: "develop".into(),
                        model: "codex-acp:gpt-5.6-sol".into(),
                        effort: Some("xhigh".into()),
                        skills: Some(vec!["coding".into()]),
                        brief: Some("Keep the public API.".into()),
                    },
                    AgentReq {
                        step: "review".into(),
                        model: "claude-agent-acp:claude-haiku-4-5".into(),
                        effort: Some("low".into()),
                        skills: Some(vec!["code-review".into()]),
                        brief: None,
                    },
                ],
                depends_on: None,
                repo_id: None,
                host: None,
            }))
            .await
            .expect("create the task");

        let seen = seen.lock().expect("lock").clone();
        assert_eq!(seen.len(), 1, "{seen:?}");
        assert_eq!(seen[0].method, "POST");
        assert_eq!(seen[0].path, "/v1/goals/01GOAL/tasks");
        let sent: serde_json::Value = serde_json::from_str(&seen[0].body).expect("json");
        assert_eq!(
            sent["agents"],
            serde_json::json!([
                {
                    "step": "develop",
                    "skills": ["coding"],
                    "model": "codex-acp:gpt-5.6-sol",
                    "effort": "xhigh",
                    "brief": "Keep the public API.",
                },
                {
                    "step": "review",
                    "skills": ["code-review"],
                    "model": "claude-agent-acp:claude-haiku-4-5",
                    "effort": "low",
                    "brief": null,
                },
            ])
        );
    }

    /// A host named on `create_task` is the host the daemon is asked for,
    /// and a task that names none sends no host, so the daemon places it
    /// (hosts).
    #[tokio::test]
    async fn a_created_task_passes_its_host_to_the_daemon() {
        assert!(
            tool_schema("create_task")["properties"]
                .get("host")
                .is_some(),
            "create_task takes no host"
        );
        for (host, sent) in [
            (Some("worker"), Some(serde_json::json!("worker"))),
            (None, None),
        ] {
            let (endpoint, seen) = recording_daemon().await;
            orchestrator_at(&endpoint)
                .create_task(Parameters(CreateTaskReq {
                    title: "Run it far".into(),
                    description: String::new(),
                    agents: vec![AgentReq {
                        step: "develop".into(),
                        model: "codex-acp:gpt-5.6-sol".into(),
                        effort: None,
                        skills: None,
                        brief: None,
                    }],
                    depends_on: None,
                    repo_id: None,
                    host: host.map(Into::into),
                }))
                .await
                .expect("create the task");
            let seen = seen.lock().expect("lock").clone();
            let body: serde_json::Value = serde_json::from_str(&seen[0].body).expect("json");
            assert_eq!(body.get("host").cloned(), sent, "{body}");
        }
    }

    /// One staffing object per column: skills left out travel as an empty
    /// list, which tells the daemon to use the column's own, and an empty
    /// staffing is refused before anything is sent.
    #[tokio::test]
    async fn a_workflow_task_staffs_one_agent_for_each_column() {
        let (endpoint, seen) = recording_daemon().await;
        orchestrator_at(&endpoint)
            .create_task(Parameters(CreateTaskReq {
                title: "Work it".into(),
                description: String::new(),
                agents: vec![
                    AgentReq {
                        step: "develop".into(),
                        model: "codex-acp:gpt-5.6-sol".into(),
                        effort: None,
                        skills: None,
                        brief: None,
                    },
                    AgentReq {
                        step: "review".into(),
                        model: "codex-acp:gpt-5.6-luna".into(),
                        effort: Some("high".into()),
                        skills: Some(vec!["code-review".into()]),
                        brief: None,
                    },
                ],
                depends_on: None,
                repo_id: None,
                host: None,
            }))
            .await
            .expect("create the task");
        let seen = seen.lock().expect("lock").clone();
        assert_eq!(seen.len(), 1, "{seen:?}");
        let body: serde_json::Value = serde_json::from_str(&seen[0].body).expect("json");
        assert_eq!(
            body["agents"][0].get("seat"),
            None,
            "a staffing names no seat"
        );
        assert_eq!(body["agents"][0]["step"], "develop");
        assert_eq!(body["agents"][0]["skills"], serde_json::json!([]));
        assert_eq!(body["agents"][1]["step"], "review");
        assert_eq!(
            body["agents"][1]["skills"],
            serde_json::json!(["code-review"])
        );

        let (endpoint, seen) = recording_daemon().await;
        let err = orchestrator_at(&endpoint)
            .create_task(Parameters(CreateTaskReq {
                title: "Work it".into(),
                description: String::new(),
                agents: vec![],
                depends_on: None,
                repo_id: None,
                host: None,
            }))
            .await
            .expect_err("an empty staffing is refused");
        assert!(
            err.message.contains("one for each column"),
            "{}",
            err.message
        );
        assert!(seen.lock().expect("lock").is_empty());
    }

    #[tokio::test]
    async fn step_tools_post_their_bodies_to_the_step_routes() {
        let (endpoint, seen) = recording_daemon().await;
        let mcp = server_at(
            McpSeat::Agent,
            Client::resolve(Some(&endpoint), None).with_session("01SESSION"),
        );
        mcp.complete_step(Parameters(CompleteStepReq {
            reason: "The code is ready.".into(),
            merge_commit: Some("abc".into()),
            no_change: None,
        }))
        .await
        .expect("complete");
        mcp.fail_step(Parameters(FailStepReq {
            reason: "Fix the test.".into(),
        }))
        .await
        .expect("fail");
        let seen = seen.lock().expect("lock").clone();
        assert_eq!(seen[0].path, "/v1/tasks/01TASK/step/complete");
        assert_eq!(seen[1].path, "/v1/tasks/01TASK/step/fail");
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&seen[0].body).expect("json"),
            serde_json::json!({"reason": "The code is ready.", "merge_commit": "abc"})
        );
    }

    /// `no_change` reaches the route only where the agent sets it, so a
    /// plain completion keeps its old body.
    #[tokio::test]
    async fn complete_step_posts_no_change_only_where_it_is_set() {
        let (endpoint, seen) = recording_daemon().await;
        let mcp = server_at(
            McpSeat::Agent,
            Client::resolve(Some(&endpoint), None).with_session("01SESSION"),
        );
        mcp.complete_step(Parameters(CompleteStepReq {
            reason: "The work is on main in abc.".into(),
            merge_commit: None,
            no_change: Some(true),
        }))
        .await
        .expect("complete");
        let seen = seen.lock().expect("lock").clone();
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&seen[0].body).expect("json"),
            serde_json::json!({
                "reason": "The work is on main in abc.",
                "merge_commit": null,
                "no_change": true
            })
        );
    }

    /// The word that clears an *effort* travels as it was written — the
    /// daemon is what knows "default" runs the model at the CLI's own — while
    /// the same word as a model is refused here, where the agent that typed
    /// it reads the answer: a model is required, and there is nothing to
    /// clear one to.
    #[tokio::test]
    async fn an_edit_takes_default_for_the_effort_and_refuses_it_as_a_model() {
        let (endpoint, seen) = recording_daemon().await;
        orchestrator_at(&endpoint)
            .update_task(Parameters(UpdateTaskReq {
                task_id: "01TASK".into(),
                title: None,
                description: None,
                agents: Some(vec![AgentReq {
                    step: "review".into(),
                    skills: Some(vec!["code-review".into()]),
                    model: "codex-acp:gpt-5.6-luna".into(),
                    effort: Some("default".into()),
                    brief: None,
                }]),
                depends_on: None,
            }))
            .await
            .expect("edit the task");

        let seen = seen.lock().expect("lock").clone();
        assert_eq!(seen.len(), 1, "{seen:?}");
        assert_eq!(seen[0].method, "PATCH");
        assert_eq!(seen[0].path, "/v1/tasks/01TASK");
        let sent: serde_json::Value = serde_json::from_str(&seen[0].body).expect("json");
        assert_eq!(sent["title"], serde_json::Value::Null, "left alone");
        assert_eq!(
            sent["agents"],
            serde_json::json!([{
                "step": "review",
                "skills": ["code-review"],
                "model": "codex-acp:gpt-5.6-luna",
                "effort": "default",
                "brief": null,
            }])
        );

        let (endpoint, seen) = recording_daemon().await;
        let err = orchestrator_at(&endpoint)
            .update_task(Parameters(UpdateTaskReq {
                task_id: "01TASK".into(),
                title: None,
                description: None,
                agents: Some(vec![AgentReq {
                    step: "develop".into(),
                    skills: None,
                    model: "default".into(),
                    effort: None,
                    brief: None,
                }]),
                depends_on: None,
            }))
            .await
            .expect_err("default is no model");
        assert!(
            err.message.contains("a model is required"),
            "{}",
            err.message
        );
        assert!(err.message.contains("develop"), "{}", err.message);
        assert!(
            seen.lock().expect("lock").is_empty(),
            "nothing was sent for the daemon to refuse"
        );
    }

    /// `switch_session` moves a stuck or exhausted agent off its session, so
    /// it is the orchestrator's alone: a column's agent works its own task,
    /// with no session of another agent's to read off `get_task`.
    #[test]
    fn switch_session_is_offered_to_the_orchestrator_alone() {
        for (seat, offered) in [
            (McpSeat::Orchestrator, true),
            (McpSeat::Agent, false),
            (McpSeat::PullRequestReviewer, false),
        ] {
            let mcp = server_at(
                seat.clone(),
                Client::resolve(Some("http://127.0.0.1:1"), None),
            );
            assert_eq!(mcp.allows("switch_session"), offered, "{seat:?}");
        }
    }

    /// The pin named reaches the switch endpoint whole, keyed on the session
    /// id rather than on the task: a session is what runs an agent, and the
    /// one `get_task` names beside it is the one this call moves.
    #[tokio::test]
    async fn switch_session_posts_the_pin_to_the_switch_endpoint() {
        let (endpoint, seen) = recording_daemon().await;
        orchestrator_at(&endpoint)
            .switch_session(Parameters(SwitchSessionReq {
                session_id: "01SESSION2".into(),
                model: "codex-acp:gpt-5.6-sol".into(),
                effort: Some("high".into()),
            }))
            .await
            .expect("switch the session");

        let seen = seen.lock().expect("lock").clone();
        assert_eq!(seen.len(), 1, "{seen:?}");
        assert_eq!(seen[0].method, "POST");
        assert_eq!(seen[0].path, "/v1/sessions/01SESSION2/switch");
        let sent: serde_json::Value = serde_json::from_str(&seen[0].body).expect("json");
        assert_eq!(
            sent,
            serde_json::json!({"model": "codex-acp:gpt-5.6-sol", "effort": "high"})
        );
    }

    /// A model is required to run a session on, so `default` — the word that
    /// clears an *effort* — is refused here, the way `update_task` refuses it
    /// as a model.
    #[tokio::test]
    async fn switch_session_refuses_default_as_a_model() {
        let (endpoint, seen) = recording_daemon().await;
        let err = orchestrator_at(&endpoint)
            .switch_session(Parameters(SwitchSessionReq {
                session_id: "01SESSION2".into(),
                model: "default".into(),
                effort: None,
            }))
            .await
            .expect_err("default is no model");
        assert!(
            err.message.contains("a model is required"),
            "{}",
            err.message
        );
        assert!(
            seen.lock().expect("lock").is_empty(),
            "nothing was sent for the daemon to refuse"
        );
    }

    /// The catalog is what an orchestrator sizes a task from, so it reaches
    /// it whole — what each model is for, and every effort it takes with what
    /// that effort buys — and an agent narrows the answer rather than
    /// the question, since `GET /v1/models` takes no filter.
    #[tokio::test]
    async fn the_catalog_reaches_the_orchestrator_with_the_efforts_on_it() {
        const CATALOG: &str = r#"[
            {"id": "codex-acp:gpt-5.6-sol", "agent_id": "codex-acp",
             "description": "frontier", "rank": "frontier",
             "efforts": [
               {"id": "low", "description": "lighter reasoning", "default": false},
               {"id": "high", "description": "greater depth", "default": true},
               {"id": "xhigh", "description": "deeper still", "default": false}
             ]},
            {"id": "claude-agent-acp:claude-haiku-4-5", "agent_id": "claude-agent-acp",
             "description": "fast", "efforts": []}
        ]"#;
        for (filter, ids) in [
            (
                None,
                vec!["codex-acp:gpt-5.6-sol", "claude-agent-acp:claude-haiku-4-5"],
            ),
            (Some("codex-acp"), vec!["codex-acp:gpt-5.6-sol"]),
            (Some("opencode-acp"), vec![]),
        ] {
            let (endpoint, seen) = recording_daemon_answering(CATALOG).await;
            let answered = orchestrator_at(&endpoint)
                .list_models(Parameters(ListModelsReq {
                    host: None,
                    agent_id: filter.map(str::to_string),
                }))
                .await
                .expect("list the models");

            let seen = seen.lock().expect("lock").clone();
            assert_eq!(seen.len(), 1, "{seen:?}");
            assert_eq!(seen[0].method, "GET");
            assert_eq!(seen[0].path, "/v1/models");

            let ContentBlock::Text(text) = &answered.content[0] else {
                panic!("the catalog came back as something other than text");
            };
            let models: Vec<serde_json::Value> =
                serde_json::from_str(&text.text).expect("the catalog is json");
            assert_eq!(
                models.iter().map(|m| m["id"].clone()).collect::<Vec<_>>(),
                ids.iter()
                    .map(|id| serde_json::json!(id))
                    .collect::<Vec<_>>(),
                "filtered by {filter:?}"
            );
            if filter.is_none() {
                assert_eq!(models[0]["description"], serde_json::json!("frontier"));
                assert_eq!(
                    models[0]["efforts"]
                        .as_array()
                        .expect("the efforts")
                        .iter()
                        .map(|e| e["id"].clone())
                        .collect::<Vec<_>>(),
                    ["low", "high", "xhigh"].map(|id| serde_json::json!(id))
                );
                assert_eq!(models[0]["efforts"][1]["default"], serde_json::json!(true));
                assert_eq!(
                    models[0]["efforts"][1]["description"],
                    serde_json::json!("greater depth")
                );
                assert!(models[1].get("efforts").is_none());
            }
        }
    }

    /// One host that reports its stats and holds new work, and one of an
    /// older version that sends no stats.
    const LOADED_HOSTS: &str = r#"[
        {"name": "local", "kind": "local", "endpoint": "/run/a.sock", "status": "ready",
         "sync": {"state": "in_sync", "error": null, "missing_repositories": [], "skipped_permissions": 0},
         "stats": {"sampled_at": "2026-11-29T10:00:00Z", "cpu_percent": 37.4, "load_per_core": 0.4,
                   "cores": 8, "memory_used_percent": 92.3, "memory_total_bytes": 17179869184,
                   "memory_available_bytes": 1073741824, "swap_used_bytes": 0,
                   "disk_free_bytes": 128849018880, "disk_total_bytes": 536870912000},
         "pressure": {"level": "hold", "cpu": "ok", "load": "ok", "memory": "hold", "swap": "ok", "disk": "ok"},
         "held": true, "held_reason": "memory 92 %"},
        {"name": "old", "kind": "direct", "endpoint": "http://10.0.0.3:7676", "status": "ready",
         "sync": {"state": "in_sync", "error": null, "missing_repositories": [], "skipped_permissions": 0}}
    ]"#;

    /// A host reaches the orchestrator as its name, status, sync, stats,
    /// worst pressure level and hold, in the order the daemon lists them,
    /// and `list_models` with a host asks for that host's models.
    /// `move_task` posts the host to the move route, and answers the task's
    /// id, its new host and its status (hosts).
    #[tokio::test]
    async fn a_moved_task_answers_its_new_host() {
        let (endpoint, seen) = recording_daemon_answering(
            r#"{"id": "t1", "host": "far", "status": "pending", "title": "Moved"}"#,
        )
        .await;
        let answered = orchestrator_at(&endpoint)
            .move_task(Parameters(MoveTaskReq {
                task_id: "t1".into(),
                host: Some("far".into()),
            }))
            .await
            .expect("move the task");
        let seen = seen.lock().expect("lock");
        assert_eq!(seen[0].path, "/v1/tasks/t1/move");
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&seen[0].body).expect("json"),
            serde_json::json!({"host": "far"})
        );
        let ContentBlock::Text(text) = &answered.content[0] else {
            panic!("the move came back as something other than text");
        };
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&text.text).expect("json"),
            serde_json::json!({"id": "t1", "host": "far", "status": "pending"})
        );
    }

    #[tokio::test]
    async fn the_hosts_and_the_models_of_a_host_reach_the_orchestrator() {
        const HOSTS: &str = r#"[
            {"name": "local", "kind": "local", "endpoint": "/run/a.sock", "status": "ready",
             "sync": {"state": "in_sync", "error": null, "missing_repositories": [], "skipped_permissions": 0}},
            {"name": "far", "kind": "direct", "endpoint": "http://10.0.0.2:7676", "status": "down",
             "error": "no route",
             "sync": {"state": "pending", "error": null,
                      "missing_repositories": [{"name": "ariadne"}], "skipped_permissions": 0}}
        ]"#;
        let (endpoint, seen) = recording_daemon_answering(HOSTS).await;
        let answered = orchestrator_at(&endpoint)
            .list_hosts(Parameters(Empty {}))
            .await
            .expect("list the hosts");
        assert_eq!(seen.lock().expect("lock")[0].path, "/v1/hosts");
        let ContentBlock::Text(text) = &answered.content[0] else {
            panic!("the hosts came back as something other than text");
        };
        let hosts: serde_json::Value = serde_json::from_str(&text.text).expect("json");
        assert_eq!(hosts[0]["name"], "local");
        assert_eq!(
            hosts[0]["sync"]["missing_repositories"],
            serde_json::json!([])
        );
        assert_eq!(hosts[1]["name"], "far");
        assert_eq!(hosts[1]["status"], "down");
        assert_eq!(hosts[1]["sync"]["state"], "pending");
        assert_eq!(
            hosts[1]["sync"]["missing_repositories"],
            serde_json::json!([{"name": "ariadne"}])
        );
        assert!(hosts[1].get("endpoint").is_none());

        let (endpoint, _) = recording_daemon_answering(LOADED_HOSTS).await;
        let answered = orchestrator_at(&endpoint)
            .list_hosts(Parameters(Empty {}))
            .await
            .expect("list the loaded hosts");
        let ContentBlock::Text(text) = &answered.content[0] else {
            panic!("the hosts came back as something other than text");
        };
        let hosts: serde_json::Value = serde_json::from_str(&text.text).expect("json");
        assert_eq!(hosts[0]["pressure"], "hold");
        assert_eq!(hosts[0]["held"], true);
        assert_eq!(hosts[0]["held_reason"], "memory 92 %");
        assert_eq!(hosts[0]["stats"]["memory_used_percent"], 92.3);
        assert_eq!(hosts[0]["stats"]["cores"], 8);
        assert_eq!(hosts[1]["stats"], serde_json::Value::Null);
        assert_eq!(hosts[1]["pressure"], serde_json::Value::Null);
        assert_eq!(hosts[1]["held"], false);

        let (endpoint, seen) = recording_daemon_answering("[]").await;
        orchestrator_at(&endpoint)
            .list_models(Parameters(ListModelsReq {
                agent_id: None,
                host: Some("far".into()),
            }))
            .await
            .expect("list the models of a host");
        assert_eq!(seen.lock().expect("lock")[0].path, "/v1/hosts/far/models");
    }

    /// The rank the user gave a model reaches the orchestrator, and the tool
    /// says what a rank is.
    ///
    /// The rank is the only thing in the catalog about cost, so a staffing
    /// rule that reads it needs both halves: the value on every entry, and a
    /// description that names the two ends of the ladder. The description is
    /// short, so each ranked entry carries `rank_meaning`, the sentence of
    /// its rank, which says the rest.
    /// An unranked entry has no `rank` field, which is the orchestrator's
    /// cue to size that model from its description instead.
    #[tokio::test]
    async fn the_rank_of_each_model_reaches_the_orchestrator() {
        use ariadne_core::models::ModelRank;
        const CATALOG: &str = r#"[
            {"id": "codex-acp:gpt-5.6-sol", "agent_id": "codex-acp",
             "rank": "frontier", "efforts": []},
            {"id": "codex-acp:gpt-5.6-astra", "agent_id": "codex-acp",
             "rank": "flagship", "efforts": []},
            {"id": "codex-acp:gpt-5.6-mini", "agent_id": "codex-acp",
             "rank": "fast", "efforts": []},
            {"id": "opencode-acp:ollama/llama3", "agent_id": "opencode-acp",
             "rank": "local", "efforts": []},
            {"id": "claude-agent-acp:claude-haiku-4-5",
             "agent_id": "claude-agent-acp", "efforts": []}
        ]"#;
        let (endpoint, _) = recording_daemon_answering(CATALOG).await;
        let answered = orchestrator_at(&endpoint)
            .list_models(Parameters(ListModelsReq {
                agent_id: None,
                host: None,
            }))
            .await
            .expect("list the models");

        let ContentBlock::Text(text) = &answered.content[0] else {
            panic!("the catalog came back as something other than text");
        };
        let models: Vec<serde_json::Value> =
            serde_json::from_str(&text.text).expect("the catalog is json");
        assert_eq!(
            models
                .iter()
                .map(|m| m.get("rank").cloned())
                .collect::<Vec<_>>(),
            [
                Some(serde_json::json!("frontier")),
                Some(serde_json::json!("flagship")),
                Some(serde_json::json!("fast")),
                Some(serde_json::json!("local")),
                None,
            ]
        );
        // Each ranked entry says what its rank means, in the words of the
        // rank itself; an unranked one has neither field.
        assert_eq!(
            models
                .iter()
                .map(|m| m.get("rank_meaning").and_then(|meaning| meaning.as_str()))
                .collect::<Vec<_>>(),
            [
                Some(ModelRank::Frontier.meaning()),
                Some(ModelRank::Flagship.meaning()),
                Some(ModelRank::Fast.meaning()),
                Some(ModelRank::Local.meaning()),
                None,
            ]
        );
        assert!(ModelRank::Flagship.meaning().contains("hardest work only"));

        let tool = AriadneMcp::tool_router()
            .list_all()
            .into_iter()
            .find(|tool| tool.name == "list_models")
            .expect("the tool");
        let description = tool.description.expect("the description").to_string();
        for part in [
            "`rank`, from `fast` up to `flagship`, or `local`",
            "no rank, no field",
            "`rank_meaning`, the work that rank is for",
        ] {
            assert!(
                description.contains(part),
                "the description says nothing of \"{part}\": {description}"
            );
        }
    }

    async fn text_of(answered: CallToolResult) -> String {
        let ContentBlock::Text(text) = &answered.content[0] else {
            panic!("the result came back as something other than text");
        };
        text.text.clone()
    }

    /// Asserts that a result is compact JSON that holds `expected`. The key
    /// order depends on whether another crate turns on `preserve_order`, so
    /// the keys are compared as a value.
    fn assert_compact_json(text: &str, expected: &str) {
        let value: serde_json::Value = serde_json::from_str(text).expect("the result is JSON");
        assert_eq!(serde_json::to_string(&value).expect("write"), text);
        let expected: serde_json::Value = serde_json::from_str(expected).expect("JSON");
        assert_eq!(value, expected);
    }

    /// A result is one compact line, and a field that holds nothing is left
    /// out at every depth, while `false`, `0` and a string stay.
    #[tokio::test]
    async fn a_result_is_compact_and_drops_empty_fields_at_every_depth() {
        let answered = json_result(serde_json::json!({
            "a": null, "b": [], "c": {}, "d": false, "e": 0, "f": "",
            "g": {"h": null, "i": [], "j": 1, "k": [{"l": null, "m": "x"}]},
            "n": [null]
        }))
        .expect("a result");
        assert_eq!(
            text_of(answered).await,
            r#"{"d":false,"e":0,"f":"","g":{"j":1,"k":[{"m":"x"}]},"n":[null]}"#
        );
    }

    /// Each write on a task answers its `id`, `status` and `step` and
    /// nothing else; a goal write answers its `id` and `status`.
    #[tokio::test]
    async fn a_write_answers_a_short_acknowledgement() {
        const TASK: &str = r#"{"id":"01TASK","status":"in_progress","step":"review",
            "title":"T","description":"D","agents":[],"merge_commit":null}"#;
        let (endpoint, _) = recording_daemon_answering(TASK).await;
        let mcp = server_at(
            McpSeat::Agent,
            Client::resolve(Some(&endpoint), None).with_session("01SESSION"),
        );
        let done = mcp
            .complete_step(Parameters(CompleteStepReq {
                reason: "Done.".into(),
                merge_commit: None,
                no_change: None,
            }))
            .await
            .expect("complete");
        assert_eq!(
            text_of(done).await,
            r#"{"id":"01TASK","status":"in_progress","step":"review"}"#
        );

        const PULL: &str = r#"{"id":"01TASK","status":"in_progress","step":"pr",
            "pr_url":"https://example.test/pull/1","title":"T","agents":[]}"#;
        let (endpoint, _) = recording_daemon_answering(PULL).await;
        let mcp = server_at(
            McpSeat::Agent,
            Client::resolve(Some(&endpoint), None).with_session("01SESSION"),
        );
        let opened = mcp
            .open_pull_request(Parameters(OpenPullRequestReq {
                title: "T".into(),
                body: "B".into(),
            }))
            .await
            .expect("open");
        assert_compact_json(
            &text_of(opened).await,
            r#"{"id":"01TASK","pr_url":"https://example.test/pull/1","status":"in_progress","step":"pr"}"#,
        );

        const GOAL: &str = r#"{"id":"01GOAL","status":"active","title":"G","steps":[]}"#;
        let (endpoint, _) = recording_daemon_answering(GOAL).await;
        let completed = orchestrator_at(&endpoint)
            .complete_goal(Parameters(Empty {}))
            .await
            .expect("complete");
        assert_eq!(
            text_of(completed).await,
            r#"{"id":"01GOAL","status":"active"}"#
        );
    }

    /// `create_task` answers the task's standing, the host it was placed on
    /// and what each agent was staffed with.
    #[tokio::test]
    async fn a_created_task_answers_its_standing_and_its_staffing() {
        const TASK: &str = r#"{"id":"01TASK","status":"pending","step":null,"title":"T","host":"far",
            "agents":[{"id":"01A","step":"develop","model":"codex-acp:m","effort":null,
            "brief":null,"skills":["coding"]}]}"#;
        let (endpoint, _) = recording_daemon_answering(TASK).await;
        let created = orchestrator_at(&endpoint)
            .create_task(Parameters(CreateTaskReq {
                title: "T".into(),
                description: "D".into(),
                repo_id: None,
                agents: vec![AgentReq {
                    step: "develop".into(),
                    skills: None,
                    model: "codex-acp:m".into(),
                    effort: None,
                    brief: None,
                }],
                depends_on: None,
                host: None,
            }))
            .await
            .expect("create");
        assert_compact_json(
            &text_of(created).await,
            r#"{"agents":[{"model":"codex-acp:m","skills":["coding"],"step":"develop"}],"host":"far","id":"01TASK","status":"pending"}"#,
        );

        // A task whose host the daemon has still to choose names none.
        let waiting = TASK.replace(r#""host":"far""#, r#""host":"local","host_pending":true"#);
        let (endpoint, _) = recording_daemon_answering(waiting.leak()).await;
        let created = orchestrator_at(&endpoint)
            .create_task(Parameters(CreateTaskReq {
                title: "T".into(),
                description: "D".into(),
                repo_id: None,
                agents: vec![AgentReq {
                    step: "develop".into(),
                    skills: None,
                    model: "codex-acp:m".into(),
                    effort: None,
                    brief: None,
                }],
                depends_on: None,
                host: None,
            }))
            .await
            .expect("create");
        assert!(!text_of(created).await.contains("local"));
    }

    /// Every other write on a task answers its `id`, `status` and `step`
    /// alone, and `update_task` adds the staffing; `complete_goal` answers
    /// the goal's `id` and `status`.
    #[tokio::test]
    async fn every_other_write_answers_a_short_acknowledgement() {
        const TASK: &str = r#"{"id":"01TASK","status":"failed","step":"develop",
            "title":"T","reason":"R","agents":[{"id":"01A","step":"develop",
            "model":"codex-acp:m","effort":"high","brief":null,"skills":["coding"]}]}"#;
        const ACK: &str = r#"{"id":"01TASK","status":"failed","step":"develop"}"#;

        let (endpoint, _) = recording_daemon_answering(TASK).await;
        let agent = server_at(
            McpSeat::Agent,
            Client::resolve(Some(&endpoint), None).with_session("01SESSION"),
        );
        let failed_step = agent
            .fail_step(Parameters(FailStepReq {
                reason: "Fix it.".into(),
            }))
            .await
            .expect("fail the step");
        assert_eq!(text_of(failed_step).await, ACK);
        let failed_task = agent
            .fail_task(Parameters(FailTaskReq {
                reason: "Cannot.".into(),
            }))
            .await
            .expect("fail the task");
        assert_eq!(text_of(failed_task).await, ACK);

        let orchestrator = orchestrator_at(&endpoint);
        let retried = orchestrator
            .retry_task(Parameters(TaskId {
                task_id: "01TASK".into(),
            }))
            .await
            .expect("retry");
        assert_eq!(text_of(retried).await, ACK);
        let cancelled = orchestrator
            .cancel_task(Parameters(TaskId {
                task_id: "01TASK".into(),
            }))
            .await
            .expect("cancel");
        assert_eq!(text_of(cancelled).await, ACK);

        let updated = orchestrator
            .update_task(Parameters(UpdateTaskReq {
                task_id: "01TASK".into(),
                title: Some("T".into()),
                description: None,
                agents: None,
                depends_on: None,
            }))
            .await
            .expect("update");
        assert_compact_json(
            &text_of(updated).await,
            r#"{"agents":[{"effort":"high","model":"codex-acp:m","skills":["coding"],"step":"develop"}],"id":"01TASK","status":"failed","step":"develop"}"#,
        );

        const GOAL: &str = r#"{"id":"01GOAL","status":"completed","title":"G","steps":[]}"#;
        let (endpoint, _) = recording_daemon_answering(GOAL).await;
        let completed = orchestrator_at(&endpoint)
            .complete_goal(Parameters(Empty {}))
            .await
            .expect("complete the goal");
        assert_eq!(
            text_of(completed).await,
            r#"{"id":"01GOAL","status":"completed"}"#
        );
    }
}
