//! The shipped `specification` workflow, from the description of a task to
//! its landing (planning-a-goal, from "Agents of the specification workflow"
//! to "Close of the specification").
//!
//! The agents are the stub of the harness, and `git` is real. The test does
//! the work of each agent: it commits the specification, creates the
//! subtasks, squashes each one onto the branch of the task, closes the
//! specification, and squashes the branch onto the base. Each assertion reads
//! a ref, a file, a record of the task, or the words of Ariadne.

use std::path::{Path, PathBuf};

use ariadne_api::tasks::TaskDto;
use ariadne_core::{Seat, TaskStatus};
use ariadne_store::{AgentSession, Repository, Task};
use axum::http::StatusCode;
use serde_json::{Value, json};

use crate::approvals::{approve, send_back};
use crate::common::forge::{StubForgeCli, stub_forge_cli};
use crate::common::{
    Harness, TIMEOUT, as_session, eventually, eventually_some, harness, post_json, sh, test_pin,
    with_forge,
};
use crate::questions::{answer_uri, asking, open_question, reply_of};
use crate::subtasks::on_step;
use crate::workflow_pull_request::script;
use crate::workflow_steps::session_at;

const COMMIT: &str = "git add -A && git -c user.name=Test -c user.email=test@test commit -qm";

/// The steps of `specification` that take an agent. The last `land` runs in
/// the session of `specify`.
const STAFFED: [&str; 4] = ["specify", "review-spec", "plan", "validate"];

/// A task on the shipped `specification`, with the repository that it works
/// in.
pub(crate) struct Flow {
    pub(crate) h: Harness,
    pub(crate) task: Task,
    repo: Repository,
    /// The stub of the forge CLI, which lives as long as the harness.
    forge: Option<StubForgeCli>,
}

/// A task on `specification` in a repository that lands by a squash merge,
/// with no remote.
pub(crate) async fn flow() -> Flow {
    started(harness().scheduler().await, None).await
}

/// [`flow`] in a repository with the remote `origin`, which lands by a
/// request.
async fn request_flow() -> Flow {
    let forge = stub_forge_cli(script("OPEN", "unused", &[], &[]));
    let h = harness().forge_cli(&forge).scheduler().await;
    started(h, Some(forge)).await
}

async fn started(h: Harness, forge: Option<StubForgeCli>) -> Flow {
    let repo = h.repository(&h.git_repo("notes-repo")).await;
    if forge.is_some() {
        with_forge(&h, &repo).await;
        h.land_by_request(&repo.id).await;
    }
    let agents: Vec<Value> = STAFFED
        .iter()
        .map(|step| json!({"step": step, "model": test_pin().model}))
        .collect();
    let task: TaskDto = h
        .json(
            post_json(
                "/v1/tasks",
                json!({"title": "Add host notes", "repo_id": repo.id, "host": "local",
                       "workflow": "specification", "agents": agents}),
            ),
            StatusCode::CREATED,
        )
        .await;
    let task = h.store.get_task(&task.id).await.unwrap();
    Flow {
        h,
        task,
        repo,
        forge,
    }
}

impl Flow {
    async fn read(&self) -> Task {
        self.h.store.get_task(&self.task.id).await.unwrap()
    }

    /// The worktree of the task, which exists after `specify` starts.
    async fn worktree(&self) -> PathBuf {
        PathBuf::from(self.read().await.worktree_path.expect("the worktree"))
    }

    fn primary(&self) -> &Path {
        Path::new(&self.repo.path)
    }

    /// The tip of the branch of the task.
    async fn tip(&self) -> String {
        let task = self.read().await;
        sh(
            self.primary(),
            &format!("git rev-parse refs/heads/{}", task.branch),
        )
    }

