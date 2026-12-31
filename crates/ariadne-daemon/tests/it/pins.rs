//! What the API says a task's and a goal's agents run on.
//!
//! The pins live on `task_agents` and `goals`, and the launcher spawns from
//! them. There is nothing behind a pin to fall back to: what the orchestrator
//! sized an agent at, or what the user chose instead, is the whole of the
//! answer, and a model is required wherever an agent is pinned — no agent
//! default stands in for one.
//!
//! One field carries the whole choice, `<agent>:<model>` — the id of an agent
//! in the ACP registry and a model of it — on the way in and on the way out.
//! The effort rides in the field beside it, checked against the model it is
//! to run at before anything is written; `default` stays legal for the
//! effort alone. An edit of a task replaces its whole staffing: every column
//! is staffed afresh, with the model and the effort the edit names for it.

use crate::common;

use ariadne_api::SESSION_HEADER;
use ariadne_api::goals::GoalDto;
use ariadne_api::models::ModelDto;
use ariadne_api::tasks::TaskDto;

use axum::http::StatusCode;

use common::acp::{discovery_settled, registry_home, script, stub_acp_agent};
use common::{Harness, TIMEOUT, eventually, get, harness, patch_json, post_json, put_json};

/// A goal on `pin`, in a repository of its own.
async fn goal_on(h: &Harness, pin: serde_json::Value) -> GoalDto {
    let repo = h.repository(&h.git_repo("repo")).await;
    let mut body = serde_json::json!({ "title": "Ship it", "repository_ids": [repo.id] });
    merge(&mut body, pin);
    h.json(post_json("/v1/goals", body), StatusCode::CREATED)
        .await
}

/// The staffing of a task's `develop` and `review` columns, each agent on
/// the pin given: two agents that answer for themselves, so no assertion
/// below can pass by reading the other one's.
fn staffing(develop: serde_json::Value, review: serde_json::Value) -> serde_json::Value {
    let mut d = serde_json::json!({ "step": "develop", "skills": ["coding"] });
    merge(&mut d, develop);
    let mut r = serde_json::json!({ "step": "review", "skills": ["code-review"] });
    merge(&mut r, review);
    serde_json::json!([d, r])
}

/// A task on `goal`, its `develop` and `review` columns staffed with the
/// pins given.
async fn task_on(
    h: &Harness,
    goal: &GoalDto,
    develop: serde_json::Value,
    review: serde_json::Value,
) -> TaskDto {
    h.takes_tasks(&goal.id).await;
    h.json(
        post_json(
            &format!("/v1/goals/{}/tasks", goal.id),
            serde_json::json!({ "title": "Do the thing", "host": "local",
                "agents": staffing(develop, review) }),
        ),
        StatusCode::CREATED,
    )
    .await
}

/// The edit that staffs `task` afresh: `PATCH /v1/tasks/{id}` with the whole
/// staffing, which is what a change of one agent's pin amounts to.
fn restaff(
    task: &TaskDto,
    develop: serde_json::Value,
    review: serde_json::Value,
) -> axum::http::Request<axum::body::Body> {
    patch_json(
        &format!("/v1/tasks/{}", task.id),
        serde_json::json!({ "agents": staffing(develop, review) }),
    )
}

/// The fields of `extra` written over `body`.
fn merge(body: &mut serde_json::Value, extra: serde_json::Value) {
    let object = body.as_object_mut().expect("an object");
    for (key, value) in extra.as_object().expect("an object") {
        object.insert(key.clone(), value.clone());
    }
}

/// The agent of column `step`, which is what a pin is read off.
fn agent<'a>(task: &'a TaskDto, step: &str) -> &'a ariadne_api::tasks::TaskAgentDto {
    task.agents
        .iter()
        .find(|a| a.step == step)
        .unwrap_or_else(|| panic!("the task staffs no {step}"))
}

