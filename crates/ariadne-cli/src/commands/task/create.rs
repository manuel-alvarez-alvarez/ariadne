//! `ariadne task create`: the flags, and the body that they make.

use anyhow::{Result, bail};
use clap::Args;

use ariadne_api::issues::IssueDto;
use ariadne_api::repositories::RepositoryDto;
use ariadne_api::tasks::{AgentAssignment, CreateStandaloneTaskRequest, TaskDto};
use ariadne_api::workflows::{WorkflowDto, WorkflowEntryDto};
use ariadne_client::Client;
use ariadne_core::workflow::{WorkflowCatalog, WorkflowStep, parse};

use super::edit::parse_agent_slot;
use crate::commands::resolve::{self, Kind};
use crate::commands::{parse_effort, parse_model};
use crate::error::Failure;

/// What `task create --help` ends with.
pub(crate) const EXAMPLES: &str = "\
Examples:
  # on the default workflow of the repository, one model for each step
  ariadne task create --repo ~/projects/api -d \"Add rate limiting\" \\
      --model claude-acp:claude-sonnet-5

  # another model on one step, reasoned deeply
  ariadne task create --repo ~/projects/api --title \"Fix the flaky test\" \\
      --workflow develop-review-land --model codex-acp:gpt-5.6-sol \\
      --agent review=claude-acp:claude-opus-5@high

  # from an issue, in the repository that it belongs to
  ariadne task create --from-issue https://github.com/acme/api/issues/12 \\
      --model claude-acp:claude-sonnet-5

  # on a branch other than the repository's base, and on a ready host
  ariadne task create --title \"Backport the fix\" --repo ~/projects/api \\
      --base release/2.1 --model claude-acp:claude-sonnet-5 --host build

  # a subtask of a task that is on a fan-out step, after another subtask
  ariadne task create --parent <task-id> --title \"Add the search index\" \\
      --depends-on <subtask-id> --model codex-acp:gpt-5.6-sol
";

#[derive(Args)]
pub(crate) struct CreateArgs {
    /// Short task title. Required with a parent. Otherwise, omit it to use
    /// the title of the issue or the description
    #[arg(long)]
    pub(crate) title: Option<String>,
    /// Task description: the brief every step's agent works from
    #[arg(short = 'd', long)]
    pub(crate) description: Option<String>,
    /// Create the task from an issue, with its title, its description and its
    /// repository. The work of the task closes the issue
    #[arg(long, value_name = "URL", conflicts_with = "parent")]
    pub(crate) from_issue: Option<String>,
    /// The agent of one step of the workflow: the step id, then optionally
    /// `:SKILLS` — comma-separated; empty means the step's own — then
    /// `=MODEL`, the agent and model it runs on, required, and optionally
    /// `@EFFORT` to say how deeply it reasons there
    /// (`--agent review:code-review=codex-acp:gpt-5.6-luna@high`).
    /// Repeatable, one per step or member that takes an agent
    #[arg(long = "agent", value_name = "STEP[:SKILLS]=MODEL[@EFFORT]", value_parser = parse_agent_slot)]
    pub(crate) agents: Vec<AgentAssignment>,
    /// What each step that no --agent names runs on: AGENT:MODEL, the id of an
    /// agent of the ACP registry and one model of it
    #[arg(long, value_name = "MODEL", value_parser = parse_model, add = clap_complete::engine::ArgValueCandidates::new(crate::complete::models))]
    pub(crate) model: Option<String>,
    /// The reasoning effort of --model: one of the efforts `ariadne models ls`
    /// lists for it. Default: whatever the agent runs it at
    #[arg(long, value_name = "EFFORT", value_parser = parse_effort, requires = "model", add = clap_complete::engine::ArgValueCandidates::new(crate::complete::efforts))]
    pub(crate) effort: Option<String>,
    /// The workflow the task runs. Fixed once the task is created. Default:
    /// the default workflow of its repository
    #[arg(long, add = clap_complete::engine::ArgValueCandidates::new(crate::complete::workflow_names))]
    pub(crate) workflow: Option<String>,
    /// Id of a subtask of the same parent that must finish before this one
    /// starts; repeatable
    #[arg(long = "depends-on", add = clap_complete::engine::ArgValueCandidates::new(crate::complete::task_ids))]
    pub(crate) depends_on: Vec<String>,
    /// The repository the task works in, by id or by its registered path.
    /// Default: that of the issue. Otherwise required
    #[arg(long, add = clap_complete::engine::ArgValueCandidates::new(crate::complete::repo_ids))]
    pub(crate) repo: Option<String>,
    /// The branch the task starts from and lands on. Fixed once the task is
    /// created. Default: the repository's base branch
    #[arg(long, value_name = "BRANCH")]
    pub(crate) base: Option<String>,
    /// Id of the task that this one is a subtask of. That task is on a
    /// fan-out step
    #[arg(long, add = clap_complete::engine::ArgValueCandidates::new(crate::complete::task_ids))]
    pub(crate) parent: Option<String>,
    /// The fan-out step of the parent that the subtask belongs to,
    /// default: the step that the parent is on
    #[arg(long, value_name = "STEP", requires = "parent")]
    pub(crate) parent_step: Option<String>,
}