    /// The subjects of the commits that the branch of the task has past the
    /// base, oldest first.
    async fn subjects(&self) -> Vec<String> {
        let task = self.read().await;
        sh(
            self.primary(),
            &format!(
                "git log --reverse --format=%s {}..{}",
                self.repo.base_branch, task.branch
            ),
        )
        .lines()
        .map(str::to_string)
        .collect()
    }

    /// The agent of `specify` writes the specification and commits it, then
    /// passes its step.
    async fn specify(&self) -> AgentSession {
        let specify = session_at(&self.h, &self.task, "specify").await;
        sh(
            &self.worktree().await,
            &format!(
                "mkdir -p spec && printf '%s\\n' '- [ ] 1.1 The store' '- [ ] 1.2 The route' \
                 > spec/notes.md && {COMMIT} 'docs(specs): specify host notes'"
            ),
        );
        self.h
            .complete_step(&self.task, &specify, "The specification is written.")
            .await;
        specify
    }

    /// The session of the agent of `step` that was told `words`: the newest
    /// one, because a later round can start a new session for an agent.
    async fn briefed(&self, step: &str, words: &str) -> AgentSession {
        let agent = self
            .h
            .store
            .list_task_agents(&self.task.id)
            .await
            .unwrap()
            .into_iter()
            .find(|agent| agent.step == step)
            .expect("the agent of the step");
        eventually_some(TIMEOUT, words, || async {
            self.h
                .sessions_of(&self.task.id)
                .await
                .into_iter()
                .rev()
                .find(|session| {
                    session.task_agent_id.as_ref() == Some(&agent.id)
                        && self.h.told(&session.id).contains(words)
                })
        })
        .await
    }

    /// The agent of `review-spec` reads the report `after` of `specify` and
    /// passes its step, and the task waits for the user.
    async fn review(&self, after: &str) -> AgentSession {
        let review = self.briefed("review-spec", after).await;
        let answer = self
            .h
            .complete_step(&self.task, &review, "The specification holds.")
            .await;
        assert_eq!(answer["wait"], "approval");
        assert_eq!(answer["step"], "review-spec");
        review
    }

    /// The task on `plan`, after the specification, its review and the
    /// approval of the user: the sessions of `specify` and of `plan`.
    pub(crate) async fn planning(&self) -> (AgentSession, AgentSession) {
        let specify = self.specify().await;
        self.review("The specification is written.").await;
        let approved = approve(&self.h, &self.task, json!({})).await;
        assert_eq!(approved.step.as_deref(), Some("plan"));
        let plan = session_at(&self.h, &self.task, "plan").await;
        (specify, plan)
    }

    /// The request that creates a subtask with a develop and a review agent.
    fn subtask_request(
        &self,
        by: &AgentSession,
        title: &str,
        depends_on: &[&Task],
    ) -> axum::http::Request<axum::body::Body> {
        let agents: Vec<Value> = ["develop", "review"]
            .iter()
            .map(|step| json!({"step": step, "model": test_pin().model}))
            .collect();
        let depends_on: Vec<&str> = depends_on.iter().map(|task| task.id.as_str()).collect();
        as_session(
            "/v1/tasks",
            &by.id,
            json!({"title": title, "parent_id": self.task.id, "host": "local", "agents": agents,
                   "depends_on": depends_on}),
        )
    }

    /// A subtask that the agent of `plan` creates.
    async fn subtask(&self, plan: &AgentSession, title: &str, depends_on: &[&Task]) -> Task {
        let made: TaskDto = self
            .h
            .json(
                self.subtask_request(plan, title, depends_on),
                StatusCode::CREATED,
            )
            .await;
        self.h.store.get_task(&made.id).await.unwrap()
    }