/// A harness whose registry agent offers two models, discovered: a catalog
/// with one to turn off and one left on, since the last one left on cannot
/// be turned off.
async fn two_model_harness(dir: &std::path::Path) -> Harness {
    let mut two_models = script();
    two_models["config_options"][0]["options"] = serde_json::json!([
        {"value": "old-model", "name": "The old one"},
        {"value": "new-model", "name": "The new one"},
    ]);
    let stub = stub_acp_agent(dir, two_models);
    let h = harness().home(registry_home(&stub)).discover_agents().await;
    discovery_settled(&h, &stub).await;
    h
}

/// A goal created on a model plans on it, and the session its orchestrator
/// is spawned into is launched with it: the registry agent the pin names, and
/// the model half of the pin in the launch file.
#[tokio::test]
async fn a_goal_created_with_a_model_plans_on_it() {
    let h = harness().await;
    let goal = goal_on(&h, serde_json::json!({ "model": "stub:model-one" })).await;
    assert_eq!(goal.model, "stub:model-one");

    let session = h.launcher.spawn_orchestrator(&goal.id).await.unwrap();
    assert_eq!(session.model, "stub:model-one");
    let launch = h.launch_file(&session.id).expect("a launch file");
    assert_eq!(launch.model, "model-one");
}

/// A goal or a task with no model at all, an empty one, or the word `default`
/// is refused, and the refusal says a model is required.
#[tokio::test]
async fn a_request_with_no_model_is_refused_because_a_model_is_required() {
    let h = harness().await;
    let repo = h.repository(&h.dir.path().join("plain-repo")).await;

    // A goal with the field missing entirely never deserializes: the field is
    // required on the wire.
    let err = h
        .error(
            post_json(
                "/v1/goals",
                serde_json::json!({ "title": "Ship it", "repository_ids": [repo.id] }),
            ),
            StatusCode::UNPROCESSABLE_ENTITY,
        )
        .await;
    assert!(
        err.error.message.contains("model"),
        "the refusal names the missing field: {}",
        err.error.message
    );

    // Empty, whitespace-only and `default` deserialize, and are refused by
    // the rule — a colon followed by whitespace alone is an empty model too.
    for model in ["", " ", "default", "stub: ", "stub:   "] {
        let err = h
            .error(
                post_json(
                    "/v1/goals",
                    serde_json::json!({
                        "title": "Ship it",
                        "repository_ids": [repo.id],
                        "model": model,
                    }),
                ),
                StatusCode::BAD_REQUEST,
            )
            .await;
        assert!(
            err.error.message.contains("a model is required"),
            "{model:?}: {}",
            err.error.message
        );
    }

    // An agent assignment is held to the same rule: the field is required on
    // the wire, and the words that used to clear it are refused by the rule.
    let goal = goal_on(&h, serde_json::json!({ "model": "stub:model-one" })).await;
    h.takes_tasks(&goal.id).await;
    for (develop, status) in [
        (
            serde_json::json!({ "step": "develop", "skills": ["coding"] }),
            StatusCode::UNPROCESSABLE_ENTITY,
        ),
        (
            serde_json::json!({ "step": "develop", "skills": ["coding"], "model": "" }),
            StatusCode::BAD_REQUEST,
        ),
        (
            serde_json::json!({ "step": "develop", "skills": ["coding"], "model": "default" }),
            StatusCode::BAD_REQUEST,
        ),
        (
            serde_json::json!({ "step": "develop", "skills": ["coding"], "model": "stub: " }),
            StatusCode::BAD_REQUEST,
        ),
    ] {
        let err = h
            .error(
                post_json(
                    &format!("/v1/goals/{}/tasks", goal.id),
                    serde_json::json!({ "title": "A task", "agents": [develop] }),
                ),
                status,
            )
            .await;
        assert!(err.error.message.contains("model"), "{}", err.error.message);
    }

    // And so is an edit: `default` used to clear the pin, and there is no
    // longer anything to clear it to.
    let task = task_on(
        &h,
        &goal,
        serde_json::json!({ "model": "stub:model-two" }),
        serde_json::json!({ "model": "stub:model-one" }),
    )
    .await;
    for model in ["", " ", "default", "stub: "] {
        let err = h
            .error(
                restaff(
                    &task,
                    serde_json::json!({ "model": model }),
                    serde_json::json!({ "model": "stub:model-one" }),
                ),
                StatusCode::BAD_REQUEST,
            )
            .await;
        assert!(
            err.error.message.contains("a model is required"),
            "{model:?}: {}",
            err.error.message
        );
    }
    h.error(
        restaff(
            &task,
            serde_json::json!({}),
            serde_json::json!({ "model": "stub:model-one" }),
        ),
        StatusCode::UNPROCESSABLE_ENTITY,
    )
    .await;
    let untouched: TaskDto = h.json(get_task(&task.id), StatusCode::OK).await;
    assert_eq!(
        agent(&untouched, "develop").model,
        "stub:model-two",
        "a refused edit moved nothing"
    );
}

