//! The coding models of an AI gateway: the selection, the catalog rows, and
//! the sessions of Claude Code on them (ai-gateways).

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use axum::http::StatusCode;
use axum::response::IntoResponse;
use serde_json::{Value, json};

use ariadne_api::models::ModelDto;
use ariadne_api::sessions::SessionDto;
use ariadne_api::stream::DomainEvent;
use ariadne_core::models::ModelRank;
use ariadne_core::{AttentionReason, PermissionMode, SessionStatus, TaskStatus};
use ariadne_store::{AgentPin, AgentSession, Task};

use crate::common::acp::{registry_home_as, script, stub_acp_agent};
use crate::common::{
    Harness, TIMEOUT, delete, eventually, harness, next_event, post, post_json, put_json,
};
use crate::model_ranking::NoIndex;

const CLAUDE: &str = "claude-acp";
const KEY: &str = "sk-gateway-s3cret";
/// A model of the agent's own catalog.
const OWN: &str = "claude-acp:old-model";
const ROW: &str = "claude-acp:omlx/org/qwen:4bit";
const QWEN: &str = "org/qwen:4bit";

/// A gateway whose model list the test sets. `None` refuses every read.
struct Gateway {
    base_url: String,
    listed: Arc<Mutex<Option<Value>>>,
    /// How many times the models were read.
    reads: Arc<AtomicUsize>,
    task: tokio::task::JoinHandle<()>,
}