    /// The two agents of `subtask` build `file`, review it and land it: one
    /// squashed commit on the branch of the task, which the worktree of the
    /// task fast-forwards to. Answers the sha of that commit.
    async fn build_and_land(&self, subtask: &Task, file: &str, subject: &str) -> String {
        let develop = session_at(&self.h, subtask, "develop").await;
        let worktree = PathBuf::from(develop.worktree_path.as_deref().unwrap());
        sh(
            &worktree,
            &format!(
                "echo one > {file} && {COMMIT} 'wip: one' && echo two >> {file} && {COMMIT} 'wip: two'"
            ),
        );
        self.h
            .complete_step(subtask, &develop, "The item is built.")
            .await;
        let review = session_at(&self.h, subtask, "review").await;
        self.h
            .complete_step(subtask, &review, "The change holds.")
            .await;

        let parent = self.read().await;
        let sha = sh(
            &worktree,
            &format!(
                "git reset -q --soft {} && {COMMIT} '{subject}' && git rev-parse HEAD",
                parent.branch
            ),
        );
        let subtask = self.h.store.get_task(&subtask.id).await.unwrap();
        sh(
            &self.worktree().await,
            &format!("git merge -q --ff-only {}", subtask.branch),
        );
        let landed: TaskDto = self
            .h
            .json(
                as_session(
                    &format!("/v1/tasks/{}/step/complete", subtask.id),
                    &develop.id,
                    json!({"reason": "Landed.", "merge_commit": sha}),
                ),
                StatusCode::OK,
            )
            .await;
        assert_eq!(landed.status, TaskStatus::Finished);
        sha
    }

    /// The agent of `validate` closes the specification, commits the close
    /// and passes its step.
    async fn validate(&self) -> AgentSession {
        on_step(&self.h, &self.task, "validate").await;
        let validate = session_at(&self.h, &self.task, "validate").await;
        self.close(&validate).await;
        validate
    }

    /// The work of [`Self::validate`], by the session `validate`.
    async fn close(&self, validate: &AgentSession) {
        sh(
            &self.worktree().await,
            &format!(
                "mkdir -p spec/closed && git mv spec/notes.md spec/closed/notes.md && \
                 {COMMIT} 'docs(specs): close host notes'"
            ),
        );
        self.h
            .complete_step(&self.task, validate, "Each requirement holds.")
            .await;
    }

    /// The seat text, the supplements and the skill index that `session` was
    /// launched with.
    fn system_prompt(&self, session: &AgentSession) -> String {
        self.h
            .launch_file(&session.id)
            .expect("the launch file")
            .system_prompt
    }
}

/// The name of each skill in the index of a system prompt, in its order.
fn indexed_skills(system_prompt: &str) -> Vec<String> {
    let (_, index) = system_prompt
        .split_once("Your skills.")
        .expect("the skill index");
    index
        .lines()
        .filter_map(|line| line.strip_prefix("- "))
        .filter_map(|line| line.split_once(':'))
        .map(|(name, _)| name.to_string())
        .collect()
}