fn get_task(id: &str) -> axum::http::Request<axum::body::Body> {
    common::get(&format!("/v1/tasks/{id}"))
}

/// A bare agent parses nowhere: it names no model, and a model is required.
#[tokio::test]
async fn a_bare_agent_is_refused_wherever_a_model_is_written() {
    let h = harness().await;
    let repo = h.repository(&h.dir.path().join("repo")).await;

    let err = h
        .error(
            post_json(
                "/v1/goals",
                serde_json::json!({
                    "title": "Ship it",
                    "repository_ids": [repo.id],
                    "model": "stub",
                }),
            ),
            StatusCode::BAD_REQUEST,
        )
        .await;
    assert!(
        err.error.message.contains("`stub` names no agent")
            && err.error.message.contains("a model is required"),
        "{}",
        err.error.message
    );
}

/// Every agent of a task answers for itself: the develop column's pin and
/// the review column's are each read off their own row.
#[tokio::test]
async fn a_task_staffs_each_agent_on_its_own_pin() {
    let h = harness().await;
    let goal = goal_on(&h, serde_json::json!({ "model": "stub:model-one" })).await;
    let task = task_on(
        &h,
        &goal,
        serde_json::json!({ "model": "stub:model-two", "effort": "high" }),
        serde_json::json!({ "model": "stub:model-three" }),
    )
    .await;

    let develop = agent(&task, "develop");
    assert_eq!(develop.model, "stub:model-two");
    assert_eq!(develop.effort.as_deref(), Some("high"));

    let review = agent(&task, "review");
    assert_eq!(review.model, "stub:model-three");
    assert_eq!(review.effort, None, "no effort chosen is the agent's own");
}

/// An edit moves a column's pin whole: the new model, and no effort left
/// behind from the model that was. The other column keeps what the edit
/// names for it.
#[tokio::test]
async fn an_edit_moves_the_pin_whole() {
    let h = harness().await;
    let goal = goal_on(&h, serde_json::json!({ "model": "stub:model-one" })).await;
    let task = task_on(
        &h,
        &goal,
        serde_json::json!({ "model": "stub:model-two", "effort": "high" }),
        serde_json::json!({ "model": "stub:model-one" }),
    )
    .await;

    let moved: TaskDto = h
        .json(
            restaff(
                &task,
                serde_json::json!({ "model": "stub:model-three" }),
                serde_json::json!({ "model": "stub:model-one" }),
            ),
            StatusCode::OK,
        )
        .await;
    let develop = agent(&moved, "develop");
    assert_eq!(develop.model, "stub:model-three");
    assert_eq!(
        develop.effort, None,
        "the effort belonged to the model that was left behind"
    );
    assert_eq!(agent(&moved, "review").model, "stub:model-one");
}