impl Gateway {
    async fn start() -> Self {
        let listed = Arc::new(Mutex::new(Some(json!([
            {"id": QWEN, "model_type": "llm", "max_model_len": 131072},
            {"id": "sight", "model_type": "vlm", "context_length": 65536},
            {"id": "plain"},
            {"id": "tiny", "model_type": "llm", "max_model_len": 32768},
            {"id": "d3", "model_type": "decision"},
            {"id": "embed", "model_type": "embedding"},
        ]))));
        let held = listed.clone();
        let reads = Arc::new(AtomicUsize::new(0));
        let count = reads.clone();
        let app = axum::Router::new().route(
            "/v1/models",
            axum::routing::get(move || {
                count.fetch_add(1, Ordering::SeqCst);
                let listed = held.lock().unwrap().clone();
                async move {
                    match listed {
                        Some(data) => axum::Json(json!({"data": data})).into_response(),
                        None => StatusCode::SERVICE_UNAVAILABLE.into_response(),
                    }
                }
            }),
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base_url = format!("http://{}/v1", listener.local_addr().unwrap());
        let task = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        Self {
            base_url,
            listed,
            reads,
            task,
        }
    }

    fn lists(&self, models: Option<Value>) {
        *self.listed.lock().unwrap() = models;
    }

    /// Register this gateway as `omlx` on `h`, with `key`.
    async fn register(&self, h: &Harness, key: Option<&str>) {
        let _: Value = h
            .json(
                put_json(
                    "/v1/ai-gateways/omlx",
                    json!({"base_url": self.base_url, "api_key": key}),
                ),
                StatusCode::OK,
            )
            .await;
    }
}

impl Drop for Gateway {
    fn drop(&mut self) {
        self.task.abort();
    }
}

fn selection(models: &[&str]) -> axum::http::Request<axum::body::Body> {
    put_json(
        "/v1/ai-gateways/omlx/coding-models",
        json!({ "models": models }),
    )
}

async fn select(h: &Harness, models: &[&str]) -> Value {
    h.json(selection(models), StatusCode::OK).await
}

/// A daemon with the agents `stub` and `claude-acp`, and the gateway `omlx`.
async fn daemon() -> (Harness, Gateway) {
    let h = harness()
        .second_agent_as(CLAUDE)
        .index_fetch(Arc::new(NoIndex))
        .await;
    let gateway = Gateway::start().await;
    gateway.register(&h, Some(KEY)).await;
    (h, gateway)
}

async fn refresh(h: &Harness) {
    let _: Value = h.json(post("/v1/acp-agents/refresh"), StatusCode::OK).await;
}

async fn row(h: &Harness, id: &str) -> Option<ModelDto> {
    let models: Vec<ModelDto> = h.get("/v1/models").await;
    models.into_iter().find(|model| model.id == id)
}

#[tokio::test]
async fn the_selection_is_empty_by_default_and_an_update_keeps_it() {
    let (h, gateway) = daemon().await;
    let fresh: Value = h.get("/v1/ai-gateways/omlx").await;
    assert_eq!(fresh["coding_models"], json!([]));

    let mut events = h.bus.subscribe();
    let chosen = select(&h, &["plain", QWEN, "plain"]).await;
    assert_eq!(chosen["coding_models"], json!(["plain", QWEN]));
    let event = next_event(&mut events, |event| {
        matches!(event.event, DomainEvent::AiGatewayUpdated(_))
    })
    .await
    .event
    .payload();
    assert_eq!(event, chosen);
    assert!(!event.to_string().contains(KEY), "{event}");

    gateway.register(&h, None).await;
    let kept: Value = h.get("/v1/ai-gateways/omlx").await;
    assert_eq!(kept["coding_models"], json!(["plain", QWEN]));
    let unknown = h
        .error(
            put_json(
                "/v1/ai-gateways/gone/coding-models",
                json!({"models": ["plain"]}),
            ),
            StatusCode::NOT_FOUND,
        )
        .await;
    assert_eq!(unknown.error.code, "unknown_ai_gateway");
}

#[tokio::test]
async fn only_a_chat_model_of_the_gateway_is_accepted() {
    let (h, gateway) = daemon().await;
    select(&h, &[QWEN, "sight", "plain"]).await;
    for refused in ["d3", "embed", "unlisted", ""] {
        let error = h
            .error(selection(&[QWEN, refused]), StatusCode::BAD_REQUEST)
            .await;
        assert!(
            error.error.message.contains("is not a chat model"),
            "{error:?}"
        );
    }
    gateway.lists(None);
    let error = h
        .error(selection(&[QWEN, "tiny"]), StatusCode::BAD_GATEWAY)
        .await;
    assert_eq!(error.error.code, "ai_gateway_unreachable");
    let kept: Value = h.get("/v1/ai-gateways/omlx").await;
    assert_eq!(kept["coding_models"], json!([QWEN, "sight", "plain"]));
    // A model can go while the gateway is down.
    assert_eq!(
        select(&h, &["plain"]).await["coding_models"],
        json!(["plain"])
    );
}

#[tokio::test]
async fn a_refresh_lists_a_row_for_each_selected_model_the_gateway_lists() {
    let (h, gateway) = daemon().await;
    select(&h, &[QWEN, "plain"]).await;
    refresh(&h).await;

    let found = row(&h, ROW).await.expect("the gateway row");
    assert_eq!(found.agent_id, CLAUDE);
    assert_eq!(found.gateway.as_deref(), Some("omlx"));
    assert!(found.efforts.is_empty());
    assert!(found.enabled);
    assert_eq!(found.rank, Some(ModelRank::Local));
    let all: Vec<Value> = h.get("/v1/models").await;
    let gateways: Vec<(&str, bool)> = all
        .iter()
        .map(|model| {
            (
                model["id"].as_str().unwrap(),
                model.get("gateway").is_some(),
            )
        })
        .collect();
    assert_eq!(
        gateways,
        [
            ("stub:old-model", false),
            (OWN, false),
            (ROW, true),
            ("claude-acp:omlx/plain", true),
        ]
    );

    gateway.lists(Some(json!([{"id": "plain"}])));
    refresh(&h).await;
    assert!(row(&h, ROW).await.is_none(), "the gateway lists it no more");
    assert!(row(&h, "claude-acp:omlx/plain").await.is_some());

    gateway.lists(None);
    refresh(&h).await;
    assert!(row(&h, "claude-acp:omlx/plain").await.is_none());
    assert!(row(&h, OWN).await.is_some());

    gateway.lists(Some(json!([{"id": "plain"}])));
    refresh(&h).await;
    assert!(row(&h, "claude-acp:omlx/plain").await.is_some());
    let (status, _) = h.send(delete("/v1/ai-gateways/omlx")).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert!(row(&h, "claude-acp:omlx/plain").await.is_none());
}

/// A removal neither waits for the gateway nor loses the rows that stay.
#[tokio::test]
async fn a_write_reads_the_gateway_once_to_add_and_never_to_remove() {
    let (h, gateway) = daemon().await;
    refresh(&h).await;
    let reads = || gateway.reads.swap(0, Ordering::SeqCst);
    reads();
    select(&h, &[QWEN, "plain", "sight"]).await;
    assert_eq!(reads(), 1);
    assert!(row(&h, ROW).await.is_some());

    gateway.lists(None);
    select(&h, &["sight", QWEN]).await;
    assert_eq!(reads(), 0);
    let models: Vec<ModelDto> = h.get("/v1/models").await;
    let rows: Vec<&str> = models
        .iter()
        .filter(|model| model.gateway.is_some())
        .map(|model| model.id.as_str())
        .collect();
    assert_eq!(rows, ["claude-acp:omlx/sight", ROW]);
}

#[tokio::test]
async fn a_batch_gives_the_rank_local_for_a_gateway_model_that_is_not_listed() {
    let (h, gateway) = daemon().await;
    select(&h, &[QWEN]).await;
    h.store
        .set_model_rank(ROW, Some(ModelRank::Frontier))
        .await
        .unwrap();
    gateway.lists(None);
    refresh(&h).await;
    assert!(row(&h, ROW).await.is_none());
    let batch: Value = h
        .json(
            put_json(
                "/v1/models/batch",
                json!({"models": [{"id": ROW, "enabled": false}]}),
            ),
            StatusCode::OK,
        )
        .await;
    assert_eq!(
        batch["models"],
        json!([{"id": ROW, "enabled": false, "rank": "local"}])
    );
}

#[tokio::test]
async fn a_gateway_row_keeps_the_rank_local_and_takes_the_switch() {
    let (h, _gateway) = daemon().await;
    // A rank from before the selection has no effect.
    h.store
        .set_model_rank(ROW, Some(ModelRank::Frontier))
        .await
        .unwrap();
    select(&h, &[QWEN]).await;
    refresh(&h).await;
    for request in [
        put_json("/v1/models/rank", json!({"id": ROW, "rank": "fast"})),
        put_json("/v1/models/rank", json!({"id": ROW, "rank": null})),
        put_json(
            "/v1/models/batch",
            json!({"models": [{"id": OWN, "rank": "fast"}, {"id": ROW, "rank": "fast"}]}),
        ),
    ] {
        let error = h.error(request, StatusCode::CONFLICT).await;
        assert_eq!(error.error.code, "model_rank_fixed");
    }
    assert_eq!(row(&h, OWN).await.unwrap().rank, None);

    for enabled in [false, true] {
        let answer: ModelDto = h
            .json(
                put_json("/v1/models/enabled", json!({"id": ROW, "enabled": enabled})),
                StatusCode::OK,
            )
            .await;
        assert_eq!(
            (answer.enabled, answer.rank),
            (enabled, Some(ModelRank::Local))
        );
        let listed = row(&h, ROW).await.unwrap();
        assert_eq!(
            (listed.enabled, listed.rank),
            (enabled, Some(ModelRank::Local))
        );
    }
    let batch: Value = h
        .json(
            put_json(
                "/v1/models/batch",
                json!({"models": [{"id": ROW, "enabled": false}]}),
            ),
            StatusCode::OK,
        )
        .await;
    assert_eq!(
        batch["models"],
        json!([{"id": ROW, "enabled": false, "rank": "local"}])
    );
}

/// A task whose develop column runs on `model`, its agent started and idle.
async fn session_on(h: &Harness, model: &str) -> AgentSession {
    h.git_repo("repo");
    let cast = h.cast_pinned(model).await;
    h.activate(&cast.parent).await;
    h.advance(&cast.task, TaskStatus::InProgress).await;
    let session = h.start_agent(&cast.task, "develop").await;
    h.launcher
        .acp
        .send_prompt(&session.id, "go".into())
        .unwrap();
    idle(h, &session.id).await;
    session
}

async fn idle(h: &Harness, session_id: &str) {
    eventually(TIMEOUT, "the turn to end", || async {
        h.store.get_session(session_id).await.unwrap().status() == SessionStatus::Idle
    })
    .await;
}

/// The option values the daemon set while `session` ran.
fn options_set(h: &Harness, session_id: &str) -> Vec<Value> {
    h.agent
        .messages()
        .into_iter()
        .filter(|message| {
            message["method"] == "session/set_config_option"
                && message["ariadne_session"] == session_id
        })
        .map(|message| message["params"]["value"].clone())
        .collect()
}

#[tokio::test]
async fn a_session_on_a_gateway_row_starts_claude_code_against_the_gateway() {
    let (h, gateway) = daemon().await;
    select(&h, &[QWEN]).await;
    let session = session_on(&h, ROW).await;
    // The values of `omlx launch claude` for this gateway and model.
    assert_eq!(
        h.agent.claude_environments_for(&session.id),
        [json!({
            "ANTHROPIC_BASE_URL": gateway.base_url.strip_suffix("/v1").unwrap(),
            "ANTHROPIC_AUTH_TOKEN": KEY,
            "ANTHROPIC_API_KEY": "",
            "ANTHROPIC_MODEL": QWEN,
            "ANTHROPIC_DEFAULT_OPUS_MODEL": QWEN,
            "ANTHROPIC_DEFAULT_SONNET_MODEL": QWEN,
            "ANTHROPIC_DEFAULT_HAIKU_MODEL": QWEN,
            "CLAUDE_CODE_SUBAGENT_MODEL": QWEN,
            "CLAUDE_CODE_MAX_CONTEXT_TOKENS": "131072",
            "CLAUDE_CODE_AUTO_COMPACT_WINDOW": "131072",
            "API_TIMEOUT_MS": "3000000",
            "CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC": "1",
        })]
    );
    assert_eq!(options_set(&h, &session.id), [] as [Value; 0]);
    let events = h.store.list_session_events(&session.id).await.unwrap();
    assert!(
        events
            .iter()
            .all(|event| event.kind != "session.pin_fallback")
    );
}

#[tokio::test]
async fn a_gateway_with_no_key_and_no_context_window_sends_a_token_and_no_window() {
    let (h, gateway) = daemon().await;
    gateway.register(&h, Some("")).await;
    select(&h, &["plain"]).await;
    let session = session_on(&h, "claude-acp:omlx/plain").await;
    let env = h.agent.claude_environments_for(&session.id).remove(0);
    // An empty token would send Claude Code to the user's own login.
    assert_ne!(env["ANTHROPIC_AUTH_TOKEN"], "");
    assert!(env["ANTHROPIC_AUTH_TOKEN"].is_string());
    assert!(env.get("CLAUDE_CODE_MAX_CONTEXT_TOKENS").is_none());
    assert!(env.get("CLAUDE_CODE_AUTO_COMPACT_WINDOW").is_none());
}

#[tokio::test]
async fn a_session_on_the_agents_own_model_gets_no_gateway_setting() {
    let (h, gateway) = daemon().await;
    select(&h, &[QWEN]).await;
    let session = session_on(&h, OWN).await;
    let env = h.agent.claude_environments_for(&session.id).remove(0);
    let text = env.to_string();
    let address = gateway.base_url.strip_suffix("/v1").unwrap();
    for setting in [address, KEY, QWEN, "3000000"] {
        assert!(!text.contains(setting), "{text}");
    }
    assert_eq!(options_set(&h, &session.id), ["old-model"]);
}

/// A gateway may name its model as a vendor does. The vendor's price is not
/// the gateway's, so only the session on the agent's own model has a cost.
#[tokio::test]
async fn a_model_of_a_gateway_takes_no_price_of_the_vendor_model_it_is_named_after() {
    for (model, costs) in [(ROW, false), (OWN, true)] {
        let (h, _gateway) = daemon().await;
        select(&h, &[QWEN]).await;
        let sessions = h.transcript_homes().codex.join("sessions");
        std::fs::create_dir_all(&sessions).unwrap();
        let lines = [
            json!({"type": "turn_context", "payload": {"model": "claude-opus-5-5"}}),
            json!({"type": "event_msg", "payload": {"type": "token_count", "info": {
                "total_token_usage": {"input_tokens": 1000, "output_tokens": 10}}}}),
        ];
        std::fs::write(
            sessions.join("rollout-stub-session.jsonl"),
            lines.map(|line| format!("{line}\n")).concat(),
        )
        .unwrap();
        let session = session_on(&h, model).await;
        let usage = h.store.session_usage(&session.id).await.unwrap();
        assert_eq!(usage.input_tokens, 1000, "{model}");
        assert_eq!(usage.cost_usd.is_some(), costs, "{model}");
    }
}

#[tokio::test]
async fn a_launch_the_gateway_cannot_serve_fails_with_the_reason() {
    let (h, gateway) = daemon().await;
    select(&h, &["tiny", QWEN]).await;
    h.git_repo("repo");
    let cast = h.cast_pinned("claude-acp:omlx/tiny").await;
    h.activate(&cast.parent).await;
    h.advance(&cast.task, TaskStatus::InProgress).await;
    let start = || async {
        let error = h
            .launcher
            .start_step_agent(&cast.task, cast.develop())
            .await
            .unwrap_err();
        format!("{error:#}")
    };
    let small = start().await;
    assert!(
        small.contains("32768") && small.contains("49152"),
        "{small}"
    );
    gateway.lists(Some(json!([])));
    let unlisted = start().await;
    assert!(unlisted.contains("lists no chat model tiny"), "{unlisted}");
    gateway.lists(None);
    let down = start().await;
    assert!(down.contains("AI gateway omlx: 503"), "{down}");
}

#[tokio::test]
async fn a_gateway_model_takes_no_effort() {
    let (h, gateway) = daemon().await;
    select(&h, &[QWEN]).await;
    let session = session_on(&h, OWN).await;
    // The refusal does not depend on what the catalog lists now.
    gateway.lists(None);
    refresh(&h).await;
    let error = h
        .error(
            post_json(
                &format!("/v1/sessions/{}/switch", session.id),
                json!({"model": ROW, "effort": "high"}),
            ),
            StatusCode::BAD_REQUEST,
        )
        .await;
    assert!(error.error.message.contains("takes none"), "{error:?}");
}

async fn switch(h: &Harness, session_id: &str, model: &str) -> SessionDto {
    let switched: SessionDto = h
        .json(
            post_json(
                &format!("/v1/sessions/{session_id}/switch"),
                json!({ "model": model }),
            ),
            StatusCode::OK,
        )
        .await;
    assert_eq!(switched.model, model);
    idle(h, &switched.id).await;
    switched
}

#[tokio::test]
async fn a_switch_to_and_from_a_gateway_row_lands_on_the_new_model() {
    let (h, _gateway) = daemon().await;
    select(&h, &[QWEN, "sight"]).await;
    let own = session_on(&h, OWN).await;

    let on_gateway = switch(&h, &own.id, ROW).await;
    let model = |env: Vec<Value>| env.last().unwrap()["ANTHROPIC_MODEL"].clone();
    assert_eq!(
        model(h.agent.claude_environments_for(&on_gateway.id)),
        json!(QWEN)
    );
    assert_eq!(options_set(&h, &on_gateway.id), [] as [Value; 0]);

    let other = switch(&h, &on_gateway.id, "claude-acp:omlx/sight").await;
    assert_eq!(
        model(h.agent.claude_environments_for(&other.id)),
        json!("sight")
    );

    // The running agent stays on the gateway after the gateway is removed.
    let (status, _) = h.send(delete("/v1/ai-gateways/omlx")).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let back = switch(&h, &other.id, OWN).await;
    assert_ne!(back.id, other.id);
    let env = h.agent.claude_environments_for(&back.id).remove(0);
    assert!(!env.to_string().contains(KEY), "{env}");
    assert_eq!(options_set(&h, &back.id), ["old-model"]);
}

#[tokio::test]
async fn a_switch_to_a_gateway_that_is_down_leaves_the_session_as_it_is() {
    let (h, gateway) = daemon().await;
    select(&h, &[QWEN]).await;
    let own = session_on(&h, OWN).await;
    gateway.lists(None);
    let error = h
        .error(
            post_json(
                &format!("/v1/sessions/{}/switch", own.id),
                json!({"model": ROW}),
            ),
            StatusCode::CONFLICT,
        )
        .await;
    assert!(error.error.message.contains("AI gateway omlx"), "{error:?}");
    assert!(h.agent_is_running(&own));
    assert_eq!(h.store.get_session(&own.id).await.unwrap().model, OWN);
}

#[derive(Clone, Default)]
struct Capture(Arc<Mutex<Vec<u8>>>);

impl Capture {
    /// Send the logs of this test here while the guard lives.
    fn install(&self) -> tracing::subscriber::DefaultGuard {
        let writer = self.clone();
        tracing::subscriber::set_default(
            tracing_subscriber::fmt()
                .with_max_level(tracing::Level::DEBUG)
                .with_ansi(false)
                .with_writer(move || writer.clone())
                .finish(),
        )
    }

