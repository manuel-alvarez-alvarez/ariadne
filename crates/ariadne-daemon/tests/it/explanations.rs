//! Explanations of a change (explanations): a fresh explainer session reads the
//! change of a task or of a pull request, submits one walkthrough and ends.

use std::path::{Path, PathBuf};

use axum::body::Body;
use axum::http::{Request, StatusCode};
use serde_json::{Value, json};

use crate::common::forge::{StubForgeCli, request_harness, stub_forge_cli};
use crate::common::{
    Harness, QUIET, RUNS_OUT, TIMEOUT, acp, delete, eventually, get, harness, next_event, post,
    post_json, put_json, sh, test_pin,
};
use crate::pull_request_reviews::{
    PIN, Shown, ask_review, checkout, get_as, idle_session, push, repository, script, the_request,
};
use ariadne_api::SESSION_HEADER;
use ariadne_api::explanations::{ExplanationDto, ExplanationStatus};
use ariadne_api::stream::DomainEvent;
use ariadne_core::{Actor, AttentionReason, Seat, SessionStatus, TaskStatus};
use ariadne_daemon::timeouts::Timeouts;
use ariadne_store::defaults::{
    EXPLAINER_SKILL, default_skill_document, skill_supplement, skill_text,
};
use ariadne_store::{
    AgentPin, AgentSession, NewPullRequest, NewTask, NewTaskAgent, PullRequestAsks, Task,
};

/// The model a test explains with, which no seat of the task is staffed on.
const PICKED: &str = "stub:explain-model";

const COMMIT: &str = "git -c user.email=t@t -c user.name=t commit -qm";

/// A task with a change in its worktree: `file.txt` modified, `sub/added.txt`
/// added and `old.txt` renamed to `new.txt`.
struct Changed {
    h: Harness,
    task: Task,
    worktree: PathBuf,
    /// The agent of the first column, which cut the worktree.
    author: AgentSession,
}

impl Changed {
    async fn new() -> Self {
        Self::on(harness().await).await
    }

    /// The columns are staffed last column first, each on a model of its own.
    async fn on(h: Harness) -> Self {
        let path = h.git_repo("repo");
        sh(
            &path,
            &format!(
                "printf 'one\\ntwo\\nthree\\nfour\\n' > old.txt && \
                 echo keep > keep.txt && git add . && {COMMIT} base"
            ),
        );
        let repo = h.repository(&path).await;
        let goal = h.goal_on(&repo, test_pin()).await;
        let mut agents: Vec<NewTaskAgent> = h
            .store
            .goal_steps(&goal.id)
            .await
            .unwrap()
            .into_iter()
            .filter(|step| step.session.is_none())
            .map(|step| {
                let pin = AgentPin {
                    model: format!("stub:{}-model", step.id),
                    effort: None,
                };
                NewTaskAgent::new(step.id, Vec::<String>::new(), pin)
            })
            .collect();
        agents.reverse();
        let task = h
            .store
            .create_task(NewTask {
                goal_id: goal.id.clone(),
                repo_id: repo.id.clone(),
                title: "Rename the list".into(),
                description: "The list has a better name.".into(),
                agents,
                depends_on: vec![],
            })
            .await
            .unwrap();
        let author = h.start_agent(&task, "develop").await;
        eventually(TIMEOUT, "the author's turn to end", async || {
            h.session_status(&author).await == SessionStatus::Idle
        })
        .await;
        let task = h.store.get_task(&task.id).await.unwrap();
        let worktree = PathBuf::from(task.worktree_path.as_deref().unwrap());
        sh(
            &worktree,
            &format!(
                "echo changed > file.txt && mkdir sub && echo new > sub/added.txt && \
                 git mv old.txt new.txt && git add . && {COMMIT} work"
            ),
        );
        // An agent asked for from here on holds its turn open.
        h.agent.reprogram(held(&h));
        Self {
            h,
            task,
            worktree,
            author,
        }
    }

    fn uri(&self, rest: &str) -> String {
        format!("/v1/tasks/{}/{rest}", self.task.id)
    }

    /// Start an explanation, and wait until its agent has its briefing.
    async fn explained(&self) -> (ExplanationDto, AgentSession) {
        started(&self.h, &self.uri("explanations")).await
    }

    async fn newest(&self) -> ExplanationDto {
        self.h.get(&self.uri("explanation")).await
    }

    /// Take the task's worktree off the disk, as a cleanup does.
    fn remove_worktree(&self) {
        sh(
            &self.h.at("repo"),
            &format!("git worktree remove --force '{}'", self.worktree.display()),
        );
    }

    /// The worktrees cut for explanations that are on disk.
    fn cuts(&self) -> Vec<PathBuf> {
        std::fs::read_dir(self.worktree.parent().unwrap().parent().unwrap())
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| {
                path.file_name()
                    .unwrap()
                    .to_string_lossy()
                    .starts_with("explain-")
            })
            .collect()
    }
}

/// The stub's script with a turn that stays open until [`release`].
fn held(h: &Harness) -> Value {
    let mut script = acp::script();
    script["prompts"][0]["wait_for"] = json!(h.at("release"));
    script
}

/// Let every held turn end.
fn release(h: &Harness) {
    std::fs::write(h.at("release"), "").unwrap();
}

/// The start of an explanation on [`PICKED`].
pub(crate) fn start(uri: &str) -> Request<Body> {
    post_json(uri, json!({ "model": PICKED }))
}

async fn started(h: &Harness, uri: &str) -> (ExplanationDto, AgentSession) {
    let explanation: ExplanationDto = h.json(start(uri), StatusCode::ACCEPTED).await;
    let session = h.store.get_session(&explanation.session_id).await.unwrap();
    eventually(TIMEOUT, "the explainer to be briefed", async || {
        !h.prompts_to(&session).is_empty()
    })
    .await;
    (explanation, session)
}

fn submission(id: &str, session: &str, steps: Value) -> Request<Body> {
    Request::builder()
        .method("PUT")
        .uri(format!("/v1/explanations/{id}"))
        .header("content-type", "application/json")
        .header(SESSION_HEADER, session)
        .body(Body::from(json!({ "steps": steps }).to_string()))
        .unwrap()
}

fn anchor(path: &str, start: u32, end: u32, side: &str) -> Value {
    json!({"path": path, "start_line": start, "end_line": end, "side": side})
}

fn step(anchors: Value) -> Value {
    json!({"title": "The rename", "body": "It is clearer.", "anchors": anchors})
}

async fn ended(h: &Harness, session: &AgentSession) {
    eventually(TIMEOUT, "the explainer to end", async || {
        !h.session_status(session).await.is_live() && !h.agent_is_running(session)
    })
    .await;
}

async fn removed(repo: &Path, cut: &Path) {
    eventually(TIMEOUT, "the cut worktree to go", async || {
        !cut.exists()
            && !sh(repo, "git worktree list --porcelain").contains(&cut.display().to_string())
    })
    .await;
}

async fn failed(h: &Harness, uri: &str) -> String {
    eventually(TIMEOUT, "the explanation to fail", async || {
        h.get::<Value>(uri).await["status"] == "failed"
    })
    .await;
    let explanation: Value = h.get(uri).await;
    assert_eq!(explanation["steps"], json!([]));
    assert!(explanation["ended_at"].is_string());
    explanation["error"].as_str().unwrap().to_string()
}

#[tokio::test]
async fn a_start_answers_running_with_its_session_and_a_second_one_is_refused() {
    let t = Changed::new().await;
    let mut events = t.h.bus.subscribe();
    let (explanation, session) = t.explained().await;
    let sent = serde_json::to_value(&explanation).unwrap();
    assert_eq!(
        sent,
        json!({
            "id": explanation.id,
            "subject_kind": "task",
            "subject_id": t.task.id,
            "head_sha": sh(&t.worktree, "git rev-parse HEAD"),
            "session_id": session.id,
            "model": PICKED,
            "effort": null,
            "status": "running",
            "steps": [],
            "error": null,
            "created_at": explanation.created_at,
            "ended_at": null,
        })
    );
    let event = next_event(&mut events, |e| {
        matches!(e.event, DomainEvent::ExplanationUpdated(_))
    })
    .await;
    assert_eq!(event.event.kind(), "explanation_updated");
    assert_eq!(event.event.payload(), sent);
    assert_eq!(event.task_id.as_ref(), Some(&t.task.id));

    let refusal =
        t.h.error(start(&t.uri("explanations")), StatusCode::CONFLICT)
            .await;
    assert!(refusal.error.message.contains("running already"));
    let explainers = t.h.sessions_of(&t.task.id).await;
    assert_eq!(
        explainers
            .iter()
            .filter(|s| s.seat() == Some(Seat::Explainer))
            .count(),
        1
    );
}

