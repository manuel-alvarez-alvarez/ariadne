//! A refresh on `local` gives each unranked model a rank from the default
//! decision model (models-effort-and-pins).

use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::routing::post as route_post;
use futures_util::future::BoxFuture;
use serde_json::{Value, json};
use tokio::sync::broadcast::Receiver;

use ariadne_api::hosts::{HostDto, HostStatus};
use ariadne_api::models::{ModelDto, ModelRankingDto};
use ariadne_api::stream::DomainEvent;
use ariadne_core::models::ModelRank;
use ariadne_daemon::acp_discovery::IndexFetch;
use ariadne_daemon::bus::BusEvent;
use ariadne_daemon::timeouts::Timeouts;

use crate::common::acp::{StubAcpAgent, registry_home_as, script, stub_acp_agent};
use crate::common::gateway::{self, MODEL};
use crate::common::{
    Harness, HarnessBuilder, RUNS_OUT, TIMEOUT, assert_quiet, eventually, harness, next_event,
    post, put_json,
};

/// No index to download: the daemon keeps the one it has.
pub(crate) struct NoIndex;

impl IndexFetch for NoIndex {
    fn fetch<'a>(
        &'a self,
        url: &'a str,
        _timeout: Duration,
    ) -> BoxFuture<'a, anyhow::Result<String>> {
        Box::pin(async move { anyhow::bail!("no index at {url}") })
    }
}

