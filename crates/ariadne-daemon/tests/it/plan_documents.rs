//! The plan document of a goal (plan-documents): `GET` and
//! `PUT /v1/goals/{id}/plan`. Its approval is in [`crate::plan_approval`].
//!
//! A save is checked as a task creation is, so the refusals of
//! `POST /v1/goals/{goal_id}/tasks` are what the problems are held to here.

use axum::body::Body;
use axum::http::{Request, StatusCode};
use serde_json::{Value, json};

use ariadne_api::SESSION_HEADER;
use ariadne_api::goals::GoalDto;
use ariadne_api::plan_documents::PlanDocumentDto;
use ariadne_api::repositories::RepositoryDto;
use ariadne_api::stream::DomainEvent;
use ariadne_api::tasks::TaskDto;
use ariadne_core::plan_document::PlanDocumentAuthor;
use ariadne_store::{AgentSession, Goal};

use crate::common::acp::{discovery_settled, option, registry_home, script, stub_acp_agent};
use crate::common::{
    Harness, QUIET, as_session, get, harness, next_event, post_json, put_json, test_pin,
};
use crate::far_tasks::{forge_repository, goal_on, pair};

/// A plan of one task that has no problem on the harness of [`planner`].
pub(crate) const PLAN: &str = "# Plan: Ship it

## Summary
## Decisions

## Task store: Store the widget
Host: local

### Objective
A widget is stored.
### Criteria
1. It is stored.
### Interfaces
### Out of scope
### Agents
#### develop
Model: stub:one
Effort: low
Skills: coding
#### review
Model: stub:one
";

/// The task creation that asks what [`PLAN`] does.
fn creation() -> Value {
    json!({
        "title": "Store the widget",
        "host": "local",
        "agents": [
            {"step": "develop", "model": "stub:one", "effort": "low", "skills": ["coding"]},
            {"step": "review", "model": "stub:one"},
        ],
    })
}

/// `PLAN` with `from` replaced by `to`.
pub(crate) fn plan(from: &str, to: &str) -> String {
    assert!(PLAN.contains(from), "{from}");
    PLAN.replacen(from, to, 1)
}

pub(crate) fn uri(goal: &str) -> String {
    format!("/v1/goals/{goal}/plan")
}

pub(crate) fn save(goal: &str, base: i64, text: &str) -> Request<Body> {
    put_json(&uri(goal), json!({"text": text, "base_revision": base}))
}

/// `request` as the agent of `session` makes it.
pub(crate) fn by(session: &AgentSession, mut request: Request<Body>) -> Request<Body> {
    let id = session.id.parse().unwrap();
    request.headers_mut().insert(SESSION_HEADER, id);
    request
}

pub(crate) async fn saved(h: &Harness, request: Request<Body>) -> PlanDocumentDto {
    h.json(request, StatusCode::OK).await
}

/// A plan of one task with no problems, on the model that the goal runs on.
pub(crate) async fn clean_plan(h: &Harness, goal: &str) -> String {
    let model = h.store.get_goal(goal).await.unwrap().model;
    plan("Effort: low\nSkills: coding\n", "").replace("stub:one", &model)
}

/// Save the [`clean_plan`] of a goal as the user, and approve it.
pub(crate) async fn approve_a_plan(h: &Harness, goal: &str) {
    let text = clean_plan(h, goal).await;
    let document = saved(h, save(goal, 0, &text)).await;
    assert_eq!(document.problems, []);
    let _: Value = h
        .json(
            post_json(&format!("{}/approve", uri(goal)), json!({"revision": 1})),
            StatusCode::OK,
        )
        .await;
}

/// An active goal in the repository of `goal` that takes the task
/// creation that a problem of the document of `goal` is held to.
async fn active_twin(h: &Harness, goal: &str) -> Goal {
    let repository = h.store.get_goal_repository(goal).await.unwrap();
    let twin = h.goal_on(&repository, test_pin()).await;
    h.activate(&twin).await
}

/// The problems of a save, as lines and messages.
fn problems(document: &PlanDocumentDto) -> Vec<(usize, &str)> {
    document
        .problems
        .iter()
        .map(|problem| (problem.line, problem.message.as_str()))
        .collect()
}