#[tokio::test]
async fn the_explainer_is_a_new_session_in_the_tasks_worktree_with_the_agreed_briefing() {
    let t = Changed::new().await;
    let before = sh(&t.worktree, "git status --porcelain && git rev-parse HEAD");
    let (explanation, session) = t.explained().await;
    assert_ne!(session.id, t.author.id);
    assert_eq!(session.seat(), Some(Seat::Explainer));
    assert_eq!(session.goal_id, None);
    assert_eq!(session.task_agent_id, None);
    assert_eq!(session.worktree_path, t.task.worktree_path);

    let launch = t.h.launch_file(&session.id).unwrap();
    assert!(
        launch.resume_session_id.is_none(),
        "no earlier conversation"
    );
    let seat_text = ariadne_store::defaults::default_system_prompt(Seat::Explainer);
    let supplement = skill_supplement(EXPLAINER_SKILL, Seat::Explainer).unwrap();
    let (owed, index) = launch
        .system_prompt
        .split_once("\n\nYour skills.")
        .expect("a skill index");
    assert_eq!(
        owed,
        format!("{}\n\n{}", seat_text.trim(), supplement.trim())
    );
    assert!(index.contains("- explainer: "), "{index}");
    assert_eq!(index.matches("SKILL.md").count(), 1, "{index}");
    assert_eq!(
        std::fs::read_to_string(skill_of(&t.h, &session)).unwrap(),
        skill_text(default_skill_document(EXPLAINER_SKILL).unwrap())
    );
    let briefing = t.h.prompted(&session);
    for told in [
        "Rename the list",
        "The list has a better name.",
        t.worktree.to_str().unwrap(),
        &explanation.head_sha,
        "Explain this change. Then end your turn.",
    ] {
        assert!(briefing.contains(told), "{told}: {briefing}");
    }
    let env = serde_json::to_string(&launch.mcp_servers).unwrap();
    assert!(env.contains("ARIADNE_EXPLANATION_ID"), "{env}");
    assert!(env.contains(&explanation.id), "{env}");
    assert_eq!(
        sh(&t.worktree, "git status --porcelain && git rev-parse HEAD"),
        before,
        "nothing is written to the worktree"
    );
}

/// The briefing of a task reads the task alone (explanations).
#[tokio::test]
async fn an_explanation_reads_the_task() {
    let t = Changed::new().await;
    let (_, session) = t.explained().await;

    let briefing = t.h.prompted(&session);
    assert!(
        briefing.contains("# Explain this change: Rename the list\n\nThe list has a better name."),
        "{briefing}"
    );
    assert!(!briefing.contains("Ship the UI"), "{briefing}");
}

/// Where the launch of `session` reads the `explainer` skill.
fn skill_of(h: &Harness, session: &AgentSession) -> PathBuf {
    h.launcher
        .cfg
        .run_dir
        .join(&session.id)
        .join("skills")
        .join(EXPLAINER_SKILL)
        .join("SKILL.md")
}

/// The `explainer` skill is edited and reset as any other: the next start
/// loads what the skill says then (explanations, skills-and-staffed-agents).
#[tokio::test]
async fn an_edit_of_the_explainer_skill_reaches_the_next_start_and_a_reset_restores_it() {
    const EDITED: &str = "---\nname: explainer\ndescription: our way\n---\nExplain it twice.\n";
    let t = Changed::on(harness().scheduler().await).await;
    release(&t.h);
    for (request, expected) in [
        (
            put_json("/v1/skills/explainer", json!({ "document": EDITED })),
            EDITED,
        ),
        (
            post("/v1/skills/explainer/document/reset"),
            &skill_text(default_skill_document(EXPLAINER_SKILL).unwrap()),
        ),
    ] {
        t.h.json::<Value>(request, StatusCode::OK).await;
        let (_, session) = t.explained().await;
        assert_eq!(
            std::fs::read_to_string(skill_of(&t.h, &session)).unwrap(),
            expected
        );
        failed(&t.h, &t.uri("explanation")).await;
        ended(&t.h, &session).await;
    }
}

/// The start names the model and the effort: the pins of the task's columns
/// have no part in it.
#[tokio::test]
async fn the_explainer_runs_on_the_model_and_the_effort_of_the_start() {
    let t = Changed::new().await;
    let request = post_json(
        &t.uri("explanations"),
        json!({"model": PICKED, "effort": "high"}),
    );
    let explanation: ExplanationDto = t.h.json(request, StatusCode::ACCEPTED).await;
    assert_eq!(explanation.model, PICKED);
    assert_eq!(explanation.effort.as_deref(), Some("high"));
    let session = t.h.store.get_session(&explanation.session_id).await;
    let session = session.unwrap();
    assert_eq!(session.model, PICKED);
    assert_eq!(session.effort.as_deref(), Some("high"));
    let read = t.newest().await;
    assert_eq!(
        (read.model, read.effort),
        (PICKED.into(), Some("high".into()))
    );
}

/// A task with nobody on its first column has no pin to read, and is
/// explained on the picked model all the same.
#[tokio::test]
async fn a_task_with_nobody_on_its_first_column_is_explained() {
    let t = Changed::new().await;
    t.h.unstaff_column(&t.task, "develop").await;
    let (_, session) = t.explained().await;
    assert_eq!(session.model, PICKED);
}

/// A start with no model, or with one the host cannot run, says why and
/// starts nothing, for a task and for a request.
#[tokio::test]
async fn a_start_refuses_a_missing_model_and_what_the_host_cannot_run() {
    let stub = stub_forge_cli(json!([]));
    let bin = tempfile::tempdir().unwrap();
    let mut offer = acp::script();
    offer["config_options"] = json!([
        {
            "id": "model-id", "name": "Model", "category": "model", "type": "select",
            "currentValue": "one-model",
            "options": [{"value": "one-model", "name": "One"}],
        },
        {
            "id": "effort-id", "name": "Effort", "category": "thought_level", "type": "select",
            "currentValue": "low",
            "options": [{"value": "low", "name": "Low"}],
        },
    ]);
    let agent = acp::stub_acp_agent(bin.path(), offer);
    let h = harness()
        .forge_cli(&stub)
        .home(acp::registry_home(&agent))
        .discover_agents()
        .await;
    acp::discovery_settled(&h, &agent).await;
    let t = Changed::on(h).await;
    let head = sh(&t.worktree, "git rev-parse HEAD");
    let request = opened(&t, &stub, &head).await;
    for uri in [
        t.uri("explanations"),
        format!("/v1/pull-requests/{request}/explanations"),
    ] {
        for (body, why) in [
            (json!({}), "model"),
            (json!({"effort": "low"}), "model"),
            (json!({"model": ""}), "a model is required"),
            (json!({"model": "one-model"}), "one-model"),
            (json!({"model": "gone:model"}), "unknown agent `gone`"),
            (
                json!({"model": "stub:one-model", "effort": "ultra"}),
                "ultra",
            ),
        ] {
            let (status, answer) = t.h.send(post_json(&uri, body.clone())).await;
            let expected = match body.get("model") {
                Some(_) => StatusCode::BAD_REQUEST,
                None => StatusCode::UNPROCESSABLE_ENTITY,
            };
            assert_eq!(status, expected, "{body}");
            let answer = String::from_utf8(answer).unwrap();
            assert!(answer.contains(why), "{body}: {answer}");
        }
    }
    let explainers = t.h.sessions_of(&t.task.id).await;
    assert!(explainers.iter().all(|s| s.seat() != Some(Seat::Explainer)));
    t.h.error(get(&t.uri("explanation")), StatusCode::NOT_FOUND)
        .await;
    assert_eq!(t.cuts(), Vec::<PathBuf>::new());
}

