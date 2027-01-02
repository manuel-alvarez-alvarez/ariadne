//! `ariadne task ...`

pub(super) mod edit;

use std::collections::HashMap;

use anyhow::Result;
use clap::Subcommand;
use serde_json::json;

use ariadne_api::goals::GoalDto;
use ariadne_api::stream::EventStreamQuery;
use ariadne_api::tasks::{
    AgentAssignment, ApproveStepRequest, CreateStandaloneTaskRequest, CreateTaskRequest,
    LOCAL_HOST, MoveTaskRequest, SendBackRequest, SubtaskCountDto, TaskDto, TaskListQuery,
    TaskRowDto, TaskTransitionDto,
};
use ariadne_api::usage::TokenUsageDto;
use ariadne_api::workflows::WorkflowStepDto;
use ariadne_client::{Client, ClientError, SseEvent};
use ariadne_core::models::ModelRank;
use ariadne_core::{TaskStatus, TaskWait};
use http::StatusCode;

use super::follow;
use super::resolve::{self, Kind};
use super::{Subject, agent_label, agent_pin_label, confirm, one_of, query_path};
use crate::cli::values::Spelling;
use crate::error::Failure;
use crate::output::listing::Listing;
use crate::output::{
    Column, Format, Kv, UNCAPPED, View, age, col, dash, empty_state, local_time, moment,
    ok_id_line, pager, print, print_json, print_kv, print_list, spend_cell, status_line, style,
    usage_block, view, yes_no,
};
use ariadne_console::Since;

use crate::commands::transcript::Filters;
use edit::{Edits, parse_agent_slot, parse_create_agent_slot, resolve_repo, update_request};

/// Columns of `task ls`. Titles and branches are the long ones: a task whose
/// title runs to a paragraph would otherwise push the status off-screen.
///
/// `pr` says whether the task has been published yet rather than where: a
/// table is for scanning, and `task inspect` and `--format json` carry the
/// link itself.
///
/// What the task is and where it got to are what an 80-column terminal is
/// left with; the branch goes first, since it is the title again in
/// kebab-case, and the spend last of the droppable ones.
const LS: &[Column] = &[
    col("id", UNCAPPED).id(),
    col("title", 48).title(),
    col("status", UNCAPPED).status(),
    col("step", UNCAPPED).rank(5),
    col("age", UNCAPPED).rank(4),
    col("stalled", UNCAPPED).rank(3),
    col("pr", UNCAPPED).rank(2),
    col("tokens", UNCAPPED).rank(1),
    col("branch", 40).rank(0),
];

/// The columns of `task ls` when one task of the list runs on another host,
/// or has no host yet:
/// [`LS`] with `HOST` after the title, which names the host of each task.
const LS_HOST: &[Column] = &[
    col("id", UNCAPPED).id(),
    col("title", 48).title(),
    col("host", UNCAPPED).rank(5),
    col("status", UNCAPPED).status(),
    col("step", UNCAPPED).rank(5),
    col("age", UNCAPPED).rank(4),
    col("stalled", UNCAPPED).rank(3),
    col("pr", UNCAPPED).rank(2),
    col("tokens", UNCAPPED).rank(1),
    col("branch", 40).rank(0),
];

/// Where a continuation line of `task inspect` starts: [`print_kv`] pads its
/// keys to the longest one — `pull request` — and then two spaces, and a
/// block that spills over several lines lines them all up under the first.
const INDENT: &str = "\n              ";

/// Columns of `task history`. `time` is when each transition happened rather
/// than how long ago, since a run of them is read as a sequence and the exact
/// times are what line one up against the daemon's own log; `from` and `to`
/// carry the same colour and glyph a status cell always does.
const HISTORY: &[Column] = &[
    col("time", UNCAPPED),
    col("from", UNCAPPED).status(),
    col("from step", UNCAPPED).rank(2),
    col("to", UNCAPPED).status(),
    col("to step", UNCAPPED).rank(2),
    col("actor", UNCAPPED).rank(1),
    col("reason", 60).rank(0),
];

/// What `task create --help` ends with.
const CREATE_EXAMPLES: &str = "\
Examples:
  ariadne task create <goal-id> --title \"Add the rate limiter middleware\" \\
      --agent develop:coding,testing=claude-acp:claude-sonnet-5 \\
      --agent review=codex-acp:gpt-5.6-luna

  # after another task, reasoned deeply on the develop column
  ariadne task create <goal-id> --title \"Wire it up\" --depends-on <task-id> \\
      --agent develop=codex-acp:gpt-5.6-sol@xhigh \\
      --agent review=claude-acp:claude-opus-5@high

  # no goal: a task of its own, in a repository, on a workflow of your choice
  ariadne task create --title \"Fix the flaky test\" --repo ~/projects/api \\
      --workflow default --agent develop=codex-acp:gpt-5.6-sol \\
      --agent review=claude-acp:claude-opus-5

  # no goal: on a branch other than the repository's base
  ariadne task create --title \"Backport the fix\" --repo ~/projects/api \\
      --base release/2.1 --agent :coding=claude-acp:claude-sonnet-5

  # no goal and no workflow: one agent does it all, and on a ready host
  ariadne task create --title \"Bump the lockfile\" --repo ~/projects/api \\
      --agent :coding=claude-acp:claude-sonnet-5 --host build

  # a subtask of a task that is on a fan-out step, after another subtask
  ariadne task create --parent <task-id> --title \"Add the search index\" \\
      --depends-on <subtask-id> --agent develop=codex-acp:gpt-5.6-sol \\
      --agent review=claude-acp:claude-opus-5
";

/// What `task update --help` ends with.
const UPDATE_EXAMPLES: &str = "\
Examples:
  ariadne task update <task-id> --title \"Add the rate limiter middleware\"
  ariadne task update <task-id> --agent develop=claude-acp:claude-opus-5@xhigh \\
      --agent review=codex-acp:gpt-5.6-luna
  ariadne task update <task-id> --clear-depends-on     # free it to start now
";