/// A harness whose agent offers the models `one` and `two`, each at the
/// efforts `low` and `high`, with `two` turned off.
pub(crate) async fn planner() -> (tempfile::TempDir, Harness) {
    let dir = tempfile::tempdir().unwrap();
    let mut offered = script();
    let choices = |names: [&str; 2]| names.map(|name| json!({"value": name, "name": name}));
    let mut model = option("model-id", "model", "one");
    model["options"] = json!(choices(["one", "two"]));
    let mut effort = option("effort-id", "thought_level", "low");
    effort["options"] = json!(choices(["low", "high"]));
    offered["config_options"] = json!([model, effort]);
    let stub = stub_acp_agent(dir.path(), offered);
    let h = harness().home(registry_home(&stub)).discover_agents().await;
    discovery_settled(&h, &stub).await;
    let _: Value = h
        .json(
            put_json(
                "/v1/models/enabled",
                json!({"id": "stub:two", "enabled": false}),
            ),
            StatusCode::OK,
        )
        .await;
    (dir, h)
}

/// Each save is the next revision, with its author, and every revision stays
/// readable; a goal with no save yet answers an empty document.
#[tokio::test]
async fn each_save_is_a_numbered_revision_with_its_author() {
    let (_dir, h) = planner().await;
    let goal = h.planning_goal().await;
    let orchestrator = h.orchestrator_session(&goal).await;

    let empty: PlanDocumentDto = h.get(&uri(&goal.id)).await;
    assert_eq!((empty.revision, empty.author), (0, None));
    assert_eq!((empty.text.as_str(), problems(&empty)), ("", vec![]));

    let first = saved(&h, by(&orchestrator, save(&goal.id, 0, PLAN))).await;
    assert_eq!(first.revision, 1);
    assert_eq!(first.author, Some(PlanDocumentAuthor::Orchestrator));
    assert_eq!(first.text, PLAN);
    assert_eq!(problems(&first), []);

    let edited = plan("A widget is stored.", "Two widgets are stored.");
    let second = saved(&h, save(&goal.id, 1, &edited)).await;
    assert_eq!(second.revision, 2);
    assert_eq!(second.author, Some(PlanDocumentAuthor::User));

    let last: PlanDocumentDto = h.get(&uri(&goal.id)).await;
    assert_eq!((last.revision, last.text), (2, edited));
    let older: PlanDocumentDto = h.get(&format!("{}?revision=1", uri(&goal.id))).await;
    assert_eq!(older.text, PLAN);
    assert_eq!(older.author, Some(PlanDocumentAuthor::Orchestrator));

    for missing in [
        format!("{}?revision=3", uri(&goal.id)),
        uri("01nosuchgoal0000000000000"),
    ] {
        h.error(get(&missing), StatusCode::NOT_FOUND).await;
    }
}

/// A save names the revision it started from: a stale base is refused and
/// writes nothing, and of two saves on one base exactly one lands.
#[tokio::test]
async fn a_save_whose_base_is_not_the_last_revision_is_refused() {
    let h = harness().await;
    let goal = h.planning_goal().await;

    let (one, two) = tokio::join!(
        h.send(save(&goal.id, 0, "one")),
        h.send(save(&goal.id, 0, "two"))
    );
    let mut statuses = [one.0, two.0];
    statuses.sort();
    assert_eq!(statuses, [StatusCode::OK, StatusCode::CONFLICT]);

    for base in [0, 2, -1] {
        let refused = h
            .error(save(&goal.id, base, "late"), StatusCode::CONFLICT)
            .await;
        assert!(
            refused.error.message.contains("at revision 1"),
            "{}",
            refused.error.message
        );
    }
    let last: PlanDocumentDto = h.get(&uri(&goal.id)).await;
    assert_eq!(last.revision, 1);
    assert_ne!(last.text, "late");
}

/// Only the user and the orchestrator of the goal itself save.
#[tokio::test]
async fn only_the_user_and_the_orchestrator_of_the_goal_save() {
    let h = harness().await;
    let cast = h.cast().await;
    let goal = &cast.goal;
    let agent = h.agent_session(&cast, "develop").await;
    let repo = h.repository(&h.at("other")).await;
    let other: Goal = h.goal_on(&repo, crate::common::test_pin()).await;
    let stranger = h.orchestrator_session(&other).await;

    for session in [&agent, &stranger] {
        let request = by(session, save(&goal.id, 0, PLAN));
        h.error(request, StatusCode::FORBIDDEN).await;
    }
    let untouched: PlanDocumentDto = h.get(&uri(&goal.id)).await;
    assert_eq!(untouched.revision, 0);
}