/// The agent has the last word on its models. The start refuses a pick that
/// the agent refuses, or answers with another value, and says why. The agent
/// gets no turn, and no worktree and no kept explanation is left.
#[tokio::test]
async fn a_start_refuses_a_pick_the_agent_does_not_take_and_says_why() {
    let t = Changed::on(harness().scheduler().await).await;
    t.remove_worktree();
    let start_high = || {
        post_json(
            &t.uri("explanations"),
            json!({"model": PICKED, "effort": "high"}),
        )
    };
    for (key, value, told) in [
        (
            "reject_config_value",
            json!("explain-model"),
            "the agent does not run the model `explain-model`",
        ),
        (
            "settle_config_values",
            json!({"explain-model": "old-model"}),
            "kept model on `old-model`",
        ),
        (
            "reject_config_value",
            json!("high"),
            "the agent does not run the effort `high`",
        ),
    ] {
        let mut script = held(&t.h);
        script[key] = value;
        t.h.agent.reprogram(script);
        let refusal = t.h.error(start_high(), StatusCode::BAD_REQUEST).await;
        assert!(
            refusal.error.message.contains(told),
            "{}",
            refusal.error.message
        );
        let stored = t.newest().await;
        assert_eq!(stored.status, ExplanationStatus::Failed);
        assert!(stored.error.unwrap().contains(told));
        let session = t.h.store.get_session(&stored.session_id).await.unwrap();
        ended(&t.h, &session).await;
        assert_eq!(t.h.prompts_to(&session), Vec::<String>::new());
        assert_eq!(t.cuts(), Vec::<PathBuf>::new());
    }

    // The same pick runs once the agent takes it: no failure is kept.
    t.h.agent.reprogram(held(&t.h));
    t.h.json::<Value>(start_high(), StatusCode::ACCEPTED).await;
}

/// An agent that dies while it opens its session is one that did not start.
#[tokio::test]
async fn a_start_whose_agent_dies_before_it_is_ready_is_refused_and_says_why() {
    let t = Changed::new().await;
    let mut script = held(&t.h);
    script["new_wait_for"] = json!(t.h.at("no-such-gate"));
    t.h.agent.reprogram(script);
    let refusal =
        t.h.error(start(&t.uri("explanations")), StatusCode::CONFLICT)
            .await;
    let why = refusal.error.message;
    assert!(why.starts_with("the explainer did not start: "), "{why}");
    let stored = t.newest().await;
    assert_eq!(stored.status, ExplanationStatus::Failed);
    assert_eq!(stored.error, Some(why));
}

/// A pick that the agent cannot confirm starts nothing either: an agent that
/// asks for a sign-in, or that needs too long, ends with the start, which says
/// why.
#[tokio::test]
async fn a_start_whose_pick_is_not_confirmed_is_refused_and_ends_the_agent() {
    let short = Timeouts {
        explainer_setup: RUNS_OUT,
        cancel_grace: RUNS_OUT,
        ..Timeouts::default()
    };
    for (slow, told) in [
        (false, "sign in"),
        (true, "did not take the model and the effort in 500ms"),
    ] {
        let h = match slow {
            true => harness().timeouts(short),
            false => harness(),
        };
        let t = Changed::on(h.scheduler().await).await;
        t.remove_worktree();
        let socket = t.h.at("gate");
        let _gate = tokio::net::UnixListener::bind(&socket).unwrap();
        let mut script = held(&t.h);
        match slow {
            true => script["new_wait_for"] = json!(socket),
            false => script["auth_required_at"] = json!("session/new"),
        }
        t.h.agent.reprogram(script);
        let refusal =
            t.h.error(start(&t.uri("explanations")), StatusCode::CONFLICT)
                .await;
        let why = refusal.error.message;
        assert!(why.starts_with("the explainer did not start: "), "{why}");
        assert!(why.contains(told), "{why}");
        let stored = t.newest().await;
        assert_eq!(stored.status, ExplanationStatus::Failed);
        assert_eq!(stored.error, Some(why));
        let session = t.h.store.get_session(&stored.session_id).await.unwrap();
        ended(&t.h, &session).await;
        assert_eq!(t.cuts(), Vec::<PathBuf>::new());
        eventually(TIMEOUT, "nothing to ask of the user", async || {
            let session = t.h.store.get_session(&session.id).await.unwrap();
            session.attention_reason().is_none()
        })
        .await;
    }
}

/// A client that hangs up during the setup leaves the start to its end: the
/// agent that does not confirm the pick ends, and its cut goes.
#[tokio::test]
async fn a_start_whose_client_hangs_up_still_ends_an_agent_that_is_not_ready() {
    let h = harness().timeouts(Timeouts {
        explainer_setup: RUNS_OUT,
        cancel_grace: RUNS_OUT,
        ..Timeouts::default()
    });
    let t = Changed::on(h.scheduler().await).await;
    t.remove_worktree();
    let socket = t.h.at("gate");
    let gate = tokio::net::UnixListener::bind(&socket).unwrap();
    let mut script = held(&t.h);
    script["new_wait_for"] = json!(socket);
    t.h.agent.reprogram(script);

    let _held = {
        let uri = t.uri("explanations");
        let call = t.h.send(start(&uri));
        tokio::pin!(call);
        // The agent is up and answers nothing. The call is dropped here.
        tokio::select! {
            answer = &mut call => panic!("the start answered first: {answer:?}"),
            held = tokio::time::timeout(TIMEOUT, gate.accept()) => held.unwrap().unwrap(),
        }
    };
    let running = t.newest().await;
    let session = t.h.store.get_session(&running.session_id).await.unwrap();
    let why = failed(&t.h, &t.uri("explanation")).await;
    assert!(
        why.contains("did not take the model and the effort"),
        "{why}"
    );
    ended(&t.h, &session).await;
    eventually(TIMEOUT, "the cut to go", async || t.cuts().is_empty()).await;
}

/// End the running explanation `done`, and wait for its session to end.
async fn submitted(t: &Changed, explanation: &ExplanationDto, session: &AgentSession) {
    let steps = json!([step(json!([anchor("new.txt", 1, 4, "new")]))]);
    t.h.json::<Value>(
        submission(&explanation.id, &session.id, steps),
        StatusCode::OK,
    )
    .await;
    release(&t.h);
    ended(&t.h, session).await;
}

/// The explainer sessions the task ever had.
async fn explainers(t: &Changed) -> usize {
    let sessions = t.h.sessions_of(&t.task.id).await;
    let explainers = sessions
        .iter()
        .filter(|s| s.seat() == Some(Seat::Explainer));
    explainers.count()
}

/// The same change on the same model and effort is answered from what is
/// kept, which the read routes then answer: no session, no worktree cut, and
/// one event. An effort of `default` is no effort.
#[tokio::test]
async fn a_start_on_a_kept_key_answers_the_kept_explanation_and_starts_nothing() {
    let t = Changed::on(harness().scheduler().await).await;
    t.remove_worktree();
    let (kept, session) = t.explained().await;
    submitted(&t, &kept, &session).await;
    let other = post_json(&t.uri("explanations"), json!({"model": "stub:other-model"}));
    let other: ExplanationDto = t.h.json(other, StatusCode::ACCEPTED).await;
    let session = t.h.store.get_session(&other.session_id).await.unwrap();
    submitted(&t, &other, &session).await;
    assert_eq!(t.newest().await.id, other.id);
    let cut = PathBuf::from(session.worktree_path.as_deref().unwrap());
    removed(&t.h.at("repo"), &cut).await;
    let before = explainers(&t).await;

    for body in [
        json!({"model": PICKED}),
        json!({"model": PICKED, "effort": null}),
        json!({"model": PICKED, "effort": "default"}),
    ] {
        let mut events = t.h.bus.subscribe();
        let answer: ExplanationDto =
            t.h.json(post_json(&t.uri("explanations"), body), StatusCode::OK)
                .await;
        assert_eq!(answer.id, kept.id);
        assert_eq!(answer.status, ExplanationStatus::Done);
        assert_eq!(answer.steps.len(), 1);
        let event = next_event(&mut events, |e| {
            matches!(e.event, DomainEvent::ExplanationUpdated(_))
        })
        .await;
        assert_eq!(
            event.event.payload(),
            serde_json::to_value(&answer).unwrap()
        );
        assert_eq!(t.newest().await.id, kept.id, "the one asked for last");
    }
    assert_eq!(explainers(&t).await, before);
    assert_eq!(t.cuts(), Vec::<PathBuf>::new());
}