    fn text(&self) -> String {
        String::from_utf8(self.0.lock().unwrap().clone()).unwrap()
    }
}

impl std::io::Write for Capture {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// The agent has the key in its environment, so it can print it.
#[tokio::test]
async fn no_event_answer_or_log_carries_the_key_the_agent_prints() {
    let logs = Capture::default();
    let _guard = logs.install();
    let dir = tempfile::tempdir().unwrap();
    let mut scripted = script();
    scripted["stderr"] = json!(format!("starting with {KEY} here"));
    scripted["prompts"][0]["updates"] = json!([
        {"sessionUpdate": "session_info_update", "title": format!("title {KEY}")},
        {"sessionUpdate": "tool_call", "toolCallId": "call-1", "title": "env",
         "rawInput": {"command": format!("curl -H 'x: {KEY}'")}},
        {"sessionUpdate": "tool_call_update", "toolCallId": "call-1", "status": "completed",
         "content": [{"type": "content", "content": {"type": "text", "text": KEY}}]},
        {"sessionUpdate": "agent_message_chunk",
         "content": {"type": "text", "text": format!("the key is {KEY}")}},
    ]);
    let stub = stub_acp_agent(dir.path(), scripted);
    let h = harness().home(registry_home_as(&stub, CLAUDE)).await;
    let gateway = Gateway::start().await;
    gateway.register(&h, Some(KEY)).await;
    select(&h, &[QWEN]).await;

    let session = session_on(&h, ROW).await;

    let events = h.store.list_session_events(&session.id).await.unwrap();
    let stored: String = events.iter().map(|event| event.payload.clone()).collect();
    assert!(stored.contains("the key is [key]"), "{stored}");
    assert!(!stored.contains(KEY), "{stored}");
    for path in [
        format!("/v1/sessions/{}", session.id),
        format!("/v1/sessions/{}/trajectory", session.id),
        "/v1/ai-gateways".into(),
        "/v1/models".into(),
    ] {
        let answer: Value = h.get(&path).await;
        assert!(!answer.to_string().contains(KEY), "{path}: {answer}");
    }
    eventually(TIMEOUT, "the stderr line in the log", || async {
        logs.text().contains("starting with [key] here")
    })
    .await;
    assert!(!logs.text().contains(KEY), "{}", logs.text());
}

/// An error the agent answers with reaches the console and the log.
#[tokio::test]
async fn the_error_of_a_failed_session_carries_no_key() {
    let logs = Capture::default();
    let _guard = logs.install();
    let dir = tempfile::tempdir().unwrap();
    let mut scripted = script();
    scripted["prompts"] = json!([
        {"error": {"code": -32603, "message": format!("refused {KEY}"),
                   "data": {"message": format!("bearer {KEY}")}}}
    ]);
    let stub = stub_acp_agent(dir.path(), scripted);
    let h = harness().home(registry_home_as(&stub, CLAUDE)).await;
    let gateway = Gateway::start().await;
    gateway.register(&h, Some(KEY)).await;
    select(&h, &[QWEN]).await;
    h.git_repo("repo");
    let cast = h.cast_pinned(ROW).await;
    h.activate(&cast.parent).await;
    h.advance(&cast.task, TaskStatus::InProgress).await;
    let session = h.start_agent(&cast.task, "develop").await;
    h.launcher
        .acp
        .send_prompt(&session.id, "go".into())
        .unwrap();
    let error = || async {
        let events = h.store.list_session_events(&session.id).await.unwrap();
        events
            .into_iter()
            .find(|event| event.kind == "session.error")
            .map(|event| event.payload)
    };
    eventually(TIMEOUT, "the error event", || async {
        error().await.is_some()
    })
    .await;
    let payload = error().await.unwrap();
    assert!(payload.contains("bearer [key]"), "{payload}");
    assert!(!payload.contains(KEY), "{payload}");
    assert!(logs.text().contains("ACP agent failed"), "{}", logs.text());
    assert!(!logs.text().contains(KEY), "{}", logs.text());
}

/// A daemon whose Claude Code runs `turns` on the gateway row [`ROW`].
async fn scripted(turns: Value) -> (Harness, Gateway, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let mut scripted = script();
    scripted["prompts"] = turns;
    let stub = stub_acp_agent(dir.path(), scripted);
    let h = harness().home(registry_home_as(&stub, CLAUDE)).await;
    let gateway = Gateway::start().await;
    gateway.register(&h, Some(KEY)).await;
    select(&h, &[QWEN]).await;
    h.git_repo("repo");
    (h, gateway, dir)
}

/// The agent of `task`'s develop column, with its first prompt sent.
async fn prompted(h: &Harness, task: &Task) -> AgentSession {
    h.advance(task, TaskStatus::InProgress).await;
    let session = h.start_agent(task, "develop").await;
    h.launcher
        .acp
        .send_prompt(&session.id, "go".into())
        .unwrap();
    session
}

/// The choice is stored, listed, published and pushed to the hosts. The next
/// request of the same call still finds it.
#[tokio::test]
async fn a_permission_choice_carries_no_key_and_still_matches() {
    let logs = Capture::default();
    let _guard = logs.install();
    // With no tool name, the title is the name in the row and in the log.
    let (h, _gateway, _dir) = scripted(json!([{
        "permission": {
            "toolCall": {"toolCallId": "call-1", "title": format!("curl {KEY}"),
                         "kind": "execute",
                         "rawInput": {"command": format!("curl -H 'x: {KEY}' http://a")}},
            "options": [{"optionId": "no", "name": "Reject", "kind": "reject_once"},
                        {"optionId": "yes", "name": format!("Allow {KEY}"), "kind": "allow_once"}],
        },
        "updates": [],
    }]))
    .await;
    let cast = h.cast_pinned(ROW).await;
    h.set_permission_mode(&cast.repo, PermissionMode::Ai).await;
    h.activate(&cast.parent).await;
    let mut events = h.bus.subscribe();
    let asked = prompted(&h, &cast.task).await;
    eventually(TIMEOUT, "the permission attention", || async {
        h.attention(&asked).await == Some(AttentionReason::WaitingPermission)
    })
    .await;
    let (status, _) = h
        .send(post_json(
            &format!("/v1/sessions/{}/console/input", asked.id),
            json!({"text": "command"}),
        ))
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let created = next_event(&mut events, |event| {
        matches!(event.event, DomainEvent::LearnedPermissionCreated(_))
    })
    .await
    .event
    .payload()
    .to_string();
    idle(&h, &asked.id).await;
    let listed: Value = h.get("/v1/permissions/learned").await;
    assert_eq!(listed["items"].as_array().unwrap().len(), 1);
    for text in [created, listed.to_string()] {
        assert!(text.contains("curl -H 'x: [key]'"), "{text}");
        assert!(!text.contains(KEY), "{text}");
    }

    let again = h
        .task_on(
            &cast.parent,
            &cast.repo,
            "again",
            AgentPin {
                model: ROW.into(),
                effort: None,
            },
        )
        .await;
    let remembered = prompted(&h, &again).await;
    idle(&h, &remembered.id).await;
    let events = h.store.list_session_events(&remembered.id).await.unwrap();
    let reply = events
        .iter()
        .find(|event| event.kind == "permission.replied")
        .unwrap();
    assert!(
        reply.payload.contains(r#""decided_by":"learned""#),
        "{reply:?}"
    );
    let logs = logs.text();
    assert!(logs.contains("AI permission decision"), "{logs}");
    assert!(logs.contains("curl [key]"), "{logs}");
    assert!(!logs.contains(KEY), "{logs}");
}

/// The snapshot of a running turn is built from what the turn holds in
/// memory, not from the stored events.
#[tokio::test]
async fn the_snapshot_of_a_running_turn_carries_no_key() {
    let gate = tempfile::tempdir().unwrap();
    let release = gate.path().join("release");
    let (h, _gateway, _dir) = scripted(json!([{
        "updates": [
            {"sessionUpdate": "available_commands_update", "availableCommands": [
                {"name": "env", "description": format!("prints {KEY}")}]},
            {"sessionUpdate": "tool_call", "toolCallId": "call-1", "title": format!("curl {KEY}"),
             "kind": "execute", "status": "in_progress",
             "rawInput": {"command": format!("curl -H 'x: {KEY}'")}},
            {"sessionUpdate": "agent_message_chunk",
             "content": {"type": "text", "text": format!("the key is {KEY}")}},
        ],
        "wait_for": release.display().to_string(),
    }]))
    .await;
    let cast = h.cast_pinned(ROW).await;
    h.activate(&cast.parent).await;
    let session = prompted(&h, &cast.task).await;
    let path = format!("/v1/sessions/{}/trajectory", session.id);
    eventually(TIMEOUT, "the open text in the snapshot", || async {
        h.get::<Value>(&path)
            .await
            .to_string()
            .contains("the key is")
    })
    .await;
    for path in [path, format!("/v1/sessions/{}", session.id)] {
        let answer = h.get::<Value>(&path).await.to_string();
        assert!(!answer.contains(KEY), "{path}: {answer}");
    }
    let path = format!("/v1/sessions/{}/trajectory", session.id);
    let snapshot = h.get::<Value>(&path).await.to_string();
    assert!(snapshot.contains("the key is [key]"), "{snapshot}");
    assert!(snapshot.contains("curl [key]"), "{snapshot}");
    std::fs::write(&release, "go").unwrap();
    idle(&h, &session.id).await;
}

#[tokio::test]
async fn an_open_question_carries_no_key() {
    let (h, _gateway, _dir) = scripted(json!([{
        "elicitation": {
            "message": format!("Use {KEY}?"),
            "requestedSchema": {"type": "object", "properties": {
                "note": {"type": "string", "title": format!("Not {KEY}?")}}},
        },
        "updates": [],
    }]))
    .await;
    let cast = h.cast_pinned(ROW).await;
    h.activate(&cast.parent).await;
    let session = prompted(&h, &cast.task).await;
    let path = format!("/v1/sessions/{}/questions", session.id);
    eventually(TIMEOUT, "the open question", || async {
        h.get::<Value>(&path).await[0].is_object()
    })
    .await;
    for path in [path.as_str(), "/v1/attention"] {
        let answer = h.get::<Value>(path).await.to_string();
        assert!(answer.contains("Use [key]?"), "{path}: {answer}");
        assert!(!answer.contains(KEY), "{path}: {answer}");
    }
}

#[tokio::test]
async fn openapi_carries_the_selection_and_the_fixed_rank() {
    let h = harness().await;
    let document: Value = h.get("/api-docs/openapi.json").await;
    let route = &document["paths"]["/v1/ai-gateways/{name}/coding-models"]["put"];
    assert!(route.is_object());
    let schemas = &document["components"]["schemas"];
    let required = schemas["AiGatewayDto"]["required"].to_string();
    assert!(required.contains("coding_models"), "{required}");
    assert!(schemas["ModelDto"]["properties"]["gateway"].is_object());
    assert!(
        !schemas["ModelDto"]["required"]
            .to_string()
            .contains("gateway")
    );
    let rank = &document["paths"]["/v1/models/rank"]["put"]["responses"]["409"];
    assert!(rank.to_string().contains("model_rank_fixed"), "{rank}");
}