/// A goal that left planning keeps its document readable and takes no save.
#[tokio::test]
async fn a_goal_that_is_not_in_planning_takes_no_save() {
    let h = harness().await;
    let cast = h.cast().await;
    saved(&h, save(&cast.goal.id, 0, PLAN)).await;
    h.activate(&cast.goal).await;

    let refused = h
        .error(save(&cast.goal.id, 1, PLAN), StatusCode::CONFLICT)
        .await;
    assert!(
        refused.error.message.contains("planning"),
        "{}",
        refused.error.message
    );
    let kept: PlanDocumentDto = h.get(&uri(&cast.goal.id)).await;
    assert_eq!((kept.revision, kept.text.as_str()), (1, PLAN));
}

/// A document with problems is stored, and its problems stay with the
/// revision after a later one repairs them.
#[tokio::test]
async fn a_document_with_problems_is_stored_with_them() {
    let (_dir, h) = planner().await;
    let goal = h.planning_goal().await;
    let broken = plan("### Interfaces\n", "").replace("Effort: low", "Effort: absurd");

    let first = saved(&h, save(&goal.id, 0, &broken)).await;
    let lines: Vec<usize> = first.problems.iter().map(|p| p.line).collect();
    assert_eq!(lines, [6, 17], "{:?}", first.problems);
    let second = saved(&h, save(&goal.id, 1, PLAN)).await;
    assert_eq!(problems(&second), []);

    let older: PlanDocumentDto = h.get(&format!("{}?revision=1", uri(&goal.id))).await;
    assert_eq!(older.text, broken);
    assert_eq!(older.problems, first.problems);
}

/// A line break of any system counts as one, in the lines of the problems
/// and in the text that is stored.
#[tokio::test]
async fn each_line_break_is_stored_as_one_newline() {
    let (_dir, h) = planner().await;
    let goal = h.planning_goal().await;
    let broken = plan("Effort: low", "Effort: absurd");
    for (base, ending) in [(0, "\r\n"), (1, "\r")] {
        let text = broken.replace('\n', ending);
        let document = saved(&h, save(&goal.id, base, &text)).await;
        assert_eq!(document.text, broken);
        assert_eq!(document.problems[0].line, 18);
    }
}

/// Every save is one `plan_document_updated` event of its goal, which carries
/// the whole document; a refused save is none.
#[tokio::test]
async fn a_save_is_one_event_that_carries_the_document() {
    let h = harness().await;
    let goal = h.planning_goal().await;
    let mut events = h.bus.subscribe();
    h.error(save(&goal.id, 7, PLAN), StatusCode::CONFLICT).await;
    let document = saved(&h, save(&goal.id, 0, PLAN)).await;

    let event = next_event(&mut events, |event| {
        matches!(event.event, DomainEvent::PlanDocumentUpdated(_))
    })
    .await;
    assert_eq!(event.goal_id.as_deref(), Some(goal.id.as_str()));
    assert_eq!(event.event.kind(), "plan_document_updated");
    let DomainEvent::PlanDocumentUpdated(told) = event.event else {
        unreachable!()
    };
    assert_eq!(
        serde_json::to_value(&told).unwrap(),
        serde_json::to_value(&document).unwrap()
    );
    let more = tokio::time::timeout(
        QUIET,
        next_event(&mut events, |event| {
            matches!(event.event, DomainEvent::PlanDocumentUpdated(_))
        }),
    );
    assert!(more.await.is_err(), "one save is one event");
}

/// One thing that a task creation refuses: the edits that make [`PLAN`] ask
/// for it, the same edit of [`creation`], and the line of the problem.
struct Refused {
    edits: &'static [(&'static str, &'static str)],
    body: fn(&mut Value),
    line: usize,
    /// Whether the user may ask for it all the same.
    orchestrator_only: bool,
}