/// Create the task of `args`, on `host` where the command line names one.
pub(super) async fn create(
    client: &Client,
    mut args: CreateArgs,
    host: Option<&str>,
) -> Result<TaskDto> {
    let body = match args.parent.take() {
        // `local` is a choice too: a subtask that names no host goes to a
        // free one.
        Some(parent) => subtask(client, &parent, args, host.map(str::to_owned)).await?,
        None => {
            let host = host.filter(|h| *h != "local").map(str::to_owned);
            task(client, args, host).await?
        }
    };
    Ok(client.post_json("/v1/tasks", &body).await?)
}

/// The body of a task with no parent.
async fn task(
    client: &Client,
    args: CreateArgs,
    host: Option<String>,
) -> Result<CreateStandaloneTaskRequest> {
    if !args.depends_on.is_empty() {
        return Err(Failure::usage(
            "--depends-on needs --parent: only a subtask waits for another task",
        )
        .err());
    }
    if args.repo.is_none() && args.from_issue.is_none() {
        return Err(Failure::usage("the task needs --repo")
            .hint("ariadne repo ls lists the registered repositories")
            .err());
    }
    let repositories: Vec<RepositoryDto> = client.get_json("/v1/repositories").await?;
    let issue = match &args.from_issue {
        Some(url) => {
            let (repository, number) = issue_reference(&repositories, url)?;
            let path = format!("/v1/repositories/{repository}/issues/{number}");
            Some((repository, client.get_json::<IssueDto>(&path).await?))
        }
        None => None,
    };
    let repo_id = match (&args.repo, &issue) {
        (Some(spec), _) => pick_repository(&repositories, spec)?,
        (None, Some((repository, _))) => repository.clone(),
        (None, None) => unreachable!("refused above"),
    };
    let issue = issue.map(|(_, issue)| issue);
    let workflow = match &args.workflow {
        Some(name) => name,
        None => repositories
            .iter()
            .find(|repository| repository.id == repo_id)
            .map(|repository| &repository.default_workflow)
            .expect("the id is of this list"),
    };
    let columns = columns_of_workflow(client, workflow).await?;
    Ok(CreateStandaloneTaskRequest {
        title: nonblank(args.title).or_else(|| issue.as_ref().map(|issue| issue.title.clone())),
        description: args
            .description
            .or_else(|| issue.as_ref().map(|issue| issue.body.clone()))
            .unwrap_or_default(),
        repo_id: Some(repo_id),
        parent_id: None,
        parent_step: None,
        depends_on: Vec::new(),
        workflow: args.workflow,
        issue_url: issue.map(|issue| issue.url),
        agents: staff(&columns, args.agents, args.model, args.effort)?,
        host,
        base_branch: args.base,
    })
}