#[derive(Subcommand)]
pub(crate) enum TaskCommand {
    /// Create a task, in a goal or on its own
    ///
    /// What the orchestrator does through its MCP tools, from the terminal: the
    /// task starts out `pending` and is picked up once the tasks it depends on
    /// have finished. A goal in planning refuses it: its tasks come from its
    /// plan document. Prints the new task id.
    ///
    /// With no goal, the task is its own: `--repo` is required, `--workflow`
    /// is optional, `--host` names the ready host it runs on (this machine
    /// when left out) and `--depends-on` is refused.
    ///
    /// With `--parent`, the task is a subtask of that task. It needs
    /// `--title`, and takes one `--agent` for each step of the subflow. The
    /// parent gives the repository, the workflow and the branch, so `--repo`,
    /// `--workflow` and `--base` are refused. `--depends-on` names other
    /// subtasks of the same parent.
    #[command(after_help = CREATE_EXAMPLES)]
    Create {
        /// Goal id the task belongs to; leave it out for a task of its own
        #[arg(requires = "title", add = clap_complete::engine::ArgValueCandidates::new(crate::complete::goal_ids))]
        goal: Option<String>,
        /// Short task title. Required with a goal. Otherwise, omit it to use the description.
        #[arg(long)]
        title: Option<String>,
        /// Task description: the brief every column's agent works from
        #[arg(short = 'd', long, default_value = "", hide_default_value = true)]
        description: String,
        /// One workflow column's staffing: the column id, then optionally
        /// `:SKILLS` — comma-separated; empty means the column's own — then
        /// `=MODEL`, the agent and model it runs on, required, and optionally
        /// `@EFFORT` to say how deeply it reasons there
        /// (`--agent review:code-review=codex-acp:gpt-5.6-luna@high`).
        /// Repeatable, one per column of the goal's (or `--workflow`'s)
        /// workflow. A task with no goal and no workflow takes exactly one,
        /// with no column: `--agent =MODEL` or `--agent :SKILLS=MODEL@EFFORT`
        #[arg(long = "agent", required = true, value_name = "[STEP][:SKILLS]=MODEL[@EFFORT]", value_parser = parse_create_agent_slot)]
        agents: Vec<AgentAssignment>,
        /// With no goal, the workflow the task runs; left out, it has none
        #[arg(long)]
        workflow: Option<String>,
        /// Id of a task that must finish before this one starts; repeatable
        #[arg(long = "depends-on", add = clap_complete::engine::ArgValueCandidates::new(crate::complete::task_ids))]
        depends_on: Vec<String>,
        /// Which repository the task works in, by id or by its registered
        /// path. With a goal, defaults to its repository. Otherwise required
        #[arg(long, add = clap_complete::engine::ArgValueCandidates::new(crate::complete::goal_repository))]
        repo: Option<String>,
        /// With no goal, the branch the task starts from and lands on,
        /// default: the repository's base branch. A task of a goal uses the
        /// base of its goal
        #[arg(long, value_name = "BRANCH")]
        base: Option<String>,
        /// Id of the task that this one is a subtask of. That task is on a
        /// fan-out step
        #[arg(long, conflicts_with = "goal", add = clap_complete::engine::ArgValueCandidates::new(crate::complete::task_ids))]
        parent: Option<String>,
        /// The fan-out step of the parent that the subtask belongs to,
        /// default: the step that the parent is on
        #[arg(long, value_name = "STEP", requires = "parent")]
        parent_step: Option<String>,
    },
    /// Edit a task that has not started, or failed
    ///
    /// Title, description, staffing and dependencies, while the task is
    /// pending, ready or failed — once an agent is on it the daemon refuses
    /// the edit. Every flag left out keeps what the task already has;
    /// `--agent` and `--depends-on` replace the whole list they name.
    #[command(after_help = UPDATE_EXAMPLES)]
    Update {
        /// Task id
        #[arg(add = clap_complete::engine::ArgValueCandidates::new(crate::complete::task_ids))]
        id: String,
        /// New title
        #[arg(long)]
        title: Option<String>,
        /// New description
        #[arg(short = 'd', long)]
        description: Option<String>,
        /// Every workflow column's staffing, replaced whole: the same
        /// `STEP[:SKILLS]=MODEL[@EFFORT]` form `task create --agent` takes;
        /// repeatable, one per column. The way to staff a column a task
        /// lacks before it is retried
        #[arg(long = "agent", value_name = "STEP[:SKILLS]=MODEL[@EFFORT]", value_parser = parse_agent_slot)]
        agents: Vec<AgentAssignment>,
        /// Id of a task that must finish first; repeatable, and replaces the
        /// task's dependencies rather than adding to them
        #[arg(long = "depends-on", conflicts_with = "clear_depends_on", add = clap_complete::engine::ArgValueCandidates::new(crate::complete::task_ids))]
        depends_on: Vec<String>,
        /// Drop every dependency, leaving the task free to start
        #[arg(long)]
        clear_depends_on: bool,
    },
    /// List tasks: the unfinished ones, newest first (--all includes the rest)
    Ls {
        /// Filter by goal id
        #[arg(long, add = clap_complete::engine::ArgValueCandidates::new(crate::complete::goal_ids))]
        goal: Option<String>,
        /// List only the tasks that have no goal
        #[arg(long, conflicts_with = "goal")]
        no_goal: bool,
        /// Filter by status; repeatable and comma-separated, and a task in
        /// any of the named statuses is listed. Names the statuses precisely,
        /// so it replaces the unfinished/finished split --all makes
        #[arg(long = "status", value_parser = Spelling::<TaskStatus>::new(), value_delimiter = ',')]
        statuses: Vec<TaskStatus>,
        /// Include finished tasks (finished/cancelled/failed), not just the
        /// ones still going; nothing to add once --status names one
        #[arg(short, long)]
        all: bool,
        /// Narrow to tasks whose current workflow column is this one
        #[arg(long)]
        step: Option<String>,
        /// List this task and each subtask below it
        #[arg(long, add = clap_complete::engine::ArgValueCandidates::new(crate::complete::task_ids))]
        tree: Option<String>,
        /// List only the subtasks of this task
        #[arg(long, add = clap_complete::engine::ArgValueCandidates::new(crate::complete::task_ids))]
        parent: Option<String>,
        /// List only the tasks that have no parent
        #[arg(long, conflicts_with = "parent")]
        top: bool,
        /// Redraw the table whenever a task changes, until Ctrl-C
        #[arg(long)]
        watch: bool,
    },
    /// Show a task
    Inspect {
        /// Task id
        #[arg(add = clap_complete::engine::ArgValueCandidates::new(crate::complete::task_ids))]
        id: String,
    },
    /// Show a task's transition history
    History {
        /// Task id
        #[arg(add = clap_complete::engine::ArgValueCandidates::new(crate::complete::task_ids))]
        id: String,
    },
    /// Cancel a task
    Cancel {
        /// Task id
        #[arg(add = clap_complete::engine::ArgValueCandidates::new(crate::complete::cancellable_task_ids))]
        id: String,
        /// Do not ask for confirmation
        #[arg(short, long)]
        yes: bool,
    },
    /// Retry a failed task
    Retry {
        /// Task id
        #[arg(add = clap_complete::engine::ArgValueCandidates::new(crate::complete::retryable_task_ids))]
        id: String,
    },
    /// Approve the step that a task waits on
    ///
    /// The task moves to its next step, or finishes from its last one. Prints
    /// the task id and the new step.
    Approve {
        /// Task id
        #[arg(add = clap_complete::engine::ArgValueCandidates::new(crate::complete::approvable_task_ids))]
        id: String,
        /// What the agent of the next step reads after the report
        #[arg(long, value_name = "TEXT")]
        note: Option<String>,
    },
    /// Send back the step that a task waits on, with a note for its agent
    ///
    /// The task moves to the nearest step above, as a failure of the step
    /// does. The first step runs again itself. Prints the task id and the new
    /// step.
    SendBack {
        /// Task id
        #[arg(add = clap_complete::engine::ArgValueCandidates::new(crate::complete::approvable_task_ids))]
        id: String,
        /// What the agent that gets the work must change
        #[arg(long, value_name = "TEXT", value_parser = nonblank)]
        note: String,
    },
    /// Delete a task that ended, with every session that ran it
    ///
    /// Only a failed, finished or cancelled task can go: `task cancel` ends
    /// any other first. Its branch and its worktree stay on disk.
    Rm {
        /// Task id
        #[arg(add = clap_complete::engine::ArgValueCandidates::new(crate::complete::deletable_task_ids))]
        id: String,
        /// Do not ask for confirmation
        #[arg(short, long)]
        yes: bool,
    },
    /// Move a task with no running agent to another host
    ///
    /// The task keeps its id, branch, agents and dependencies; its column
    /// starts afresh on the new host. With `--to`, the task goes to that host
    /// (`local` or a ready host of `ariadne host ls`); left out, the daemon
    /// picks the best eligible host. Prints the task id and its new host.
    Move {
        /// Task id
        #[arg(add = clap_complete::engine::ArgValueCandidates::new(crate::complete::task_ids))]
        id: String,
        /// Host to move the task to; left out, the daemon picks one
        #[arg(long, add = clap_complete::engine::ArgValueCandidates::new(crate::complete::target_host_names))]
        to: Option<String>,
    },
    /// Show the diff of the task branch against its base
    Diff {
        /// Task id
        #[arg(add = clap_complete::engine::ArgValueCandidates::new(crate::complete::task_ids))]
        id: String,
    },
    /// Attach to the console of the task's agent
    Attach {
        /// Task id
        #[arg(add = clap_complete::engine::ArgValueCandidates::new(crate::complete::task_ids))]
        id: String,
        /// Which seat's session: agent (default), the agent of the task's
        /// current column
        #[arg(long, conflicts_with = "step", value_parser = Spelling::<ariadne_core::Seat>::new())]
        seat: Option<ariadne_core::Seat>,
        /// Workflow column id, or the id of a member of a parallel step; with
        /// none, the task's current column
        #[arg(long)]
        step: Option<String>,
    },
    /// Show the transcript of the task's agent
    Logs {
        /// Task id
        #[arg(add = clap_complete::engine::ArgValueCandidates::new(crate::complete::task_ids))]
        id: String,
        /// Which seat's session: agent (default), the agent of the task's
        /// current column
        #[arg(long, value_parser = Spelling::<ariadne_core::Seat>::new())]
        seat: Option<ariadne_core::Seat>,
        /// Keep printing output until the session ends
        #[arg(short, long)]
        follow: bool,
        /// Print each step of a turn under it
        #[arg(long)]
        steps: bool,
        /// Print only the last N turns
        #[arg(long, value_name = "N")]
        tail: Option<usize>,
        /// Print turns and steps at or after an RFC 3339 time, or from a duration ago
        #[arg(long, value_name = "TIME")]
        since: Option<Since>,
        /// Print only steps of this kind; repeatable
        #[arg(id = "kind", long = "kind", add = clap_complete::engine::ArgValueCandidates::new(crate::complete::transcript_kinds))]
        kinds: Vec<String>,
    },
}