/// A model is one field, and it names the registry agent that runs it: a
/// string that names none is refused, and so is one whose agent the registry
/// does not hold.
#[tokio::test]
async fn a_model_naming_no_agent_is_refused_by_name() {
    let h = harness().await;
    let repo = h.repository(&h.dir.path().join("repo")).await;
    let goal_with = |pin: serde_json::Value| {
        let mut body = serde_json::json!({ "title": "Ship it", "repository_ids": [repo.id] });
        merge(&mut body, pin);
        post_json("/v1/goals", body)
    };

    let err = h
        .error(
            goal_with(serde_json::json!({ "model": "claude-opus-5" })),
            StatusCode::BAD_REQUEST,
        )
        .await;
    assert!(
        err.error.message.contains("`claude-opus-5` names no agent")
            && err.error.message.contains("`<agent>:claude-opus-5`"),
        "the refusal names the model and writes the form it wanted: {}",
        err.error.message
    );

    // An agent half the registry does not hold is refused by name, and the
    // refusal says where the agents are.
    let err = h
        .error(
            goal_with(serde_json::json!({ "model": "llama:x" })),
            StatusCode::BAD_REQUEST,
        )
        .await;
    assert!(
        err.error.message.contains("unknown agent `llama`")
            && err.error.message.contains("ACP registry"),
        "{}",
        err.error.message
    );
}

/// The model half is free text handed to the agent as typed: an id with
/// colons and slashes of its own reaches the row whole, catalog or no
/// catalog, and reaches the agent whole behind its registry id.
#[tokio::test]
async fn a_model_is_stored_as_typed_whatever_the_catalogs_list() {
    let h = harness().await;
    let goal = goal_on(&h, serde_json::json!({ "model": "stub:ollama/llama3:8b" })).await;
    assert_eq!(goal.model, "stub:ollama/llama3:8b");

    let session = h.launcher.spawn_orchestrator(&goal.id).await.unwrap();
    assert_eq!(session.model, "stub:ollama/llama3:8b");
    let launch = h.launch_file(&session.id).expect("a launch file");
    assert_eq!(launch.model, "ollama/llama3:8b");
}

/// An effort belongs to a model, so it is checked against the one it will run
/// at, and one that model does not take is refused before anything is written.
#[tokio::test]
async fn an_effort_is_checked_against_the_model_it_runs_at() {
    let h = harness().discover_agents().await;
    let repo = h.repository(&h.dir.path().join("repo")).await;

    let err = h
        .error(
            post_json(
                "/v1/goals",
                serde_json::json!({
                    "title": "Ship it",
                    "repository_ids": [repo.id],
                    "model": "stub:old-model",
                    "effort": "nonsense",
                }),
            ),
            StatusCode::BAD_REQUEST,
        )
        .await;
    assert!(
        err.error.message.contains("nonsense"),
        "the refusal names the effort: {}",
        err.error.message
    );
}

/// The effort rides beside the model: an edit that names the model the
/// column already runs with another effort runs it at that effort, and
/// `default` — still legal for the effort — clears it back to the agent's
/// own.
#[tokio::test]
async fn an_edit_runs_the_same_model_at_another_effort_and_default_clears_it() {
    let h = harness().await;
    let goal = goal_on(&h, serde_json::json!({ "model": "stub:model-one" })).await;
    let task = task_on(
        &h,
        &goal,
        serde_json::json!({ "model": "stub:model-two", "effort": "high" }),
        serde_json::json!({ "model": "stub:model-one" }),
    )
    .await;

    let deeper: TaskDto = h
        .json(
            restaff(
                &task,
                serde_json::json!({ "model": "stub:model-two", "effort": "xhigh" }),
                serde_json::json!({ "model": "stub:model-one" }),
            ),
            StatusCode::OK,
        )
        .await;
    let develop = agent(&deeper, "develop");
    assert_eq!(
        develop.model, "stub:model-two",
        "the model stayed where it was"
    );
    assert_eq!(develop.effort.as_deref(), Some("xhigh"));

    let plain: TaskDto = h
        .json(
            restaff(
                &task,
                serde_json::json!({ "model": "stub:model-two", "effort": "default" }),
                serde_json::json!({ "model": "stub:model-one" }),
            ),
            StatusCode::OK,
        )
        .await;
    let develop = agent(&plain, "develop");
    assert_eq!(develop.model, "stub:model-two");
    assert_eq!(develop.effort, None);
}

