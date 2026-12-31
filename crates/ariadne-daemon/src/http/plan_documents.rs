//! The plan document of a goal (046): its revisions, and the check of each
//! save.
//!
//! The text alone answers the grammar ([`ariadne_core::plan_document`]). The
//! check here asks what a task creation asks ([`super::tasks`]): the
//! repositories and the columns of the goal, the skills, and the models of
//! the host that a task names or of the ones that could run it. Each refusal
//! becomes a problem on the line that causes it, and the revision keeps them.

use std::collections::{HashMap, HashSet};
use std::path::Path as FilePath;

use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use serde::Deserialize;

use ariadne_api::plan_documents::{PlanDocumentDto, PlanDocumentQuery, SavePlanDocumentRequest};
use ariadne_api::tasks::LOCAL_HOST;
use ariadne_core::Actor;
use ariadne_core::models::effort_error;
use ariadne_core::plan_document::{
    Located, PlanAgent, PlanDocumentAuthor, PlanProblem, PlanTask, parse,
};
use ariadne_store::{
    GoalStep, NewPlanRevision, Repository, no_skill, skill_seat_refusal, staffable_column,
    staffed_skills, unstaffed_columns,
};

use super::AppState;
use super::caller::call_ctx;
use super::convert::plan_document_dto;
use super::error::{ApiError, ApiResult, Json};
use super::tasks::{FarHost, far_host};
use super::{pins, placement, source_tasks};

/// Read the plan document of a goal: its last revision, or the one the query
/// names.
#[utoipa::path(get, path = "/v1/goals/{id}/plan", tag = "goals",
    params(("id" = String, Path, description = "goal id"), PlanDocumentQuery),
    responses((status = 200, body = PlanDocumentDto), (status = 404)))]
pub(super) async fn get(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Query(query): Query<PlanDocumentQuery>,
) -> ApiResult<Json<PlanDocumentDto>> {
    let goal = state.store.get_goal(&id).await?;
    let document = match query.revision {
        Some(revision) => Some(
            state
                .store
                .plan_document_revision(&goal.id, revision)
                .await?,
        ),
        None => state.store.plan_document(&goal.id).await?,
    };
    Ok(Json(match document {
        Some(document) => plan_document_dto(document),
        None => PlanDocumentDto {
            goal_id: goal.id,
            revision: 0,
            author: None,
            text: String::new(),
            problems: Vec::new(),
        },
    }))
}

/// Save the next revision of the plan document of a goal in planning, with
/// the problems its check finds. A text that has problems is saved too.
#[utoipa::path(put, path = "/v1/goals/{id}/plan", tag = "goals",
    request_body = SavePlanDocumentRequest,
    params(("id" = String, Path, description = "goal id")),
    responses((status = 200, body = PlanDocumentDto), (status = 400), (status = 403), (status = 404),
        (status = 409, description = "the goal is not in planning, or the base is not the last revision")))]
pub(super) async fn save(
    State(state): State<AppState>,
    Path(id): Path<String>,
    headers: HeaderMap,
    Json(req): Json<SavePlanDocumentRequest>,
) -> ApiResult<Json<PlanDocumentDto>> {
    let ctx = call_ctx(&state.store, &headers).await?;
    let author = match ctx.actor {
        Actor::User => PlanDocumentAuthor::User,
        Actor::Orchestrator => PlanDocumentAuthor::Orchestrator,
        _ => {
            return Err(ApiError::forbidden(
                "only the orchestrator or the user may save the plan document",
            ));
        }
    };
    if let Some(session) = &ctx.session
        && session.goal_id.as_deref() != Some(id.as_str())
    {
        return Err(ApiError::forbidden("session belongs to a different goal"));
    }
    let goal = state.store.get_goal(&id).await?;
    // One line break, so a line has one number for the check and an editor.
    let text = req.text.replace("\r\n", "\n").replace('\r', "\n");
    let problems = check(&state, &goal.id, &text, author).await?;
    let document = state
        .store
        .save_plan_document(NewPlanRevision {
            goal_id: goal.id,
            base_revision: req.base_revision,
            author,
            text,
            problems,
        })
        .await?;
    Ok(Json(plan_document_dto(document)))
}