pub(crate) async fn run(
    client: &Client,
    cmd: TaskCommand,
    host: Option<&str>,
    format: Format,
) -> Result<()> {
    match cmd {
        TaskCommand::Create {
            goal,
            title,
            description,
            agents,
            workflow,
            depends_on,
            repo,
            base,
            parent,
            parent_step,
        } => {
            let t: TaskDto = match goal {
                Some(goal) => {
                    let title = title
                        .filter(|title| !title.trim().is_empty())
                        .ok_or_else(|| Failure::usage("a task in a goal needs --title").err())?;
                    if workflow.is_some() {
                        return Err(Failure::usage(
                            "--workflow is for a task with no goal; a goal's tasks run its workflow",
                        )
                        .err());
                    }
                    if base.is_some() {
                        return Err(Failure::usage(
                            "--base is for a task with no goal; a task of a goal uses the base of its goal",
                        )
                        .err());
                    }
                    if agents.iter().any(|a| a.step.is_none()) {
                        return Err(Failure::usage(
                            "every --agent of a goal's task names its column: STEP[:SKILLS]=MODEL",
                        )
                        .err());
                    }
                    let goal = resolve::id(client, Kind::Goal, &goal).await?;
                    let depends_on = resolve::ids(client, Kind::Task, &depends_on).await?;
                    let repo_id = match repo {
                        Some(spec) => Some(resolve_repo(client, &goal, &spec).await?),
                        None => None,
                    };
                    client
                        .post_json(
                            &format!("/v1/goals/{goal}/tasks"),
                            &CreateTaskRequest {
                                title,
                                description,
                                repo_id,
                                agents,
                                depends_on,
                                host: None,
                                origin_task_id: None,
                            },
                        )
                        .await?
                }
                None => {
                    let body = match parent {
                        Some(parent) => {
                            let body = subtask_request(
                                title,
                                description,
                                agents,
                                FromParent {
                                    repo: repo.is_some(),
                                    workflow: workflow.is_some(),
                                    base: base.is_some(),
                                },
                                host,
                            )?;
                            let parent = resolve::id(client, Kind::Task, &parent).await?;
                            let depends_on = resolve::ids(client, Kind::Task, &depends_on).await?;
                            CreateStandaloneTaskRequest {
                                parent_id: Some(parent),
                                parent_step,
                                depends_on,
                                ..body
                            }
                        }
                        None => {
                            let body = standalone_request(
                                title,
                                description,
                                agents,
                                workflow,
                                &depends_on,
                                repo,
                                host,
                            )?;
                            let typed = body.repo_id.as_deref().unwrap_or_default();
                            let repo_id = super::goal::resolve_repository(client, typed).await?;
                            CreateStandaloneTaskRequest {
                                repo_id: Some(repo_id),
                                base_branch: base,
                                ..body
                            }
                        }
                    };
                    client.post_json("/v1/tasks", &body).await?
                }
            };
            print(format, &t, || {
                outln!(
                    "{}",
                    ok_id_line(view().color, view().quiet, "created", &t.id)
                )
            })?;
        }
        TaskCommand::Update {
            id,
            title,
            description,
            agents,
            depends_on,
            clear_depends_on,
        } => {
            let id = resolve::id(client, Kind::Task, &id).await?;
            let depends_on = resolve::ids(client, Kind::Task, &depends_on).await?;
            let body = update_request(Edits {
                title,
                description,
                agents,
                depends_on,
                clear_depends_on,
            })?;
            let t: TaskDto = client.patch_json(&task_path(&id), &body).await?;
            print(format, &t, || {
                outln!(
                    "{}",
                    ok_id_line(view().color, view().quiet, "updated", &t.id)
                )
            })?;
        }
        TaskCommand::Ls {
            goal,
            no_goal,
            statuses,
            all,
            step,
            tree,
            parent,
            top,
            watch,
        } => {
            let scope = Scope {
                goal,
                no_goal,
                tree,
                parent,
                top,
            };
            ls(client, scope, statuses, all, step, watch, format).await?
        }
        TaskCommand::Inspect { id } => {
            let id = resolve::id(client, Kind::Task, &id).await?;
            let t: TaskDto = client.get_json(&task_path(&id)).await?;
            // The goal carries the columns the task runs through, titles and
            // all; the task alone names only the id of the one it is in.
            let goal: Option<GoalDto> = if t.execution_context.is_none() && t.goal_id.is_some() {
                Some(
                    client
                        .get_json(&format!(
                            "/v1/goals/{}",
                            t.goal_id.as_deref().unwrap_or_default()
                        ))
                        .await?,
                )
            } else {
                None
            };
            // The parent and the subtasks are lines of the block only: the
            // JSON is the task as the daemon gave it.
            let (parent, subtasks) = match format {
                Format::Table => (parent_of(client, &t).await?, subtasks_of(client, &t).await?),
                Format::Json => (None, Vec::new()),
            };
            print(format, &t, || {
                print_kv(&tree_pairs(
                    inspect_pairs(&t, goal.as_ref()),
                    &t,
                    parent.as_ref(),
                    &subtasks,
                ))
            })?;
        }
        TaskCommand::History { id } => {
            let id = resolve::id(client, Kind::Task, &id).await?;
            let rows: Vec<TaskTransitionDto> = client
                .get_json(&format!("/v1/tasks/{id}/transitions"))
                .await?;
            print_list(format, &rows, HISTORY, history_row, "no transitions yet")?;
        }
        TaskCommand::Cancel { id, yes } => {
            let id = resolve::id(client, Kind::Task, &id).await?;
            let t: TaskDto = client.get_json(&task_path(&id)).await?;
            let subject = Subject::new("task", &t.title, &t.id);
            // The question is the only reader of the count.
            let open = match yes {
                true => 0,
                false => open_subtasks(client, &t).await?,
            };
            confirm(
                "cancel",
                &subject,
                &cancel_question(&t, &subject, open),
                yes,
            )?;
            let t: TaskDto = client.post_empty(&format!("/v1/tasks/{id}/cancel")).await?;
            print_status(&t, format)?;
        }
        TaskCommand::Retry { id } => {
            let id = resolve::id(client, Kind::Task, &id).await?;
            let t: TaskDto = client.post_empty(&format!("/v1/tasks/{id}/retry")).await?;
            print_status(&t, format)?;
        }
        TaskCommand::Approve { id, note } => {
            let id = resolve::id(client, Kind::Task, &id).await?;
            let body = ApproveStepRequest { note };
            let t: TaskDto = client
                .post_json(&format!("/v1/tasks/{id}/approve"), &body)
                .await?;
            print(format, &t, || outln!("{}", moved_line(&t, view())))?;
        }
        TaskCommand::SendBack { id, note } => {
            let id = resolve::id(client, Kind::Task, &id).await?;
            let t: TaskDto = client
                .post_json(
                    &format!("/v1/tasks/{id}/send-back"),
                    &SendBackRequest { note },
                )
                .await?;
            print(format, &t, || outln!("{}", moved_line(&t, view())))?;
        }
        TaskCommand::Rm { id, yes } => {
            let id = resolve::id(client, Kind::Task, &id).await?;
            let t: TaskDto = client.get_json(&task_path(&id)).await?;
            // The daemon decides this too; asking here turns its refusal into
            // the command that unblocks it.
            if !t.status.is_terminal() && t.status != TaskStatus::Failed {
                return Err(
                    Failure::conflict(format!("task {id} is {}", t.status.as_str()))
                        .hint(format!("cancel it first: ariadne task cancel {id}"))
                        .err(),
                );
            }
            let subject = Subject::new("task", &t.title, &t.id);
            let question = format!("Delete task {} and its sessions?", subject.named());
            confirm("delete", &subject, &question, yes)?;
            client
                .send_no_content::<()>(http::Method::DELETE, &task_path(&id), None)
                .await?;
            print(format, &json!({"task": id, "deleted": true}), || {
                outln!("{}", ok_id_line(view().color, view().quiet, "deleted", &id))
            })?;
        }
        TaskCommand::Move { id, to } => {
            let id = resolve::id(client, Kind::Task, &id).await?;
            let t: TaskDto = client
                .post_json(
                    &format!("/v1/tasks/{id}/move"),
                    &MoveTaskRequest { host: to },
                )
                .await
                .map_err(move_refusal)?;
            print(format, &t, || {
                if view().quiet {
                    outln!("{}", t.id)
                } else {
                    outln!(
                        "{} {}",
                        ok_id_line(view().color, view().quiet, "moved", &t.id),
                        t.host
                    )
                }
            })?;
        }
        TaskCommand::Diff { id } => {
            let id = resolve::id(client, Kind::Task, &id).await?;
            let diff = client.get_text(&format!("/v1/tasks/{id}/diff")).await?;
            match format {
                // A diff is text, not a document; json mode still has to be
                // parseable, so it travels as one.
                Format::Json => print_json(&json!({"task_id": id, "diff": diff}))?,
                // On a terminal: coloured, and through the pager, since a
                // review-sized diff is not something one reads by scrolling
                // back. In a pipe: the bytes the daemon sent, so `task diff |
                // git apply` still works.
                Format::Table => pager::page(&pager::diff(&diff, view().color))?,
            }
        }
        TaskCommand::Attach { id, seat, step } => {
            let id = resolve::id(client, Kind::Task, &id).await?;
            match (step, seat) {
                (Some(step), _) => crate::commands::attach::attach_step(client, &id, &step).await?,
                (None, Some(seat)) => {
                    crate::commands::attach::attach(client, &id, Some(seat)).await?
                }
                // Neither flag: the task's own current column says which
                // agent's session that is — a pending task with no column
                // yet falls through to the plain seat-based lookup, which
                // reports the same "nothing to attach to" it always did. A
                // parallel step has no agent of its own, and the lookup picks
                // one of its members.
                (None, None) => {
                    let t: TaskDto = client.get_json(&task_path(&id)).await?;
                    match t.step {
                        Some(step) if t.members.is_empty() => {
                            crate::commands::attach::attach_step(client, &id, &step).await?
                        }
                        _ => crate::commands::attach::attach(client, &id, None).await?,
                    }
                }
            }
        }
        TaskCommand::Logs {
            id,
            seat,
            follow,
            steps,
            tail,
            since,
            kinds,
        } => {
            let id = resolve::id(client, Kind::Task, &id).await?;
            let session = crate::commands::attach::resolve_live(client, &id, seat).await?;
            crate::commands::console::logs(
                client,
                &session.id,
                follow,
                steps,
                Filters { tail, since, kinds },
                format,
            )
            .await?;
        }
    }
    Ok(())
}

/// The body of `POST /v1/tasks`, checked the way the daemon will, so the
/// refusal comes before a round trip. `repo_id` still holds what was typed.
fn standalone_request(
    title: Option<String>,
    description: String,
    agents: Vec<AgentAssignment>,
    workflow: Option<String>,
    depends_on: &[String],
    repo: Option<String>,
    host: Option<&str>,
) -> Result<CreateStandaloneTaskRequest> {
    if !depends_on.is_empty() {
        return Err(Failure::usage(
            "--depends-on needs a goal: a task with no goal has no other task to wait for",
        )
        .err());
    }
    let Some(repo_id) = repo else {
        return Err(Failure::usage("a task with no goal needs --repo")
            .hint("ariadne repo ls lists the registered repositories")
            .err());
    };
    match &workflow {
        Some(_) if agents.iter().any(|a| a.step.is_none()) => {
            return Err(Failure::usage(
                "with --workflow, every --agent names its column: STEP[:SKILLS]=MODEL",
            )
            .err());
        }
        None if agents.len() != 1 || agents[0].step.is_some() => {
            return Err(Failure::usage(
                "with no --workflow, the task takes exactly one --agent and no column: =MODEL or :SKILLS=MODEL",
            )
            .err());
        }
        _ => {}
    }
    Ok(CreateStandaloneTaskRequest {
        title,
        description,
        repo_id: Some(repo_id),
        parent_id: None,
        parent_step: None,
        depends_on: Vec::new(),
        workflow,
        agents,
        host: host.filter(|h| *h != "local").map(str::to_owned),
        base_branch: None,
    })
}

/// Which flags the user gave of those that a subtask takes from its parent.
struct FromParent {
    repo: bool,
    workflow: bool,
    base: bool,
}

/// The body of `POST /v1/tasks` for a subtask, checked before a round trip.
/// The caller adds the ids: the parent, its step and the dependencies.
fn subtask_request(
    title: Option<String>,
    description: String,
    agents: Vec<AgentAssignment>,
    given: FromParent,
    host: Option<&str>,
) -> Result<CreateStandaloneTaskRequest> {
    let refused = [
        (
            given.repo,
            "--repo is not for a subtask: it works in the repository of its parent",
        ),
        (
            given.workflow,
            "--workflow is not for a subtask: it runs the subflow of the step of its parent",
        ),
        (
            given.base,
            "--base is not for a subtask: a subtask starts from the branch of its parent",
        ),
    ];
    if let Some((_, reason)) = refused.iter().find(|(given, _)| *given) {
        return Err(Failure::usage(*reason).err());
    }
    let title = title
        .filter(|title| !title.trim().is_empty())
        .ok_or_else(|| Failure::usage("a subtask needs --title").err())?;
    Ok(CreateStandaloneTaskRequest {
        title: Some(title),
        description,
        repo_id: None,
        parent_id: None,
        parent_step: None,
        depends_on: Vec::new(),
        workflow: None,
        agents,
        host: host.filter(|h| *h != "local").map(str::to_owned),
        base_branch: None,
    })
}

/// The refusal of a move, as the daemon sent it. A `move_pending` answer
/// says the move finishes by itself, so the line says so before the reason.
/// The exit code and the JSON envelope stay the daemon's own.
fn move_refusal(error: ClientError) -> anyhow::Error {
    match error {
        ClientError::Api {
            status: StatusCode::CONFLICT,
            code,
            message,
            details,
        } if code == "move_pending" => ClientError::Api {
            status: StatusCode::CONFLICT,
            code,
            message: format!(
                "the move is pending; it finishes by itself when the old host answers: {message}"
            ),
            details,
        }
        .into(),
        other => other.into(),
    }
}