const REFUSED: [Refused; 14] = [
    Refused {
        edits: &[("#### review", "#### ship")],
        body: |body| {
            body["agents"][1]["step"] = json!("ship");
        },
        line: 20,
        orchestrator_only: false,
    },
    Refused {
        edits: &[("#### review", "#### merge")],
        body: |body| {
            body["agents"][1]["step"] = json!("merge");
        },
        line: 20,
        orchestrator_only: false,
    },
    Refused {
        edits: &[("Skills: coding", "Skills: coding, juggling")],
        body: |body| {
            body["agents"][0]["skills"] = json!(["coding", "juggling"]);
        },
        line: 19,
        orchestrator_only: false,
    },
    Refused {
        edits: &[("Skills: coding", "Skills: orchestration")],
        body: |body| {
            body["agents"][0]["skills"] = json!(["orchestration"]);
        },
        line: 19,
        orchestrator_only: false,
    },
    Refused {
        edits: &[("Skills: coding", "Skills: pr-reviewer")],
        body: |body| {
            body["agents"][0]["skills"] = json!(["pr-reviewer"]);
        },
        line: 19,
        orchestrator_only: false,
    },
    Refused {
        edits: &[("Model: stub:one\nEffort", "Model: one\nEffort")],
        body: |body| {
            body["agents"][0]["model"] = json!("one");
        },
        line: 17,
        orchestrator_only: false,
    },
    Refused {
        edits: &[("Model: stub:one\nEffort", "Model: nobody:one\nEffort")],
        body: |body| {
            body["agents"][0]["model"] = json!("nobody:one");
        },
        line: 17,
        orchestrator_only: false,
    },
    Refused {
        edits: &[("Model: stub:one\nEffort", "Model: stub:two\nEffort")],
        body: |body| {
            body["agents"][0]["model"] = json!("stub:two");
        },
        line: 17,
        orchestrator_only: true,
    },
    Refused {
        edits: &[("Effort: low", "Effort: absurd")],
        body: |body| {
            body["agents"][0]["effort"] = json!("absurd");
        },
        line: 18,
        orchestrator_only: false,
    },
    Refused {
        edits: &[("Host: local", "Host: mars")],
        body: |body| {
            body["host"] = json!("mars");
        },
        line: 7,
        orchestrator_only: false,
    },
    // With no host, some host must list every model, turned on.
    Refused {
        edits: &[
            ("Host: local\n", "\n"),
            ("Model: stub:one\nEffort", "Model: one\nEffort"),
        ],
        body: |body| {
            body.as_object_mut().unwrap().remove("host");
            body["agents"][0]["model"] = json!("one");
        },
        line: 17,
        orchestrator_only: false,
    },
    Refused {
        edits: &[
            ("Host: local\n", "\n"),
            ("Model: stub:one\nEffort", "Model: stub:ghost\nEffort"),
        ],
        body: |body| {
            body.as_object_mut().unwrap().remove("host");
            body["agents"][0]["model"] = json!("stub:ghost");
        },
        line: 17,
        orchestrator_only: false,
    },
    Refused {
        edits: &[
            ("Host: local\n", "\n"),
            ("Model: stub:one\nEffort", "Model: stub:two\nEffort"),
        ],
        body: |body| {
            body.as_object_mut().unwrap().remove("host");
            body["agents"][0]["model"] = json!("stub:two");
        },
        line: 17,
        orchestrator_only: false,
    },
    Refused {
        edits: &[("Host: local\n", "\n"), ("Effort: low", "Effort: absurd")],
        body: |body| {
            body.as_object_mut().unwrap().remove("host");
            body["agents"][0]["effort"] = json!("absurd");
        },
        line: 18,
        orchestrator_only: false,
    },
];

/// Each request that `POST /v1/goals/{goal_id}/tasks` refuses is a problem of
/// the document that asks the same, in the same words, at the line that asks;
/// and one that it takes is none. The author of the save is the one who asks.
#[tokio::test]
async fn what_a_task_creation_refuses_is_a_problem_at_its_line() {
    let (_dir, h) = planner().await;
    let goal = h.planning_goal().await;
    let orchestrator = h.orchestrator_session(&goal).await;
    let twin = active_twin(&h, &goal.id).await;
    let creator = h.orchestrator_session(&twin).await;
    let tasks = format!("/v1/goals/{}/tasks", twin.id);
    let _: TaskDto = h
        .json(post_json(&tasks, creation()), StatusCode::CREATED)
        .await;

    let mut base = 0;
    for case in REFUSED {
        let mut text = PLAN.to_string();
        for (from, to) in case.edits {
            assert!(text.contains(from), "{from}");
            text = text.replacen(from, to, 1);
        }
        let mut body = creation();
        (case.body)(&mut body);

        for author in [Some(&orchestrator), None] {
            let (create, save) = match author {
                Some(session) => (
                    as_session(&tasks, &creator.id, body.clone()),
                    by(session, save(&goal.id, base, &text)),
                ),
                None => (post_json(&tasks, body.clone()), save(&goal.id, base, &text)),
            };
            let document = saved(&h, save).await;
            base = document.revision;
            let found = problems(&document);
            let (status, answer) = h.send(create).await;
            if case.orchestrator_only && author.is_none() {
                assert_eq!(status, StatusCode::CREATED, "{:?}", case.edits);
                assert_eq!(found, [], "{:?}", case.edits);
                continue;
            }
            assert!(status.is_client_error(), "{status}: {:?}", case.edits);
            let refusal: Value = serde_json::from_slice(&answer).unwrap();
            let refusal = refusal["error"]["message"].as_str().unwrap();
            assert!(
                found
                    .iter()
                    .any(|(line, message)| *line == case.line && refusal.contains(message)),
                "{:?} is refused with {refusal:?}, not {found:?}",
                case.edits
            );
        }
    }
}