/// Every problem of `text` as the plan document of goal `goal_id` that
/// `author` saves, in the order of the lines.
async fn check(
    state: &AppState,
    goal_id: &str,
    text: &str,
    author: PlanDocumentAuthor,
) -> ApiResult<Vec<PlanProblem>> {
    let (document, problems) = parse(text);
    let mut check = Check {
        state,
        author,
        repositories: state.store.list_goal_repositories(goal_id).await?,
        steps: state.store.goal_steps(goal_id).await?,
        skills: state
            .store
            .list_skills()
            .await?
            .into_iter()
            .map(|skill| skill.name)
            .collect(),
        hosts: HashMap::new(),
        runnable: HashMap::new(),
        problems,
    };
    for task in &document.tasks {
        check.task(task).await?;
    }
    let mut problems = check.problems;
    problems.sort_by_key(|problem| problem.line);
    Ok(problems)
}

/// What a refusal of a task creation says as a problem. A failure of the
/// daemon itself is no fact about the document: it stays an error.
fn refusal<T>(result: ApiResult<T>) -> ApiResult<Result<T, String>> {
    match result {
        Ok(value) => Ok(Ok(value)),
        Err(error) if error.status == StatusCode::INTERNAL_SERVER_ERROR => Err(error),
        Err(error) => Ok(Err(error.body.error.message)),
    }
}

/// A far host that a task names, with the skills it holds.
struct Far {
    host: FarHost,
    skills: HashSet<String>,
}

/// An entry of the `GET /v1/skills` of a host, as far as the check reads it.
#[derive(Deserialize)]
struct NamedSkill {
    name: String,
}

/// The check of one save. It asks each host once for each repository, and
/// for each set of models once where they can run.
struct Check<'a> {
    state: &'a AppState,
    author: PlanDocumentAuthor,
    repositories: Vec<Repository>,
    steps: Vec<GoalStep>,
    /// The skills of this daemon.
    skills: HashSet<String>,
    /// By host and repository id.
    hosts: HashMap<(String, String), Result<Far, String>>,
    /// By repository id and models.
    runnable: HashMap<(String, Vec<String>), Result<bool, String>>,
    problems: Vec<PlanProblem>,
}