/// Another effort and another head are other keys: each one runs. A start
/// while one runs is refused, on a kept key too.
#[tokio::test]
async fn another_effort_or_another_head_is_another_explanation() {
    let t = Changed::on(harness().scheduler().await).await;
    let (kept, session) = t.explained().await;
    submitted(&t, &kept, &session).await;

    std::fs::remove_file(t.h.at("release")).unwrap();
    let high = post_json(
        &t.uri("explanations"),
        json!({"model": PICKED, "effort": "high"}),
    );
    let high: ExplanationDto = t.h.json(high, StatusCode::ACCEPTED).await;
    let refusal =
        t.h.error(start(&t.uri("explanations")), StatusCode::CONFLICT)
            .await;
    assert!(refusal.error.message.contains("running already"));
    assert_eq!(t.newest().await.id, high.id);
    let session = t.h.store.get_session(&high.session_id).await.unwrap();
    submitted(&t, &high, &session).await;

    sh(
        &t.worktree,
        &format!("echo late > late.txt && git add . && {COMMIT} late"),
    );
    let (moved, _) = t.explained().await;
    assert_ne!(moved.id, kept.id);
    assert_eq!(moved.head_sha, sh(&t.worktree, "git rev-parse HEAD"));
}

/// Two starts of one change take turns: where the first one starts an
/// explainer, the second, which arrives while the first still cuts its
/// worktree, cuts none and starts nothing.
#[tokio::test]
async fn a_start_that_overlaps_another_waits_for_it_and_starts_nothing() {
    let t = Changed::new().await;
    t.remove_worktree();
    let (cuts, go) = (t.h.at("cuts"), t.h.at("go"));
    // The hook of a cut waits for `go`, and ends with the test that runs it.
    let hook = format!(
        "#!/bin/sh\necho cut >> '{}'\nwhile [ ! -e '{}' ] && kill -0 {}; do sleep 0.01; done\n",
        cuts.display(),
        go.display(),
        std::process::id(),
    );
    let hooks = t.h.at("repo").join(".git/hooks");
    std::fs::create_dir_all(&hooks).unwrap();
    std::fs::write(hooks.join("post-checkout"), hook).unwrap();
    sh(&hooks, "chmod +x post-checkout");
    let cut = || std::fs::read_to_string(&cuts).unwrap_or_default();

    let uri = t.uri("explanations");
    let first = t.h.send(start(&uri));
    let second = async {
        eventually(TIMEOUT, "the first start to cut", async || {
            !cut().is_empty()
        })
        .await;
        let second = t.h.send(start(&uri));
        tokio::pin!(second);
        assert!(
            tokio::time::timeout(QUIET, &mut second).await.is_err(),
            "the second start waits for the first"
        );
        std::fs::write(&go, "").unwrap();
        second.await
    };
    let ((first, _), (second, why)) = tokio::join!(first, second);
    assert_eq!(first, StatusCode::ACCEPTED);
    assert_eq!(second, StatusCode::CONFLICT);
    let why = String::from_utf8(why).unwrap();
    assert!(why.contains("running already"), "{why}");
    assert_eq!(cut(), "cut\n", "one worktree was cut");
    assert_eq!(explainers(&t).await, 1);
}

#[tokio::test]
async fn a_task_with_no_change_starts_nothing() {
    let t = Changed::new().await;
    t.remove_worktree();
    sh(
        &t.h.at("repo"),
        &format!("git branch -qD '{}'", t.task.branch),
    );
    let refusal =
        t.h.error(start(&t.uri("explanations")), StatusCode::CONFLICT)
            .await;
    assert!(refusal.error.message.contains("does not exist"));
    t.h.error(get(&t.uri("explanation")), StatusCode::NOT_FOUND)
        .await;
    assert_eq!(t.cuts(), Vec::<PathBuf>::new());
}

#[tokio::test]
async fn a_landed_task_with_no_worktree_is_explained_in_one_cut_at_its_head() {
    let t = Changed::on(harness().scheduler().await).await;
    let repo = t.h.at("repo");
    sh(
        &repo,
        &format!(
            "git -c user.email=t@t -c user.name=t merge -q --no-ff -m land '{}'",
            t.task.branch
        ),
    );
    let merge = sh(&repo, "git rev-parse HEAD");
    t.h.store
        .transition_task(
            &t.task.id,
            TaskStatus::Finished,
            Actor::Daemon,
            None,
            Some(&merge),
        )
        .await
        .unwrap();
    t.h.launcher
        .cleanup_task(&t.task.id, true, true, false)
        .await
        .unwrap();
    assert!(!t.worktree.exists());

    let (explanation, session) = t.explained().await;
    let cut = PathBuf::from(session.worktree_path.as_deref().unwrap());
    assert_eq!(t.cuts(), vec![cut.clone()]);
    assert_eq!(explanation.head_sha, merge);
    assert_eq!(sh(&cut, "git rev-parse HEAD"), merge);
    assert_eq!(sh(&cut, "git rev-parse --abbrev-ref HEAD"), "HEAD");
    let briefing = t.h.prompted(&session);
    assert!(briefing.contains(&cut.display().to_string()), "{briefing}");
    let task = t.h.store.get_task(&t.task.id).await.unwrap();
    assert_eq!(task.worktree_path, None);
    // A pass over the finished task cleans it up, and leaves the cut.
    t.h.notify(&t.task.id);
    t.h.flush_scheduler().await;
    t.h.launcher
        .cleanup_task(&t.task.id, true, true, false)
        .await
        .unwrap();
    assert!(cut.exists());
    assert!(t.h.agent_is_running(&session));

    let steps = json!([step(json!([anchor("new.txt", 1, 4, "new")]))]);
    let done: Value =
        t.h.json(
            submission(&explanation.id, &session.id, steps),
            StatusCode::OK,
        )
        .await;
    assert_eq!(done["status"], "done");
    release(&t.h);
    ended(&t.h, &session).await;
    removed(&t.h.at("repo"), &cut).await;
    assert_eq!(t.newest().await.status, ExplanationStatus::Done);
}

#[tokio::test]
async fn a_cut_worktree_goes_when_its_explanation_fails() {
    let t = Changed::on(harness().scheduler().await).await;
    t.remove_worktree();
    let (_, session) = t.explained().await;
    let cut = PathBuf::from(session.worktree_path.as_deref().unwrap());
    assert!(cut.exists());
    release(&t.h);
    failed(&t.h, &t.uri("explanation")).await;
    removed(&t.h.at("repo"), &cut).await;
}

#[tokio::test]
async fn a_cut_worktree_goes_with_the_goal_of_its_task() {
    let t = Changed::new().await;
    t.remove_worktree();
    let (_, session) = t.explained().await;
    let cut = PathBuf::from(session.worktree_path.as_deref().unwrap());
    let goal = t.task.goal_id.clone().unwrap();
    let (status, _) = t.h.send(post(&format!("/v1/goals/{goal}/cancel"))).await;
    assert!(status.is_success());
    assert!(cut.exists());
    let (status, _) = t.h.send(delete(&format!("/v1/goals/{goal}"))).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert!(!cut.exists());
}

#[tokio::test]
async fn a_start_that_fails_leaves_no_cut_worktree() {
    let t = Changed::on(harness().scheduler().await).await;
    t.remove_worktree();
    let (_, session) = t.explained().await;
    let cut = PathBuf::from(session.worktree_path.as_deref().unwrap());
    t.h.error(start(&t.uri("explanations")), StatusCode::CONFLICT)
        .await;
    assert_eq!(t.cuts(), vec![cut.clone()]);

    release(&t.h);
    failed(&t.h, &t.uri("explanation")).await;
    removed(&t.h.at("repo"), &cut).await;

    // Git adds the worktree, then its hook fails the command.
    sh(
        &t.h.at("repo"),
        "printf '#!/bin/sh\necho refused-by-hook >&2\nexit 1\n' > .git/hooks/post-checkout && \
         chmod +x .git/hooks/post-checkout",
    );
    let refusal =
        t.h.error(start(&t.uri("explanations")), StatusCode::CONFLICT)
            .await;
    assert!(
        refusal.error.message.contains("refused-by-hook"),
        "{}",
        refusal.error.message
    );
    assert_eq!(t.cuts(), Vec::<PathBuf>::new());
    let listed = sh(&t.h.at("repo"), "git worktree list --porcelain");
    assert!(!listed.contains("explain-"), "{listed}");
}

#[tokio::test]
async fn a_daemon_that_starts_again_removes_each_cut_with_no_running_explanation() {
    let t = Changed::new().await;
    t.remove_worktree();
    let (_, session) = t.explained().await;
    let running = PathBuf::from(session.worktree_path.as_deref().unwrap());
    let left = running.with_file_name("explain-left");
    sh(
        &t.h.at("repo"),
        &format!("git worktree add -q --detach '{}'", left.display()),
    );
    t.h.launcher.remove_stale_explanation_cuts().await.unwrap();
    assert!(running.exists());
    assert!(!left.exists());
}