/// A model the user turned off remains a manual choice, without silently
/// turning it back on: the goal, task creation, and task edit each keep its
/// disabled state. Automated staffing still uses the filtered MCP catalog.
#[tokio::test]
async fn a_model_that_is_turned_off_is_manual_only() {
    let dir = tempfile::tempdir().unwrap();
    let h = two_model_harness(dir.path()).await;
    let off = "stub:old-model";
    let on = "stub:new-model";

    let goal = goal_on(&h, serde_json::json!({ "model": on })).await;
    let task = task_on(
        &h,
        &goal,
        serde_json::json!({ "model": off }),
        serde_json::json!({ "model": on }),
    )
    .await;

    let _: serde_json::Value = h
        .json(
            put_json(
                "/v1/models/enabled",
                serde_json::json!({"id": off, "enabled": false}),
            ),
            StatusCode::OK,
        )
        .await;

    // A manually created goal keeps the disabled choice disabled.
    let repo = h.repository(&h.git_repo("second")).await;
    let manual_goal: GoalDto = h
        .json(
            post_json(
                "/v1/goals",
                serde_json::json!({
                    "title": "Ship it",
                    "repository_ids": [repo.id],
                    "model": off,
                }),
            ),
            StatusCode::CREATED,
        )
        .await;
    assert_eq!(manual_goal.model, off);
    let catalog: Vec<ModelDto> = h.json(get("/v1/models"), StatusCode::OK).await;
    assert!(
        !catalog
            .iter()
            .find(|model| model.id == off)
            .unwrap()
            .enabled,
        "manual selection does not turn the model back on"
    );

    // Either manually staffed column may use it.
    for agents in [
        staffing(
            serde_json::json!({ "model": off }),
            serde_json::json!({ "model": on }),
        ),
        staffing(
            serde_json::json!({ "model": on }),
            serde_json::json!({ "model": off }),
        ),
    ] {
        let _: TaskDto = h
            .json(
                post_json(
                    &format!("/v1/goals/{}/tasks", goal.id),
                    serde_json::json!({ "title": "A task", "host": "local", "agents": agents }),
                ),
                StatusCode::CREATED,
            )
            .await;
    }

    // A manual edit moves a row onto it too.
    let edited: TaskDto = h
        .json(
            restaff(
                &task,
                serde_json::json!({ "model": on }),
                serde_json::json!({ "model": off }),
            ),
            StatusCode::OK,
        )
        .await;
    assert_eq!(agent(&edited, "review").model, off);

    // The orchestrator cannot put the same disabled choice back into a plan,
    // even if it names the id rather than taking the filtered MCP catalog.
    let orchestrator = h.launcher.spawn_orchestrator(&goal.id).await.unwrap();
    let mut automatic = patch_json(
        &format!("/v1/tasks/{}", task.id),
        serde_json::json!({
            "agents": staffing(
                serde_json::json!({ "model": off }),
                serde_json::json!({ "model": on }),
            ),
        }),
    );
    automatic
        .headers_mut()
        .insert(SESSION_HEADER, orchestrator.id.parse().unwrap());
    let err = h.error(automatic, StatusCode::BAD_REQUEST).await;
    assert!(err.error.message.contains("`stub:old-model` is turned off"));
}