fn task_path(id: &str) -> String {
    format!("/v1/tasks/{id}")
}

/// The events that change what `task ls` shows. A goal going takes its tasks
/// with it, which no `task_*` event says.
fn relevant(frame: &SseEvent) -> bool {
    matches!(
        frame.event.as_str(),
        "task_created" | "task_updated" | "task_deleted" | "goal_deleted"
    )
}

/// Which tasks `task ls` asks the daemon for: those of one goal or with no
/// goal, and those of one tree, below one parent or with no parent. With
/// nothing set, it is every task.
pub(crate) struct Scope {
    pub(crate) goal: Option<String>,
    pub(crate) no_goal: bool,
    pub(crate) tree: Option<String>,
    pub(crate) parent: Option<String>,
    pub(crate) top: bool,
}

impl Scope {
    /// The scope with each id that the caller typed as a full id on `client`.
    async fn resolved(self, client: &Client) -> Result<Self> {
        Ok(Self {
            goal: match self.goal {
                Some(goal) => Some(resolve_task_goal(client, &goal).await?),
                None => None,
            },
            tree: match self.tree {
                Some(tree) => Some(resolve::id(client, Kind::Task, &tree).await?),
                None => None,
            },
            parent: match self.parent {
                Some(parent) => Some(resolve::id(client, Kind::Task, &parent).await?),
                None => None,
            },
            ..self
        })
    }

    /// Whether the scope leaves some task out.
    fn narrows(&self) -> bool {
        self.goal.is_some()
            || self.no_goal
            || self.tree.is_some()
            || self.parent.is_some()
            || self.top
    }
}

/// `task ls [--watch]`: the table, and with `--watch` the table again every
/// time a task moves.
async fn ls(
    client: &Client,
    scope: Scope,
    statuses: Vec<TaskStatus>,
    all: bool,
    step: Option<String>,
    watch: bool,
    format: Format,
) -> Result<()> {
    // Resolved once rather than per redraw: what the caller typed names the
    // same goal and task every time round, and a watch is not a new question.
    let scope = scope.resolved(client).await?;
    if !watch {
        return listing(client, &scope, &statuses, all, step.as_deref())
            .await?
            .print(format);
    }
    // The stream takes the goal and the tree of the list, so a watch on one
    // of them is not woken by every other task in the system. The subtasks
    // of a parent are in its tree.
    let path = query_path(
        "/v1/events/stream",
        &EventStreamQuery {
            goal: scope.goal.clone(),
            task: None,
            tree: scope.tree.clone().or_else(|| scope.parent.clone()),
            source: None,
            ..Default::default()
        },
    )?;
    follow::watch(client, &path, relevant, async || {
        listing(client, &scope, &statuses, all, step.as_deref())
            .await?
            .print(format)
    })
    .await
}

/// `task ls`, as one host answers it: the ids the caller typed, resolved on
/// that host, and the list under them.
pub(crate) async fn list(
    client: &Client,
    scope: Scope,
    statuses: &[TaskStatus],
    all: bool,
    step: Option<&str>,
) -> Result<Listing> {
    let scope = scope.resolved(client).await?;
    listing(client, &scope, statuses, all, step).await
}

/// Resolve a source goal saved on a worker when that worker has no goal row.
async fn resolve_task_goal(client: &Client, typed: &str) -> Result<String> {
    match resolve::id(client, Kind::Goal, typed).await {
        Ok(id) => Ok(id),
        Err(error) if crate::error::exit(&error) == crate::error::Exit::NotFound => {
            let tasks: Vec<TaskRowDto> = client.all_tasks(&TaskListQuery::default()).await?;
            let mut goals = std::collections::BTreeMap::new();
            for task in tasks {
                if let Some(context) = task.execution_context
                    && let Some(source) = context.source_goal
                {
                    goals.insert(source.goal_id, source.title);
                }
            }
            let rows = goals.into_iter().map(|(id, title)| resolve::row(id, title));
            Ok(resolve::among(Kind::Goal, rows).pick(typed)?.id.clone())
        }
        Err(error) => Err(error),
    }
}

/// The list as it stands. `--step` narrows client-side: the daemon's own
/// filter is the scope and the one status `one_of` can ask for, the same
/// split every other listing follows.
async fn listing(
    client: &Client,
    scope: &Scope,
    statuses: &[TaskStatus],
    all: bool,
    step: Option<&str>,
) -> Result<Listing> {
    let filtered = scope.narrows() || !statuses.is_empty() || step.is_some();
    // `GET /v1/tasks` takes one status, so one is asked for and the rest is
    // narrowed on the answer — with the live/finished split.
    let status = one_of(statuses);
    let tasks: Vec<TaskRowDto> = client
        .all_tasks(&TaskListQuery {
            no_goal: scope.no_goal,
            goal: scope.goal.clone(),
            top: scope.top,
            parent: scope.parent.clone(),
            tree: scope.tree.clone(),
            status,
            ..TaskListQuery::default()
        })
        .await?;
    let tasks = visible(tasks, all, statuses, step);
    let now = chrono::Utc::now();
    // `HOST` appears only when a task of the list runs somewhere other than
    // the daemon that answered, or has no host yet.
    let hosts = tasks.iter().any(|t| t.host != LOCAL_HOST || t.host_pending);
    // The table has each subtask below its parent. The JSON keeps the order
    // of the list, so each row names its place there.
    let (places, rows) = tree_rows(&tasks, now)
        .into_iter()
        .map(|(at, mut row)| {
            let t = &tasks[at];
            if hosts {
                row.insert(2, host_cell(&t.host, t.host_pending, t.host_unreachable));
            }
            (at, row)
        })
        .unzip();
    // A row of the daemon leaves out the usual host. A script reads it here.
    let payload = tasks
        .iter()
        .map(|t| {
            let mut task = serde_json::to_value(t)?;
            task["host"] = t.host.as_str().into();
            task["host_unreachable"] = t.host_unreachable.into();
            Ok(task)
        })
        .collect::<Result<Vec<_>>>()?;
    Ok(Listing::new(
        &payload,
        if hosts { LS_HOST } else { LS },
        rows,
        // An empty list under a filter is not an empty system, and saying so
        // would send the reader looking for tasks that are right there.
        match (filtered, all) {
            (true, _) => empty_state("No tasks match that filter.", Some("ariadne task ls")),
            (false, true) => empty_state("No tasks yet.", Some("ariadne goal create --help")),
            (false, false) => empty_state("No tasks are under way.", Some("ariadne task ls --all")),
        },
    )?
    .placed(places))
}

/// The rows of `task ls` in the order of the table, each with its place in
/// `tasks`. A subtask is directly below its parent, and its title is indented
/// by two spaces for each level. A subtask whose parent is not in `tasks`
/// stands at its own place, with no indent.
fn tree_rows(
    tasks: &[TaskRowDto],
    now: chrono::DateTime<chrono::Utc>,
) -> Vec<(usize, Vec<String>)> {
    let places: HashMap<&str, usize> = tasks
        .iter()
        .enumerate()
        .map(|(at, t)| (t.id.as_str(), at))
        .collect();
    // The subtasks of each task of the list, and the tasks with no parent
    // there, each in the order of the list.
    let mut below = vec![Vec::new(); tasks.len()];
    let mut top = Vec::new();
    for (at, t) in tasks.iter().enumerate() {
        match t.parent_id.as_deref().and_then(|id| places.get(id)) {
            Some(parent) => below[*parent].push(at),
            None => top.push(at),
        }
    }
    // Each task to print, with its level: the last one is the next row.
    let mut open: Vec<(usize, usize)> = top.into_iter().rev().map(|at| (at, 0)).collect();
    let mut rows = Vec::with_capacity(tasks.len());
    while let Some((at, level)) = open.pop() {
        let mut row = ls_row(&tasks[at], now);
        row[1].insert_str(0, &"  ".repeat(level));
        rows.push((at, row));
        open.extend(below[at].iter().rev().map(|child| (*child, level + 1)));
    }
    rows
}

/// The host of a task in `task ls`. A host that cannot be reached is marked,
/// so the row says why its state may be old. A task whose host the daemon has
/// still to choose says so.
fn host_cell(host: &str, pending: bool, unreachable: bool) -> String {
    if pending {
        return "not chosen".into();
    }
    match unreachable {
        true => format!("{host} (unreachable)"),
        false => host.into(),
    }
}

/// The status of a task as a list says it: what the task waits for, where it
/// waits on its step for the user or for its subtasks.
fn status_cell(status: TaskStatus, wait: Option<TaskWait>) -> &'static str {
    match wait {
        Some(TaskWait::Approval) => style::NEEDS_APPROVAL,
        Some(TaskWait::Subtasks) => style::WAITS_FOR_SUBTASKS,
        None => status.as_str(),
    }
}

/// The subtasks of the step that the task is on, as the daemon counted them.
/// None where the step has no subtask.
fn current_subtasks<'a>(
    step: Option<&str>,
    subtasks: &'a [SubtaskCountDto],
) -> Option<&'a SubtaskCountDto> {
    subtasks
        .iter()
        .find(|count| Some(count.step.as_str()) == step && count.all > 0)
}

/// The step of a task in `task ls`. A task with subtasks on that step adds
/// how many of them ended, and how many failed: `plan 1/3 · 1 failed`.
fn step_cell(step: Option<&str>, subtasks: &[SubtaskCountDto]) -> String {
    let Some(count) = current_subtasks(step, subtasks) else {
        return dash(step);
    };
    let failed = match count.failed {
        0 => String::new(),
        failed => format!(" · {failed} failed"),
    };
    format!("{} {}/{}{failed}", dash(step), count.done, count.all)
}

/// One row of `task ls`, in [`LS`]'s order.
fn ls_row(t: &TaskRowDto, now: chrono::DateTime<chrono::Utc>) -> Vec<String> {
    vec![
        t.id.clone(),
        t.title.clone(),
        status_cell(t.status, t.wait).into(),
        step_cell(t.step.as_deref(), &t.subtasks),
        age(&t.created_at, now),
        yes_no(t.stalled, "-"),
        yes_no(t.pr_url.is_some(), "-"),
        spend_cell(&t.usage),
        t.branch.clone(),
    ]
}