/// A task goes from its specification to one squashed commit on its base:
/// the specification, its review, the approval of the user, two subtasks,
/// the validation with the close, and the landing by the session of
/// `specify` (planning-a-goal, "Agents of the specification workflow",
/// "Specification by the agent of specify", "Review of the specification",
/// "Approval of the specification", "Subtasks from the work list", "Pass of
/// the plan step", "Validation of the task", "Close of the specification",
/// "Last landing by the agent of specify").
#[tokio::test]
async fn a_task_runs_from_its_specification_to_its_landing() {
    let f = flow().await;
    let h = &f.h;
    let base_before = sh(f.primary(), "git rev-parse main");

    // `specify`: the `committed` gate refuses a worktree with no commit.
    let specify = session_at(h, &f.task, "specify").await;
    assert_eq!(specify.seat(), Some(Seat::Agent));
    let refused = h
        .error(
            as_session(
                &format!("/v1/tasks/{}/step/complete", f.task.id),
                &specify.id,
                json!({"reason": "Written."}),
            ),
            StatusCode::CONFLICT,
        )
        .await;
    assert_eq!(refused.error.code, "step_gate_failed");
    let specify = f.specify().await;
    assert_eq!(
        indexed_skills(&f.system_prompt(&specify)),
        ["spec-writing", "merge", "openspec"]
    );

    // `review-spec`: the agent passes, and the task waits for the user. No
    // subtask exists before the approval.
    let review = f.review("The specification is written.").await;
    assert_eq!(review.seat(), Some(Seat::Agent));
    assert_eq!(
        indexed_skills(&f.system_prompt(&review)),
        ["spec-review", "openspec"]
    );
    let waiting = f.read().await;
    assert!(waiting.waits_for_approval());
    assert_eq!(waiting.step.as_deref(), Some("review-spec"));
    h.error(
        post_json(
            "/v1/tasks",
            json!({"title": "Too early", "parent_id": f.task.id, "host": "local",
                   "agents": [{"step": "develop", "model": test_pin().model},
                              {"step": "review", "model": test_pin().model}]}),
        ),
        StatusCode::CONFLICT,
    )
    .await;

    // The approval moves the task to `plan`, whose agent has the
    // orchestrator seat and the `orchestration` skill.
    let approved = approve(h, &f.task, json!({})).await;
    assert_eq!(approved.step.as_deref(), Some("plan"));
    let plan = session_at(h, &f.task, "plan").await;
    assert_eq!(plan.seat(), Some(Seat::Orchestrator));
    assert_eq!(
        indexed_skills(&f.system_prompt(&plan)),
        ["orchestration", "openspec"]
    );

    // Two subtasks, where the second waits for the first. The pass of `plan`
    // starts them, with no answer of the user.
    let store = f.subtask(&plan, "Write the store", &[]).await;
    let route = f.subtask(&plan, "Write the route", &[&store]).await;
    assert_eq!(h.status(&store.id).await, TaskStatus::Pending);
    let passed = h
        .complete_step(&f.task, &plan, "Write the store: 1.1\nWrite the route: 1.2")
        .await;
    assert_eq!(passed["step"], "plan");
    assert_eq!(passed["wait"], "subtasks");
    let steps: Vec<String> = h
        .store
        .task_steps(&store)
        .await
        .unwrap()
        .into_iter()
        .map(|step| step.id)
        .collect();
    assert_eq!(steps, ["develop", "review", "land"]);

    let first = f
        .build_and_land(&store, "store.rs", "feat: add the store")
        .await;
    // The second subtask starts from the branch of the task, with the
    // specification and the first subtask on it.
    let develop = session_at(h, &route, "develop").await;
    let worktree = PathBuf::from(develop.worktree_path.as_deref().unwrap());
    assert!(worktree.join("spec/notes.md").exists());
    assert_eq!(
        std::fs::read_to_string(worktree.join("store.rs")).unwrap(),
        "one\ntwo\n"
    );
    assert_eq!(
        indexed_skills(&f.system_prompt(&develop)),
        ["coding", "merge"]
    );
    let second = f
        .build_and_land(&route, "route.rs", "feat: add the route")
        .await;
    assert_ne!(first, second);
    assert_eq!(f.tip().await, second);
    // Nothing is on the base before the last step.
    assert_eq!(sh(f.primary(), "git rev-parse main"), base_before);

    // `validate`: its agent closes the specification in the same step, and
    // the `committed` gate reads the commit of the close.
    let validate = f.validate().await;
    assert_eq!(validate.seat(), Some(Seat::Agent));
    assert_eq!(
        indexed_skills(&f.system_prompt(&validate)),
        ["validation", "openspec"]
    );
    on_step(h, &f.task, "land").await;

    // The last `land`: the session of `specify` squashes the whole branch
    // onto the base.
    eventually(
        TIMEOUT,
        "the landing to reach the session of specify",
        || async { h.prompted(&specify).contains("Land (land)") },
    )
    .await;
    let task = f.read().await;
    let sha = sh(
        &f.worktree().await,
        &format!(
            "git reset -q --soft main && {COMMIT} 'feat: add host notes' && git rev-parse HEAD"
        ),
    );
    sh(
        f.primary(),
        &format!("git merge -q --ff-only {}", task.branch),
    );
    let landed: TaskDto = h
        .json(
            as_session(
                &format!("/v1/tasks/{}/step/complete", f.task.id),
                &specify.id,
                json!({"reason": "Landed.", "merge_commit": sha}),
            ),
            StatusCode::OK,
        )
        .await;
    assert_eq!(landed.status, TaskStatus::Finished);
    assert_eq!(landed.merge_commit.as_deref(), Some(sha.as_str()));

    // One commit on the base, with the closed specification and the work of
    // the two subtasks.
    assert_eq!(sh(f.primary(), "git rev-parse main"), sha);
    assert_eq!(
        sh(
            f.primary(),
            &format!("git rev-list --count {base_before}..main")
        ),
        "1"
    );
    for file in ["spec/closed/notes.md", "store.rs", "route.rs"] {
        assert!(f.primary().join(file).exists(), "{file}");
    }
    assert!(!f.primary().join("spec/notes.md").exists());

    // Four agents and four sessions, one for each step that takes an agent.
    let agents = h.store.list_task_agents(&f.task.id).await.unwrap();
    let steps: Vec<&str> = agents.iter().map(|agent| agent.step.as_str()).collect();
    assert_eq!(steps, STAFFED);
    assert_eq!(h.sessions_of(&f.task.id).await.len(), 4);
    for subtask in [&store, &route] {
        assert_eq!(h.sessions_of(&subtask.id).await.len(), 2);
    }
}

