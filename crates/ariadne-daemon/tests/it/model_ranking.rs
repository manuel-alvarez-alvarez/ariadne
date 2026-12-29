//! A refresh on `local` gives each unranked model a rank from the default
//! decision model (011).

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::routing::post as route_post;
use futures_util::future::BoxFuture;
use serde_json::{Value, json};

use ariadne_api::hosts::{HostDto, HostStatus};
use ariadne_api::models::ModelDto;
use ariadne_core::models::ModelRank;
use ariadne_daemon::acp_discovery::IndexFetch;
use ariadne_daemon::timeouts::Timeouts;

use crate::common::acp::{StubAcpAgent, registry_home_as, script, stub_acp_agent};
use crate::common::gateway::{self, MODEL};
use crate::common::{
    Harness, HarnessBuilder, RUNS_OUT, TIMEOUT, eventually, harness, post, put_json,
};

/// No index to download: the daemon keeps the one it has.
struct NoIndex;

impl IndexFetch for NoIndex {
    fn fetch<'a>(
        &'a self,
        url: &'a str,
        _timeout: std::time::Duration,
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
    /// Answer `fast` only once this many questions wait together.
    Together(Arc<tokio::sync::Barrier>),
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
        Reply::Together(barrier) => {
            barrier.wait().await;
            ranked("fast")
        }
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

    refresh(&h).await;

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

    refresh(&h).await;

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

    assert!(gateway.asked().is_empty());
    assert_eq!(ranks(&h).await, [("stub:one".into(), None)]);
}

#[tokio::test]
async fn the_questions_of_a_refresh_go_out_together() {
    let dir = tempfile::tempdir().unwrap();
    let h = daemon(
        dir.path(),
        &[("one", "1"), ("two", "2"), ("three", "3")],
        Timeouts::default(),
    )
    .await;
    let barrier = Arc::new(tokio::sync::Barrier::new(3));
    let gateway = Gateway::start(move |_| Reply::Together(barrier.clone())).await;
    gateway.select(&h).await;

    refresh(&h).await;

    assert!(
        ranks(&h)
            .await
            .iter()
            .all(|(_, rank)| *rank == Some(ModelRank::Fast))
    );
}