/// One row of `task history`, in [`HISTORY`]'s order. The columns a move
/// crossed travel beside the statuses they are a reading of, and a dash is
/// a move that crossed no column — into `ready`, out to `cancelled`.
fn history_row(t: &TaskTransitionDto) -> Vec<String> {
    vec![
        local_time(&t.created_at),
        t.from_status.clone(),
        dash(t.from_step.as_deref()),
        t.to_status.clone(),
        dash(t.to_step.as_deref()),
        t.actor.clone(),
        dash(t.reason.as_deref()),
    ]
}

/// Which of the tasks the daemon answered with `task ls` shows: the ones
/// still going, newest first, with everything behind --all.
///
/// The same default as `session ls` and `goal ls`. A goal that has run its
/// course is thirty finished tasks and the two that matter, and the two are
/// what a list is read for; `--status finished` is how one asks for the
/// thirty. A named --status takes over, since it has already said which tasks
/// are wanted.
fn visible(
    tasks: Vec<TaskRowDto>,
    all: bool,
    statuses: &[TaskStatus],
    step: Option<&str>,
) -> Vec<TaskRowDto> {
    let mut tasks: Vec<TaskRowDto> = tasks
        .into_iter()
        // `--status` is asked of the daemon one at a time; the rest of what it
        // named is narrowed here, as `session ls --seat` has always been.
        .filter(|t| statuses.is_empty() || statuses.contains(&t.status))
        .filter(|t| all || !statuses.is_empty() || !t.status.is_terminal())
        // `--step` is a column id, which the daemon's own filters know
        // nothing of: narrowed here, the same way.
        .filter(|t| step.is_none() || t.step.as_deref() == step)
        .collect();
    tasks.sort_by(|a, b| b.id.cmp(&a.id));
    tasks
}

/// The key/value pairs `task inspect` prints, in the order it prints them —
/// pulled out of the `Inspect` arm so the block's own content is testable
/// without a daemon behind it.
///
/// A task names its goal's workflow, its current column, and the agent of
/// every column in column order; the goal is what carries the columns, since
/// a task pending its first column has no `step` of its own yet.
fn inspect_pairs(t: &TaskDto, g: Option<&GoalDto>) -> Vec<(&'static str, Kv)> {
    let own_workflow = t.workflow.clone().unwrap_or_default();
    let (workflow, steps) = match &t.execution_context {
        Some(context) => (&context.workflow.name, &context.workflow.steps),
        None => match g {
            Some(goal) => (&goal.workflow, &goal.steps),
            // A goal-less task keeps its own workflow and columns.
            None => (&own_workflow, &t.steps),
        },
    };
    let mut pairs = vec![
        ("id", Kv::id(t.id.clone())),
        ("goal", Kv::id(t.goal_id.clone().unwrap_or_default())),
        ("title", Kv::title(t.title.clone())),
        ("status", Kv::status(t.status.as_str())),
        ("workflow", workflow.clone().into()),
        ("step", dash(t.step.as_deref()).into()),
        ("agents", step_lines(t, steps).into()),
        (
            "depends on",
            Kv::id(match t.depends_on.is_empty() {
                true => "-".into(),
                false => t.depends_on.join(", "),
            }),
        ),
        ("branch", t.branch.clone().into()),
        ("landing", t.landing.as_str().into()),
        ("worktree", dash(t.worktree_path.as_deref()).into()),
        ("tokens", usage_lines(t).into()),
        ("stalled", yes_no(t.stalled, "no").into()),
        ("merge", dash(t.merge_commit.as_deref()).into()),
        // Why a failed or cancelled task ended, which is the whole of what
        // the agent that gave it up said about it.
        ("reason", dash(t.reason.as_deref()).into()),
        // The forge's own link, where the rest of a published task's story
        // is; only a landing step that opened one reports it.
        ("pull request", dash(t.pr_url.as_deref()).into()),
        ("created", Kv::meta(moment(&t.created_at))),
        ("description", format!("\n---\n{}", t.description).into()),
    ];
    // The request of a review or babysit task has its own base, and a daemon
    // of an older release sends none.
    if t.operation.is_none()
        && !t.base_branch.is_empty()
        && let Some(at) = pairs.iter().position(|(key, _)| *key == "branch")
    {
        pairs.insert(at + 1, ("base", t.base_branch.clone().into()));
    }
    if let Some(wait) = t.wait
        && let Some(at) = pairs.iter().position(|(key, _)| *key == "step")
    {
        pairs.insert(at + 1, ("waits for", waits_for(t, wait).into()));
        // The report of the agent is then the `reason` of the task.
        if wait == TaskWait::Approval
            && let Some(reason) = pairs.iter_mut().find(|(key, _)| *key == "reason")
        {
            reason.0 = "report";
        }
    }
    if t.host != LOCAL_HOST || t.host_pending {
        pairs.insert(
            3,
            (
                "host",
                host_cell(&t.host, t.host_pending, t.host_unreachable).into(),
            ),
        );
    }
    pairs
}

/// What a task waits for on its step. A wait for subtasks adds how many of
/// them ended: `subtasks (1/2)`.
fn waits_for(t: &TaskDto, wait: TaskWait) -> String {
    match (wait, current_subtasks(t.step.as_deref(), &t.subtasks)) {
        (TaskWait::Subtasks, Some(count)) => {
            format!("{} ({}/{})", wait.as_str(), count.done, count.all)
        }
        _ => wait.as_str().into(),
    }
}