/// A discovered catalog id — `<agent-id>:<model>`, the id `GET /v1/models`
/// serves — pins agents through the public API: the goal and the task take
/// it, spell it back whole, and the launch it produces runs the registry
/// agent's command with the bare model half pinned. An id naming no
/// registry agent stays refused.
#[tokio::test]
async fn a_discovered_catalog_id_pins_agents_through_the_api() {
    let dir = tempfile::tempdir().unwrap();
    let stub = stub_acp_agent(dir.path(), script());
    let h = harness().home(registry_home(&stub)).discover_agents().await;
    discovery_settled(&h, &stub).await;

    // The goal takes the id and spells it back whole.
    let goal = goal_on(
        &h,
        serde_json::json!({ "model": "stub:old-model", "effort": "low" }),
    )
    .await;
    assert_eq!(goal.model, "stub:old-model");
    assert_eq!(goal.effort.as_deref(), Some("low"));

    // So does a task's agent, on creation and on an edit.
    let task = task_on(
        &h,
        &goal,
        serde_json::json!({ "model": "stub:old-model" }),
        serde_json::json!({ "model": "stub:old-model", "effort": "low" }),
    )
    .await;
    assert_eq!(agent(&task, "develop").model, "stub:old-model");
    assert_eq!(agent(&task, "review").model, "stub:old-model");
    let moved: TaskDto = h
        .json(
            restaff(
                &task,
                serde_json::json!({ "model": "stub:old-model", "effort": "low" }),
                serde_json::json!({ "model": "stub:old-model" }),
            ),
            StatusCode::OK,
        )
        .await;
    assert_eq!(agent(&moved, "develop").model, "stub:old-model");
    assert_eq!(agent(&moved, "develop").effort.as_deref(), Some("low"));

    // The pin reaches the registry command: the orchestrator spawned off it
    // runs the stub, with the bare model and effort halves pinned.
    let session = h.launcher.spawn_orchestrator(&goal.id).await.unwrap();
    assert_eq!(session.model, "stub:old-model");
    eventually(TIMEOUT, "the stub to be launched and pinned", || async {
        stub.calls_of("session/set_config_option").len() >= 2
    })
    .await;
    let pins = stub.calls_of("session/set_config_option");
    assert_eq!(pins[0]["value"], "old-model");
    assert_eq!(pins[1]["value"], "low");

    // An id the registry does not carry is refused as before.
    let err = h
        .error(
            restaff(
                &task,
                serde_json::json!({ "model": "nobody:some-model" }),
                serde_json::json!({ "model": "stub:old-model" }),
            ),
            StatusCode::BAD_REQUEST,
        )
        .await;
    assert!(
        err.error.message.contains("unknown agent `nobody`"),
        "{}",
        err.error.message
    );
}

/// A discovered model's effort choices bound its pin: an effort discovery
/// never listed for it is refused by name, and a model the catalog does not
/// list stays free text, held to nothing.
#[tokio::test]
async fn a_discovered_models_effort_choices_bound_its_pin() {
    let dir = tempfile::tempdir().unwrap();
    let stub = stub_acp_agent(dir.path(), script());
    let h = harness().home(registry_home(&stub)).discover_agents().await;
    discovery_settled(&h, &stub).await;

    let repo = h.repository(&h.dir.path().join("plain-repo")).await;
    let err = h
        .error(
            post_json(
                "/v1/goals",
                serde_json::json!({
                    "title": "Ship it",
                    "repository_ids": [repo.id],
                    "model": "stub:old-model",
                    "effort": "wild",
                }),
            ),
            StatusCode::BAD_REQUEST,
        )
        .await;
    assert!(
        err.error
            .message
            .contains("`wild` is no effort of that model"),
        "{}",
        err.error.message
    );

    // A model discovery never listed is free text: the agent is real, and
    // the model and effort halves are handed on as typed.
    let goal = goal_on(
        &h,
        serde_json::json!({ "model": "stub:unlisted-model", "effort": "anything" }),
    )
    .await;
    assert_eq!(goal.model, "stub:unlisted-model");
    assert_eq!(goal.effort.as_deref(), Some("anything"));
}

/// A manually chosen discovered model stays available under the same catalog
/// id after it is turned off.
#[tokio::test]
async fn a_discovered_model_turned_off_can_be_manually_pinned() {
    let dir = tempfile::tempdir().unwrap();
    let h = two_model_harness(dir.path()).await;

    let _: serde_json::Value = h
        .json(
            put_json(
                "/v1/models/enabled",
                serde_json::json!({"id": "stub:old-model", "enabled": false}),
            ),
            StatusCode::OK,
        )
        .await;

    let repo = h.repository(&h.dir.path().join("plain-repo")).await;
    let goal: GoalDto = h
        .json(
            post_json(
                "/v1/goals",
                serde_json::json!({
                    "title": "Ship it",
                    "repository_ids": [repo.id],
                    "model": "stub:old-model",
                }),
            ),
            StatusCode::CREATED,
        )
        .await;
    assert_eq!(goal.model, "stub:old-model");
}