impl Check<'_> {
    fn problem(&mut self, line: usize, message: impl Into<String>) {
        self.problems.push(PlanProblem::new(line, message));
    }

    async fn task(&mut self, task: &PlanTask) -> ApiResult<()> {
        let repositories = match resolve_repository(&self.repositories, task) {
            Ok(repository) => vec![repository],
            Err(problem) => {
                self.problems.push(problem);
                // The rest of the task holds where one of them can run it.
                self.repositories.clone()
            }
        };
        self.columns(task);
        if let Some(host) = &task.host
            && host.value != LOCAL_HOST
        {
            return self.far_task(task, host, &repositories).await;
        }
        let skills = self.skills.clone();
        self.staffed_skills(task, &skills)?;
        if task.host.is_none() {
            return self.unplaced_task(task, &repositories).await;
        }
        for agent in &task.agents {
            self.local_pin(agent).await?;
        }
        Ok(())
    }

    /// Each agent is on a column that takes one, and each such column has one.
    fn columns(&mut self, task: &PlanTask) {
        for agent in &task.agents {
            if let Err(why) = staffable_column(&self.steps, &agent.column) {
                self.problems.push(PlanProblem::new(agent.line, why));
            }
        }
        let staffed: Vec<String> = task.agents.iter().map(|a| a.column.clone()).collect();
        for column in unstaffed_columns(&self.steps, &staffed) {
            self.problems.push(PlanProblem::new(
                task.line,
                format!("no agent is on column {column}; add `#### {column}` to the task"),
            ));
        }
    }

    /// Each skill an agent loads is one of `catalog` that a task agent can
    /// load. A named one is a problem of its `Skills:` line, one that comes
    /// from a column is a problem of the agent.
    fn staffed_skills(&mut self, task: &PlanTask, catalog: &HashSet<String>) -> ApiResult<()> {
        for agent in &task.agents {
            let named = agent.skills.as_ref();
            let names = named.map(|skills| skills.value.clone()).unwrap_or_default();
            let loaded = match staffable_column(&self.steps, &agent.column) {
                Ok(step) => staffed_skills(&self.steps, step, names.clone())?,
                Err(_) => names.clone(),
            };
            for skill in loaded {
                let line = match named {
                    Some(skills) if names.contains(&skill) => skills.line,
                    _ => agent.line,
                };
                if let Some(why) = skill_seat_refusal(&skill) {
                    self.problem(line, why);
                } else if !catalog.contains(&skill) {
                    self.problem(line, no_skill(&skill));
                }
            }
        }
        Ok(())
    }

    /// The model and the effort of an agent that this daemon runs, as the
    /// author of the save may staff it.
    async fn local_pin(&mut self, agent: &PlanAgent) -> ApiResult<()> {
        let Some(model) = &agent.model else {
            return Ok(());
        };
        if let Err(why) = self.pin(&model.value, None).await? {
            self.problem(model.line, why);
        } else if let Some(effort) = &agent.effort
            && let Err(why) = self.pin(&model.value, Some(&effort.value)).await?
        {
            self.problem(effort.line, why);
        }
        Ok(())
    }

    async fn pin(&self, model: &str, effort: Option<&str>) -> ApiResult<Result<(), String>> {
        let (store, registry) = (&self.state.store, &self.state.agent_registry);
        let pin = match self.author {
            PlanDocumentAuthor::User => pins::chosen(store, registry, Some(model), effort).await,
            PlanDocumentAuthor::Orchestrator => {
                pins::staffed(store, registry, Some(model), effort).await
            }
        };
        refusal(pin.map(|_| ()))
    }

    /// A task that names a far host: the host is ready and takes far tasks,
    /// it holds the repository, and it has the skills, the models and the
    /// efforts. A far host turns down a model that is off there, whoever
    /// staffs it.
    async fn far_task(
        &mut self,
        task: &PlanTask,
        host: &Located<String>,
        repositories: &[Repository],
    ) -> ApiResult<()> {
        let mut found = Err(String::new());
        for repository in repositories {
            let key = (host.value.clone(), repository.id.clone());
            if !self.hosts.contains_key(&key) {
                let far = refusal(far(self.state, &host.value, repository).await)?;
                self.hosts.insert(key.clone(), far);
            }
            match &self.hosts[&key] {
                Ok(_) => {
                    found = Ok(key);
                    break;
                }
                Err(why) => found = Err(why.clone()),
            }
        }
        let key = match found {
            Ok(key) => key,
            Err(why) => {
                self.problem(host.line, why);
                return Ok(());
            }
        };
        let far = self.hosts.remove(&key).expect("the host was found");
        if let Ok(far) = &far {
            self.staffed_skills(task, &far.skills)?;
            for agent in &task.agents {
                let Some(model) = &agent.model else { continue };
                let entry = match refusal(far.host.model(&model.value, true))? {
                    Ok(entry) => entry,
                    Err(why) => {
                        self.problem(model.line, why);
                        continue;
                    }
                };
                let efforts: Vec<String> = entry.efforts.iter().map(|e| e.id.clone()).collect();
                if let Some(effort) = &agent.effort
                    && effort.value != "default"
                    && let Some(why) = effort_error(Some(&efforts), &effort.value)
                {
                    self.problem(effort.line, why);
                }
            }
        }
        self.hosts.insert(key, far);
        Ok(())
    }

    /// A task that names no host: one host must be able to run all its
    /// models. Where none can, each model that no host runs is a problem; if
    /// each one alone has a host, the task is.
    async fn unplaced_task(
        &mut self,
        task: &PlanTask,
        repositories: &[Repository],
    ) -> ApiResult<()> {
        let mut agents = Vec::new();
        for agent in &task.agents {
            let Some(model) = &agent.model else { continue };
            match refusal(pins::spelled(&model.value))? {
                Ok(()) => agents.push((agent, model)),
                Err(why) => self.problem(model.line, why),
            }
        }
        let models: Vec<String> = agents.iter().map(|(_, m)| m.value.clone()).collect();
        if models.is_empty() || repositories.is_empty() {
            return Ok(());
        }
        let together = self.runs(repositories, models).await?;
        let mut alone = true;
        for (agent, model) in agents {
            let here = match &together {
                Ok(here) => *here,
                Err(_) => match self.runs(repositories, vec![model.value.clone()]).await? {
                    Ok(here) => here,
                    Err(why) => {
                        alone = false;
                        self.problem(model.line, why);
                        continue;
                    }
                },
            };
            if here {
                self.local_pin(agent).await?;
            }
        }
        if let Err(why) = together
            && alone
        {
            self.problem(task.line, why);
        }
        Ok(())
    }

    /// Whether a host can run `models` on one of `repositories`: true where
    /// this daemon can, false where only a far host can, else why none can.
    async fn runs(
        &mut self,
        repositories: &[Repository],
        models: Vec<String>,
    ) -> ApiResult<Result<bool, String>> {
        let mut verdict = Err(String::new());
        for repository in repositories {
            let key = (repository.id.clone(), models.clone());
            if !self.runnable.contains_key(&key) {
                let runs =
                    placement::runnable(self.state, repository, &models, false, None).await?;
                let runs = runs.map_err(|refusals| {
                    format!(
                        "no host is eligible for this task. {}",
                        placement::reasons(refusals)
                    )
                });
                self.runnable.insert(key.clone(), runs);
            }
            verdict = self.runnable[&key].clone();
            if verdict.is_ok() {
                break;
            }
        }
        Ok(verdict)
    }
}