/// `pairs` with the tree of the task: the id and the title of its parent,
/// and one line for each subtask with its id, title, status and step.
fn tree_pairs(
    mut pairs: Vec<(&'static str, Kv)>,
    t: &TaskDto,
    parent: Option<&TaskDto>,
    subtasks: &[TaskRowDto],
) -> Vec<(&'static str, Kv)> {
    if !subtasks.is_empty()
        && let Some(at) = pairs.iter().position(|(key, _)| *key == "depends on")
    {
        let lines = subtasks
            .iter()
            .map(|s| {
                format!(
                    "{} · {} · {} · {}",
                    s.id,
                    s.title,
                    s.status.as_str(),
                    dash(s.step.as_deref())
                )
            })
            .collect::<Vec<_>>()
            .join(INDENT);
        pairs.insert(at + 1, ("subtasks", lines.into()));
    }
    if let Some(id) = &t.parent_id
        && let Some(at) = pairs.iter().position(|(key, _)| *key == "goal")
    {
        // A worker can hold a subtask whose parent is on the source.
        let line = match parent {
            Some(parent) => format!("{id} · {}", parent.title),
            None => id.clone(),
        };
        pairs.insert(at + 1, ("parent", line.into()));
    }
    pairs
}

/// The parent of a subtask, read for its title. None for a task with no
/// parent, and for a parent that this daemon does not hold.
async fn parent_of(client: &Client, t: &TaskDto) -> Result<Option<TaskDto>> {
    let Some(id) = &t.parent_id else {
        return Ok(None);
    };
    match client.get_json(&task_path(id)).await {
        Ok(parent) => Ok(Some(parent)),
        Err(error) => {
            let error = anyhow::Error::from(error);
            match crate::error::exit(&error) == crate::error::Exit::NotFound {
                true => Ok(None),
                false => Err(error),
            }
        }
    }
}

/// The subtasks of a task, oldest first. The counts of the task say whether
/// it has one, so a task with none costs no request.
async fn subtasks_of(client: &Client, t: &TaskDto) -> Result<Vec<TaskRowDto>> {
    if t.subtasks.iter().all(|count| count.all == 0) {
        return Ok(Vec::new());
    }
    Ok(client
        .all_tasks(&TaskListQuery {
            parent: Some(t.id.clone()),
            ..TaskListQuery::default()
        })
        .await?)
}

/// How many subtasks below a task, at each depth, have not ended. A cancel
/// of the task cancels each of them.
async fn open_subtasks(client: &Client, t: &TaskDto) -> Result<usize> {
    if t.subtasks.iter().all(|count| count.all == 0) {
        return Ok(0);
    }
    let tree: Vec<TaskRowDto> = client
        .all_tasks(&TaskListQuery {
            tree: Some(t.id.clone()),
            ..TaskListQuery::default()
        })
        .await?;
    Ok(tree
        .iter()
        .filter(|s| s.id != t.id && !s.status.is_terminal())
        .count())
}

/// One line per column of the task's workflow, in column order: the column,
/// the skills its agent carries, the pin it runs on, its session, the ranks
/// of its band and its gates. A column nobody has staffed yet reads as
/// unstaffed rather than vanishing from the block, since it is what a retry
/// is refused for. A parallel step has a line for each member below its own,
/// with the state of the member while the task is on the step.
fn step_lines(t: &TaskDto, steps: &[WorkflowStepDto]) -> String {
    if steps.is_empty() {
        return "-".to_string();
    }
    let staffed = |column: &str| match t.agents.iter().find(|a| a.step == column) {
        Some(a) => format!(
            "{} · {}",
            agent_pin_label(&a.skills, &a.model, a.effort.as_deref()),
            dash(a.session_id.as_deref())
        ),
        None => "unstaffed".to_string(),
    };
    let band = |ranks: &[ModelRank]| {
        (!ranks.is_empty()).then(|| format!("ranks {}", super::ranks_label(ranks)))
    };
    let line = |parts: Vec<Option<String>>| parts.into_iter().flatten().collect::<Vec<_>>();
    let mut lines = Vec::new();
    for s in steps {
        let title = match &s.subflow {
            Some(subflow) => format!("{} ({})", s.title, super::workflow::columns_label(subflow)),
            None => s.title.clone(),
        };
        let gates: Vec<&str> = s.gates.iter().map(|gate| gate.as_str()).collect();
        lines.push(line(vec![
            Some(title),
            s.members
                .is_none()
                .then(|| staffed(super::attach::session_owner(steps, &s.id))),
            band(&s.ranks),
            (!gates.is_empty()).then(|| format!("gates {}", gates.join(", "))),
        ]));
        for member in s.members.iter().flatten() {
            let state = (t.step.as_deref() == Some(s.id.as_str()))
                .then(|| t.members.iter().find(|m| m.id == member.id))
                .flatten();
            lines.push(line(vec![
                Some(format!("  {}", member.title)),
                state.map(|m| m.status.as_str().to_string()),
                Some(staffed(&member.id)),
                band(&member.ranks),
            ]));
        }
    }
    lines
        .iter()
        .map(|parts| parts.join(" · "))
        .collect::<Vec<_>>()
        .join(INDENT)
}

/// What the task cost, spender by spender: the total first, then the agent
/// of every column under it, each named by its column and its skills.
///
/// Every staffed agent gets a line, whether or not it has spent anything: a
/// column missing from the block would read as one the task does not have,
/// and `0` is a fact where a gap is a question. An agent that spent on the
/// task and is staffed no longer is listed after them by its id, so the lines
/// still add up to the total.
fn usage_lines(t: &TaskDto) -> String {
    let mut agents: Vec<(String, TokenUsageDto)> = t
        .agents
        .iter()
        .map(|a| {
            (
                format!("{} · {}", a.step, agent_label(&a.skills)),
                spent_by(t, &a.id).unwrap_or_default(),
            )
        })
        .collect();
    agents.extend(
        t.usage
            .agents
            .iter()
            .filter(|u| !t.agents.iter().any(|a| a.id == u.agent_id))
            .map(|u| (u.agent_id.clone(), u.usage)),
    );
    usage_block(&t.usage.total, &agents, INDENT)
}

/// What one staffed agent spent on the task, if the daemon reported it at
/// all — an agent that has never been spawned has no entry.
fn spent_by(t: &TaskDto, agent_id: &str) -> Option<TokenUsageDto> {
    t.usage
        .agents
        .iter()
        .find(|u| u.agent_id == agent_id)
        .map(|u| u.usage)
}

/// What `task cancel` asks before the work is thrown away: cancelling is
/// irreversible and the id alone does not say which work that is, so the
/// question names the task and where it got to. `open` is the number of
/// subtasks below it that have not ended: the cancel takes them too.
fn cancel_question(t: &TaskDto, subject: &Subject, open: usize) -> String {
    let task = format!("Cancel {} task {}", t.status.as_str(), subject.named());
    match open {
        0 => format!("{task}?"),
        1 => format!("{task} and its 1 subtask that has not ended?"),
        open => format!("{task} and its {open} subtasks that have not ended?"),
    }
}

/// What a mutation prints: the task it produced, or where it got to.
fn print_status(t: &TaskDto, format: Format) -> Result<()> {
    print(format, t, || {
        outln!(
            "{}",
            status_line(view().color, view().quiet, "task", &t.id, t.status.as_str())
        )
    })
}

/// Where an answer of the user took a task: its new step, or the status that
/// it ended with.
fn moved_line(t: &TaskDto, view: &View) -> String {
    let to = match &t.step {
        Some(step) => format!("on {step}"),
        None => t.status.as_str().to_string(),
    };
    status_line(view.color, view.quiet, "task", &t.id, &to)
}

/// A note with something in it: a blank one is a usage error.
fn nonblank(note: &str) -> Result<String, String> {
    match note.trim().is_empty() {
        true => Err("the note is blank".into()),
        false => Ok(note.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use ariadne_api::tasks::{AgentUsageDto, TaskAgentDto, TaskUsageDto};

    use ariadne_core::Landing;

    use crate::commands::fixtures;
    use crate::output::{kv_block, render_table};

    /// Three hours after every fixture was created, so an `AGE` cell is a
    /// figure a test can name.
    fn now() -> chrono::DateTime<chrono::Utc> {
        chrono::DateTime::parse_from_rfc3339(fixtures::NOW)
            .expect("parse")
            .with_timezone(&chrono::Utc)
            + chrono::Duration::hours(3)
    }

    /// A plain task, for the blocks that render one.
    fn dto() -> TaskDto {
        TaskDto {
            title: "Add the frobnicator".into(),
            branch: "add-the-frobnicator-01task".into(),
            ..fixtures::task("01TASK", "01GOAL")
        }
    }

    /// The task as the list answers it.
    fn listed(task: &TaskDto) -> TaskRowDto {
        TaskRowDto::of(task.clone(), "")
    }

    fn usage(input: u64, cached: u64, output: u64) -> TokenUsageDto {
        TokenUsageDto {
            input_tokens: input,
            cached_input_tokens: cached,
            output_tokens: output,
            ..TokenUsageDto::default()
        }
    }

    /// What one agent spent, as the daemon reports it beside the total.
    fn spent(
        agent_id: &str,
        step: Option<&str>,
        skills: &[&str],
        u: TokenUsageDto,
    ) -> AgentUsageDto {
        AgentUsageDto {
            step: step.map(Into::into),
            agent_id: agent_id.into(),
            skills: skills.iter().map(|s| s.to_string()).collect(),
            usage: u,
        }
    }

    /// The keys and values of `task inspect`, as printed.
    fn inspect_lines(t: &TaskDto) -> Vec<(String, String)> {
        kv_block(&inspect_pairs(t, None), &View::default())
            .lines()
            .filter_map(|line| line.split_once(' '))
            .map(|(key, value)| (key.to_string(), value.trim().to_string()))
            .collect()
    }

    #[test]
    fn task_inspect_names_the_base_in_effect() {
        let lines = inspect_lines(&TaskDto {
            base_branch: "release/2.1".into(),
            ..dto()
        });
        let branch = lines.iter().position(|(key, _)| key == "branch").unwrap();
        assert_eq!(lines[branch + 1], ("base".into(), "release/2.1".into()));
    }

    #[test]
    fn an_operation_task_and_an_older_task_print_no_base() {
        use ariadne_core::workflow::PrOperation;

        let review = TaskDto {
            operation: Some(PrOperation::Review),
            ..dto()
        };
        let babysit = TaskDto {
            operation: Some(PrOperation::Babysit),
            ..dto()
        };
        let older = TaskDto {
            base_branch: String::new(),
            ..dto()
        };
        for t in [review, babysit, older] {
            let lines = inspect_lines(&t);
            assert!(!lines.iter().any(|(key, _)| key == "base"), "{lines:?}");
        }
    }

    /// One column of a workflow, titled, for the inspect block to read.
    fn column(id: &str, title: &str, skill: &str) -> WorkflowStepDto {
        WorkflowStepDto {
            id: id.into(),
            title: title.into(),
            description: String::new(),
            skills: vec![skill.into()],
            ranks: Vec::new(),
            ..WorkflowStepDto::default()
        }
    }

    /// A task nobody has run yet still says what it spent: `0`, which is a
    /// figure, where a blank or a dash would read as "the daemon does not
    /// know".
    #[test]
    fn a_task_that_has_spent_nothing_says_zero() {
        assert_eq!(ls_row(&listed(&dto()), now())[7], "↑0 0.0% ↓0");
        let block = usage_lines(&dto());
        assert_eq!(block.lines().next().unwrap(), "input   0  0.0%");
        assert!(block.contains("output  0"), "{block}");
    }

    /// The block is the total and then who spent it: the agent of every
    /// column, named by its column and the skills it works with — including
    /// the one that has never been spawned, which spent `0` rather than
    /// nothing at all.
    #[test]
    fn the_block_names_the_agent_of_every_column_of_the_task() {
        let t = TaskDto {
            agents: vec![
                fixtures::agent("01DEV", "develop", &["coding"]),
                fixtures::agent("01REV", "review", &["code-review"]),
                fixtures::agent("01MERGE", "merge", &["merge"]),
            ],
            usage: TaskUsageDto {
                total: usage(1_204_567, 1_100_000, 45_300),
                agents: vec![
                    spent(
                        "01DEV",
                        Some("develop"),
                        &["coding"],
                        usage(1_200_000, 1_100_000, 45_000),
                    ),
                    spent(
                        "01REV",
                        Some("review"),
                        &["code-review"],
                        usage(4_567, 0, 300),
                    ),
                ],
            },
            ..dto()
        };
        assert_eq!(
            usage_lines(&t),
            [
                "input   1.2M  91.3%",
                "              output   45k",
                "              develop · coding      ↑1.2M ↓45k",
                "              review · code-review  ↑4.6k ↓300",
                "              merge · merge         ↑0 ↓0",
            ]
            .join("\n")
        );
        assert_eq!(
            ls_row(&listed(&t), now())[7],
            "↑1.2M 91.3% ↓45k",
            "the row carries the total, and the same share"
        );
    }

    /// An agent that spent on the task and is staffed on it no longer is
    /// still listed, by its id: the lines under the total are meant to add
    /// up to it.
    #[test]
    fn a_spender_the_task_no_longer_staffs_is_still_listed() {
        let t = TaskDto {
            usage: TaskUsageDto {
                total: usage(1_000, 0, 100),
                agents: vec![
                    spent("01DEVELOP", Some("develop"), &["coding"], usage(600, 0, 60)),
                    spent("01GONE", None, &[], usage(400, 0, 40)),
                ],
            },
            ..dto()
        };
        let block = usage_lines(&t);
        let gone = block
            .lines()
            .map(str::trim)
            .find(|line| line.starts_with("01GONE"))
            .unwrap_or_else(|| panic!("no line for the gone agent: {block}"));
        assert!(gone.ends_with("↑400 ↓40"), "{gone}");
        assert!(block.contains("develop · coding"), "{block}");
    }

    /// The question is the last thing between the caller and a cancelled
    /// task, so it says which task by title, not by the id already typed.
    #[test]
    fn the_cancel_question_names_the_task_and_its_status() {
        let t = TaskDto {
            id: "01m15jmta93b130wka2qdn2p1x".into(),
            ..dto()
        };
        let subject = Subject::new("task", &t.title, &t.id);
        assert_eq!(
            cancel_question(&t, &subject, 0),
            "Cancel in_progress task \"Add the frobnicator\" (…2qdn2p1x)?"
        );
        assert_eq!(
            cancel_question(&t, &subject, 2),
            "Cancel in_progress task \"Add the frobnicator\" (…2qdn2p1x) and its 2 subtasks that have not ended?"
        );
        assert_eq!(
            cancel_question(&t, &subject, 1),
            "Cancel in_progress task \"Add the frobnicator\" (…2qdn2p1x) and its 1 subtask that has not ended?"
        );
    }

    #[test]
    fn a_task_with_no_host_yet_says_so() {
        let t = TaskDto {
            host_pending: true,
            ..dto()
        };
        assert_eq!(
            host_cell(&t.host, t.host_pending, t.host_unreachable),
            "not chosen"
        );
        let block = kv_block(&inspect_pairs(&t, None), &View::plain());
        assert!(block.contains("not chosen"), "{block}");
    }

    /// `task inspect` types its id, its goal, its title and its status the
    /// way a row of `task ls` would: the id and the goal dimmed, the title
    /// bold, the status carrying its glyph inside its colour. Colour is
    /// escapes and nothing else — strip them and the block reads exactly as
    /// it does with `--color never`, and everything this task leaves plain
    /// (branch, tokens, …) is untouched either way.
    #[test]
    fn a_goal_less_task_inspects_its_own_workflow_and_columns() {
        let t = TaskDto {
            goal_id: None,
            workflow: Some("solo".into()),
            ..dto()
        };
        let block = kv_block(&inspect_pairs(&t, None), &View::plain());
        assert!(block.contains("solo"), "{block}");
    }

    #[test]
    fn the_inspect_block_types_its_id_title_and_status() {
        let t = TaskDto {
            depends_on: vec!["01DEP".into()],
            ..dto()
        };
        let pairs = inspect_pairs(&t, Some(&fixtures::goal("01GOAL", "Ship the board")));
        let keys: Vec<_> = pairs.iter().map(|(key, _)| *key).collect();
        assert!(keys.contains(&"depends on"), "{keys:?}");
        assert!(keys.contains(&"pull request"), "{keys:?}");
        assert!(keys.iter().all(|key| !key.contains('_')), "{keys:?}");

        let coloured = kv_block(
            &pairs,
            &View {
                color: true,
                ..View::plain()
            },
        );
        assert!(
            coloured.contains(&style::paint(true, style::ID, &t.id)),
            "{coloured}"
        );
        assert!(
            coloured.contains(&style::paint(
                true,
                style::status("in_progress").0,
                "● in_progress"
            )),
            "{coloured}"
        );
        assert!(
            coloured.contains(&style::paint(true, style::ID, "01DEP")),
            "depends on is a list of ids, painted whole: {coloured}"
        );
        assert!(coloured.contains("add-the-frobnicator"), "{coloured}");

        let plain = kv_block(&pairs, &View::plain());
        assert!(!plain.contains('\u{1b}'), "{plain}");
        assert_eq!(strip_escapes(&coloured), plain, "colour adds only escapes");
    }

    /// The escapes taken back out of a line, the way a reader's terminal
    /// would show it: what is left is what `--color never` prints outright.
    fn strip_escapes(line: &str) -> String {
        let mut out = String::new();
        let mut escaped = false;
        for c in line.chars() {
            match (escaped, c) {
                (false, '\u{1b}') => escaped = true,
                (true, 'm') => escaped = false,
                (true, _) => {}
                (false, c) => out.push(c),
            }
        }
        out
    }

    /// A published task says so in the list, which is the question a table
    /// answers; the link itself is `task inspect`'s.
    #[test]
    fn the_list_says_whether_a_task_was_published() {
        let published = TaskDto {
            step: Some("pr".into()),
            pr_url: Some("https://github.com/owner/repo/pull/12".into()),
            ..dto()
        };
        let row = ls_row(&listed(&published), now());
        assert_eq!(row.len(), LS.len(), "a row per column, in LS's order");
        assert_eq!(
            row,
            [
                "01TASK",
                "Add the frobnicator",
                "in_progress",
                "pr",
                "3h",
                "-",
                "yes",
                "↑0 0.0% ↓0",
                "add-the-frobnicator-01task",
            ]
        );
        assert_eq!(
            ls_row(&listed(&dto()), now())[6],
            "-",
            "and a task nobody published says nothing"
        );
    }

    /// `--step` narrows the list to the one column named, client-side: the
    /// daemon knows nothing of workflow columns in its own task filters.
    #[test]
    fn step_narrows_the_list_to_the_named_column() {
        let develop = TaskDto {
            id: "01DEVELOP".into(),
            step: Some("develop".into()),
            ..dto()
        };
        let review = TaskDto {
            id: "01REVIEW".into(),
            step: Some("review".into()),
            ..dto()
        };
        let tasks = visible(
            vec![listed(&develop), listed(&review)],
            true,
            &[],
            Some("review"),
        );
        assert_eq!(
            tasks.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(),
            ["01REVIEW"]
        );
        let unfiltered = visible(vec![listed(&develop), listed(&review)], true, &[], None);
        assert_eq!(unfiltered.len(), 2, "no --step leaves every column in");
    }

    /// A task names its workflow, its current column, and the agent of every
    /// column of it, in column order — a column nobody has staffed yet still
    /// gets a line, since it is what a retry is refused for.
    #[test]
    fn a_task_lists_its_workflow_and_every_columns_agent() {
        let t = TaskDto {
            step: Some("review".into()),
            agents: vec![TaskAgentDto {
                session_id: Some("01SESSION".into()),
                ..fixtures::agent("01REV", "review", &["code-review"])
            }],
            ..dto()
        };
        let g = GoalDto {
            steps: vec![
                column("develop", "Develop", "coding"),
                column("review", "Review", "code-review"),
            ],
            ..fixtures::goal("01GOAL", "Ship the board")
        };
        let pairs = inspect_pairs(&t, Some(&g));
        let keys: Vec<_> = pairs.iter().map(|(key, _)| *key).collect();
        assert_eq!(
            &keys[..7],
            [
                "id", "goal", "title", "status", "workflow", "step", "agents"
            ]
        );

        let block = kv_block(&pairs, &View::plain());
        assert!(
            block.contains("workflow      develop-review-land"),
            "{block}"
        );
        assert!(block.contains("step          review"), "{block}");
        assert!(
            block.contains("Develop · unstaffed"),
            "an unstaffed column still gets a line: {block}"
        );
        assert!(
            block.contains("Review · code-review · stub:test-model · 01SESSION"),
            "{block}"
        );
    }

    /// A parallel step has one line for each member with its state, a fan-out
    /// step names the steps of its subflow, and a step says its band and its
    /// gates.
    #[test]
    fn inspect_prints_each_member() {
        use ariadne_api::tasks::TaskMemberDto;
        use ariadne_api::workflows::{StepForm, WorkflowEntryDto, WorkflowMemberDto};
        use ariadne_core::MemberStatus;
        use ariadne_core::workflow::StepGate;

        let member = |id: &str, title: &str| WorkflowMemberDto {
            id: id.into(),
            title: title.into(),
            description: String::new(),
            skills: vec!["code-review".into()],
            ranks: vec![ModelRank::Flagship],
        };
        let state = |id: &str, status: MemberStatus| TaskMemberDto {
            id: id.into(),
            title: id.into(),
            status,
            report: None,
        };
        let t = TaskDto {
            goal_id: None,
            workflow: Some("checked".into()),
            step: Some("checks".into()),
            steps: vec![
                WorkflowStepDto {
                    ranks: vec![ModelRank::Balanced, ModelRank::Flagship],
                    gates: vec![StepGate::Approved],
                    ..column("develop", "Develop", "coding")
                },
                WorkflowStepDto {
                    form: StepForm::Parallel,
                    skills: Vec::new(),
                    members: Some(vec![member("code", "Code"), member("security", "Security")]),
                    ..column("checks", "Checks", "")
                },
                WorkflowStepDto {
                    subflow: Some(vec![
                        WorkflowEntryDto::Step(Box::new(column("build", "Build", "coding"))),
                        WorkflowEntryDto::Step(Box::new(column("land", "Land", "merge"))),
                    ]),
                    ..column("plan", "Plan", "orchestration")
                },
            ],
            members: vec![
                state("code", MemberStatus::Completed),
                state("security", MemberStatus::Running),
            ],
            agents: vec![TaskAgentDto {
                session_id: Some("01SESSION".into()),
                ..fixtures::agent("01CODE", "code", &["code-review"])
            }],
            ..dto()
        };
        let block = kv_block(&inspect_pairs(&t, None), &View::plain());
        for line in [
            "Develop · unstaffed · ranks balanced, flagship · gates approved",
            "  Code · completed · code-review · stub:test-model · 01SESSION · ranks flagship",
            "  Security · running · unstaffed · ranks flagship",
            "Plan (Build → Land) · unstaffed",
        ] {
            assert!(block.contains(line), "no {line:?} in {block}");
        }
        assert!(
            block.lines().any(|line| line.trim() == "Checks"),
            "the step has a line with no agent of its own: {block}"
        );

        // The states belong to the step that the task is on.
        let left = TaskDto {
            step: Some("plan".into()),
            members: Vec::new(),
            ..t
        };
        let block = kv_block(&inspect_pairs(&left, None), &View::plain());
        assert!(block.contains("  Security · unstaffed"), "{block}");
    }

    /// Each answer of the user prints the id and where the task went.
    #[test]
    fn approve_and_send_back_print_the_new_step() {
        let on = |step: &str| TaskDto {
            step: Some(step.into()),
            ..dto()
        };
        assert_eq!(
            moved_line(&on("plan"), &View::plain()),
            "task 01TASK is now on plan"
        );
        assert_eq!(
            moved_line(&on("specify"), &View::plain()),
            "task 01TASK is now on specify"
        );
        let done = TaskDto {
            status: TaskStatus::Finished,
            step: None,
            ..dto()
        };
        assert_eq!(
            moved_line(&done, &View::plain()),
            "task 01TASK is now finished"
        );
        assert!(nonblank(" \n").is_err());
    }

    /// A wait for the user is in the status cell, and the block says what the
    /// task waits for and what its agent reported.
    #[test]
    fn a_task_that_waits_for_its_approval_says_so() {
        let t = TaskDto {
            status: TaskStatus::InProgress,
            step: Some("review-spec".into()),
            wait: Some(TaskWait::Approval),
            reason: Some("The specification holds.".into()),
            ..dto()
        };
        assert_eq!(
            ls_row(&listed(&t), now())[2],
            "in progress · needs approval"
        );
        let block = kv_block(&inspect_pairs(&t, None), &View::plain());
        assert!(block.contains("waits for     approval"), "{block}");
        assert!(
            block.contains("report        The specification holds."),
            "{block}"
        );
    }

    /// A subtask of `parent`, as the list answers it.
    fn subtask(id: &str, title: &str, parent: &str) -> TaskRowDto {
        listed(&TaskDto {
            id: id.into(),
            title: title.into(),
            parent_id: Some(parent.into()),
            parent_step: Some("plan".into()),
            step: Some("develop".into()),
            ..dto()
        })
    }

    /// The counts of one fan-out step, as the daemon gives them.
    fn counted(step: &str, done: u64, all: u64, failed: u64) -> SubtaskCountDto {
        SubtaskCountDto {
            step: step.into(),
            all,
            done,
            failed,
        }
    }

    /// The table has each subtask directly below its parent, two spaces in
    /// for each level. The step of the parent has the counts of the daemon.
    #[test]
    fn a_tree_prints_indented_with_its_counts() {
        let parent = listed(&TaskDto {
            id: "01PARENT".into(),
            title: "Ship the search".into(),
            step: Some("plan".into()),
            wait: Some(TaskWait::Subtasks),
            subtasks: vec![counted("plan", 1, 3, 1)],
            ..dto()
        });
        let other = listed(&TaskDto {
            id: "01OTHER".into(),
            title: "Bump the lockfile".into(),
            step: Some("develop".into()),
            ..dto()
        });
        // The order of the list: the newest task first.
        let tasks = [
            subtask("03DEEP", "Tune the ranking", "02INDEX"),
            subtask("02QUERY", "Parse the query", "01PARENT"),
            subtask("02INDEX", "Add the index", "01PARENT"),
            parent,
            other,
            subtask("00LOST", "Fix the cache", "00GONE"),
        ];
        let (places, rows): (Vec<usize>, Vec<Vec<String>>) =
            tree_rows(&tasks, now()).into_iter().unzip();
        assert_eq!(places, [3, 1, 2, 0, 4, 5]);
        assert_eq!(
            rows.iter().map(|row| row[1].as_str()).collect::<Vec<_>>(),
            [
                "Ship the search",
                "  Parse the query",
                "  Add the index",
                "    Tune the ranking",
                "Bump the lockfile",
                "Fix the cache",
            ]
        );
        assert_eq!(rows[0][2], "in progress · waits for subtasks");
        assert_eq!(rows[0][3], "plan 1/3 · 1 failed");
        assert_eq!(rows[1][3], "develop", "a task with no subtask");

        // The printed table keeps the indent of each title.
        let table = render_table(LS, &rows, &View::plain()).expect("render");
        let lines: Vec<&str> = table.lines().collect();
        let column = lines[1].find("Ship the search").expect("the parent");
        assert_eq!(
            lines[2].find("Parse the query"),
            Some(column + 2),
            "{table}"
        );
        assert_eq!(lines[3].find("Add the index"), Some(column + 2), "{table}");
        assert_eq!(
            lines[4].find("Tune the ranking"),
            Some(column + 4),
            "{table}"
        );
        assert_eq!(lines[5].find("Bump the lockfile"), Some(column), "{table}");

        // A list with the parent left out, as `--parent` gives it.
        let below = [
            subtask("02QUERY", "Parse the query", "01PARENT"),
            subtask("02INDEX", "Add the index", "01PARENT"),
        ];
        let titles: Vec<String> = tree_rows(&below, now())
            .into_iter()
            .map(|(_, row)| row[1].clone())
            .collect();
        assert_eq!(titles, ["Parse the query", "Add the index"]);
    }

    /// The count is the one of the step that the task is on. A step with no
    /// subtask, and a count with no failure, add nothing.
    #[test]
    fn the_step_cell_counts_the_subtasks_of_the_current_step() {
        let counts = [counted("plan", 2, 2, 0), counted("fix", 0, 0, 0)];
        assert_eq!(step_cell(Some("plan"), &counts), "plan 2/2");
        assert_eq!(step_cell(Some("fix"), &counts), "fix");
        assert_eq!(step_cell(Some("validate"), &counts), "validate");
        assert_eq!(step_cell(None, &counts), "-");
    }

    /// A task that waits for its subtasks says how many ended, and has one
    /// line for each of them.
    #[test]
    fn a_waiting_parent_inspects_its_subtasks() {
        let t = TaskDto {
            step: Some("plan".into()),
            wait: Some(TaskWait::Subtasks),
            subtasks: vec![counted("plan", 1, 2, 0)],
            ..dto()
        };
        let done = TaskRowDto {
            status: TaskStatus::Finished,
            step: None,
            ..subtask("02INDEX", "Add the index", "01TASK")
        };
        let subtasks = [done, subtask("02QUERY", "Parse the query", "01TASK")];
        let pairs = tree_pairs(inspect_pairs(&t, None), &t, None, &subtasks);
        let keys: Vec<_> = pairs.iter().map(|(key, _)| *key).collect();
        assert!(!keys.contains(&"parent"), "{keys:?}");
        assert!(keys.contains(&"reason"), "no report of an agent: {keys:?}");
        let block = kv_block(&pairs, &View::plain());
        assert!(block.contains("waits for     subtasks (1/2)"), "{block}");
        assert!(
            block.contains(
                "subtasks      02INDEX · Add the index · finished · -\n              02QUERY · Parse the query · in_progress · develop"
            ),
            "{block}"
        );
    }

    /// A subtask names its parent by id and title. A parent that the daemon
    /// does not hold is named by its id alone.
    #[test]
    fn a_subtask_inspects_its_parent() {
        let t = TaskDto {
            parent_id: Some("01PARENT".into()),
            parent_step: Some("plan".into()),
            ..dto()
        };
        let parent = TaskDto {
            id: "01PARENT".into(),
            title: "Ship the search".into(),
            ..dto()
        };
        let pairs = tree_pairs(inspect_pairs(&t, None), &t, Some(&parent), &[]);
        let keys: Vec<_> = pairs.iter().map(|(key, _)| *key).collect();
        assert_eq!(&keys[..4], ["id", "goal", "parent", "title"]);
        assert!(!keys.contains(&"subtasks"), "{keys:?}");
        let block = kv_block(&pairs, &View::plain());
        assert!(
            block.contains("parent        01PARENT · Ship the search\n"),
            "{block}"
        );

        let alone = tree_pairs(inspect_pairs(&t, None), &t, None, &[]);
        let block = kv_block(&alone, &View::plain());
        assert!(block.contains("parent        01PARENT\n"), "{block}");
    }

    /// The landing of a task is fixed at its creation, so its block names it
    /// beside the branch and the base.
    #[test]
    fn task_inspect_names_the_landing() {
        for (landing, word) in [(Landing::Merge, "merge"), (Landing::Pr, "pr")] {
            let t = TaskDto { landing, ..dto() };
            let pairs = inspect_pairs(&t, None);
            let keys: Vec<_> = pairs.iter().map(|(key, _)| *key).collect();
            let at = keys.iter().position(|key| *key == "branch").unwrap();
            assert_eq!(keys[at..at + 3], ["branch", "base", "landing"]);
            let block = kv_block(&pairs, &View::plain());
            assert!(
                block.contains(&format!("landing       {word}\n")),
                "{block}"
            );
        }
    }

    /// A task pending its first column has no `step` of its own yet, and the
    /// block says so with a dash rather than inventing one; a goal whose
    /// columns the daemon did not send reads the same way.
    #[test]
    fn a_task_before_its_first_column_has_no_step_to_name() {
        let t = TaskDto {
            status: TaskStatus::Pending,
            ..dto()
        };
        let block = kv_block(
            &inspect_pairs(&t, Some(&fixtures::goal("01GOAL", "Ship the board"))),
            &View::plain(),
        );
        assert!(block.contains("step          -"), "{block}");
        assert!(block.contains("agents        -"), "{block}");
    }

    /// A transition, in [`HISTORY`]'s order — and a dash where it carries no
    /// reason or no step, the way every optional cell in this CLI reads.
    #[test]
    fn a_history_row_carries_the_transition_and_a_dash_for_no_reason() {
        let t = TaskTransitionDto {
            from_step: None,
            to_step: None,
            id: "01TRANS".into(),
            from_status: "pending".into(),
            to_status: "ready".into(),
            actor: "daemon".into(),
            reason: None,
            created_at: fixtures::NOW.into(),
        };
        let row = history_row(&t);
        assert_eq!(
            row.len(),
            HISTORY.len(),
            "a row per column, in HISTORY's order"
        );
        assert_eq!(row[0], local_time(fixtures::NOW));
        assert_eq!(row[1], "pending");
        assert_eq!(row[2], "-", "no column on a move that crossed none");
        assert_eq!(row[3], "ready");
        assert_eq!(row[4], "-");
        assert_eq!(row[5], "daemon");
        assert_eq!(row[6], "-");

        let reasoned = TaskTransitionDto {
            reason: Some("every dependency finished".into()),
            ..t
        };
        assert_eq!(history_row(&reasoned)[6], "every dependency finished");
    }

    /// A task's move carries the column it left and the one it entered,
    /// beside the statuses those columns sit under.
    #[test]
    fn a_history_row_paints_the_columns_a_move_crossed() {
        let t = TaskTransitionDto {
            from_step: Some("develop".into()),
            to_step: Some("review".into()),
            id: "01TRANS".into(),
            from_status: "in_progress".into(),
            to_status: "in_progress".into(),
            actor: "agent".into(),
            reason: Some("ready for review".into()),
            created_at: fixtures::NOW.into(),
        };
        let row = history_row(&t);
        assert_eq!(row[2], "develop");
        assert_eq!(row[4], "review");
    }

    /// `task history` colours `from` and `to` the way every status cell is —
    /// glyph inside the colour — the same contract `task ls`'s status column
    /// keeps; with colour off, the row is bare words and no escapes.
    #[test]
    fn history_paints_the_from_and_to_statuses() {
        let row = history_row(&TaskTransitionDto {
            from_step: Some("merge".into()),
            to_step: None,
            id: "01TRANS".into(),
            from_status: "in_progress".into(),
            to_status: "finished".into(),
            actor: "agent".into(),
            reason: None,
            created_at: fixtures::NOW.into(),
        });
        let rows = vec![row];

        let coloured = render_table(
            HISTORY,
            &rows,
            &View {
                color: true,
                ..View::plain()
            },
        )
        .expect("render");
        assert!(
            coloured.contains(&style::paint(
                true,
                style::status("in_progress").0,
                "● in_progress"
            )),
            "{coloured}"
        );
        assert!(
            coloured.contains(&style::paint(
                true,
                style::status("finished").0,
                "✓ finished"
            )),
            "{coloured}"
        );

        let plain = render_table(HISTORY, &rows, &View::plain()).expect("render");
        assert!(!plain.contains('\u{1b}'), "{plain}");
        assert_eq!(strip_escapes(&coloured), plain, "colour adds only escapes");
    }
}