/// The agent of `specify` asks the user an open point with the question tool
/// of its client. The task stays on `specify` while the question is open, and
/// the agent reads the answer, writes it in the specification, commits and
/// passes its step (planning-a-goal, "Specification by the agent of
/// specify").
#[tokio::test]
async fn the_agent_of_specify_asks_the_user_an_open_point() {
    let h = harness().scheduler().await;
    let schema = json!({
        "type": "object",
        "properties": {"offline": {
            "type": "string", "title": "What does a note do on an offline host?",
            "oneOf": [{"const": "queue", "title": "Queue it (Recommended)"},
                      {"const": "refuse", "title": "Refuse it"}]}},
        "required": ["offline"],
    });
    h.agent.reprogram(asking(json!({
        "elicitation": {"message": "One point is open.",
                        "requestedSchema": schema, "toolCallId": "call-ask"},
    })));
    let f = started(h, None).await;
    let h = &f.h;
    let specify = session_at(h, &f.task, "specify").await;
    let question = open_question(h, &specify).await;
    assert_eq!(question.message, "One point is open.");
    assert_eq!(question.schema, schema);
    // Each agent process reads the script as it starts, so the agents of the
    // later steps ask nothing.
    h.agent.reprogram(crate::common::acp::script());

    // The question waits for the user: the task is on `specify`, with no
    // commit on its branch.
    assert_eq!(reply_of(h), None);
    assert_eq!(f.read().await.step.as_deref(), Some("specify"));
    assert!(f.subjects().await.is_empty());

    let (status, _) = h
        .send(post_json(
            &answer_uri(&specify, &question),
            json!({"action": "accept", "content": {"offline": "refuse"}}),
        ))
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let reply = eventually_some(TIMEOUT, "the answer to reach the agent", || async {
        reply_of(h)
    })
    .await;
    assert_eq!(reply["action"], "accept");
    let answer = reply["content"]["offline"].as_str().unwrap();
    assert_eq!(answer, "refuse");

    // The specification holds the answer, on the branch of the task.
    sh(
        &f.worktree().await,
        &format!(
            "mkdir -p spec && echo 'Offline host: {answer}' > spec/notes.md && \
             {COMMIT} 'docs(specs): specify host notes'"
        ),
    );
    h.complete_step(&f.task, &specify, "The open point is settled.")
        .await;
    f.review("The open point is settled.").await;
    assert_eq!(
        sh(
            f.primary(),
            &format!("git show {}:spec/notes.md", f.read().await.branch)
        ),
        "Offline host: refuse"
    );
}