/// The body of a subtask of `parent`.
async fn subtask(
    client: &Client,
    parent: &str,
    args: CreateArgs,
    host: Option<String>,
) -> Result<CreateStandaloneTaskRequest> {
    let refused = [
        (
            args.repo.is_some(),
            "--repo is not for a subtask: it works in the repository of its parent",
        ),
        (
            args.workflow.is_some(),
            "--workflow is not for a subtask: it runs the subflow of the step of its parent",
        ),
        (
            args.base.is_some(),
            "--base is not for a subtask: a subtask starts from the branch of its parent",
        ),
    ];
    if let Some((_, reason)) = refused.iter().find(|(given, _)| *given) {
        return Err(Failure::usage(*reason).err());
    }
    let title =
        nonblank(args.title).ok_or_else(|| Failure::usage("a subtask needs --title").err())?;
    let parent = resolve::id(client, Kind::Task, parent).await?;
    let depends_on = resolve::ids(client, Kind::Task, &args.depends_on).await?;
    let above: TaskDto = client.get_json(&super::task_path(&parent)).await?;
    let step = args.parent_step.as_ref().or(above.step.as_ref());
    // A parent that is on no fan-out step has no subflow to check here: the
    // daemon refuses the create, and its message names the step.
    let columns: Vec<String> = above
        .steps
        .iter()
        .find(|of_parent| Some(&of_parent.id) == step)
        .and_then(|of_parent| of_parent.subflow.as_ref())
        .into_iter()
        .flatten()
        .flat_map(|entry| match entry {
            WorkflowEntryDto::Step(step) => match &step.members {
                Some(members) => members.iter().map(|member| member.id.clone()).collect(),
                None if step.session.is_some() => Vec::new(),
                None => vec![step.id.clone()],
            },
            // The saved steps of a task have their includes expanded.
            WorkflowEntryDto::Include(_) => Vec::new(),
        })
        .collect();
    Ok(CreateStandaloneTaskRequest {
        title: Some(title),
        description: args.description.unwrap_or_default(),
        repo_id: None,
        parent_id: Some(parent),
        parent_step: args.parent_step,
        depends_on,
        workflow: None,
        issue_url: None,
        agents: staff(&columns, args.agents, args.model, args.effort)?,
        host,
        base_branch: None,
    })
}

fn nonblank(text: Option<String>) -> Option<String> {
    text.filter(|text| !text.trim().is_empty())
}

/// The id of each step and each member of the workflow `name` that takes an
/// agent, its includes expanded.
async fn columns_of_workflow(client: &Client, name: &str) -> Result<Vec<String>> {
    let workflows: Vec<WorkflowDto> = client.get_json("/v1/workflows").await?;
    let Some(chosen) = workflows.iter().find(|workflow| workflow.name == name) else {
        return Err(Failure::not_found(format!("no workflow is named {name}"))
            .hint("ariadne workflow ls lists the workflows")
            .err());
    };
    let mut catalog = WorkflowCatalog::default();
    for workflow in &workflows {
        catalog.insert(&workflow.name, &workflow.document);
    }
    let steps = parse(&chosen.document)
        .and_then(|workflow| catalog.expand(&workflow))
        .map_err(|e| Failure::conflict(format!("the workflow {name} cannot run: {e}")).err())?;
    Ok(steps.iter().flat_map(agent_columns).collect())
}

/// The ids that one agent each works in `step`: its members, or its own. A
/// step with a `session` runs in the session of a step above.
fn agent_columns(step: &WorkflowStep) -> Vec<String> {
    match (step.members.is_empty(), &step.session) {
        (false, _) => step.members.iter().map(|m| m.id.clone()).collect(),
        (true, Some(_)) => Vec::new(),
        (true, None) => vec![step.id.clone()],
    }
}

/// The agent of each of `columns`: that of its `--agent`, else one on `model`
/// with the skills of the step. A column with neither refuses the create.
fn staff(
    columns: &[String],
    mut agents: Vec<AgentAssignment>,
    model: Option<String>,
    effort: Option<String>,
) -> Result<Vec<AgentAssignment>> {
    let open: Vec<&str> = columns
        .iter()
        .map(String::as_str)
        .filter(|column| !agents.iter().any(|a| a.step.as_deref() == Some(column)))
        .collect();
    if open.is_empty() {
        return Ok(agents);
    }
    let Some(model) = model else {
        return Err(Failure::usage(format!(
            "no model for {} — a model is required for each step",
            open.join(", ")
        ))
        .hint("give --model MODEL for each of them, or --agent STEP=MODEL for one")
        .err());
    };
    let filled: Vec<AgentAssignment> = open
        .into_iter()
        .map(|step| AgentAssignment {
            step: Some(step.to_string()),
            skills: Vec::new(),
            model: model.clone(),
            effort: effort.clone(),
            brief: None,
        })
        .collect();
    agents.extend(filled);
    Ok(agents)
}