/// Each column that takes an agent has one: what a task creation refuses
/// is a problem of its heading.
#[tokio::test]
async fn a_column_with_no_agent_is_a_problem_of_the_task() {
    let (_dir, h) = planner().await;
    let goal = h.planning_goal().await;
    let text = plan("#### review\nModel: stub:one\n", "");
    let document = saved(&h, save(&goal.id, 0, &text)).await;
    assert_eq!(
        problems(&document),
        [(
            6,
            "no agent is on column review; add `#### review` to the task"
        )]
    );
}

/// One thing that is wrong hides no other: a task with a repository line, a dependency on no task, and an effort, a skill and a model that
/// nothing knows are found in one save.
#[tokio::test]
async fn one_save_finds_every_problem() {
    let (_dir, h) = planner().await;
    let goal = h.planning_goal().await;
    let text = plan("Effort: low", "Effort: absurd")
        .replace("Skills: coding", "Skills: juggling")
        .replace("Host: local", "Repository: nowhere\nDepends on: ghost")
        .replace(
            "#### review\nModel: stub:one",
            "#### review\nModel: stub:ghost",
        );
    let document = saved(&h, save(&goal.id, 0, &text)).await;
    let lines: Vec<usize> = document.problems.iter().map(|p| p.line).collect();
    assert_eq!(lines, [7, 8, 19, 20, 22], "{:?}", document.problems);
}

/// A pair of daemons with the repository of a goal on both.
pub(crate) async fn both_hold(p: &crate::far_tasks::Pair) -> (RepositoryDto, GoalDto) {
    let repo = forge_repository(&p.local, "mine", "acme/widgets").await;
    let goal = goal_on(&p.local, &repo).await;
    (repo, goal)
}

/// A task that names a far host is held to that host: it is ready, it holds
/// the repository, and its own catalogs have the models, the efforts and the
/// skills.
#[tokio::test]
async fn a_task_on_a_far_host_is_checked_against_that_host() {
    let p = pair().await;
    let (_repo, goal) = both_hold(&p).await;
    let text = |host: &str, model: &str, extra: &str| {
        PLAN.replace("Host: local", &format!("Host: {host}"))
            .replace("stub:one", model)
            .replace("Effort: low\nSkills: coding\n", extra)
    };
    let twin = active_twin(&p.local, &goal.id).await;
    let tasks = format!("/v1/goals/{}/tasks", twin.id);
    let refused = |host: &str, model: &str| {
        post_json(
            &tasks,
            crate::far_tasks::task_body(&goal, "Far", model, json!({"host": host})),
        )
    };

    // The host does not hold the repository yet.
    let lacks = saved(&p.local, save(&goal.id, 0, &text("far", &p.model, ""))).await;
    let refusal = p
        .local
        .error(refused("far", &p.model), StatusCode::CONFLICT)
        .await;
    assert_eq!(problems(&lacks), [(7, refusal.error.message.as_str())]);

    forge_repository(&p.far, "theirs", "acme/widgets").await;
    let whole = saved(&p.local, save(&goal.id, 1, &text("far", &p.model, ""))).await;
    assert_eq!(problems(&whole), []);

    let dead = saved(&p.local, save(&goal.id, 2, &text("dead", &p.model, ""))).await;
    assert_eq!(problems(&dead).len(), 1);
    assert_eq!(dead.problems[0].line, 7);
    assert!(
        dead.problems[0]
            .message
            .contains("a far task needs a ready host")
    );

    let ghost = saved(&p.local, save(&goal.id, 3, &text("far", "stub:ghost", ""))).await;
    let refusal = p
        .local
        .error(refused("far", "stub:ghost"), StatusCode::BAD_REQUEST)
        .await;
    let message = refusal.error.message.as_str();
    assert_eq!(problems(&ghost), [(17, message), (19, message)]);

    let extra = "Effort: absurd\nSkills: juggling\n";
    let both = saved(&p.local, save(&goal.id, 4, &text("far", &p.model, extra))).await;
    let lines: Vec<usize> = both.problems.iter().map(|p| p.line).collect();
    assert_eq!(lines, [18, 19], "{:?}", both.problems);

    // The far host has a skill that the goal's daemon has not.
    let _: Value = p
        .far
        .json(
            post_json(
                "/v1/skills",
                json!({"name": "juggling",
                    "document": "---\nname: juggling\ndescription: Juggles.\n---\nJuggle."}),
            ),
            StatusCode::CREATED,
        )
        .await;
    let extra = "Skills: juggling\n";
    let there = saved(&p.local, save(&goal.id, 5, &text("far", &p.model, extra))).await;
    assert_eq!(problems(&there), []);
    let here = saved(
        &p.local,
        save(&goal.id, 6, &text("local", "stub:any", extra)),
    )
    .await;
    assert_eq!(problems(&here), [(18, "no skill is called juggling")]);
}