/// Far host `name`, as a far task of `repository` needs it.
async fn far(state: &AppState, name: &str, repository: &Repository) -> ApiResult<Far> {
    let host = far_host(state, name, repository).await?;
    source_tasks::worker_protocol(state, name, &host.client, false).await?;
    let skills: Vec<NamedSkill> = host
        .client
        .get_json("/v1/skills")
        .await
        .map_err(|error| super::tasks::far_error(name, error))?;
    Ok(Far {
        host,
        skills: skills.into_iter().map(|skill| skill.name).collect(),
    })
}

/// The repository of `task` among the `repositories` of the goal, or the
/// problem. A task names one by its id, its path, its folder, or its name on
/// the forge, alone or after its owner; a goal with one needs no name.
fn resolve_repository(
    repositories: &[Repository],
    task: &PlanTask,
) -> Result<Repository, PlanProblem> {
    let known = || {
        let paths: Vec<&str> = repositories.iter().map(|r| r.path.as_str()).collect();
        paths.join(", ")
    };
    let Some(named) = &task.repository else {
        return match repositories {
            [only] => Ok(only.clone()),
            _ => Err(PlanProblem::new(
                task.line,
                format!(
                    "the goal has {} repositories; name one with `Repository:`: {}",
                    repositories.len(),
                    known()
                ),
            )),
        };
    };
    let name = named.value.as_str();
    let exact = repositories.iter().find(|r| r.id == name || r.path == name);
    let matches: Vec<&Repository> = match exact {
        Some(repository) => vec![repository],
        None => repositories.iter().filter(|r| goes_by(r, name)).collect(),
    };
    match matches[..] {
        [only] => Ok(only.clone()),
        [] => Err(PlanProblem::new(
            named.line,
            format!(
                "repository {name} does not belong to the goal; it has {}",
                known()
            ),
        )),
        _ => Err(PlanProblem::new(
            named.line,
            format!("more than one repository of the goal is called {name}; name its path"),
        )),
    }
}

/// Whether `name` is the folder of `repository` or its name on the forge.
fn goes_by(repository: &Repository, name: &str) -> bool {
    FilePath::new(&repository.path)
        .file_name()
        .is_some_and(|folder| folder == name)
        || repository.forge.as_ref().is_some_and(|forge| {
            forge.name == name || format!("{}/{}", forge.owner, forge.name) == name
        })
}