/// Match an issue URL to one enabled registered repository and its issue number.
fn issue_reference(repositories: &[RepositoryDto], url: &str) -> Result<(String, i64)> {
    let (_, rest) = url
        .split_once("://")
        .ok_or_else(|| anyhow::anyhow!("invalid issue URL"))?;
    let (host, path) = rest
        .split_once('/')
        .ok_or_else(|| anyhow::anyhow!("invalid issue URL"))?;
    let (repository_path, number) = path
        .rsplit_once("/issues/")
        .ok_or_else(|| anyhow::anyhow!("invalid issue URL"))?;
    let number: i64 = number
        .parse()
        .map_err(|_| anyhow::anyhow!("invalid issue number"))?;
    let repository_path = repository_path.trim_end_matches("/-");
    let repository = repositories
        .iter()
        .find(|repository| {
            repository.forge.as_ref().is_some_and(|forge| {
                forge.enabled
                    && forge.host.eq_ignore_ascii_case(host)
                    && format!("{}/{}", forge.owner, forge.name)
                        .eq_ignore_ascii_case(repository_path)
            })
        })
        .ok_or_else(|| anyhow::anyhow!("no enabled repository matches {url}"))?;
    Ok((repository.id.clone(), number))
}

/// The repository a `--repo` argument names: by id, or by the absolute path it
/// was registered with. The same checkout can be registered once per base
/// branch, so a path that names several says so instead of picking one.
fn pick_repository(repos: &[RepositoryDto], spec: &str) -> Result<String> {
    if let Some(repo) = repos.iter().find(|r| r.id == spec) {
        return Ok(repo.id.clone());
    }
    let by_path: Vec<&RepositoryDto> = repos.iter().filter(|r| r.path == spec).collect();
    match by_path.as_slice() {
        [repo] => Ok(repo.id.clone()),
        [] => by_short_id(repos, spec),
        several => bail!(
            "{spec} is registered on several base branches ({}) — name the one you mean by id",
            several
                .iter()
                .map(|r| format!("{} = {}", r.base_branch, r.id))
                .collect::<Vec<_>>()
                .join(", ")
        ),
    }
}

/// The registered repository a short id names: the `…last8` every table and
/// the UI show, or the head of one. Only ids — a path that matches none of
/// them is not a typo to disambiguate but a repository nobody registered.
fn by_short_id(repos: &[RepositoryDto], spec: &str) -> Result<String> {
    let catalog = resolve::among(
        Kind::Repo,
        repos
            .iter()
            .map(|r| resolve::row(&r.id, format!("{} [{}]", r.path, r.base_branch))),
    );
    match catalog.pick(spec) {
        Ok(row) => Ok(row.id.clone()),
        Err(e) if crate::error::exit(&e) == crate::error::Exit::NotFound => Err(
            crate::error::Failure::not_found(format!("unknown repository \"{spec}\""))
                .hint(format!("register it first with: ariadne repo add {spec}"))
                .err(),
        ),
        Err(e) => Err(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::commands::fixtures::repository;

    /// Two repositories, one of them registered on two base branches.
    fn repos() -> Vec<RepositoryDto> {
        vec![
            repository("01REPOAPI", "/home/me/api", "main"),
            repository("01REPOUI", "/home/me/ui", "main"),
            repository("01REPOUINEXT", "/home/me/ui", "next"),
        ]
    }

    #[test]
    fn a_repository_is_named_by_id_or_by_path() {
        assert_eq!(pick_repository(&repos(), "01REPOAPI").unwrap(), "01REPOAPI");
        assert_eq!(
            pick_repository(&repos(), "/home/me/api").unwrap(),
            "01REPOAPI"
        );
    }

    /// Nothing is registered on the fly any more, so the refusal says where
    /// registering happens — and it is a missing thing, which exits 4.
    #[test]
    fn an_unknown_repository_points_at_repo_add() {
        let err = pick_repository(&repos(), "/home/me/other").unwrap_err();
        assert!(
            crate::error::human_line(&err).contains("ariadne repo add /home/me/other"),
            "{err}"
        );
        assert_eq!(crate::error::exit(&err), crate::error::Exit::NotFound);
    }

    /// A repository is named by the same short spellings as everything else:
    /// the `…last8` the tables print, or the head of an id.
    #[test]
    fn a_repository_is_named_by_a_short_id_too() {
        let repos = [repository(
            "01m0repo00000000000000abcd",
            "/home/me/api",
            "main",
        )];
        assert_eq!(
            pick_repository(&repos, "000abcd").unwrap(),
            "01m0repo00000000000000abcd"
        );
        assert_eq!(
            pick_repository(&repos, "01M0REPO").unwrap(),
            "01m0repo00000000000000abcd"
        );
    }

    /// One checkout, two base branches: the path alone does not say which.
    #[test]
    fn a_path_on_several_base_branches_is_ambiguous() {
        let err = pick_repository(&repos(), "/home/me/ui").unwrap_err();
        assert!(err.to_string().contains("01REPOUINEXT"), "{err}");
        assert!(err.to_string().contains("by id"), "{err}");
    }
}