#[tokio::test]
async fn a_daemon_that_starts_again_removes_a_cut_whose_repository_is_gone() {
    let t = Changed::new().await;
    let gone = t.h.git_repo("gone");
    let left = t
        .worktree
        .parent()
        .unwrap()
        .with_file_name("explain-orphan");
    sh(
        &gone,
        &format!("git worktree add -q --detach '{}'", left.display()),
    );
    std::fs::remove_dir_all(&gone).unwrap();
    t.h.launcher.remove_stale_explanation_cuts().await.unwrap();
    assert!(!left.exists());
}

/// A run directory that cannot be made lets no process start.
#[tokio::test]
async fn a_start_whose_agent_does_not_start_fails_the_explanation_and_says_why() {
    let t = Changed::new().await;
    let run_dir = &t.h.launcher.cfg.run_dir;
    std::fs::rename(run_dir, run_dir.with_extension("aside")).unwrap();
    std::fs::write(run_dir, "").unwrap();
    t.h.error(start(&t.uri("explanations")), StatusCode::CONFLICT)
        .await;
    let why = failed(&t.h, &t.uri("explanation")).await;
    assert!(why.starts_with("the explainer did not start: "), "{why}");
    let session = t.newest().await.session_id;
    let session = t.h.store.get_session(&session).await.unwrap();
    assert_eq!(session.status(), SessionStatus::Failed);
}

#[tokio::test]
async fn only_the_user_starts_an_explanation() {
    let t = Changed::new().await;
    let request = Request::builder()
        .method("POST")
        .uri(t.uri("explanations"))
        .header(SESSION_HEADER, &t.author.id)
        .header("content-type", "application/json")
        .body(Body::from(json!({ "model": PICKED }).to_string()))
        .unwrap();
    t.h.error(request, StatusCode::FORBIDDEN).await;
}

#[tokio::test]
async fn a_submission_is_stored_and_ends_the_session_after_the_turn() {
    let t = Changed::new().await;
    let (explanation, session) = t.explained().await;
    let steps = json!([
        step(json!([
            anchor("new.txt", 1, 4, "new"),
            anchor("old.txt", 1, 4, "old")
        ])),
        step(json!([])),
    ]);
    let mut events = t.h.bus.subscribe();
    let done: Value =
        t.h.json(
            submission(&explanation.id, &session.id, steps.clone()),
            StatusCode::OK,
        )
        .await;
    assert_eq!(done["status"], "done");
    assert_eq!(done["steps"], steps);
    assert_eq!(done["error"], Value::Null);
    assert!(done["ended_at"].is_string());
    let event = next_event(&mut events, |e| {
        matches!(e.event, DomainEvent::ExplanationUpdated(_))
    })
    .await;
    assert_eq!(event.event.payload(), done);
    assert_eq!(t.h.get::<Value>(&t.uri("explanation")).await, done);
    assert!(
        t.h.agent_is_running(&session),
        "the turn that submitted goes on"
    );

    let late =
        t.h.error(
            submission(&explanation.id, &session.id, steps),
            StatusCode::CONFLICT,
        )
        .await;
    assert!(late.error.message.contains("done"));

    release(&t.h);
    ended(&t.h, &session).await;
    assert_eq!(t.h.get::<Value>(&t.uri("explanation")).await, done);
}

#[tokio::test]
async fn a_submission_is_refused_from_any_other_caller() {
    let t = Changed::new().await;
    let (explanation, _) = t.explained().await;
    let steps = json!([step(json!([]))]);
    t.h.error(
        submission(&explanation.id, &t.author.id, steps.clone()),
        StatusCode::FORBIDDEN,
    )
    .await;
    let user = put_json(
        &format!("/v1/explanations/{}", explanation.id),
        json!({ "steps": steps }),
    );
    t.h.error(user, StatusCode::FORBIDDEN).await;
    assert_eq!(
        t.newest().await.status,
        ariadne_api::explanations::ExplanationStatus::Running
    );
}

/// The refusal names every bad anchor, no good one, and leaves the
/// explanation running for the corrected call.
#[tokio::test]
async fn a_submission_with_anchors_off_the_change_is_refused_and_names_each_one() {
    let t = Changed::new().await;
    let (explanation, session) = t.explained().await;
    let refused = async |steps: Value| {
        t.h.error(
            submission(&explanation.id, &session.id, steps),
            StatusCode::BAD_REQUEST,
        )
        .await
        .error
        .message
    };
    let message = refused(json!([
        step(json!([
            anchor("keep.txt", 1, 1, "new"),
            anchor("sub/added.txt", 1, 1, "new"),
        ])),
        step(json!([
            anchor("nowhere.rs", 2, 3, "old"),
            anchor("file.txt", 4, 2, "new"),
        ])),
    ]))
    .await;
    for named in [
        "step 1, keep.txt:1-1: the path is not in the change",
        "step 2, nowhere.rs:2-3: the path is not in the change",
        "step 2, file.txt:4-2",
    ] {
        assert!(message.contains(named), "{named}: {message}");
    }
    assert!(!message.contains("added.txt"), "{message}");
    refused(json!([])).await;

    let good = json!([step(json!([anchor("sub/added.txt", 1, 1, "new")]))]);
    t.h.json::<Value>(
        submission(&explanation.id, &session.id, good),
        StatusCode::OK,
    )
    .await;
}

/// The change is the one the explanation started on: a commit made since
/// moves neither the diff the explainer reads nor the check of its anchors.
#[tokio::test]
async fn a_commit_made_since_the_start_moves_neither_the_diff_nor_the_check() {
    let t = Changed::new().await;
    let (explanation, session) = t.explained().await;
    sh(
        &t.worktree,
        &format!("echo late > late.txt && git add . && {COMMIT} late"),
    );
    let uri = t.uri("diff?stat=true");
    let (status, body) = t.h.send(get_as(&uri, &session.id)).await;
    assert_eq!(status, StatusCode::OK);
    let mine = String::from_utf8(body).unwrap();
    assert!(mine.contains("added.txt"), "{mine}");
    assert!(!mine.contains("late.txt"), "{mine}");
    let (_, body) = t.h.send(get(&uri)).await;
    assert!(String::from_utf8(body).unwrap().contains("late.txt"));

    let late = json!([step(json!([anchor("late.txt", 1, 1, "new")]))]);
    t.h.error(
        submission(&explanation.id, &session.id, late),
        StatusCode::BAD_REQUEST,
    )
    .await;
}

/// The explainer reads one change and moves nothing: its task's step calls
/// and another task's diff are refused.
#[tokio::test]
async fn the_explainer_acts_on_no_task_and_reads_no_other_change() {
    let t = Changed::new().await;
    let (_, session) = t.explained().await;
    t.h.error(
        crate::common::as_session(
            &t.uri("step/complete"),
            &session.id,
            json!({"reason": "done"}),
        ),
        StatusCode::FORBIDDEN,
    )
    .await;
    t.h.error(
        get_as("/v1/tasks/another/diff", &session.id),
        StatusCode::FORBIDDEN,
    )
    .await;
}

#[tokio::test]
async fn a_turn_that_ends_with_no_submission_fails_the_explanation_and_starts_nothing() {
    let t = Changed::on(harness().scheduler().await).await;
    let (first, session) = t.explained().await;
    release(&t.h);
    let why = failed(&t.h, &t.uri("explanation")).await;
    assert!(why.contains("the turn ended without a submission"), "{why}");
    ended(&t.h, &session).await;
    t.h.flush_scheduler().await;
    let explainers: Vec<_> =
        t.h.sessions_of(&t.task.id)
            .await
            .into_iter()
            .filter(|s| s.seat() == Some(Seat::Explainer))
            .collect();
    assert_eq!(explainers.len(), 1, "nothing relaunches it");
    assert_eq!(explainers[0].launch_id, session.launch_id);
    assert_eq!(explainers[0].attention_reason(), None);

    // A failed one is no kept answer: the same start runs again.
    let (second, _) = t.explained().await;
    assert_ne!(second.id, first.id);
    assert_eq!(t.newest().await.id, second.id);
}