/// The agent of `plan` passes its step with no commit: no gate is read, the
/// branch of the task is as `specify` left it, and the commits of that branch
/// at the validation are the specification and one squash for each subtask
/// (planning-a-goal, "No file by the reviewer and the orchestrator";
/// workflows, "The plan step").
#[tokio::test]
async fn the_plan_step_adds_no_commit_of_its_agent() {
    let f = flow().await;
    let (_, plan) = f.planning().await;
    let specified = f.tip().await;
    assert_eq!(f.subjects().await, ["docs(specs): specify host notes"]);

    let store = f.subtask(&plan, "Write the store", &[]).await;
    let route = f.subtask(&plan, "Write the route", &[&store]).await;
    let passed =
        f.h.complete_step(&f.task, &plan, "Two subtasks are planned.")
            .await;
    assert_eq!(passed["wait"], "subtasks");
    // The pass changed no ref and no file of the task.
    assert_eq!(f.tip().await, specified);
    assert_eq!(sh(&f.worktree().await, "git status --porcelain"), "");

    f.build_and_land(&store, "store.rs", "feat: add the store")
        .await;
    f.build_and_land(&route, "route.rs", "feat: add the route")
        .await;
    on_step(&f.h, &f.task, "validate").await;
    assert_eq!(
        f.subjects().await,
        [
            "docs(specs): specify host notes",
            "feat: add the store",
            "feat: add the route"
        ]
    );
    assert_eq!(sh(&f.worktree().await, "git status --porcelain"), "");
}

/// Each failure goes to the nearest agent step above: a failed review and a
/// send back go to `specify`, a failed `plan` goes to `review-spec`, a failed
/// validation goes to `plan`, and a failed last landing goes to `validate`.
/// A failure of `specify` fails the task (planning-a-goal, "Return of a
/// specification", "Specification that cannot be built", "Failed
/// validation", "Last landing by the agent of specify").
#[tokio::test]
async fn each_failure_goes_to_the_step_above() {
    let f = flow().await;
    let h = &f.h;

    // A failed review returns the task to `specify`, with the changes.
    f.specify().await;
    let review = f
        .briefed("review-spec", "The specification is written.")
        .await;
    let back = h
        .fail_step(&f.task, &review, "No test can check requirement 2.")
        .await;
    assert_eq!(back["step"], "specify");
    let specify = f
        .briefed("specify", "No test can check requirement 2.")
        .await;

    // A send back at the gate returns it too, with the note of the user.
    h.complete_step(&f.task, &specify, "Requirement 2 names its test.")
        .await;
    f.review("Requirement 2 names its test.").await;
    let moved = send_back(h, &f.task, "Cover the offline case.").await;
    assert_eq!(moved.step.as_deref(), Some("specify"));
    let specify = f.briefed("specify", "Cover the offline case.").await;

    // A failed `plan` goes to `review-spec`, and no subtask started.
    h.complete_step(&f.task, &specify, "The offline case is covered.")
        .await;
    f.review("The offline case is covered.").await;
    approve(h, &f.task, json!({})).await;
    let plan = session_at(h, &f.task, "plan").await;
    let back = h
        .fail_step(
            &f.task,
            &plan,
            "Requirements 1 and 3 contradict each other.",
        )
        .await;
    assert_eq!(back["step"], "review-spec");
    let review = f
        .briefed("review-spec", "Requirements 1 and 3 contradict each other.")
        .await;
    let tree: Vec<Task> = h.store.subtasks(&f.task.id).await.unwrap();
    assert!(tree.is_empty(), "no subtask started");

    // The reviewer passes again, the user approves, and the plan is passed
    // with no subtask: the task is on `validate`.
    h.complete_step(&f.task, &review, "The two requirements agree now.")
        .await;
    approve(h, &f.task, json!({})).await;
    let plan = f.briefed("plan", "The two requirements agree now.").await;
    assert_eq!(plan.seat(), Some(Seat::Orchestrator));
    h.complete_step(&f.task, &plan, "No subtask is open.").await;

    // A failed validation goes to `plan`, with the report.
    let validate = f.briefed("validate", "No subtask is open.").await;
    let back = h.fail_step(&f.task, &validate, "Item 1.2 is open.").await;
    assert_eq!(back["step"], "plan");
    let plan = f.briefed("plan", "Item 1.2 is open.").await;

    // The next validation passes, and a failed last landing goes back to
    // `validate`.
    h.complete_step(&f.task, &plan, "Item 1.2 is closed.").await;
    let validate = f.briefed("validate", "Item 1.2 is closed.").await;
    f.close(&validate).await;
    let specify = f.briefed("specify", "Each requirement holds.").await;
    let back = h
        .fail_step(&f.task, &specify, "A check of the squashed branch fails.")
        .await;
    assert_eq!(back["step"], "validate");
    f.briefed("validate", "A check of the squashed branch fails.")
        .await;

    // `specify` has no step above: its failure fails the task.
    let alone = flow().await;
    let first = session_at(&alone.h, &alone.task, "specify").await;
    alone
        .h
        .fail_step(&alone.task, &first, "The task cannot be specified.")
        .await;
    assert_eq!(alone.h.status(&alone.task.id).await, TaskStatus::Failed);
}