/// A task that names no host needs one host that runs all its models. A model
/// of a far host alone is no problem; models that no one host has together
/// are one problem of the task.
#[tokio::test]
async fn a_task_with_no_host_needs_one_host_for_all_its_models() {
    let p = pair().await;
    let (_repo, goal) = both_hold(&p).await;
    forge_repository(&p.far, "theirs", "acme/widgets").await;
    let text = PLAN
        .replace("Host: local\n", "")
        .replace("Effort: low\n", "")
        .replace("stub:one", &p.model);
    let far_only = saved(&p.local, save(&goal.id, 0, &text)).await;
    assert_eq!(problems(&far_only), []);

    // The goal's daemon lists another model than the far one.
    let mut offered = script();
    offered["config_options"][0] = option("model-id", "model", "mine");
    stub_acp_agent(p._stub_dir.path(), offered);
    p.local.state.agent_registry.discover().await;
    let split = text.replacen(&p.model, "stub:mine", 1);
    let document = saved(&p.local, save(&goal.id, 1, &split)).await;
    let twin = active_twin(&p.local, &goal.id).await;
    let tasks = format!("/v1/goals/{}/tasks", twin.id);
    let mut body = crate::far_tasks::task_body(&goal, "Split", &p.model, json!({}));
    body["agents"][0]["model"] = json!("stub:mine");
    let refusal = p
        .local
        .error(post_json(&tasks, body), StatusCode::CONFLICT)
        .await;
    assert_eq!(problems(&document), [(6, refusal.error.message.as_str())]);
}

/// A named base requires worker support for explicit and automatic placement.
#[tokio::test]
async fn a_named_base_on_an_older_host_is_a_problem_for_either_placement() {
    let p = pair().await;
    crate::far_tasks::without_named_base_support(&p).await;
    let repo = forge_repository(&p.local, "mine", "acme/widgets").await;
    forge_repository(&p.far, "theirs", "acme/widgets").await;
    let create = json!({"title": "Ship it", "repository_id": repo.id,
                        "model": test_pin().model, "base_branch": "next"});
    let goal: GoalDto = p
        .local
        .json(post_json("/v1/goals", create), StatusCode::CREATED)
        .await;
    let text = PLAN
        .replace("Effort: low\nSkills: coding\n", "")
        .replace("stub:one", &p.model);
    let on_far = text.replace("Host: local", "Host: far");
    let no_host = text.replace("Host: local\n", "");
    for (version, text, lines) in [(0, on_far, vec![7]), (1, no_host, vec![16, 18])] {
        let document = saved(&p.local, save(&goal.id, version, &text)).await;
        let found: Vec<usize> = document.problems.iter().map(|p| p.line).collect();
        assert_eq!(found, lines, "{:?}", document.problems);
        for problem in &document.problems {
            let why = "upgrade Ariadne on host far: named-base-v1 is required";
            assert!(problem.message.contains(why), "{}", problem.message);
        }
    }
}

#[tokio::test]
async fn a_host_without_named_base_support_is_a_problem() {
    let p = pair().await;
    let repo = forge_repository(&p.local, "mine", "acme/widgets").await;
    forge_repository(&p.far, "theirs", "acme/widgets").await;
    crate::far_tasks::without_named_base_support(&p).await;
    let goal = crate::far_tasks::named_goal(&p.local, &repo).await;
    let text = PLAN
        .replace("Host: local", "Host: far")
        .replace("stub:one", &p.model);
    let checked = saved(&p.local, save(&goal.id, 0, &text)).await;
    assert_eq!(
        problems(&checked),
        [(7, "upgrade Ariadne on host far: named-base-v1 is required")]
    );
}