#[tokio::test]
async fn a_session_that_dies_fails_the_explanation_and_is_not_resumed() {
    let t = Changed::on(harness().scheduler().await).await;
    let (_, session) = t.explained().await;
    let (status, _) =
        t.h.send(post(&format!("/v1/sessions/{}/kill", session.id)))
            .await;
    assert!(status.is_success());
    let why = failed(&t.h, &t.uri("explanation")).await;
    assert!(
        why.contains("the session ended without a submission"),
        "{why}"
    );
    ended(&t.h, &session).await;
    for (route, body) in [
        ("resume", json!({})),
        ("switch", json!({"model": "stub:other-model"})),
    ] {
        t.h.error(
            post_json(&format!("/v1/sessions/{}/{route}", session.id), body),
            StatusCode::CONFLICT,
        )
        .await;
    }
}

/// A daemon that stopped with an explainer at work finds its row with no
/// process at the next pass, and fails it.
#[tokio::test]
async fn an_explainer_whose_process_is_gone_fails_at_the_next_pass() {
    let t = Changed::on(harness().scheduler().await).await;
    let gone = json!({"prompts": [{"exit": 1, "updates": []}]});
    let mut script = acp::script();
    script["prompts"] = gone["prompts"].clone();
    t.h.agent.reprogram(script);
    let (_, session) = t.explained().await;
    failed(&t.h, &t.uri("explanation")).await;
    ended(&t.h, &session).await;
    // The pass fails the explanation first, and takes the flag down after.
    eventually(TIMEOUT, "the flag of the dead agent to go", async || {
        t.h.attention(&session).await.is_none()
    })
    .await;
}

/// The explainer's question to the user is its own: a pass over its task,
/// which clears what the other columns' agents raised, leaves it up while the
/// explanation runs.
#[tokio::test]
async fn a_pass_over_the_task_leaves_what_the_explainer_raised() {
    let t = Changed::on(harness().scheduler().await).await;
    let goal = t.h.store.get_goal(t.task.goal_id.as_ref().unwrap()).await;
    t.h.activate(&goal.unwrap()).await;
    // A turn that says nothing more: what an agent reports clears its flag.
    let mut silent = held(&t.h);
    silent["prompts"][0]["updates"] = json!([]);
    t.h.agent.reprogram(silent);
    let (_, session) = t.explained().await;
    eventually(TIMEOUT, "the turn to be recorded", async || {
        let kind = "user_prompt_submit";
        t.h.store
            .count_session_events(&session.id, kind)
            .await
            .unwrap()
            > 0
    })
    .await;
    t.h.raise(&session, AttentionReason::WaitingPermission)
        .await;
    t.h.notify(&t.task.id);
    t.h.flush_scheduler().await;
    assert_eq!(
        t.h.attention(&session).await,
        Some(AttentionReason::WaitingPermission)
    );
    release(&t.h);
    failed(&t.h, &t.uri("explanation")).await;
}

/// A cleanup that keeps the worktree leaves the explainer at work; one that
/// removes it ends the explainer first, and says why.
#[tokio::test]
async fn a_cleanup_ends_the_explainer_only_with_its_worktree() {
    let t = Changed::new().await;
    let (_, session) = t.explained().await;
    t.h.launcher
        .cleanup_task(&t.task.id, false, false, false)
        .await
        .unwrap();
    assert!(!t.h.session_status(&t.author).await.is_live());
    assert!(t.h.agent_is_running(&session));

    t.h.launcher
        .cleanup_task(&t.task.id, true, false, false)
        .await
        .unwrap();
    assert!(!t.worktree.exists());
    assert!(!t.h.agent_is_running(&session));
    let why = failed(&t.h, &t.uri("explanation")).await;
    assert!(why.contains("worktree"), "{why}");
}

#[tokio::test]
async fn deleting_the_goal_of_a_task_ends_the_explainer_and_removes_the_explanation() {
    let t = Changed::new().await;
    let (explanation, session) = t.explained().await;
    let goal = t.task.goal_id.clone().unwrap();
    let (status, _) = t.h.send(post(&format!("/v1/goals/{goal}/cancel"))).await;
    assert!(status.is_success());
    let (status, _) = t.h.send(delete(&format!("/v1/goals/{goal}"))).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert!(!t.h.agent_is_running(&session));
    assert!(t.h.store.get_explanation(&explanation.id).await.is_err());
    t.h.error(get(&t.uri("explanation")), StatusCode::NOT_FOUND)
        .await;
}

/// A request that asks for my review, and the checkout it is read in.
async fn a_request() -> (Harness, StubForgeCli, PathBuf, String, String) {
    let stub = stub_forge_cli(json!([]));
    let h = request_harness().forge_cli(&stub).await;
    let (path, _) = checkout(&h);
    let head = push(&path);
    stub.reprogram(script(&Shown::open(&head)));
    let repo = repository(&h, &path).await;
    let id = the_request(&h).await;
    (h, stub, path, repo, id)
}

#[tokio::test]
async fn a_request_under_review_is_explained_in_its_worktree_on_the_picked_model() {
    let (h, _stub, _, repo, id) = a_request().await;
    let uri = format!("/v1/pull-requests/{id}/explanations");
    let newest = format!("/v1/pull-requests/{id}/explanation");
    h.error(get(&newest), StatusCode::NOT_FOUND).await;

    ask_review(&h, &id, &repo, 1, PIN).await;
    let reviewer = idle_session(&h, &id).await;
    h.agent.reprogram(held(&h));
    let (explanation, session) = started(&h, &uri).await;
    let sent = serde_json::to_value(&explanation).unwrap();
    assert_eq!(sent["subject_kind"], "pull_request");
    assert_eq!(sent["subject_id"], id);
    assert_eq!(session.seat(), Some(Seat::Explainer));
    assert_eq!(session.model, PICKED);
    assert_eq!(session.worktree_path, reviewer.worktree_path);
    assert_eq!(session.task_id, None);
    let briefing = h.prompted(&session);
    assert!(
        briefing.contains("<<<untrusted>>>Add widgets<<<end untrusted>>>"),
        "{briefing}"
    );
    h.error(start(&uri), StatusCode::CONFLICT).await;

    // The request still names its reviewer as the session that works on it.
    let row: Value = h.get(&format!("/v1/pull-requests/{id}")).await;
    assert_eq!(row["session_id"], reviewer.id);

    let diff = format!("/v1/pull-requests/{id}/diff?stat=true");
    let (status, body) = h.send(get_as(&diff, &session.id)).await;
    assert_eq!(status, StatusCode::OK);
    assert!(String::from_utf8(body).unwrap().contains("b.txt"));
    h.error(
        get_as(&format!("/v1/pull-requests/{id}/comments"), &session.id),
        StatusCode::FORBIDDEN,
    )
    .await;

    let steps = json!([step(json!([anchor("b.txt", 1, 1, "new")]))]);
    h.json::<Value>(
        submission(&explanation.id, &session.id, steps),
        StatusCode::OK,
    )
    .await;
    release(&h);
    ended(&h, &session).await;
    assert_eq!(h.get::<Value>(&newest).await["status"], "done");

    // The same start is answered from what is kept.
    let kept: ExplanationDto = h.json(start(&uri), StatusCode::OK).await;
    assert_eq!(kept.id, explanation.id);
}

/// A task whose request is open on the forge at `head`, and that request.
async fn opened(t: &Changed, stub: &StubForgeCli, head: &str) -> String {
    let repo = t.h.store.get_repository(&t.task.repo_id).await.unwrap();
    crate::common::with_forge(&t.h, &repo).await;
    // The clone URL that the forge names is the remote on disk.
    sh(
        &t.h.at("repo"),
        "git push -qf origin main && git config \
         \"url.$(git remote get-url origin).insteadOf\" https://github.com/acme/widgets.git",
    );
    let (row, _) =
        t.h.store
            .upsert_pull_request(NewPullRequest {
                repository_id: repo.id.clone(),
                number: 1,
                url: "https://github.com/acme/widgets/pull/1".into(),
                role: "author".into(),
                origin_task_id: Some(t.task.id.clone()),
            })
            .await
            .unwrap();
    shows(stub, head);
    row.id
}

fn shows(stub: &StubForgeCli, head: &str) {
    stub.reprogram(script(&Shown {
        author: "me",
        ..Shown::open(head)
    }));
}