#[tokio::test]
async fn the_ranking_ends_at_its_time_limit_and_keeps_the_answers_it_has() {
    let dir = tempfile::tempdir().unwrap();
    let h = daemon(
        dir.path(),
        &[("silent", "1"), ("quick", "2")],
        Timeouts {
            model_ranking: RUNS_OUT * 4,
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

    // A multiple of the limit, far under what the silent call would take.
    tokio::time::timeout(RUNS_OUT * 16, refresh(&h))
        .await
        .expect("the refresh answers at the time limit");

    assert_eq!(
        ranks(&h).await,
        [
            ("stub:silent".into(), None),
            ("stub:quick".into(), Some(ModelRank::Fast)),
        ]
    );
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

    tokio::join!(refresh(&h), async {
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

    assert!(gateway.asked().is_empty());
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
        model_ranking: RUNS_OUT * 8,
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
    let mute_url = serve(mute.router.clone().layer(axum::middleware::from_fn(
        |request: axum::extract::Request, next: axum::middleware::Next| async move {
            if request.uri().path() == "/v1/models" {
                std::future::pending::<()>().await;
            }
            next.run(request).await
        },
    )))
    .await;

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

    refresh(&local).await;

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

#[tokio::test]
async fn the_ranking_ends_at_its_time_limit_while_another_write_holds_the_model_settings() {
    // A host that is ready and never answers for its models.
    let reads = Arc::new(AtomicUsize::new(0));
    let mute = harness().await;
    let mute_url = serve(without_models(&mute, reads.clone(), Models::Hang)).await;
    let dir = tempfile::tempdir().unwrap();
    let local = with_host(
        dir.path(),
        &[("silent", "1"), ("quick", "2")],
        &mute_url,
        RUNS_OUT * 4,
    )
    .await;
    let gateway = Gateway::start(|id| match id {
        "stub:silent" => Reply::Hang,
        _ => Reply::Rank("fast"),
    })
    .await;
    gateway.select(&local).await;

    // This write holds the model settings while it asks the host.
    let holder = local.send(put_json(
        "/v1/models/enabled",
        json!({"id": "nowhere:model", "enabled": false}),
    ));
    let refreshed = async {
        eventually(TIMEOUT, "the write to ask the host", || async {
            reads.load(Ordering::SeqCst) > 0
        })
        .await;
        tokio::time::timeout(RUNS_OUT * 16, refresh(&local))
            .await
            .expect("the refresh answers at the time limit");
    };
    tokio::select! {
        biased;
        _ = holder => panic!("the other write ended: nothing held the settings"),
        () = refreshed => {}
    }

    assert_eq!(
        ranks(&local).await,
        [("stub:silent".into(), None), ("stub:quick".into(), None)]
    );
    local.state.hosts.shutdown().await;
}

/// The host keeps its own rank of `stub:one`, takes the rank of `stub:two`,
/// and then takes the rank that the user sets on `stub:one`.
async fn assert_the_host_keeps_its_rank(local: &Harness, far: &Harness) {
    eventually(TIMEOUT, "the pushed rank on the host", || async {
        far.store.model_ranks().await.unwrap().get("stub:two") == Some(&ModelRank::Balanced)
    })
    .await;
    assert_eq!(
        far.store.model_ranks().await.unwrap().get("stub:one"),
        Some(&ModelRank::Local)
    );
    set_rank(local, "stub:one", "frontier").await;
    eventually(TIMEOUT, "the user's rank on the host", || async {
        far.store.model_ranks().await.unwrap().get("stub:one") == Some(&ModelRank::Frontier)
    })
    .await;
}

#[tokio::test]
async fn a_host_whose_models_cannot_be_read_keeps_its_rank() {
    let far = harness().await;
    far.store
        .set_model_rank("stub:one", Some(ModelRank::Local))
        .await
        .unwrap();
    let far_url = serve(without_models(&far, Default::default(), Models::Fail)).await;
    let dir = tempfile::tempdir().unwrap();
    let local = with_host(
        dir.path(),
        &[("one", "1"), ("two", "2")],
        &far_url,
        RUNS_OUT * 8,
    )
    .await;
    let gateway = Gateway::start(|_| Reply::Rank("balanced")).await;
    gateway.select(&local).await;

    refresh(&local).await;

    assert_the_host_keeps_its_rank(&local, &far).await;
    local.state.hosts.shutdown().await;
}

#[tokio::test]
async fn a_rank_that_a_host_gets_after_its_read_stays() {
    let far = harness().await;
    let far_url = serve(far.router.clone()).await;
    let dir = tempfile::tempdir().unwrap();
    let local = with_host(
        dir.path(),
        &[("one", "1"), ("two", "2")],
        &far_url,
        RUNS_OUT * 8,
    )
    .await;
    let gate = Arc::new(tokio::sync::Mutex::new(()));
    let held = gate.clone();
    let gateway = Gateway::start(move |id| match id {
        "stub:one" | "stub:two" => Reply::Held(held.clone(), "balanced"),
        _ => Reply::Refuse,
    })
    .await;
    gateway.select(&local).await;
    let closed = gate.lock().await;

    tokio::join!(refresh(&local), async {
        // The questions go out after the host's models are read.
        eventually(TIMEOUT, "the questions", || async {
            gateway.asked().contains(&"stub:one".to_string())
        })
        .await;
        far.store
            .set_model_rank("stub:one", Some(ModelRank::Local))
            .await
            .unwrap();
        drop(closed);
    });

    assert_the_host_keeps_its_rank(&local, &far).await;
    local.state.hosts.shutdown().await;
}

/// A host of an older version refuses `keep_rank`. It gets the rest of the
/// push, and no rank that could replace one of its own.
#[tokio::test]
async fn an_older_host_gets_no_automatic_rank() {
    let far = harness().await;
    let router = far.router.clone().layer(axum::middleware::from_fn(
        |request: axum::extract::Request, next: axum::middleware::Next| async move {
            if request.uri().path() != "/v1/models/sync" {
                return next.run(request).await;
            }
            let (parts, body) = request.into_parts();
            let body = axum::body::to_bytes(body, usize::MAX).await.unwrap();
            if String::from_utf8_lossy(&body).contains("keep_rank") {
                return (
                    StatusCode::UNPROCESSABLE_ENTITY,
                    axum::Json(json!({"error": {
                        "code": "invalid_request",
                        "message": "unknown field `keep_rank`",
                    }})),
                )
                    .into_response();
            }
            next.run(axum::extract::Request::from_parts(parts, body.into()))
                .await
        },
    ));
    let far_url = serve(router).await;
    let dir = tempfile::tempdir().unwrap();
    let local = with_host(dir.path(), &[("one", "1")], &far_url, RUNS_OUT * 8).await;
    let gateway = Gateway::start(|_| Reply::Rank("balanced")).await;
    gateway.select(&local).await;

    refresh(&local).await;
    local
        .store
        .set_model_enabled("unlisted:off", false)
        .await
        .unwrap();

    eventually(TIMEOUT, "the rest of the push", || async {
        far.store
            .disabled_models()
            .await
            .unwrap()
            .contains("unlisted:off")
    })
    .await;
    assert_eq!(far.store.model_ranks().await.unwrap().get("stub:one"), None);
    local.state.hosts.shutdown().await;
}

/// How [`without_models`] answers `GET /v1/models`.
#[derive(Clone, Copy)]
enum Models {
    Hang,
    Fail,
}

/// The router of `host`, with no answer for its models. `reads` counts them.
fn without_models(host: &Harness, reads: Arc<AtomicUsize>, models: Models) -> axum::Router {
    host.router.clone().layer(axum::middleware::from_fn(
        move |request: axum::extract::Request, next: axum::middleware::Next| {
            let reads = reads.clone();
            async move {
                if request.uri().path() != "/v1/models" {
                    return next.run(request).await;
                }
                reads.fetch_add(1, Ordering::SeqCst);
                match models {
                    Models::Hang => std::future::pending().await,
                    Models::Fail => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
                }
            }
        },
    ))
}

/// A daemon with the agent `stub` offering `models`, and one ready host `far`
/// at `url` that it syncs.
async fn with_host(
    dir: &std::path::Path,
    models: &[(&str, &str)],
    url: &str,
    model_ranking: std::time::Duration,
) -> Harness {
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
            model_ranking,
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