/// A failed validation returns the task to `plan`, where the orchestrator
/// creates one subtask for the defects and passes its step again. After that
/// subtask ends, the task is on `validate` again, and the specification is
/// still open (planning-a-goal, "Failed validation").
#[tokio::test]
async fn a_failed_validation_adds_a_subtask() {
    let f = flow().await;
    let h = &f.h;
    let (_, plan) = f.planning().await;
    let store = f.subtask(&plan, "Write the store", &[]).await;
    h.complete_step(&f.task, &plan, "One subtask is planned.")
        .await;
    f.build_and_land(&store, "store.rs", "feat: add the store")
        .await;
    on_step(h, &f.task, "validate").await;

    let validate = session_at(h, &f.task, "validate").await;
    let back = h
        .fail_step(
            &f.task,
            &validate,
            "The route is missing.\nItem 1.2 is open.",
        )
        .await;
    assert_eq!(back["step"], "plan");
    eventually(
        TIMEOUT,
        "the two defects to reach the orchestrator",
        || async {
            let told = h.prompted(&plan);
            told.contains("The route is missing.") && told.contains("Item 1.2 is open.")
        },
    )
    .await;
    // The specification is not closed.
    assert!(f.worktree().await.join("spec/notes.md").exists());

    // The step is not passed until its agent completes it again.
    let route = f.subtask(&plan, "Write the route", &[]).await;
    h.notify(&route.id);
    h.flush_scheduler().await;
    assert_eq!(h.status(&route.id).await, TaskStatus::Pending);
    h.complete_step(&f.task, &plan, "One subtask repairs the defects.")
        .await;
    f.build_and_land(&route, "route.rs", "feat: add the route")
        .await;
    on_step(h, &f.task, "validate").await;
    assert_eq!(h.status(&store.id).await, TaskStatus::Finished);
    assert_eq!(h.status(&route.id).await, TaskStatus::Finished);
    // The same session of `validate` judges the task again.
    eventually(TIMEOUT, "the second validation", || async {
        h.prompted(&validate)
            .contains("One subtask repairs the defects.")
    })
    .await;
}