/// With no worktree on disk, the explainer of a request reads in one cut at
/// the head of the request, which goes with the explanation.
#[tokio::test]
async fn a_request_with_no_worktree_is_explained_in_one_cut_at_its_head() {
    let stub = stub_forge_cli(json!([]));
    let t = Changed::on(harness().scheduler().forge_cli(&stub).await).await;
    let head = sh(&t.worktree, "git rev-parse HEAD");
    let base = sh(&t.h.at("repo"), "git rev-parse main");
    let id = opened(&t, &stub, &head).await;
    t.remove_worktree();

    let uri = format!("/v1/pull-requests/{id}/explanations");
    let (explanation, session) = started(&t.h, &uri).await;
    let cut = PathBuf::from(session.worktree_path.as_deref().unwrap());
    assert_eq!(t.cuts(), vec![cut.clone()]);
    assert_eq!(explanation.head_sha, head);
    assert_eq!(session.model, PICKED);
    assert_eq!(sh(&cut, "git rev-parse HEAD"), head);
    assert_eq!(sh(&cut, "git rev-parse --abbrev-ref HEAD"), "HEAD");
    let briefing = t.h.prompted(&session);
    assert!(briefing.contains(&cut.display().to_string()), "{briefing}");
    assert!(briefing.contains(&base), "{briefing}");

    // A second start is refused, and leaves the one cut that runs.
    t.h.error(start(&uri), StatusCode::CONFLICT).await;
    assert_eq!(t.cuts(), vec![cut.clone()]);
    let listed = sh(&t.h.at("repo"), "git worktree list --porcelain");
    assert_eq!(listed.matches("explain-").count(), 1, "{listed}");

    let steps = json!([step(json!([anchor("new.txt", 1, 4, "new")]))]);
    t.h.json::<Value>(
        submission(&explanation.id, &session.id, steps),
        StatusCode::OK,
    )
    .await;
    release(&t.h);
    ended(&t.h, &session).await;
    removed(&t.h.at("repo"), &cut).await;
}

/// The head of a request that only the remote holds is fetched for the cut.
/// One that cannot be fetched, or cut, starts nothing and leaves nothing.
#[tokio::test]
async fn a_request_whose_worktree_cannot_be_cut_says_why_and_leaves_none() {
    let stub = stub_forge_cli(json!([]));
    let t = Changed::on(harness().forge_cli(&stub).await).await;
    let id = opened(&t, &stub, &"d".repeat(40)).await;
    t.remove_worktree();
    let uri = format!("/v1/pull-requests/{id}/explanations");
    let refused = async |why: &str| {
        let refusal = t.h.error(start(&uri), StatusCode::CONFLICT).await;
        let message = refusal.error.message;
        assert!(message.contains("cannot cut a worktree"), "{message}");
        assert!(message.contains(why), "{message}");
        assert_eq!(t.cuts(), Vec::<PathBuf>::new());
        let listed = sh(&t.h.at("repo"), "git worktree list --porcelain");
        assert!(!listed.contains("explain-"), "{listed}");
    };
    refused("fetching the head").await;

    let clone = t.h.at("elsewhere");
    sh(
        &t.h.at("repo"),
        &format!(
            "git clone -q \"$(git remote get-url origin)\" '{0}' && cd '{0}' && \
             git checkout -q -b fix && echo far > far.txt && git add . && {COMMIT} far && \
             git push -q origin fix",
            clone.display()
        ),
    );
    let head = sh(&clone, "git rev-parse HEAD");
    shows(&stub, &head);
    // Drop the read held of the head the forge no longer shows.
    t.h.launcher.live.remove(&id);

    let hook = t.h.at("repo").join(".git/hooks/post-checkout");
    sh(
        &t.h.at("repo"),
        &format!(
            "printf '#!/bin/sh\necho refused-by-hook >&2\nexit 1\n' > '{0}' && chmod +x '{0}'",
            hook.display()
        ),
    );
    refused("refused-by-hook").await;
    std::fs::remove_file(&hook).unwrap();

    let (explanation, _) = started(&t.h, &uri).await;
    assert_eq!(explanation.head_sha, head);
}

/// A directory that is no checkout any more holds no change to explain.
#[tokio::test]
async fn a_request_whose_worktree_lost_its_checkout_is_explained_in_a_cut() {
    let stub = stub_forge_cli(json!([]));
    let t = Changed::on(harness().forge_cli(&stub).await).await;
    let head = sh(&t.worktree, "git rev-parse HEAD");
    let id = opened(&t, &stub, &head).await;
    std::fs::remove_file(t.worktree.join(".git")).unwrap();
    let (explanation, session) =
        started(&t.h, &format!("/v1/pull-requests/{id}/explanations")).await;
    assert_eq!(explanation.head_sha, head);
    let cut = PathBuf::from(session.worktree_path.as_deref().unwrap());
    assert_eq!(t.cuts(), vec![cut]);
}

/// A base that cannot be had leaves no range to pin: nothing starts, and no
/// other base stands in.
#[tokio::test]
async fn a_request_whose_base_cannot_be_had_is_not_explained() {
    let stub = stub_forge_cli(json!([]));
    let t = Changed::on(harness().forge_cli(&stub).await).await;
    let head = sh(&t.worktree, "git rev-parse HEAD");
    let id = opened(&t, &stub, &head).await;
    t.remove_worktree();
    t.h.get::<Value>(&format!("/v1/pull-requests/{id}/tree"))
        .await;
    let mut live = t.h.launcher.live.get(&id).unwrap();
    live.pull.base_branch = "release".into();
    t.h.launcher.live.set(&id, live);

    let uri = format!("/v1/pull-requests/{id}/explanations");
    let refusal = t.h.error(start(&uri), StatusCode::CONFLICT).await;
    let why = refusal.error.message;
    assert!(why.contains("does not hold its base release"), "{why}");
    assert_eq!(t.cuts(), Vec::<PathBuf>::new());
    t.h.error(
        get(&format!("/v1/pull-requests/{id}/explanation")),
        StatusCode::NOT_FOUND,
    )
    .await;
}

/// A merged request whose worktree is still on disk is explained from what its
/// merge landed on: the base branch holds the head by then.
#[tokio::test]
async fn a_merged_request_is_explained_against_what_its_merge_landed_on() {
    let stub = stub_forge_cli(json!([]));
    let t = Changed::on(harness().forge_cli(&stub).await).await;
    let repo = t.h.at("repo");
    let head = sh(&t.worktree, "git rev-parse HEAD");
    let base = sh(&repo, "git rev-parse main");
    let id = opened(&t, &stub, &head).await;
    t.h.get::<Value>(&format!("/v1/pull-requests/{id}/tree"))
        .await;
    sh(
        &repo,
        &format!(
            "git -c user.email=t@t -c user.name=t merge -q --no-ff -m land '{}' && \
             git push -q origin main",
            t.task.branch
        ),
    );
    let mut live = t.h.launcher.live.get(&id).unwrap();
    live.pull.state = "merged".into();
    live.pull.merge_sha = Some(sh(&repo, "git rev-parse main"));
    t.h.launcher.live.set(&id, live);

    let (explanation, session) =
        started(&t.h, &format!("/v1/pull-requests/{id}/explanations")).await;
    assert_eq!(session.worktree_path, t.task.worktree_path);
    assert_eq!(explanation.head_sha, head);
    let briefing = t.h.prompted(&session);
    assert!(briefing.contains(&base), "{briefing}");
    let uri = format!("/v1/pull-requests/{id}/diff?stat=true");
    let (status, diff) = t.h.send(get_as(&uri, &session.id)).await;
    assert_eq!(status, StatusCode::OK);
    assert!(String::from_utf8(diff).unwrap().contains("new.txt"));
}

/// A shallow checkout that does not hold where the head and the base parted
/// has no range to pin, in the worktree of the task or in a cut.
#[tokio::test]
async fn a_request_with_no_common_commit_is_not_explained() {
    let stub = stub_forge_cli(json!([]));
    let t = Changed::on(harness().forge_cli(&stub).await).await;
    let head = sh(&t.worktree, "git rev-parse HEAD");
    let id = opened(&t, &stub, &head).await;
    sh(
        &t.h.at("repo"),
        &format!("git rev-parse main {head} > .git/shallow"),
    );
    for on_disk in [true, false] {
        if !on_disk {
            t.remove_worktree();
        }
        let refusal =
            t.h.error(
                start(&format!("/v1/pull-requests/{id}/explanations")),
                StatusCode::CONFLICT,
            )
            .await;
        let why = refusal.error.message;
        assert!(why.contains("no common commit"), "{why}");
        assert_eq!(t.cuts(), Vec::<PathBuf>::new());
    }
    t.h.error(
        get(&format!("/v1/pull-requests/{id}/explanation")),
        StatusCode::NOT_FOUND,
    )
    .await;
}