/// What the gateway does with the question about one model.
#[derive(Clone)]
enum Reply {
    Rank(&'static str),
    Body(Value),
    Refuse,
    Hang,
    /// Answer this rank once the test lets the gate go.
    Held(Arc<tokio::sync::Mutex<()>>, &'static str),
}

type Replies = Arc<dyn Fn(&str) -> Reply + Send + Sync>;

/// A gateway with one decision model, and every question asked of it.
struct Gateway {
    base_url: String,
    questions: Arc<Mutex<Vec<Value>>>,
    task: tokio::task::JoinHandle<()>,
}

impl Gateway {
    async fn start(replies: impl Fn(&str) -> Reply + Send + Sync + 'static) -> Self {
        let questions = Arc::new(Mutex::new(Vec::new()));
        let asked = questions.clone();
        let replies: Replies = Arc::new(replies);
        let app = axum::Router::new()
            .route("/v1/models", gateway::listing())
            .route(
                "/v1/systemone",
                route_post(move |axum::Json(body): axum::Json<Value>| {
                    let id = body["state"]["model_id"].as_str().unwrap().to_owned();
                    asked.lock().unwrap().push(body);
                    let reply = replies(&id);
                    async move { answer(reply).await }
                }),
            );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base_url = format!("http://{}/v1", listener.local_addr().unwrap());
        let task = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        Self {
            base_url,
            questions,
            task,
        }
    }

    /// The ids asked about, sorted.
    fn asked(&self) -> Vec<String> {
        let mut ids: Vec<String> = self
            .questions
            .lock()
            .unwrap()
            .iter()
            .map(|body| body["state"]["model_id"].as_str().unwrap().to_owned())
            .collect();
        ids.sort();
        ids
    }

    /// Make this gateway's decision model the default one of `h`.
    async fn select(&self, h: &Harness) {
        gateway::register(h, &self.base_url).await;
        let _: Value = h
            .json(
                put_json(
                    "/v1/decision-model",
                    json!({"gateway": "stub", "model": MODEL}),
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

fn ranked(choice: &str) -> axum::response::Response {
    axum::Json(json!({
        "model": MODEL,
        "answers": {"rank": {"type": "choice", "choice": choice}},
    }))
    .into_response()
}

async fn answer(reply: Reply) -> axum::response::Response {
    match reply {
        Reply::Rank(choice) => ranked(choice),
        Reply::Body(body) => axum::Json(body).into_response(),
        Reply::Refuse => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
        Reply::Hang => std::future::pending().await,
        Reply::Held(gate, choice) => {
            drop(gate.lock().await);
            ranked(choice)
        }
    }
}

/// An agent `id` in `dir` that offers `models`, each as `(value, name)`.
fn offering(dir: &std::path::Path, models: &[(&str, &str)]) -> StubAcpAgent {
    let mut offer = script();
    let options: Vec<Value> = models
        .iter()
        .map(|(value, name)| json!({"value": value, "name": name}))
        .collect();
    offer["config_options"] = json!([{
        "id": "model", "name": "Model", "category": "model", "type": "select",
        "currentValue": models[0].0, "options": options,
    }]);
    stub_acp_agent(dir, offer)
}

fn builder(home: std::path::PathBuf, timeouts: Timeouts) -> HarnessBuilder {
    harness()
        .home(home)
        .timeouts(timeouts)
        .index_fetch(Arc::new(NoIndex))
        .discover_agents()
}

/// A daemon whose agent `stub` offers `models`.
async fn daemon(dir: &std::path::Path, models: &[(&str, &str)], timeouts: Timeouts) -> Harness {
    let stub = offering(dir, models);
    let h = builder(registry_home_as(&stub, "stub"), timeouts).await;
    // A probe under load can time out: refresh until the catalog is whole.
    eventually(TIMEOUT, "the models of the agent", || async {
        h.launcher.registry.refresh().await;
        h.get::<Vec<ModelDto>>("/v1/models").await.len() >= models.len()
    })
    .await;
    h
}

async fn refresh(h: &Harness) {
    let _: Value = h.json(post("/v1/acp-agents/refresh"), StatusCode::OK).await;
}

/// Refresh `h`, and wait for the end of the ranking that it starts.
async fn refresh_and_rank(h: &Harness) -> ModelRankingDto {
    let mut events = h.state.events.subscribe();
    refresh(h).await;
    ranking_end(&mut events).await
}

/// The status that the next ranking to end leaves.
async fn ranking_end(events: &mut Receiver<BusEvent>) -> ModelRankingDto {
    let ended = |event: &BusEvent| matches!(&event.event, DomainEvent::ModelRankingUpdated(ranking) if !ranking.running);
    match next_event(events, ended).await.event {
        DomainEvent::ModelRankingUpdated(ranking) => ranking,
        _ => unreachable!(),
    }
}

async fn ranks(h: &Harness) -> Vec<(String, Option<ModelRank>)> {
    h.get::<Vec<ModelDto>>("/v1/models")
        .await
        .into_iter()
        .map(|model| (model.id, model.rank))
        .collect()
}

async fn set_rank(h: &Harness, id: &str, rank: &str) {
    let _: Value = h
        .json(
            put_json("/v1/models/rank", json!({"id": id, "rank": rank})),
            StatusCode::OK,
        )
        .await;
}

#[tokio::test]
async fn a_model_gained_on_refresh_gets_a_rank_from_the_decision_model() {
    let dir = tempfile::tempdir().unwrap();
    let h = daemon(
        dir.path(),
        &[("old-model", "Old"), ("spare", "Spare")],
        Timeouts::default(),
    )
    .await;
    let gateway = Gateway::start(|id| match id {
        "stub:spare" => Reply::Rank("balanced"),
        _ => Reply::Rank("frontier"),
    })
    .await;
    gateway.select(&h).await;
    set_rank(&h, "stub:old-model", "fast").await;
    let _replacement = offering(
        dir.path(),
        &[
            ("old-model", "Old"),
            ("spare", "Spare"),
            ("gained/model:1", "The gained one"),
        ],
    );

    refresh_and_rank(&h).await;

    assert_eq!(
        ranks(&h).await,
        [
            ("stub:old-model".into(), Some(ModelRank::Fast)),
            ("stub:spare".into(), Some(ModelRank::Balanced)),
            ("stub:gained/model:1".into(), Some(ModelRank::Frontier)),
        ]
    );
    assert_eq!(gateway.asked(), ["stub:gained/model:1", "stub:spare"]);
    let questions = gateway.questions.lock().unwrap();
    let question = questions
        .iter()
        .find(|body| body["state"]["model_id"] == "stub:gained/model:1")
        .unwrap();
    assert_eq!(question["model"], MODEL);
    assert_eq!(
        question["state"],
        json!({
            "model_id": "stub:gained/model:1",
            "agent": "stub",
            "description": "The gained one",
        })
    );
    assert_eq!(question["questions"]["rank"]["type"], "choice");
    assert_eq!(
        question["questions"]["rank"]["criteria"]
            .as_object()
            .unwrap()
            .keys()
            .collect::<std::collections::BTreeSet<_>>(),
        ["balanced", "fast", "frontier"]
            .map(String::from)
            .iter()
            .collect()
    );
}

#[tokio::test]
async fn the_decision_model_is_never_asked_about_a_model_of_a_gateway() {
    let dir = tempfile::tempdir().unwrap();
    let stub = offering(dir.path(), &[("own", "Own")]);
    let h = builder(registry_home_as(&stub, "claude-acp"), Timeouts::default()).await;
    let gateway = Gateway::start(|_| Reply::Rank("frontier")).await;
    gateway.select(&h).await;
    let _: Value = h
        .json(
            put_json(
                "/v1/ai-gateways/stub/coding-models",
                json!({"models": [gateway::CHAT_MODEL]}),
            ),
            StatusCode::OK,
        )
        .await;

    refresh_and_rank(&h).await;

    assert_eq!(gateway.asked(), ["claude-acp:own"]);
    assert_eq!(
        ranks(&h).await,
        [
            ("claude-acp:own".into(), Some(ModelRank::Frontier)),
            ("claude-acp:stub/chat-stub".into(), Some(ModelRank::Local)),
        ]
    );
}

#[tokio::test]
async fn a_failed_or_invalid_answer_leaves_the_model_unranked() {
    let dir = tempfile::tempdir().unwrap();
    let h = daemon(
        dir.path(),
        &[
            ("refused", "1"),
            ("local", "2"),
            ("unknown", "3"),
            ("empty", "4"),
            ("good", "5"),
        ],
        Timeouts::default(),
    )
    .await;
    let gateway = Gateway::start(|id| match id {
        "stub:refused" => Reply::Refuse,
        "stub:local" => Reply::Rank("local"),
        "stub:unknown" => Reply::Rank("huge"),
        "stub:empty" => Reply::Body(json!({"answers": {}})),
        _ => Reply::Rank("fast"),
    })
    .await;
    gateway.select(&h).await;

    let mut ranking = refresh_and_rank(&h).await;

    ranking.failed.sort();
    assert_eq!(
        ranking,
        ModelRankingDto {
            running: false,
            total: 5,
            ranked: 1,
            failed: ["empty", "local", "refused", "unknown"]
                .map(|model| format!("stub:{model}"))
                .into(),
        }
    );
    assert_eq!(
        h.get::<ModelRankingDto>("/v1/models/ranking").await.total,
        5
    );

    assert_eq!(gateway.asked().len(), 5);
    assert_eq!(
        ranks(&h).await,
        [
            ("stub:refused".into(), None),
            ("stub:local".into(), None),
            ("stub:unknown".into(), None),
            ("stub:empty".into(), None),
            ("stub:good".into(), Some(ModelRank::Fast)),
        ]
    );
}

#[tokio::test]
async fn a_refresh_with_no_default_decision_model_ranks_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let h = daemon(dir.path(), &[("one", "One")], Timeouts::default()).await;
    let gateway = Gateway::start(|_| Reply::Rank("fast")).await;
    gateway::register(&h, &gateway.base_url).await;

    refresh(&h).await;

    assert_quiet(async || assert!(gateway.asked().is_empty())).await;
    assert_eq!(ranks(&h).await, [("stub:one".into(), None)]);
}

#[tokio::test]
async fn a_few_questions_wait_at_the_gateway_together() {
    let dir = tempfile::tempdir().unwrap();
    let h = daemon(
        dir.path(),
        &[("one", "1"), ("two", "2"), ("three", "3"), ("four", "4")],
        Timeouts::default(),
    )
    .await;
    let gate = Arc::new(tokio::sync::Mutex::new(()));
    let held = gate.clone();
    let gateway = Gateway::start(move |_| Reply::Held(held.clone(), "fast")).await;
    gateway.select(&h).await;
    let closed = gate.lock().await;
    let mut events = h.state.events.subscribe();

    refresh(&h).await;

    eventually(TIMEOUT, "three questions", || async {
        gateway.asked().len() == 3
    })
    .await;
    assert_quiet(async || assert_eq!(gateway.asked().len(), 3)).await;
    drop(closed);
    assert_eq!(ranking_end(&mut events).await.ranked, 4);
    assert_eq!(gateway.asked().len(), 4);
}

#[tokio::test]
async fn the_refresh_answers_first_and_each_rank_shows_as_it_arrives() {
    let dir = tempfile::tempdir().unwrap();
    let h = daemon(
        dir.path(),
        &[("slow", "1"), ("quick", "2")],
        Timeouts::default(),
    )
    .await;
    let gate = Arc::new(tokio::sync::Mutex::new(()));
    let held = gate.clone();
    let gateway = Gateway::start(move |id| match id {
        "stub:slow" => Reply::Held(held.clone(), "frontier"),
        _ => Reply::Rank("fast"),
    })
    .await;
    gateway.select(&h).await;
    let closed = gate.lock().await;
    let mut events = h.state.events.subscribe();

    refresh(&h).await;

    eventually(TIMEOUT, "the rank of the quick model", || async {
        h.get::<ModelRankingDto>("/v1/models/ranking").await
            == ModelRankingDto {
                running: true,
                total: 2,
                ranked: 1,
                failed: Vec::new(),
            }
    })
    .await;
    assert_eq!(
        ranks(&h).await,
        [
            ("stub:slow".into(), None),
            ("stub:quick".into(), Some(ModelRank::Fast)),
        ]
    );
    drop(closed);
    assert_eq!(ranking_end(&mut events).await.ranked, 2);
    assert_eq!(
        ranks(&h).await[0],
        ("stub:slow".into(), Some(ModelRank::Frontier))
    );
}

#[tokio::test]
async fn a_question_that_runs_out_of_time_costs_only_its_own_model() {
    let dir = tempfile::tempdir().unwrap();
    let h = daemon(
        dir.path(),
        &[("silent", "1"), ("quick", "2")],
        Timeouts {
            model_ranking_question: RUNS_OUT,
            ..Timeouts::default()
        },
    )
    .await;
    let gateway = Gateway::start(|id| match id {
        "stub:silent" => Reply::Hang,
        _ => Reply::Rank("fast"),
    })
    .await;
    gateway.select(&h).await;

    let ranking = refresh_and_rank(&h).await;

    assert_eq!((ranking.total, ranking.ranked), (2, 1));
    assert_eq!(ranking.failed, ["stub:silent"]);
    assert_eq!(
        ranks(&h).await,
        [
            ("stub:silent".into(), None),
            ("stub:quick".into(), Some(ModelRank::Fast)),
        ]
    );
}

#[tokio::test]
async fn a_refresh_during_the_ranking_ranks_its_models_next() {
    let dir = tempfile::tempdir().unwrap();
    let h = daemon(dir.path(), &[("one", "1")], Timeouts::default()).await;
    let gate = Arc::new(tokio::sync::Mutex::new(()));
    let held = gate.clone();
    let gateway = Gateway::start(move |_| Reply::Held(held.clone(), "fast")).await;
    gateway.select(&h).await;
    let closed = gate.lock().await;
    refresh(&h).await;
    eventually(TIMEOUT, "the question", || async {
        !gateway.asked().is_empty()
    })
    .await;
    let _replacement = offering(dir.path(), &[("one", "1"), ("two", "2")]);

    refresh(&h).await;

    assert_quiet(async || assert_eq!(gateway.asked(), ["stub:one"])).await;
    drop(closed);
    eventually(TIMEOUT, "both ranks", || async {
        ranks(&h)
            .await
            .iter()
            .all(|(_, rank)| *rank == Some(ModelRank::Fast))
    })
    .await;
    assert_eq!(gateway.asked(), ["stub:one", "stub:two"]);
}

#[tokio::test]
async fn a_rank_the_user_sets_during_the_ranking_stays() {
    let dir = tempfile::tempdir().unwrap();
    let h = daemon(dir.path(), &[("one", "One")], Timeouts::default()).await;
    let gate = Arc::new(tokio::sync::Mutex::new(()));
    let held = gate.clone();
    let gateway = Gateway::start(move |_| Reply::Held(held.clone(), "fast")).await;
    gateway.select(&h).await;
    let closed = gate.lock().await;

    tokio::join!(refresh_and_rank(&h), async {
        eventually(TIMEOUT, "the question", || async {
            !gateway.asked().is_empty()
        })
        .await;
        set_rank(&h, "stub:one", "frontier").await;
        drop(closed);
    });

    assert_eq!(
        ranks(&h).await,
        [("stub:one".into(), Some(ModelRank::Frontier))]
    );
}

#[tokio::test]
async fn a_refresh_on_a_managed_host_ranks_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let h = daemon(dir.path(), &[("one", "One")], Timeouts::default()).await;
    let gateway = Gateway::start(|_| Reply::Rank("fast")).await;
    gateway.select(&h).await;
    // Its source reads its digest: from here it is a host of that source.
    let _: Value = h.get("/v1/sync/digest").await;

    refresh(&h).await;

    assert_quiet(async || assert!(gateway.asked().is_empty())).await;
    assert_eq!(ranks(&h).await, [("stub:one".into(), None)]);
}

/// Serve `router` on a loopback port, and give its address.
async fn serve(router: axum::Router) -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    format!("http://{address}")
}

#[tokio::test]
async fn a_refresh_ranks_the_models_of_ready_hosts_and_pushes_the_ranks() {
    let timeouts = Timeouts {
        model_ranking_hosts: RUNS_OUT,
        host_check: RUNS_OUT / 10,
        host_unanswered: TIMEOUT,
        ..Timeouts::default()
    };
    let far_dir = tempfile::tempdir().unwrap();
    let far_stub = offering(far_dir.path(), &[("new", "New"), ("kept", "Kept")]);
    let far = builder(registry_home_as(&far_stub, "faragent"), Timeouts::default()).await;
    eventually(TIMEOUT, "the models of the host", || async {
        far.launcher.registry.refresh().await;
        far.get::<Vec<ModelDto>>("/v1/models")
            .await
            .iter()
            .any(|model| model.id == "faragent:kept")
    })
    .await;
    // Only the host ranks this one.
    far.store
        .set_model_rank("faragent:kept", Some(ModelRank::Local))
        .await
        .unwrap();
    let far_url = serve(far.router.clone()).await;
    // A host that is ready and never answers for its models.
    let mute = harness().await;
    let mute_url = serve(without_models(&mute)).await;

    let dir = tempfile::tempdir().unwrap();
    let stub = offering(dir.path(), &[("one", "One")]);
    let home = registry_home_as(&stub, "stub");
    std::fs::write(
        home.join("host-fixture.toml"),
        format!(
            "[hosts.far]\nendpoint = \"{far_url}\"\n\
             [hosts.mute]\nendpoint = \"{mute_url}\"\n\
             [hosts.gone]\nendpoint = \"http://127.0.0.1:1\"\n"
        ),
    )
    .unwrap();
    let local = builder(home, timeouts).await;
    eventually(TIMEOUT, "the model of local", || async {
        local.launcher.registry.refresh().await;
        !local.get::<Vec<ModelDto>>("/v1/models").await.is_empty()
    })
    .await;
    let gateway = Gateway::start(|_| Reply::Rank("balanced")).await;
    gateway.select(&local).await;
    local.state.hosts.start();
    eventually(TIMEOUT, "the two hosts ready", || async {
        let hosts: Vec<HostDto> = local.get("/v1/hosts").await;
        hosts
            .iter()
            .filter(|host| host.status == HostStatus::Ready)
            .count()
            == 3
    })
    .await;

    refresh_and_rank(&local).await;

    let stored = local.store.model_ranks().await.unwrap();
    assert_eq!(stored.get("stub:one"), Some(&ModelRank::Balanced));
    assert_eq!(stored.get("faragent:new"), Some(&ModelRank::Balanced));
    assert_eq!(stored.get("faragent:kept"), None);
    assert!(!gateway.asked().contains(&"faragent:kept".to_string()));
    eventually(TIMEOUT, "the pushed rank on the host", || async {
        far.store.model_ranks().await.unwrap().get("faragent:new") == Some(&ModelRank::Balanced)
    })
    .await;
    assert_eq!(
        far.store.model_ranks().await.unwrap().get("faragent:kept"),
        Some(&ModelRank::Local)
    );
    local.state.hosts.shutdown().await;
}

/// The router of `host`, which never answers for its models.
fn without_models(host: &Harness) -> axum::Router {
    host.router.clone().layer(axum::middleware::from_fn(
        |request: axum::extract::Request, next: axum::middleware::Next| async move {
            if request.uri().path() == "/v1/models" {
                std::future::pending::<()>().await;
            }
            next.run(request).await
        },
    ))
}

/// A daemon with the agent `stub` offering `models`, and one ready host `far`
/// at `url` that it syncs.
async fn with_host(dir: &std::path::Path, models: &[(&str, &str)], url: &str) -> Harness {
    let stub = offering(dir, models);
    let home = registry_home_as(&stub, "stub");
    std::fs::write(
        home.join("host-fixture.toml"),
        format!("[hosts.far]\nendpoint = \"{url}\"\n"),
    )
    .unwrap();
    let local = builder(
        home,
        Timeouts {
            model_ranking_hosts: RUNS_OUT,
            host_check: RUNS_OUT / 10,
            host_unanswered: TIMEOUT,
            ..Timeouts::default()
        },
    )
    .await;
    eventually(TIMEOUT, "the models of the agent", || async {
        local.launcher.registry.refresh().await;
        local.get::<Vec<ModelDto>>("/v1/models").await.len() >= models.len()
    })
    .await;
    local.state.hosts.start();
    eventually(TIMEOUT, "the host ready", || async {
        let hosts: Vec<HostDto> = local.get("/v1/hosts").await;
        hosts[1].status == HostStatus::Ready
    })
    .await;
    local
}

/// The limit of the rule that no rank changes: `local` cannot keep a rank that
/// it did not read, and pushes its new one as a user rank.
#[tokio::test]
async fn a_new_rank_replaces_a_host_rank_that_local_did_not_read() {
    let far = harness().await;
    far.store
        .set_model_rank("stub:one", Some(ModelRank::Local))
        .await
        .unwrap();
    let far_url = serve(without_models(&far)).await;
    let dir = tempfile::tempdir().unwrap();
    let local = with_host(dir.path(), &[("one", "1")], &far_url).await;
    let gateway = Gateway::start(|_| Reply::Rank("balanced")).await;
    gateway.select(&local).await;

    refresh_and_rank(&local).await;

    eventually(TIMEOUT, "the new rank on the host", || async {
        far.store.model_ranks().await.unwrap().get("stub:one") == Some(&ModelRank::Balanced)
    })
    .await;
    local.state.hosts.shutdown().await;
}

#[tokio::test]
async fn openapi_carries_the_ranking_route_and_its_event() {
    let h = harness().await;
    let doc: Value = h.get("/api-docs/openapi.json").await;

    assert!(doc["paths"]["/v1/models/ranking"]["get"].is_object());
    let ranking = &doc["components"]["schemas"]["ModelRankingDto"]["properties"];
    for field in ["running", "total", "ranked", "failed"] {
        assert!(ranking[field].is_object(), "{field}");
    }
    let event = doc["components"]["schemas"]["DomainEvent"].to_string();
    assert!(event.contains("model_ranking_updated"), "{event}");
}