/// Where the repository lands by a request, the session of `specify` opens
/// one request in the last `land`, from the branch of the task into its base
/// in effect. The subtasks landed on that branch, and they added no request
/// (pull-requests, "Request of a task with subtasks"; planning-a-goal, "Last
/// landing by the agent of specify").
#[tokio::test]
async fn the_last_landing_opens_one_request() {
    let f = request_flow().await;
    let h = &f.h;
    let forge = f.forge.as_ref().expect("the forge");
    // The subtasks land on the branch of the task by a squash merge, whatever
    // the landing of the repository, so the remote gets each squash.
    let (specify, plan) = f.planning().await;
    assert_eq!(
        indexed_skills(&f.system_prompt(&specify)),
        ["spec-writing", "pr-babysit", "openspec"]
    );
    let store = f.subtask(&plan, "Write the store", &[]).await;
    h.complete_step(&f.task, &plan, "One subtask is planned.")
        .await;
    let develop = session_at(h, &store, "develop").await;
    assert_eq!(
        indexed_skills(&f.system_prompt(&develop)),
        ["coding", "merge"]
    );
    let worktree = PathBuf::from(develop.worktree_path.as_deref().unwrap());
    sh(
        &worktree,
        &format!("echo one > store.rs && {COMMIT} 'wip: one'"),
    );
    h.complete_step(&store, &develop, "The item is built.")
        .await;
    let review = session_at(h, &store, "review").await;
    h.complete_step(&store, &review, "The change holds.").await;
    let parent = f.read().await;
    let sha = sh(
        &worktree,
        &format!(
            "git reset -q --soft {0} && {COMMIT} 'feat: add the store' && \
             git push -q origin HEAD:{0} && git rev-parse HEAD",
            parent.branch
        ),
    );
    let subtask = h.store.get_task(&store.id).await.unwrap();
    sh(
        &f.worktree().await,
        &format!("git merge -q --ff-only {}", subtask.branch),
    );
    let landed: TaskDto = h
        .json(
            as_session(
                &format!("/v1/tasks/{}/step/complete", store.id),
                &develop.id,
                json!({"reason": "Landed.", "merge_commit": sha}),
            ),
            StatusCode::OK,
        )
        .await;
    assert_eq!(landed.status, TaskStatus::Finished);
    assert!(
        !forge
            .invocations()
            .iter()
            .any(|call| call.args.starts_with(&["pr".into(), "create".into()])),
        "a subtask opened no request"
    );

    f.validate().await;
    on_step(h, &f.task, "land").await;
    let task = f.read().await;
    assert_eq!(task.landing(), ariadne_core::Landing::Pr);
    sh(&f.worktree().await, "git push -q origin HEAD");
    forge.reprogram(script("OPEN", &task.branch, &[], &[]));
    let _: Value = h
        .json(
            as_session(
                &format!("/v1/tasks/{}/pull-request", f.task.id),
                &specify.id,
                json!({"title": "feat: add host notes", "body": "Add host notes."}),
            ),
            StatusCode::OK,
        )
        .await;

    let creates: Vec<_> = forge
        .invocations()
        .into_iter()
        .filter(|call| call.args.starts_with(&["pr".into(), "create".into()]))
        .collect();
    assert_eq!(creates.len(), 1, "one request for the task");
    let value_of = |flag: &str| {
        let at = creates[0].args.iter().position(|arg| arg == flag).unwrap();
        creates[0].args[at + 1].clone()
    };
    assert_eq!(value_of("--base"), f.repo.base_branch);
    assert_eq!(value_of("--head"), task.branch);
    // The head of the request holds the specification, the squash of the
    // subtask and the close.
    assert_eq!(
        f.subjects().await,
        [
            "docs(specs): specify host notes",
            "feat: add the store",
            "docs(specs): close host notes"
        ]
    );
    assert!(
        sh(
            f.primary(),
            &format!("git ls-remote --heads origin refs/heads/{}", task.branch)
        )
        .starts_with(&f.tip().await)
    );
}