/// Where the forge does not answer and no session was told of a head, the
/// request of a task is the task's branch, against the base it opens on.
#[tokio::test]
async fn a_request_of_a_task_is_read_from_the_branch_of_the_task() {
    let stub = stub_forge_cli(json!([]));
    let t = Changed::on(harness().forge_cli(&stub).await).await;
    let head = sh(&t.worktree, "git rev-parse HEAD");
    let id = opened(&t, &stub, &head).await;
    t.remove_worktree();
    stub.reprogram(json!([]));
    t.h.launcher.live.remove(&id);
    let tree: Value = t.h.get(&format!("/v1/pull-requests/{id}/tree")).await;
    assert_eq!(tree["head_sha"], head);
    assert_eq!(tree["base_sha"], sh(&t.h.at("repo"), "git rev-parse main"));
}

/// The cut of a request goes when its explanation fails.
#[tokio::test]
async fn the_cut_of_a_request_goes_when_its_explanation_fails() {
    let stub = stub_forge_cli(json!([]));
    let t = Changed::on(harness().scheduler().forge_cli(&stub).await).await;
    let head = sh(&t.worktree, "git rev-parse HEAD");
    let id = opened(&t, &stub, &head).await;
    t.remove_worktree();
    let (_, session) = started(&t.h, &format!("/v1/pull-requests/{id}/explanations")).await;
    let cut = PathBuf::from(session.worktree_path.as_deref().unwrap());
    assert!(cut.exists());
    release(&t.h);
    failed(&t.h, &format!("/v1/pull-requests/{id}/explanation")).await;
    removed(&t.h.at("repo"), &cut).await;
}

/// Ask for the review of request 1 to stop, and wait until its worktree went.
async fn stop_review(h: &Harness, repo: &str, reviewer: &AgentSession) {
    let route = format!("/v1/repositories/{repo}/pull-requests/1/ariadne-review");
    h.json::<Value>(put_json(&route, json!({"asked": false})), StatusCode::OK)
        .await;
    let worktree = PathBuf::from(reviewer.worktree_path.as_deref().unwrap());
    eventually(TIMEOUT, "the review's worktree to go", async || {
        !worktree.exists()
    })
    .await;
}

/// A request of another author is explained after its review stopped. The cut outlives the cleanup of a review, and
/// goes with the row of the request.
#[tokio::test]
async fn a_request_whose_review_stopped_is_explained_in_a_cut_that_goes_with_its_row() {
    let (h, _stub, path, repo, id) = a_request().await;
    ask_review(&h, &id, &repo, 1, PIN).await;
    let reviewer = idle_session(&h, &id).await;
    stop_review(&h, &repo, &reviewer).await;

    h.agent.reprogram(held(&h));
    let (_, session) = started(&h, &format!("/v1/pull-requests/{id}/explanations")).await;
    assert_eq!(session.model, PICKED);
    let cut = PathBuf::from(session.worktree_path.as_deref().unwrap());
    assert_eq!(
        sh(&cut, "git rev-parse HEAD"),
        sh(&path, "git rev-parse fix")
    );

    h.agent.reprogram(acp::script());
    ask_review(&h, &id, &repo, 1, PIN).await;
    let reviewer = idle_session(&h, &id).await;
    stop_review(&h, &repo, &reviewer).await;
    assert!(cut.exists());
    assert!(h.agent_is_running(&session));

    let row = h.store.get_pull_request(&id).await.unwrap();
    h.store
        .delete_pull_request_unless_asked_since(&id, &PullRequestAsks::from(&row))
        .await
        .unwrap()
        .expect("the row is removed");
    h.sched
        .as_ref()
        .unwrap()
        .send(ariadne_daemon::scheduler::SchedEvent::FullReconcile)
        .unwrap();
    ended(&h, &session).await;
    removed(&path, &cut).await;
}

/// The session-less reads of a request never take an explainer's worktree
/// (reviewing-a-request): a commit made in the cut is not the change of the
/// request.
#[tokio::test]
async fn an_explainer_lends_no_worktree_to_the_reads_of_its_request() {
    let stub = stub_forge_cli(json!([]));
    let t = Changed::on(harness().forge_cli(&stub).await).await;
    let head = sh(&t.worktree, "git rev-parse HEAD");
    let id = opened(&t, &stub, &head).await;
    t.remove_worktree();
    let (_, session) = started(&t.h, &format!("/v1/pull-requests/{id}/explanations")).await;
    let cut = PathBuf::from(session.worktree_path.as_deref().unwrap());
    sh(
        &cut,
        &format!("echo stray > stray.txt && git add . && {COMMIT} stray"),
    );
    assert!(t.h.session_status(&session).await.is_live());

    for rest in ["tree", "files?path=new.txt"] {
        let read: Value = t.h.get(&format!("/v1/pull-requests/{id}/{rest}")).await;
        assert_eq!(read["head_sha"], head, "{rest}");
    }
    let (status, diff) = t.h.send(get(&format!("/v1/pull-requests/{id}/diff"))).await;
    assert_eq!(status, StatusCode::OK);
    assert!(!String::from_utf8(diff).unwrap().contains("stray.txt"));
}

/// The row goes with its explanation, and the explainer goes with both.
#[tokio::test]
async fn removing_the_request_row_removes_its_explanations_and_ends_the_explainer() {
    let (h, _stub, _, repo, id) = a_request().await;
    ask_review(&h, &id, &repo, 1, PIN).await;
    idle_session(&h, &id).await;
    h.agent.reprogram(held(&h));
    let (explanation, session) = started(&h, &format!("/v1/pull-requests/{id}/explanations")).await;
    let row = h.store.get_pull_request(&id).await.unwrap();
    h.store
        .delete_pull_request_unless_asked_since(&id, &PullRequestAsks::from(&row))
        .await
        .unwrap()
        .expect("the row is removed");
    assert!(h.store.get_explanation(&explanation.id).await.is_err());
    h.sched
        .as_ref()
        .unwrap()
        .send(ariadne_daemon::scheduler::SchedEvent::FullReconcile)
        .unwrap();
    ended(&h, &session).await;
}

/// A request that a task opened is explained in the task's worktree where no
/// reviewer has one.
#[tokio::test]
async fn a_request_of_a_task_is_explained_in_the_worktree_of_the_task() {
    let stub = stub_forge_cli(json!([]));
    let t = Changed::on(harness().forge_cli(&stub).await).await;
    let head = sh(&t.worktree, "git rev-parse HEAD");
    stub.reprogram(script(&Shown {
        author: "me",
        ..Shown::open(&head)
    }));
    let repo = t.h.store.get_repository(&t.task.repo_id).await.unwrap();
    crate::common::with_forge(&t.h, &repo).await;
    let (row, _) =
        t.h.store
            .upsert_pull_request(NewPullRequest {
                repository_id: repo.id.clone(),
                number: 1,
                url: "https://github.com/acme/widgets/pull/1".into(),
                role: "author".into(),
                origin_task_id: Some(t.task.id.clone()),
            })
            .await
            .unwrap();
    let (explanation, session) =
        started(&t.h, &format!("/v1/pull-requests/{}/explanations", row.id)).await;
    assert_eq!(session.model, PICKED);
    assert_eq!(session.worktree_path, t.task.worktree_path);
    assert_eq!(session.pull_request_id.as_ref(), Some(&row.id));
    assert_eq!(explanation.head_sha, head);
    assert!(Path::new(session.worktree_path.as_deref().unwrap()).is_dir());

    // The task's own explanation is another subject's.
    t.explained().await;
}

/// A task that is over keeps its explanation at work while its worktree
/// stays (explanations).
#[tokio::test]
async fn a_failed_task_is_explained_while_its_worktree_stays() {
    let t = Changed::on(harness().scheduler().await).await;
    t.h.store
        .transition_task(
            &t.task.id,
            TaskStatus::Failed,
            Actor::Daemon,
            Some("it did not work"),
            None,
        )
        .await
        .unwrap();
    let (_, session) = t.explained().await;
    t.h.notify(&t.task.id);
    t.h.flush_scheduler().await;
    assert!(t.h.agent_is_running(&session));
    release(&t.h);
    failed(&t.h, &t.uri("explanation")).await;
}
