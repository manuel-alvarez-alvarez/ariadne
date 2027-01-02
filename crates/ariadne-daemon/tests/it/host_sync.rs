//! The sync of this daemon's catalogs and settings to each host (hosts).
//!
//! Two harness daemons: the far one served on a loopback TCP port, and the
//! local one with a `direct` host that points at it.

use ariadne_core::flaky_test;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use crate::common::gateway::{self, Listing};
use crate::common::{
    Harness, QUIET, RUNS_OUT, TIMEOUT, assert_quiet, delete, eventually, eventually_some, get,
    harness, next_event, post, post_json, put_json, sh,
};
use ariadne_api::hosts::{
    HostDto, HostStatus, HostSyncDto, MissingRepositoryDto, SyncProblemDto, SyncProblemKind,
    SyncState,
};
use ariadne_api::permissions::{
    AiModelSource, AiPermissionsState, AiPermissionsStatusDto, LearnedPermissionsResponse,
};
use ariadne_api::repositories::RepositoryDto;
use ariadne_api::skills::SkillDto;
use ariadne_api::stream::DomainEvent;
use ariadne_api::workflows::WorkflowDto;
use ariadne_core::{Landing, PermissionMode, SpecificationTool};
use ariadne_daemon::bus::BusEvent;
use ariadne_daemon::timeouts::Timeouts;
use ariadne_store::NewLearnedPermission;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use serde_json::json;
use tokio::sync::Semaphore;
use tokio::sync::broadcast::Receiver;

const WORKFLOW: &str = "name: shared-flow\nsteps:\n  - id: build\n    title: Build\n    description: Do the work.\n    skills: [coding]\n";

/// A skill document named `name` whose summary is `summary`.
fn skill(name: &str, summary: &str) -> String {
    format!("---\nname: {name}\ndescription: {summary}\n---\n")
}

/// A local daemon whose one host `far` is `endpoint`, with a failed push
/// tried again after `RUNS_OUT`.
async fn local_with_host(endpoint: &str) -> (Harness, tempfile::TempDir) {
    local_with_host_reading(endpoint, RUNS_OUT / 10).await
}

/// [`local_with_host`], reading the digest of the host every `interval`.
async fn local_with_host_reading(
    endpoint: &str,
    interval: std::time::Duration,
) -> (Harness, tempfile::TempDir) {
    local_with_agents(endpoint, interval, None, RUNS_OUT / 3).await
}

/// [`local_with_host_reading`] with goose and opencode installed as `agent`,
/// and a failed push tried again after `retry`.
async fn local_with_agents(
    endpoint: &str,
    interval: std::time::Duration,
    agent: Option<&crate::common::acp::StubAcpAgent>,
    retry: std::time::Duration,
) -> (Harness, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::write(
        home.join("host-fixture.toml"),
        format!("[hosts.far]\nendpoint = \"{endpoint}\"\n"),
    )
    .unwrap();
    std::fs::write(home.join("config.toml"), "").unwrap();
    let mut builder = harness().home(home).timeouts(Timeouts {
        host_sync_retry: retry,
        // These cases test synchronization, not a health deadline.
        host_unanswered: TIMEOUT,
        host_check: RUNS_OUT / 10,
        sync_digest_interval: interval,
        ..Timeouts::default()
    });
    if let Some(agent) = agent {
        builder = builder
            .installed(agent, &["goose", "opencode"])
            .discover_agents();
    }
    let h = builder.await;
    (h, dir)
}

/// Serve `far`'s router on `listener`.
fn serve(far: &Harness, listener: tokio::net::TcpListener) {
    let router = far.router.clone();
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
}

/// What stands in front of the far daemon: while it holds, each request
/// waits for a permit the test hands out.
#[derive(Clone)]
struct Gate {
    held: Arc<AtomicBool>,
    selected: Arc<Mutex<Vec<String>>>,
    health_off: Arc<AtomicBool>,
    permits: Arc<Semaphore>,
    /// Each request that waited at the gate, as `METHOD path`.
    held_requests: Arc<Mutex<Vec<String>>>,
    held_events: tokio::sync::broadcast::Sender<String>,
    /// Each request the far daemon has answered, as `METHOD path`.
    answered: Arc<Mutex<Vec<String>>>,
}

impl Gate {
    fn new() -> Self {
        Self {
            held: Arc::new(AtomicBool::new(false)),
            selected: Arc::new(Mutex::new(Vec::new())),
            health_off: Arc::new(AtomicBool::new(false)),
            permits: Arc::new(Semaphore::new(0)),
            held_requests: Arc::new(Mutex::new(Vec::new())),
            held_events: tokio::sync::broadcast::channel(16).0,
            answered: Arc::new(Mutex::new(Vec::new())),
        }
    }

    fn hold_only(&self, requests: &[&str]) {
        *self.selected.lock().unwrap() = requests.iter().map(|r| (*r).to_string()).collect();
        self.hold();
    }

    fn hold(&self) {
        self.held.store(true, Ordering::SeqCst);
    }

    /// Let the held requests through one at a time, each answered before
    /// the next, until `request` is answered.
    ///
    /// Every answer since the last permit is checked, not only the first:
    /// two can land between one look and the next, and the one asked for
    /// may be the second.
    async fn pass_until(&self, request: &str) {
        let mut seen = self.answered.lock().unwrap().len();
        loop {
            self.permits.add_permits(1);
            eventually(TIMEOUT, "the held request answered", || async {
                self.answered.lock().unwrap().len() > seen
            })
            .await;
            let answered = self.answered.lock().unwrap();
            if answered[seen..].iter().any(|answer| answer == request) {
                return;
            }
            seen = answered.len();
        }
    }

    /// Stop holding, and let every held request through.
    fn release(&self) {
        self.held.store(false, Ordering::SeqCst);
        self.permits.add_permits(Semaphore::MAX_PERMITS / 2);
    }
}

/// Serve `far`'s router on `listener` behind `gate`.
fn serve_gated(far: &Harness, listener: tokio::net::TcpListener, gate: &Gate) {
    let gate = gate.clone();
    let router = far.router.clone().layer(axum::middleware::from_fn(
        move |request: axum::extract::Request, next: axum::middleware::Next| {
            let gate = gate.clone();
            async move {
                let what = format!("{} {}", request.method(), request.uri());
                // A read of the digest or of the agents is no push: it neither
                // waits nor takes a permit.
                if request.uri().path() == "/v1/sync/digest"
                    || what == "GET /v1/acp-agents/installed"
                {
                    return next.run(request).await;
                }
                if request.uri().path() == "/v1/health" {
                    if gate.health_off.load(Ordering::SeqCst) {
                        return StatusCode::SERVICE_UNAVAILABLE.into_response();
                    }
                    return next.run(request).await;
                }
                let selected = {
                    let requests = gate.selected.lock().unwrap();
                    requests.is_empty() || requests.contains(&what)
                };
                if gate.held.load(Ordering::SeqCst) && selected {
                    gate.held_requests.lock().unwrap().push(what.clone());
                    let _ = gate.held_events.send(what.clone());
                    gate.permits.acquire().await.unwrap().forget();
                }
                let response = next.run(request).await;
                gate.answered.lock().unwrap().push(what);
                response
            }
        },
    ));
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
}

/// The far daemon on a loopback port, and a local daemon whose host `far`
/// points at it. No sync runs until the test starts the local hosts.
async fn far_and_local() -> (Harness, Harness, tempfile::TempDir) {
    let far = harness().await;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    serve(&far, listener);
    let (local, dir) = local_with_host(&format!("http://{address}")).await;
    (far, local, dir)
}

/// The sync of the host `far`, as `GET /v1/hosts` lists it.
async fn sync_of(h: &Harness) -> HostSyncDto {
    let hosts: Vec<HostDto> = h.get("/v1/hosts").await;
    assert_eq!(hosts[1].name, "far");
    hosts[1].sync.clone()
}

/// `sync` with no time of its last change to `in_sync`, which it must have.
fn settled(mut sync: HostSyncDto) -> HostSyncDto {
    assert!(sync.last_in_sync_at.take().is_some(), "{sync:?}");
    sync
}

async fn until_in_sync(h: &Harness) {
    eventually(TIMEOUT, "the host in sync", || async {
        sync_of(h).await.state == SyncState::InSync
    })
    .await;
}

/// A checkout under `h` whose `origin` is `owner/name` on GitHub,
/// registered on `h` with `body`'s other fields.
async fn forge_repository(
    h: &Harness,
    dir: &str,
    owner_name: &str,
    body: serde_json::Value,
) -> RepositoryDto {
    let path: PathBuf = h.git_repo(dir);
    sh(
        &path,
        &format!("git remote add origin https://github.com/{owner_name}.git"),
    );
    let mut body = body;
    body["path"] = json!(path.display().to_string());
    h.json(post_json("/v1/repositories", body), StatusCode::CREATED)
        .await
}

/// A checkout under `h` with no remote, registered on `h`: the sync has
/// nothing to clone it from.
async fn plain_repository(h: &Harness, dir: &str) -> RepositoryDto {
    let path: PathBuf = h.git_repo(dir);
    h.json(
        post_json(
            "/v1/repositories",
            json!({"path": path.display().to_string()}),
        ),
        StatusCode::CREATED,
    )
    .await
}

/// A learned `Bash` approval of `command` on `repository_id`.
fn approval(repository_id: &str, command: &str) -> NewLearnedPermission {
    NewLearnedPermission {
        repository_id: repository_id.into(),
        tool_name: "Bash".into(),
        key: json!({"command": command}).to_string(),
        level: "command".into(),
        family: command.into(),
        risk_tags: Vec::new(),
        scope: "all".into(),
        tool_call: json!({"name": "Bash", "title": command, "rawInput": {"command": command}}),
        options: json!([{"optionId": "yes", "name": "Allow", "kind": "allow_once"}]),
        selected_option: "yes".into(),
        target: "learn".into(),
        output: None,
    }
}

async fn skill_on(h: &Harness, name: &str) -> Option<SkillDto> {
    let (status, body) = h.send(get(&format!("/v1/skills/{name}"))).await;
    (status == StatusCode::OK).then(|| serde_json::from_slice(&body).unwrap())
}

async fn learned_on(h: &Harness, repository_id: &str) -> LearnedPermissionsResponse {
    h.get(&format!(
        "/v1/permissions/learned?repository={repository_id}"
    ))
    .await
}

#[tokio::test]
async fn a_ready_host_takes_every_item_and_keeps_its_own() {
    let (far, local, _dir) = far_and_local().await;
    for (h, summary) in [(&far, "far words"), (&local, "local words")] {
        let _: SkillDto = h
            .json(
                post_json(
                    "/v1/skills",
                    json!({"name": "shared", "document": skill("shared", summary)}),
                ),
                StatusCode::CREATED,
            )
            .await;
    }
    let _: SkillDto = far
        .json(
            post_json(
                "/v1/skills",
                json!({"name": "far-only", "document": skill("far-only", "kept")}),
            ),
            StatusCode::CREATED,
        )
        .await;
    let _: WorkflowDto = local
        .json(
            post_json(
                "/v1/workflows",
                json!({"name": "shared-flow", "document": WORKFLOW}),
            ),
            StatusCode::CREATED,
        )
        .await;
    let _: AiPermissionsStatusDto = local
        .json(
            put_json(
                "/v1/permissions/ai",
                json!({"allow_threshold": 0.125, "deny_threshold": 0.875}),
            ),
            StatusCode::OK,
        )
        .await;
    let mine = forge_repository(&local, "mine", "acme/widgets", json!({})).await;
    let theirs = forge_repository(&far, "theirs", "acme/widgets", json!({})).await;
    local
        .store
        .record_learned_permission(approval(&mine.id, "cargo test"))
        .await
        .unwrap();

    local.state.hosts.start();
    until_in_sync(&local).await;

    let shared = skill_on(&far, "shared").await.unwrap();
    assert_eq!(shared.summary, "local words");
    assert_eq!(skill_on(&far, "far-only").await.unwrap().summary, "kept");
    let flow: WorkflowDto = far.get("/v1/workflows/shared-flow").await;
    assert_eq!(flow.document, WORKFLOW);
    let ai: AiPermissionsStatusDto = far.get("/v1/permissions/ai").await;
    assert_eq!((ai.allow_threshold, ai.deny_threshold), (0.125, 0.875));
    let learned = learned_on(&far, &theirs.id).await.items;
    assert_eq!(learned.len(), 1);
    assert_eq!(learned[0].key, r#"{"command":"cargo test"}"#);
    assert_eq!(learned[0].repository_id, theirs.id);
    assert_eq!(settled(sync_of(&local).await), HostSyncDto::in_sync());
}

/// The switch, both thresholds, the gateway and the model reach the host. The
/// gateway goes first, so the host can turn the model on in the same sync.
#[tokio::test]
async fn the_whole_ai_choice_reaches_the_host_after_its_gateway() {
    let stub = Listing::start().await;
    let (far, local, _dir) = far_and_local().await;
    gateway::select(&local, &stub.base_url).await;
    let mine: AiPermissionsStatusDto = local
        .json(
            put_json(
                "/v1/permissions/ai",
                json!({"allow_threshold": 0.125, "deny_threshold": 0.875}),
            ),
            StatusCode::OK,
        )
        .await;
    assert_eq!(mine.state, AiPermissionsState::Ready);

    local.state.hosts.start();
    until_in_sync(&local).await;
    let ai: AiPermissionsStatusDto = far.get("/v1/permissions/ai").await;
    assert_eq!(ai, mine);

    // A cleared model is a change like any other.
    let _: AiPermissionsStatusDto = local
        .json(
            put_json(
                "/v1/permissions/ai",
                json!({"enabled": false, "model": null}),
            ),
            StatusCode::OK,
        )
        .await;
    eventually(TIMEOUT, "the cleared model on the host", || async {
        let ai: AiPermissionsStatusDto = far.get("/v1/permissions/ai").await;
        !ai.enabled && ai.model.is_none() && ai.gateway.as_deref() == Some("stub")
    })
    .await;
}

/// The default reaches a host that uses it, and the host's status follows each
/// change of it.
#[tokio::test]
async fn a_host_that_uses_the_default_follows_its_changes() {
    let stub = Listing::start().await;
    let (far, local, _dir) = far_and_local().await;
    gateway::register(&local, &stub.base_url).await;
    gateway::set_default(&local, Some(gateway::MODEL)).await;
    let _: AiPermissionsStatusDto = local
        .json(
            put_json("/v1/permissions/ai", json!({"enabled": true})),
            StatusCode::OK,
        )
        .await;
    local.state.hosts.start();
    until_in_sync(&local).await;
    let ai: AiPermissionsStatusDto = far.get("/v1/permissions/ai").await;
    assert_eq!(ai.state, AiPermissionsState::Ready, "{ai:?}");
    assert_eq!((ai.gateway, ai.model), (None, None));
    assert_eq!(ai.in_use.unwrap().source, AiModelSource::Default);

    let mut events = far.bus.subscribe();
    gateway::set_default(&local, None).await;
    let published = next_event(&mut events, |e| e.event.kind() == "ai_permissions_updated").await;
    let DomainEvent::AiPermissionsUpdated(published) = published.event else {
        unreachable!()
    };
    assert_eq!(published.in_use, None);
    assert_eq!(published.state, AiPermissionsState::Unavailable);
}

/// A host that has the model on takes a selection cleared with no default,
/// and is `unavailable` as `local` is.
#[tokio::test]
async fn a_host_that_is_on_takes_a_selection_cleared_with_no_default() {
    let stub = Listing::start().await;
    let (far, local, _dir) = far_and_local().await;
    gateway::select(&local, &stub.base_url).await;
    local.state.hosts.start();
    until_in_sync(&local).await;

    let _: AiPermissionsStatusDto = local
        .json(
            put_json(
                "/v1/permissions/ai",
                json!({"gateway": null, "model": null}),
            ),
            StatusCode::OK,
        )
        .await;

    eventually(TIMEOUT, "the cleared selection on the host", || async {
        let ai: AiPermissionsStatusDto = far.get("/v1/permissions/ai").await;
        ai.enabled
            && ai.model.is_none()
            && ai.gateway.is_none()
            && ai.state == AiPermissionsState::Unavailable
    })
    .await;
    until_in_sync(&local).await;
}

/// A host that has the model on takes a cleared selection though the default
/// cannot answer there, and is `unavailable`.
#[tokio::test]
async fn a_host_that_is_on_takes_a_clear_to_a_default_that_cannot_answer() {
    let mut stub = Listing::start().await;
    let (far, local, _dir) = far_and_local().await;
    gateway::select(&local, &stub.base_url).await;
    gateway::set_default(&local, Some(gateway::MODEL)).await;
    local.state.hosts.start();
    until_in_sync(&local).await;
    stub.stop().await;

    let _: AiPermissionsStatusDto = local
        .json(
            put_json(
                "/v1/permissions/ai",
                json!({"gateway": null, "model": null}),
            ),
            StatusCode::OK,
        )
        .await;

    eventually(TIMEOUT, "the cleared selection on the host", || async {
        let ai: AiPermissionsStatusDto = far.get("/v1/permissions/ai").await;
        ai.enabled
            && ai.model.is_none()
            && ai.gateway.is_none()
            && ai.in_use.map(|used| used.source) == Some(AiModelSource::Default)
            && ai.state == AiPermissionsState::Unavailable
    })
    .await;
    until_in_sync(&local).await;
}

/// A host that cannot turn the model on says why in its sync, keeps its own
/// settings, and takes the choice at a later try, once it can.
#[tokio::test]
async fn a_host_that_refuses_the_ai_choice_reports_it_and_is_tried_again() {
    let mut stub = Listing::start().await;
    let (far, local, _dir) = far_and_local().await;
    gateway::select(&local, &stub.base_url).await;
    stub.stop().await;
    local.state.hosts.start();
    eventually(TIMEOUT, "the refusal in the sync", || async {
        format!("{:?}", sync_of(&local).await).contains("cannot be turned on: AI gateway stub: ")
    })
    .await;
    assert!(!far.store.ai_permission_settings().await.unwrap().enabled);

    let back = Listing::start().await;
    gateway::register(&local, &back.base_url).await;
    until_in_sync(&local).await;
    let ai: AiPermissionsStatusDto = far.get("/v1/permissions/ai").await;
    assert_eq!(ai.state, AiPermissionsState::Ready);
}

#[tokio::test]
async fn each_later_change_reaches_the_host_and_a_delete_removes_it() {
    let (far, local, _dir) = far_and_local().await;
    let mine = forge_repository(&local, "mine", "acme/widgets", json!({})).await;
    let theirs = forge_repository(&far, "theirs", "acme/widgets", json!({})).await;
    local.state.hosts.start();
    until_in_sync(&local).await;

    let _: SkillDto = local
        .json(
            post_json(
                "/v1/skills",
                json!({"name": "later", "document": skill("later", "first")}),
            ),
            StatusCode::CREATED,
        )
        .await;
    eventually(TIMEOUT, "the new skill on the host", || async {
        skill_on(&far, "later")
            .await
            .is_some_and(|s| s.summary == "first")
    })
    .await;
    let _: SkillDto = local
        .json(
            put_json(
                "/v1/skills/later",
                json!({"document": skill("later", "second")}),
            ),
            StatusCode::OK,
        )
        .await;
    eventually(TIMEOUT, "the changed skill on the host", || async {
        skill_on(&far, "later")
            .await
            .is_some_and(|s| s.summary == "second")
    })
    .await;
    let (status, _) = local.send(delete("/v1/skills/later")).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    eventually(TIMEOUT, "the skill gone from the host", || async {
        skill_on(&far, "later").await.is_none()
    })
    .await;

    let _: WorkflowDto = local
        .json(
            post_json(
                "/v1/workflows",
                json!({"name": "shared-flow", "document": WORKFLOW}),
            ),
            StatusCode::CREATED,
        )
        .await;
    eventually(TIMEOUT, "the workflow on the host", || async {
        far.send(get("/v1/workflows/shared-flow")).await.0 == StatusCode::OK
    })
    .await;
    let (status, _) = local.send(delete("/v1/workflows/shared-flow")).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    eventually(TIMEOUT, "the workflow gone from the host", || async {
        far.send(get("/v1/workflows/shared-flow")).await.0 == StatusCode::NOT_FOUND
    })
    .await;

    let row = local
        .store
        .record_learned_permission(approval(&mine.id, "cargo build"))
        .await
        .unwrap();
    eventually(TIMEOUT, "the learned permission on the host", || async {
        learned_on(&far, &theirs.id).await.items.len() == 1
    })
    .await;
    local
        .store
        .delete_learned_permission(&row.id)
        .await
        .unwrap();
    eventually(
        TIMEOUT,
        "the learned permission gone from the host",
        || async { learned_on(&far, &theirs.id).await.items.is_empty() },
    )
    .await;

    let _: AiPermissionsStatusDto = local
        .json(
            put_json(
                "/v1/permissions/ai",
                json!({"allow_threshold": 0.25, "deny_threshold": 0.75}),
            ),
            StatusCode::OK,
        )
        .await;
    eventually(TIMEOUT, "the AI thresholds on the host", || async {
        let ai: AiPermissionsStatusDto = far.get("/v1/permissions/ai").await;
        (ai.allow_threshold, ai.deny_threshold) == (0.25, 0.75)
    })
    .await;
}

#[tokio::test]
async fn the_source_reports_each_agent_skipped_by_the_worker() {
    let (_far, local, _dir) = far_and_local().await;
    local.state.hosts.start();
    until_in_sync(&local).await;
    assert!(sync_of(&local).await.skipped_agents.is_empty());
    let source = local.launcher.cfg.root.join("config.toml");
    let original = std::fs::read_to_string(&source).unwrap();
    std::fs::write(&source, format!("{original}\n[[acp_agents]]\nid = \"missing\"\ncommand = [\"ariadne-test-missing-command-83742\"]\n")).unwrap();
    eventually(TIMEOUT, "the skipped agent on the source", || async {
        let sync = sync_of(&local).await;
        let skipped = sync.skipped_agents;
        sync.state == SyncState::InSync
            && skipped.len() == 1
            && skipped[0].id == "missing"
            && skipped[0].command == "ariadne-test-missing-command-83742"
    })
    .await;
    std::fs::write(&source, original).unwrap();
    eventually(TIMEOUT, "the skip to clear", || async {
        sync_of(&local).await.skipped_agents.is_empty()
    })
    .await;
    local.state.hosts.shutdown().await;
}

#[tokio::test]
async fn a_restarted_source_reads_the_existing_skip_without_pushing() {
    let (_far, spy, local, dir) = spied(Digest::Real, RUNS_OUT / 10).await;
    let home = local.launcher.cfg.root.clone();
    std::fs::write(home.join("config.toml"), "[[acp_agents]]\nid = \"missing\"\ncommand = [\"ariadne-test-missing-command-83742\"]\nicon = \"https://example.invalid/icon.png\"\n").unwrap();
    local.state.hosts.start();
    eventually(TIMEOUT, "the skipped agent in sync", || async {
        let sync = sync_of(&local).await;
        sync.state == SyncState::InSync && sync.skipped_agents.len() == 1
    })
    .await;
    local.state.hosts.shutdown().await;
    drop(local);
    spy.forget();
    let restarted = harness()
        .home(home)
        .timeouts(Timeouts {
            host_sync_retry: RUNS_OUT,
            host_unanswered: TIMEOUT,
            host_check: RUNS_OUT / 10,
            sync_digest_interval: RUNS_OUT / 10,
            ..Timeouts::default()
        })
        .await;
    restarted.state.hosts.start();
    eventually(
        TIMEOUT,
        "the restarted source to report the skip",
        || async {
            let sync = sync_of(&restarted).await;
            sync.state == SyncState::InSync
                && sync.skipped_agents.len() == 1
                && sync.skipped_agents[0].id == "missing"
        },
    )
    .await;
    assert!(spy.count("GET /v1/config/sync") > 0);
    let reads = spy.count("GET /v1/sync/digest");
    eventually(TIMEOUT, "two later digest reads", || async {
        spy.count("GET /v1/sync/digest") >= reads + 2
    })
    .await;
    assert_eq!(spy.count("PUT /v1/config/sync"), 0);
    restarted.state.hosts.shutdown().await;
    drop(dir);
}

/// A source that had an agent skipped, started again with the command of
/// that agent changed from a missing executable to `command`, a TOML list.
async fn restarted_with_a_changed_skip(
    command: &str,
) -> (Harness, Spy, Harness, tempfile::TempDir) {
    let (far, spy, local, dir) = spied(Digest::Real, RUNS_OUT / 10).await;
    let home = local.launcher.cfg.root.clone();
    let agent = |command: &str| format!("[[acp_agents]]\nid = \"changed\"\ncommand = {command}\n");
    std::fs::write(
        home.join("config.toml"),
        agent("[\"ariadne-test-missing-command-83742\"]"),
    )
    .unwrap();
    local.state.hosts.start();
    eventually(TIMEOUT, "the skipped agent in sync", || async {
        let sync = sync_of(&local).await;
        sync.state == SyncState::InSync && sync.skipped_agents.len() == 1
    })
    .await;
    local.state.hosts.shutdown().await;
    drop(local);
    spy.forget();
    std::fs::write(home.join("config.toml"), agent(command)).unwrap();
    let restarted = harness()
        .home(home)
        .timeouts(Timeouts {
            host_sync_retry: RUNS_OUT,
            host_unanswered: TIMEOUT,
            host_check: RUNS_OUT / 10,
            sync_digest_interval: RUNS_OUT / 10,
            ..Timeouts::default()
        })
        .await;
    restarted.state.hosts.start();
    (far, spy, restarted, dir)
}

#[tokio::test]
async fn a_restarted_source_pushes_a_changed_command_of_a_skipped_agent() {
    let (far, spy, restarted, _dir) = restarted_with_a_changed_skip("[\"sh\"]").await;
    eventually(TIMEOUT, "the changed command on the worker", || async {
        let sync = sync_of(&restarted).await;
        // The new agent makes the worker wait for a restart.
        sync.state == SyncState::PendingRestart
            && sync.skipped_agents.is_empty()
            && far
                .launcher
                .cfg
                .live_settings()
                .acp_agents
                .iter()
                .any(|agent| agent.id == "changed" && agent.command == ["sh"])
    })
    .await;
    assert_eq!(spy.count("PUT /v1/config/sync"), 1);
    restarted.state.hosts.shutdown().await;
}

#[tokio::test]
async fn a_restarted_source_fails_on_a_path_added_to_a_skipped_agent() {
    let (_far, spy, restarted, _dir) = restarted_with_a_changed_skip(
        "[\"ariadne-test-missing-command-83742\", \"--config=/source-only/settings.toml\"]",
    )
    .await;
    eventually(TIMEOUT, "the refused path", || async {
        let sync = sync_of(&restarted).await;
        sync.state == SyncState::Failed
            && sync
                .error
                .is_some_and(|error| error.contains("needs a worker command mapping"))
    })
    .await;
    assert!(spy.count("PUT /v1/config/sync") > 0);
    restarted.state.hosts.shutdown().await;
}

#[tokio::test]
async fn a_failed_first_digest_read_still_reports_skips_after_retry() {
    let (_far, spy, local, _dir) = spied(Digest::Real, RUNS_OUT / 10).await;
    let home = local.launcher.cfg.root.clone();
    std::fs::write(
        home.join("config.toml"),
        "[[acp_agents]]\nid = \"missing\"\ncommand = [\"ariadne-test-missing-command-83742\"]\n",
    )
    .unwrap();
    local.state.hosts.start();
    eventually(TIMEOUT, "the skipped agent in sync", || async {
        let sync = sync_of(&local).await;
        sync.state == SyncState::InSync && sync.skipped_agents.len() == 1
    })
    .await;
    local.state.hosts.shutdown().await;
    drop(local);
    spy.forget();
    let restarted = harness()
        .home(home)
        .timeouts(Timeouts {
            host_sync_retry: RUNS_OUT / 10,
            host_unanswered: TIMEOUT,
            host_check: RUNS_OUT / 10,
            sync_digest_interval: RUNS_OUT / 10,
            ..Timeouts::default()
        })
        .await;
    // The digest read of the source fails after it paired the repositories.
    let database =
        sqlx::SqlitePool::connect(&format!("sqlite://{}", restarted.at("test.db").display()))
            .await
            .unwrap();
    sqlx::query("ALTER TABLE workflows RENAME TO workflows_away")
        .execute(&database)
        .await
        .unwrap();
    restarted.state.hosts.start();
    eventually(TIMEOUT, "the failed digest read", || async {
        sync_of(&restarted).await.state == SyncState::Failed
    })
    .await;
    assert_eq!(spy.count("GET /v1/config/sync"), 0);
    sqlx::query("ALTER TABLE workflows_away RENAME TO workflows")
        .execute(&database)
        .await
        .unwrap();
    eventually(TIMEOUT, "the skip after retry", || async {
        let sync = sync_of(&restarted).await;
        sync.state == SyncState::InSync
            && sync.skipped_agents.len() == 1
            && sync.skipped_agents[0].id == "missing"
    })
    .await;
    assert!(spy.count("GET /v1/config/sync") > 0);
    assert_eq!(spy.count("PUT /v1/config/sync"), 0);
    restarted.state.hosts.shutdown().await;
}

// Failed and passed on revision 673a7419 (CI run 47544199120, macOS). The
// worker did not report the installed agent within the 30 s timeout. The
// test discards the worker's log, and no Linux run failed, so the cause is
// not known.
flaky_test! {
    #[tokio::test]
    async fn installing_a_command_makes_source_sync_the_skipped_agent() {
        use crate::common::{daemon::Daemon, store_copy};
        use std::os::unix::fs::symlink;
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("worker");
        let bin = dir.path().join("bin");
        std::fs::create_dir_all(&home).unwrap();
        std::fs::create_dir_all(&bin).unwrap();
        store_copy(&home.join("ariadne.db")).await;
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        drop(listener);
        std::fs::write(
            home.join("config.toml"),
            format!("tcp_listen = \"{address}\"\nprevent_sleep = false\n"),
        )
        .unwrap();
        let path = std::env::join_paths([bin.clone(), "/usr/bin".into(), "/bin".into()]).unwrap();
        let path = path.to_str().unwrap();
        let _worker = Daemon::spawn(&home, &[("PATH", path)]);
        let client = ariadne_client::Client::for_home(Some(home));
        eventually(TIMEOUT, "worker health", || async {
            client.health().await.is_ok()
        })
        .await;
        let (source, _source_dir) = local_with_host_reading(
            &format!("http://{address}"),
            RUNS_OUT / 10,
        )
        .await;
        std::fs::write(source.launcher.cfg.root.join("config.toml"), "[[acp_agents]]\nid = \"installable\"\ncommand = [\"ariadne-test-installable-command\"]\nicon = \"https://example.invalid/icon.png\"\n").unwrap();
        source.state.hosts.start();
        eventually(TIMEOUT, "the skipped agent in sync", || async {
            let sync = sync_of(&source).await;
            sync.state == SyncState::InSync
                && sync.skipped_agents.len() == 1
                && sync.skipped_agents[0].id == "installable"
        })
        .await;
        symlink(
            "/usr/bin/true",
            bin.join("ariadne-test-installable-command"),
        )
        .unwrap();
        eventually(TIMEOUT, "the installed agent on the worker", || async {
            let Ok(status) = client
                .get_json::<serde_json::Value>("/v1/config/sync")
                .await
            else {
                return false;
            };
            let sync = sync_of(&source).await;
            sync.state == SyncState::InSync
                && sync.skipped_agents.is_empty()
                && status["configuration"]["acp_agents"]
                    .as_array()
                    .is_some_and(|agents| {
                        agents.iter().any(|agent| {
                            agent["id"] == "installable"
                                && agent["icon"] == "https://example.invalid/icon.png"
                        })
                    })
        })
        .await;
        source.state.hosts.shutdown().await;
    }
}

#[tokio::test]
async fn a_worker_mapping_clears_a_skip_after_restart() {
    use crate::common::{daemon::Daemon, store_copy};
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("worker");
    std::fs::create_dir_all(&home).unwrap();
    store_copy(&home.join("ariadne.db")).await;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    drop(listener);
    let base = format!("tcp_listen = \"{address}\"\nprevent_sleep = false\n");
    std::fs::write(home.join("config.toml"), &base).unwrap();
    let worker = Daemon::spawn(&home, &[]);
    let client = ariadne_client::Client::for_home(Some(home.clone()));
    eventually(TIMEOUT, "worker health", || async {
        client.health().await.is_ok()
    })
    .await;
    let (source, _source_dir) =
        local_with_host_reading(&format!("http://{address}"), RUNS_OUT / 10).await;
    let source_home = source.launcher.cfg.root.clone();
    std::fs::write(
        source_home.join("config.toml"),
        "[[acp_agents]]\nid = \"mapped\"\ncommand = [\"ariadne-test-missing-command-83742\"]\n",
    )
    .unwrap();
    source.state.hosts.start();
    eventually(TIMEOUT, "the skipped agent in sync", || async {
        let sync = sync_of(&source).await;
        sync.state == SyncState::InSync && sync.skipped_agents.len() == 1
    })
    .await;
    source.state.hosts.shutdown().await;
    drop(source);
    drop(worker);
    std::fs::write(
        home.join("config.toml"),
        format!("{base}\n[[acp_agents]]\nid = \"mapped\"\ncommand = [\"/bin/true\"]\n"),
    )
    .unwrap();
    let _worker = Daemon::spawn(&home, &[]);
    eventually(TIMEOUT, "worker restart", || async {
        client.health().await.is_ok()
    })
    .await;
    let status: serde_json::Value = client.get_json("/v1/config/sync").await.unwrap();
    assert_eq!(status["skipped_agents"], json!([]));
    assert!(
        status["configuration"]["acp_agents"]
            .as_array()
            .unwrap()
            .iter()
            .any(|agent| agent["id"] == "mapped" && agent["command"] == json!(["/bin/true"]))
    );
    let before: serde_json::Value = client.get_json("/v1/sync/digest").await.unwrap();
    let restarted = harness()
        .home(source_home)
        .timeouts(Timeouts {
            host_sync_retry: RUNS_OUT,
            host_unanswered: TIMEOUT,
            host_check: RUNS_OUT / 10,
            sync_digest_interval: RUNS_OUT / 10,
            ..Timeouts::default()
        })
        .await;
    restarted.state.hosts.start();
    eventually(TIMEOUT, "the mapped agent in sync", || async {
        let sync = sync_of(&restarted).await;
        let digest = client
            .get_json::<serde_json::Value>("/v1/sync/digest")
            .await;
        sync.state == SyncState::InSync
            && sync.skipped_agents.is_empty()
            && digest.is_ok_and(|value| value["items"]["config"] != before["items"]["config"])
    })
    .await;
    restarted.state.hosts.shutdown().await;
}

/// A row on a repository the host has no checkout of is counted, not
/// pushed, and the host stays `in_sync`. A delete takes it off the count.
#[tokio::test]
async fn a_learned_permission_without_a_checkout_on_the_host_is_counted_as_skipped() {
    let (far, local, _dir) = far_and_local().await;
    let lacking = plain_repository(&local, "lacking").await;
    let first = local
        .store
        .record_learned_permission(approval(&lacking.id, "cargo test"))
        .await
        .unwrap();
    local.state.hosts.start();
    eventually(TIMEOUT, "one skipped permission", || async {
        let sync = sync_of(&local).await;
        sync.state == SyncState::InSync && sync.skipped_permissions == 1
    })
    .await;
    let far_rows: LearnedPermissionsResponse = far.get("/v1/permissions/learned").await;
    assert!(far_rows.items.is_empty(), "{:?}", far_rows.items);

    local
        .store
        .record_learned_permission(approval(&lacking.id, "cargo build"))
        .await
        .unwrap();
    eventually(TIMEOUT, "two skipped permissions", || async {
        sync_of(&local).await.skipped_permissions == 2
    })
    .await;
    local
        .store
        .delete_learned_permission(&first.id)
        .await
        .unwrap();
    eventually(TIMEOUT, "one skipped permission again", || async {
        let sync = sync_of(&local).await;
        sync.state == SyncState::InSync && sync.skipped_permissions == 1
    })
    .await;
}

#[tokio::test]
async fn a_refused_repository_holds_back_no_other_repository() {
    let (far, local, _dir) = far_and_local().await;
    forge_repository(
        &local,
        "a-widgets",
        "acme/widgets",
        json!({"base_branch": "next"}),
    )
    .await;
    forge_repository(
        &local,
        "b-gadgets",
        "acme/gadgets",
        json!({"description": "Local words."}),
    )
    .await;
    let lacking = forge_repository(&local, "c-lacking", "acme/lacking", json!({})).await;
    let far_widgets = forge_repository(&far, "a-widgets", "acme/widgets", json!({})).await;
    sh(Path::new(&far_widgets.path), "git branch -D next");
    let far_gadgets = forge_repository(&far, "b-gadgets", "acme/gadgets", json!({})).await;
    local.state.hosts.start();

    let expected = vec![MissingRepositoryDto {
        id: lacking.id.clone(),
        forge: Some("acme/lacking".into()),
    }];
    eventually(
        TIMEOUT,
        "the host failed with the missing checkout listed",
        || async {
            let sync = sync_of(&local).await;
            sync.state == SyncState::Failed && sync.missing_repositories == expected
        },
    )
    .await;
    eventually(
        TIMEOUT,
        "the other repository took its settings",
        || async {
            let after: RepositoryDto = far
                .get(&format!("/v1/repositories/{}", far_gadgets.id))
                .await;
            after.description.as_deref() == Some("Local words.")
        },
    )
    .await;
}

#[tokio::test]
async fn a_repository_takes_the_local_settings_by_forge_and_a_missing_one_is_listed() {
    let (far, local, _dir) = far_and_local().await;
    let mine = forge_repository(
        &local,
        "mine",
        "acme/widgets",
        json!({"description": "Local words.", "permission_mode": "ask"}),
    )
    .await;
    let lacking = plain_repository(&local, "lacking").await;
    let theirs = forge_repository(
        &far,
        "theirs",
        "acme/widgets",
        json!({"description": "Far words."}),
    )
    .await;
    local.state.hosts.start();

    let expected = vec![MissingRepositoryDto {
        id: lacking.id.clone(),
        forge: None,
    }];
    eventually(TIMEOUT, "the missing checkout listed", || async {
        let sync = sync_of(&local).await;
        sync.state == SyncState::InSync && sync.missing_repositories == expected
    })
    .await;
    let after: RepositoryDto = far.get(&format!("/v1/repositories/{}", theirs.id)).await;
    assert_eq!(after.description.as_deref(), Some("Local words."));
    assert_eq!(after.permission_mode, PermissionMode::Ask);
    assert_eq!(after.path, theirs.path);
    assert_ne!(after.path, mine.path);
    let all: Vec<RepositoryDto> = far.get("/v1/repositories").await;
    assert_eq!(
        all.len(),
        1,
        "nothing is registered for the missing checkout"
    );
}

/// A push the host refuses is tried again on its own: the changes made
/// after it still reach the host.
#[tokio::test]
async fn a_refused_push_holds_back_no_later_change() {
    let (far, local, _dir) = far_and_local().await;
    let _: SkillDto = local
        .json(
            post_json(
                "/v1/skills",
                json!({"name": "shared", "document": skill("shared", "local")}),
            ),
            StatusCode::CREATED,
        )
        .await;
    local.state.hosts.start();
    until_in_sync(&local).await;
    // A workflow only the host has names the skill, so the host refuses to
    // delete it.
    let far_flow = "name: far-flow\nsteps:\n  - id: build\n    title: Build\n    description: Do the work.\n    skills: [shared]\n";
    let _: WorkflowDto = far
        .json(
            post_json(
                "/v1/workflows",
                json!({"name": "far-flow", "document": far_flow}),
            ),
            StatusCode::CREATED,
        )
        .await;

    let (status, _) = local.send(delete("/v1/skills/shared")).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    eventually(TIMEOUT, "the refused delete failed", || async {
        let sync = sync_of(&local).await;
        sync.state == SyncState::Failed
            && sync
                .error
                .as_deref()
                .is_some_and(|error| error.contains("skill shared"))
    })
    .await;

    let _: SkillDto = local
        .json(
            post_json(
                "/v1/skills",
                json!({"name": "later", "document": skill("later", "after")}),
            ),
            StatusCode::CREATED,
        )
        .await;
    eventually(TIMEOUT, "the later skill on the host", || async {
        skill_on(&far, "later").await.is_some()
    })
    .await;
    // A retry of the refused delete takes it off the failed list while it
    // runs, so the sync reads `pending` for that moment. Where it settles is
    // the claim.
    let settled = eventually_some(TIMEOUT, "the sync settled", || async {
        let state = sync_of(&local).await.state;
        (state != SyncState::Pending).then_some(state)
    })
    .await;
    assert_eq!(settled, SyncState::Failed);
    assert!(skill_on(&far, "shared").await.is_some());

    // Once the host lets it go, the delete that was refused lands.
    let (status, _) = far.send(delete("/v1/workflows/far-flow")).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    until_in_sync(&local).await;
    assert!(skill_on(&far, "shared").await.is_none());
    assert_eq!(sync_of(&local).await.error, None);
}

/// A newer push of an item ends its older failed push, so no retry sends
/// the older version over the newer one.
#[tokio::test]
async fn a_newer_push_of_an_item_ends_its_older_failed_push() {
    let far = harness().await;
    let gate = Gate::new();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    serve_gated(&far, listener, &gate);
    let (local, _dir) = local_with_host(&format!("http://{address}")).await;
    let _: SkillDto = local
        .json(
            post_json(
                "/v1/skills",
                json!({"name": "shared", "document": skill("shared", "first")}),
            ),
            StatusCode::CREATED,
        )
        .await;
    local.state.hosts.start();
    until_in_sync(&local).await;
    // A workflow only the host has names the skill, so the host refuses to
    // delete it.
    let far_flow = "name: far-flow\nsteps:\n  - id: build\n    title: Build\n    description: Do the work.\n    skills: [shared]\n";
    let _: WorkflowDto = far
        .json(
            post_json(
                "/v1/workflows",
                json!({"name": "far-flow", "document": far_flow}),
            ),
            StatusCode::CREATED,
        )
        .await;

    // The host holds the push of another skill, so both changes of `shared`
    // are queued before either runs.
    gate.hold();
    let _: SkillDto = local
        .json(
            post_json(
                "/v1/skills",
                json!({"name": "lead", "document": skill("lead", "held")}),
            ),
            StatusCode::CREATED,
        )
        .await;
    eventually(TIMEOUT, "the push of the other skill held", || async {
        let held = gate.held_requests.lock().unwrap();
        held.iter().any(|request| request == "PUT /v1/skills/lead")
    })
    .await;
    let (status, _) = local.send(delete("/v1/skills/shared")).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    gate.pass_until("DELETE /v1/skills/shared").await;
    // The host refused the delete, which now waits for its retry.
    let _: SkillDto = local
        .json(
            post_json(
                "/v1/skills",
                json!({"name": "shared", "document": skill("shared", "second")}),
            ),
            StatusCode::CREATED,
        )
        .await;
    // Then the host would take the delete, if it came again.
    let (status, _) = far.send(delete("/v1/workflows/far-flow")).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    gate.release();

    until_in_sync(&local).await;
    let shared = skill_on(&far, "shared").await;
    assert_eq!(shared.map(|skill| skill.summary).as_deref(), Some("second"));
}

/// The full host in the next sync change, retained for failure diagnostics.
async fn next_sync_host(rx: &mut Receiver<BusEvent>, last: &mut Option<HostDto>) -> HostSyncDto {
    loop {
        let event = next_event(rx, |event| {
            matches!(event.event, DomainEvent::HostUpdated(_))
        })
        .await;
        let DomainEvent::HostUpdated(host) = event.event else {
            unreachable!()
        };
        let previous = last.replace(host.clone());
        let Some(previous) = previous else {
            return host.sync;
        };
        assert_ne!(
            previous, host,
            "a host_updated that moved nothing: {host:?}"
        );
        if previous.sync != host.sync {
            return host.sync;
        }
    }
}

#[tokio::test]
async fn each_change_of_the_sync_publishes_one_host_updated() {
    let (_far, local, _dir) = far_and_local().await;
    let mut rx = local.bus.subscribe();
    let mut last = None;
    local.state.hosts.start();
    // The first event is the host's `ready`, before any push lands.
    assert_eq!(
        next_sync_host(&mut rx, &mut last).await.state,
        SyncState::Pending
    );
    assert_eq!(
        settled(next_sync_host(&mut rx, &mut last).await),
        HostSyncDto::in_sync()
    );

    let _: SkillDto = local
        .json(
            post_json(
                "/v1/skills",
                json!({"name": "later", "document": skill("later", "first")}),
            ),
            StatusCode::CREATED,
        )
        .await;
    assert_eq!(
        next_sync_host(&mut rx, &mut last).await.state,
        SyncState::Pending
    );
    assert_eq!(
        settled(next_sync_host(&mut rx, &mut last).await),
        HostSyncDto::in_sync()
    );
}

#[tokio::test]
async fn sync_stops_blocked_and_queued_pushes_until_the_host_recovers() {
    let far = harness().await;
    let gate = Gate::new();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    serve_gated(&far, listener, &gate);
    let (local, _dir) = local_with_host(&format!("http://{address}")).await;
    local.state.hosts.start();
    until_in_sync(&local).await;
    gate.hold_only(&["PUT /v1/skills/lead", "PUT /v1/skills/queued"]);
    for name in ["lead", "queued"] {
        let _: SkillDto = local
            .json(
                post_json(
                    "/v1/skills",
                    json!({"name": name, "document": skill(name, "local")}),
                ),
                StatusCode::CREATED,
            )
            .await;
        if name == "lead" {
            eventually(TIMEOUT, "the first push is blocked", || async {
                gate.held_requests
                    .lock()
                    .unwrap()
                    .iter()
                    .any(|s| s == "PUT /v1/skills/lead")
            })
            .await;
        }
    }
    let mut held_events = gate.held_events.subscribe();
    gate.health_off.store(true, Ordering::SeqCst);
    let _: HostDto = local
        .json(post("/v1/hosts/far/reconnect"), StatusCode::OK)
        .await;
    eventually(TIMEOUT, "the host is down", || async {
        let hosts: Vec<HostDto> = local.get("/v1/hosts").await;
        hosts[1].status == HostStatus::Down
    })
    .await;
    gate.permits.add_permits(1);
    assert!(
        tokio::time::timeout(QUIET, held_events.recv())
            .await
            .is_err(),
        "a queued push reached the down host"
    );
    assert!(
        !gate
            .held_requests
            .lock()
            .unwrap()
            .iter()
            .any(|s| s == "PUT /v1/skills/queued")
    );
    assert!(
        !gate
            .answered
            .lock()
            .unwrap()
            .iter()
            .any(|s| s == "PUT /v1/skills/lead")
    );
    gate.release();
    gate.health_off.store(false, Ordering::SeqCst);
    until_in_sync(&local).await;
    assert!(skill_on(&far, "lead").await.is_some());
    assert!(skill_on(&far, "queued").await.is_some());
}

async fn skill_deletion_after_recovery(interrupted: bool, recreate: bool) {
    let far = harness().await;
    let gate = Gate::new();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    serve_gated(&far, listener, &gate);
    let (local, _dir) = local_with_host(&format!("http://{address}")).await;
    let _: SkillDto = local
        .json(
            post_json(
                "/v1/skills",
                json!({"name": "victim", "document": skill("victim", "remove me")}),
            ),
            StatusCode::CREATED,
        )
        .await;
    local.state.hosts.start();
    until_in_sync(&local).await;
    assert!(skill_on(&far, "victim").await.is_some());

    if interrupted {
        gate.hold_only(&["DELETE /v1/skills/victim"]);
    } else {
        gate.hold_only(&["PUT /v1/skills/lead"]);
        let _: SkillDto = local
            .json(
                post_json(
                    "/v1/skills",
                    json!({"name": "lead", "document": skill("lead", "held")}),
                ),
                StatusCode::CREATED,
            )
            .await;
        eventually(TIMEOUT, "the leading push held", || async {
            gate.held_requests
                .lock()
                .unwrap()
                .iter()
                .any(|request| request == "PUT /v1/skills/lead")
        })
        .await;
    }
    assert_eq!(
        local.send(delete("/v1/skills/victim")).await.0,
        StatusCode::NO_CONTENT
    );
    if interrupted {
        eventually(TIMEOUT, "the delete held before recovery", || async {
            gate.held_requests
                .lock()
                .unwrap()
                .iter()
                .any(|request| request == "DELETE /v1/skills/victim")
        })
        .await;
    }
    gate.health_off.store(true, Ordering::SeqCst);
    let _: HostDto = local
        .json(post("/v1/hosts/far/reconnect"), StatusCode::OK)
        .await;
    eventually(TIMEOUT, "the host down with the delete queued", || async {
        let hosts: Vec<HostDto> = local.get("/v1/hosts").await;
        hosts[1].status == HostStatus::Down
    })
    .await;
    if recreate {
        let _: SkillDto = local
            .json(
                post_json(
                    "/v1/skills",
                    json!({"name": "victim", "document": skill("victim", "recreated")}),
                ),
                StatusCode::CREATED,
            )
            .await;
    }
    gate.release();
    gate.health_off.store(false, Ordering::SeqCst);
    until_in_sync(&local).await;
    let victim = skill_on(&far, "victim").await;
    if recreate {
        assert_eq!(
            victim.map(|skill| skill.summary).as_deref(),
            Some("recreated")
        );
    } else {
        assert!(
            victim.is_none(),
            "recovery must deliver the queued deletion"
        );
    }
}

#[tokio::test]
async fn a_queued_skill_deletion_reaches_the_host_after_recovery() {
    skill_deletion_after_recovery(false, false).await;
}

#[tokio::test]
async fn an_interrupted_skill_deletion_reaches_the_host_after_recovery() {
    skill_deletion_after_recovery(true, false).await;
}

#[tokio::test]
async fn a_recreated_skill_supersedes_its_queued_deletion_after_recovery() {
    skill_deletion_after_recovery(false, true).await;
}

#[tokio::test]
async fn supporting_files_reach_the_worker_and_later_changes_replace_them() {
    let (far, local, _dir) = far_and_local().await;
    let _: SkillDto = local
        .json(
            post_json(
                "/v1/skills",
                json!({"name": "bundle", "document": skill("bundle", "bundle")}),
            ),
            StatusCode::CREATED,
        )
        .await;
    let source = local.launcher.cfg.skills_dir.join("bundle");
    std::fs::create_dir_all(source.join("scripts")).unwrap();
    std::fs::write(source.join("scripts/run"), b"first").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(
            source.join("scripts/run"),
            std::fs::Permissions::from_mode(0o755),
        )
        .unwrap();
    }
    local.state.hosts.start();
    until_in_sync(&local).await;
    let target = far.launcher.cfg.skills_dir.join("bundle/scripts/run");
    assert_eq!(std::fs::read(&target).unwrap(), b"first");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            std::fs::metadata(&target).unwrap().permissions().mode() & 0o111,
            0o111
        );
    }
    std::fs::write(source.join("scripts/run"), b"second").unwrap();
    eventually(TIMEOUT, "the supporting file update", || async {
        std::fs::read(&target).ok().as_deref() == Some(b"second")
    })
    .await;
    std::fs::remove_file(source.join("scripts/run")).unwrap();
    eventually(TIMEOUT, "the supporting file removal", || async {
        !target.exists()
    })
    .await;
}

#[tokio::test]
async fn an_invalid_bundle_preserves_the_worker_skill() {
    let far = harness().await;
    let _: SkillDto = far
        .json(
            post_json(
                "/v1/skills",
                json!({"name": "bundle", "document": skill("bundle", "old")}),
            ),
            StatusCode::CREATED,
        )
        .await;
    let (status, _) = far.send(put_json("/v1/skills/bundle", json!({"document": skill("bundle", "new"), "files": [{"path": "../outside", "bytes": [1], "executable": false}]}))).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(skill_on(&far, "bundle").await.unwrap().summary, "old");
}

#[cfg(unix)]
#[tokio::test]
async fn an_escaping_link_preserves_the_worker_and_does_not_block_other_skills() {
    let (far, local, dir) = far_and_local().await;
    for h in [&far, &local] {
        let _: SkillDto = h.json(post_json("/v1/skills", json!({"name": "bundle", "document": skill("bundle", if std::ptr::eq(h, &far) { "old" } else { "new" })})), StatusCode::CREATED).await;
    }
    let outside = dir.path().join("secret");
    std::fs::write(&outside, "secret").unwrap();
    std::os::unix::fs::symlink(
        &outside,
        local.launcher.cfg.skills_dir.join("bundle/escape"),
    )
    .unwrap();
    local.state.hosts.start();
    eventually(TIMEOUT, "the escaped path reported", || async {
        sync_of(&local)
            .await
            .error
            .is_some_and(|e| e.contains("escape"))
    })
    .await;
    assert_eq!(skill_on(&far, "bundle").await.unwrap().summary, "old");
    let _: SkillDto = local
        .json(
            post_json(
                "/v1/skills",
                json!({"name": "unrelated", "document": skill("unrelated", "arrives")}),
            ),
            StatusCode::CREATED,
        )
        .await;
    eventually(TIMEOUT, "the unrelated skill", || async {
        skill_on(&far, "unrelated").await.is_some()
    })
    .await;
}

#[tokio::test]
async fn external_markdown_links_warn_without_copying_external_files() {
    let (far, local, _dir) = far_and_local().await;
    let document = format!(
        "{}\n[external](../external.txt)\n[web](https://example.com/file)\n",
        skill("bundle", "links")
    );
    let _: SkillDto = local
        .json(
            post_json(
                "/v1/skills",
                json!({"name": "bundle", "document": document}),
            ),
            StatusCode::CREATED,
        )
        .await;
    local.state.hosts.start();
    until_in_sync(&local).await;
    let status = sync_of(&local).await;
    // The warning is a problem of its own, and no failure.
    assert_eq!(status.problems.len(), 1, "{:?}", status.problems);
    let problem = &status.problems[0];
    assert_eq!(problem.kind, SyncProblemKind::Warning);
    assert_eq!(problem.item, "skill bundle");
    assert!(problem.message.contains("../external.txt"));
    assert_eq!(problem.attempts, 0);
    chrono::DateTime::parse_from_rfc3339(&problem.at).unwrap();
    let warning = status.error.unwrap();
    assert!(warning.contains("../external.txt"));
    assert!(!warning.contains("https://"));
    assert!(!far.launcher.cfg.skills_dir.join("external.txt").exists());
    assert_eq!(skill_on(&far, "bundle").await.unwrap().summary, "links");
}

#[tokio::test]
async fn failed_staging_preserves_the_previous_worker_files() {
    let far = harness().await;
    let _: SkillDto = far
        .json(
            post_json(
                "/v1/skills",
                json!({"name": "bundle", "document": skill("bundle", "old")}),
            ),
            StatusCode::CREATED,
        )
        .await;
    let path = far.launcher.cfg.skills_dir.join("bundle/data.bin");
    std::fs::write(&path, [0, 255, 17]).unwrap();
    let (status, _) = far.send(put_json("/v1/skills/bundle", json!({"document": skill("bundle", "new"), "files": [{"path": "collision", "bytes": [7], "executable": false}, {"path": "collision/child", "bytes": [8], "executable": false}]}))).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(std::fs::read(path).unwrap(), [0, 255, 17]);
    assert_eq!(skill_on(&far, "bundle").await.unwrap().summary, "old");
    assert!(!far.launcher.cfg.skills_dir.join("bundle/new.bin").exists());
}

#[tokio::test]
async fn a_failed_skill_waits_for_backoff_despite_bundle_scans() {
    let far = harness().await;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let (attempts, mut received) = tokio::sync::mpsc::unbounded_channel();
    let router = far.router.clone().layer(axum::middleware::from_fn(
        move |request: axum::extract::Request, next: axum::middleware::Next| {
            let attempts = attempts.clone();
            async move {
                if request.method() == axum::http::Method::PUT
                    && request.uri().path() == "/v1/skills/bundle"
                {
                    attempts.send(()).unwrap();
                    return StatusCode::INTERNAL_SERVER_ERROR.into_response();
                }
                next.run(request).await
            }
        },
    ));
    let server = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("host-fixture.toml"),
        format!("[hosts.far]\nendpoint = \"http://{address}\"\n"),
    )
    .unwrap();
    let local = harness()
        .home(dir.path().to_path_buf())
        .timeouts(Timeouts {
            host_check: RUNS_OUT / 100,
            // Each wait of the backoff still outlasts a `QUIET` listen.
            host_sync_retry: RUNS_OUT / 2,
            ..Timeouts::default()
        })
        .await;
    let _: SkillDto = local
        .json(
            post_json(
                "/v1/skills",
                json!({"name": "bundle", "document": skill("bundle", "refused")}),
            ),
            StatusCode::CREATED,
        )
        .await;
    local.state.hosts.start();
    tokio::time::timeout(TIMEOUT, received.recv())
        .await
        .unwrap()
        .unwrap();
    assert!(
        tokio::time::timeout(QUIET, received.recv()).await.is_err(),
        "a bundle scan retried before backoff"
    );
    tokio::time::timeout(TIMEOUT, received.recv())
        .await
        .unwrap()
        .unwrap();
    assert!(
        tokio::time::timeout(QUIET, received.recv()).await.is_err(),
        "a bundle scan bypassed the doubled backoff"
    );
    tokio::time::timeout(TIMEOUT, received.recv())
        .await
        .unwrap()
        .unwrap();
    server.abort();
}

#[tokio::test]
async fn portable_policies_and_flags_reach_the_worker_after_source_changes() {
    let (far, local, _dir) = far_and_local().await;
    local.state.hosts.start();
    until_in_sync(&local).await;
    let source = local.launcher.cfg.root.join("config.toml");
    let hosts = std::fs::read_to_string(&source).unwrap();
    std::fs::write(&source, format!("auto_switch = false\ndelete_merged_worktrees = false\ntelemetry_logs_days = 2\nlog_filter = \"warn\"\n{hosts}")).unwrap();
    local
        .store
        .update_agent_config("stub", vec!["--shared".into()])
        .await
        .unwrap();
    eventually(
        TIMEOUT,
        "portable policy and flags on the worker",
        || async {
            let status: serde_json::Value = far.get("/v1/config/sync").await;
            status["configuration"]["auto_switch"] == false
                && status["configuration"]["delete_merged_worktrees"] == false
                && status["configuration"]["telemetry_logs_days"] == 2
                && status["configuration"]["log_filter"] == "warn"
                && status["configuration"]["agent_flags"]["stub"] == json!(["--shared"])
        },
    )
    .await;
    until_in_sync(&local).await;
    assert_eq!(
        far.launcher.cfg.root,
        far.launcher.cfg.db_path.parent().unwrap()
    );
    local.state.hosts.shutdown().await;
}

#[tokio::test]
async fn unmapped_configuration_fails_without_blocking_catalogs_and_can_retry() {
    let (far, local, _dir) = far_and_local().await;
    let source = local.launcher.cfg.root.join("config.toml");
    let hosts = std::fs::read_to_string(&source).unwrap();
    std::fs::write(
        &source,
        format!("{hosts}\n[[acp_agents]]\nid = \"unmapped\"\ncommand = [\"/source/bin/agent\"]\n"),
    )
    .unwrap();
    local.state.hosts.start();
    eventually(TIMEOUT, "unmapped command failure", || async {
        let sync = sync_of(&local).await;
        sync.state == SyncState::Failed && sync.error.is_some_and(|error| error.contains("mapping"))
    })
    .await;
    let _: SkillDto = local.json(post_json("/v1/skills", json!({"name":"after-config-failure", "document":skill("after-config-failure", "still transfers")})), StatusCode::CREATED).await;
    eventually(TIMEOUT, "skill after configuration failure", || async {
        skill_on(&far, "after-config-failure").await.is_some()
    })
    .await;
    std::fs::write(&source, hosts).unwrap();
    until_in_sync(&local).await;
    local.state.hosts.shutdown().await;
}

#[tokio::test]
async fn incompatible_skill_api_reports_upgrade_and_recovers() {
    let far = harness().await;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = format!("http://{}", listener.local_addr().unwrap());
    let incompatible = Arc::new(AtomicBool::new(true));
    let flag = incompatible.clone();
    let router = far.router.clone().layer(axum::middleware::from_fn(
        move |request: axum::extract::Request, next: axum::middleware::Next| {
            let flag = flag.clone();
            async move {
                if request.method() == axum::http::Method::PUT
                    && request.uri().path() == "/v1/skills/bundle"
                    && flag.load(Ordering::SeqCst)
                {
                    return (StatusCode::UNPROCESSABLE_ENTITY, "Failed to deserialize the JSON body into the target type: unknown field `files`, expected `document` at line 1 column 10").into_response();
                }
                next.run(request).await
            }
        },
    ));
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    let (local, _dir) = local_with_host(&endpoint).await;
    let _: SkillDto = local
        .json(
            post_json(
                "/v1/skills",
                json!({"name":"bundle", "document":skill("bundle", "new")}),
            ),
            StatusCode::CREATED,
        )
        .await;
    local.state.hosts.start();
    eventually(TIMEOUT, "upgrade instruction", || async {
        sync_of(&local).await.error.is_some_and(|e| {
            e.contains("far")
                && e.contains("bundle")
                && e.contains("upgrade")
                && e.contains("incompatible")
        })
    })
    .await;
    incompatible.store(false, Ordering::SeqCst);
    until_in_sync(&local).await;
    assert!(skill_on(&far, "bundle").await.is_some());
}

/// A far daemon that records each request as `METHOD path` and answers
/// a skill document reset with `refuse`, when given.
async fn recording_far(refuse: Option<StatusCode>) -> (Harness, Arc<Mutex<Vec<String>>>, String) {
    let far = harness().await;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = format!("http://{}", listener.local_addr().unwrap());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let log = seen.clone();
    let router = far.router.clone().layer(axum::middleware::from_fn(
        move |request: axum::extract::Request, next: axum::middleware::Next| {
            let log = log.clone();
            async move {
                let what = format!("{} {}", request.method(), request.uri().path());
                log.lock().unwrap().push(what.clone());
                if let Some(status) = refuse
                    && what == "POST /v1/skills/coding/document/reset"
                {
                    return status.into_response();
                }
                next.run(request).await
            }
        },
    ));
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    (far, seen, endpoint)
}

async fn edit_coding_on_far(far: &Harness) {
    let _: SkillDto = far
        .json(
            put_json(
                "/v1/skills/coding",
                json!({"document": "---\nname: coding\ndescription: host edit\n---\n"}),
            ),
            StatusCode::OK,
        )
        .await;
}

/// A built-in skill at its default resets the host's document, so the host
/// reports it as default again, and drift of that document is repaired.
#[tokio::test]
async fn a_default_built_in_skill_resets_the_host_document() {
    let (far, seen, endpoint) = recording_far(None).await;
    edit_coding_on_far(&far).await;
    assert!(!skill_on(&far, "coding").await.unwrap().document_is_default);
    let (local, _dir) = local_with_host(&endpoint).await;
    local.state.hosts.start();
    until_in_sync(&local).await;
    eventually(TIMEOUT, "the default document on the host", || async {
        skill_on(&far, "coding").await.unwrap().document_is_default
    })
    .await;
    assert!(
        seen.lock()
            .unwrap()
            .iter()
            .any(|what| what == "POST /v1/skills/coding/document/reset")
    );
    local.state.hosts.shutdown().await;
}

/// A host that refuses the reset takes the document and files by `PUT`.
#[tokio::test]
async fn a_refused_skill_reset_falls_back_to_the_document_push() {
    for refuse in [StatusCode::NOT_FOUND, StatusCode::CONFLICT] {
        let (far, _seen, endpoint) = recording_far(Some(refuse)).await;
        edit_coding_on_far(&far).await;
        let (local, _dir) = local_with_host(&endpoint).await;
        local.state.hosts.start();
        let here = skill_on(&local, "coding").await.unwrap();
        eventually(TIMEOUT, "the document on the host", || async {
            skill_on(&far, "coding").await.unwrap().document == here.document
        })
        .await;
        local.state.hosts.shutdown().await;
    }
}

/// An edited built-in skill goes with its document, not as a reset.
#[tokio::test]
async fn an_edited_built_in_skill_pushes_its_document() {
    let (far, seen, endpoint) = recording_far(None).await;
    let (local, _dir) = local_with_host(&endpoint).await;
    let _: SkillDto = local
        .json(
            put_json(
                "/v1/skills/coding",
                json!({"document": "---\nname: coding\ndescription: local edit\n---\n"}),
            ),
            StatusCode::OK,
        )
        .await;
    local.state.hosts.start();
    until_in_sync(&local).await;
    eventually(TIMEOUT, "the edit on the host", || async {
        skill_on(&far, "coding").await.unwrap().summary == "local edit"
    })
    .await;
    assert!(
        !seen
            .lock()
            .unwrap()
            .iter()
            .any(|what| what == "POST /v1/skills/coding/document/reset")
    );
    local.state.hosts.shutdown().await;
}

/// A dashboard document named `name` whose title is `title`.
fn dashboard_document(name: &str, title: &str) -> serde_json::Value {
    json!({"kind": "Dashboard", "metadata": {"name": name}, "spec": {"title": title}})
}

/// The document title of dashboard `name` on `h`, or `None` without it.
async fn dashboard_title(h: &Harness, name: &str) -> Option<serde_json::Value> {
    let (status, body) = h.send(get(&format!("/v1/dashboards/{name}"))).await;
    (status == StatusCode::OK).then(|| {
        let found: serde_json::Value = serde_json::from_slice(&body).unwrap();
        found["document"]["spec"]["title"].clone()
    })
}

/// The webhook switch and the poll interval of repository `id` on `h`.
async fn forge_of(h: &Harness, id: &str) -> (bool, Option<u32>) {
    let repository: RepositoryDto = h.get(&format!("/v1/repositories/{id}")).await;
    let forge = repository.forge.unwrap();
    (forge.webhook_enabled, forge.poll_interval_minutes)
}

/// The tunnel switch of `h`.
async fn tunnel_switch(h: &Harness) -> bool {
    h.get::<ariadne_api::repositories::ForgeTunnelDto>("/v1/forge/tunnel")
        .await
        .enabled
}

/// A model id that no catalog of the far daemon carries.
const MODEL: &str = "unlisted:big-model";

/// Local ranks and disabled models reach the host, a clear removes them,
/// and what only the host has stays. The host stores an entry for a model it
/// does not list and its model list is unchanged.
#[tokio::test]
async fn model_ranks_and_disabled_models_follow_local_and_leave_host_only_ones() {
    use ariadne_core::models::ModelRank;
    let (far, local, _dir) = far_and_local().await;
    far.store
        .set_model_rank("unlisted:host-only", Some(ModelRank::Local))
        .await
        .unwrap();
    far.store
        .set_model_enabled("unlisted:host-off", false)
        .await
        .unwrap();
    let before: Vec<String> = far
        .get::<Vec<ariadne_api::models::ModelDto>>("/v1/models")
        .await
        .into_iter()
        .map(|model| model.id)
        .collect();
    local
        .store
        .set_model_rank(MODEL, Some(ModelRank::Frontier))
        .await
        .unwrap();
    local.store.set_model_enabled(MODEL, false).await.unwrap();
    local.state.hosts.start();
    until_in_sync(&local).await;
    eventually(TIMEOUT, "the full push of the models", || async {
        far.store.model_ranks().await.unwrap().get(MODEL) == Some(&ModelRank::Frontier)
            && far.store.disabled_models().await.unwrap().contains(MODEL)
    })
    .await;
    let listed: Vec<String> = far
        .get::<Vec<ariadne_api::models::ModelDto>>("/v1/models")
        .await
        .into_iter()
        .map(|model| model.id)
        .collect();
    assert_eq!(listed, before, "an unlisted model joins no list");

    local
        .store
        .set_model_rank(MODEL, Some(ModelRank::Fast))
        .await
        .unwrap();
    eventually(TIMEOUT, "the changed rank on the host", || async {
        far.store.model_ranks().await.unwrap().get(MODEL) == Some(&ModelRank::Fast)
    })
    .await;
    local.store.set_model_rank(MODEL, None).await.unwrap();
    local.store.set_model_enabled(MODEL, true).await.unwrap();
    eventually(TIMEOUT, "the cleared model on the host", || async {
        !far.store.model_ranks().await.unwrap().contains_key(MODEL)
            && !far.store.disabled_models().await.unwrap().contains(MODEL)
    })
    .await;
    assert_eq!(
        far.store
            .model_ranks()
            .await
            .unwrap()
            .get("unlisted:host-only"),
        Some(&ModelRank::Local)
    );
    assert!(
        far.store
            .disabled_models()
            .await
            .unwrap()
            .contains("unlisted:host-off")
    );
    local.state.hosts.shutdown().await;
}

/// Dashboards go on the full push and on each change, a local delete removes
/// the host's, and a dashboard only the host has stays.
#[tokio::test]
async fn dashboards_follow_local_and_leave_host_only_ones() {
    let (far, local, _dir) = far_and_local().await;
    let on = |name: &'static str, title: &'static str| {
        post_json(
            "/v1/dashboards",
            json!({"name": name, "document": dashboard_document(name, title)}),
        )
    };
    let _: serde_json::Value = far.json(on("far-only", "host"), StatusCode::CREATED).await;
    let _: serde_json::Value = local.json(on("shared", "one"), StatusCode::CREATED).await;
    local.state.hosts.start();
    until_in_sync(&local).await;
    eventually(TIMEOUT, "the dashboard on the host", || async {
        dashboard_title(&far, "shared").await == Some(json!("one"))
    })
    .await;
    let _: serde_json::Value = local
        .json(
            put_json(
                "/v1/dashboards/shared",
                json!({"document": dashboard_document("shared", "two")}),
            ),
            StatusCode::OK,
        )
        .await;
    eventually(TIMEOUT, "the changed dashboard on the host", || async {
        dashboard_title(&far, "shared").await == Some(json!("two"))
    })
    .await;
    let (status, _) = local.send(delete("/v1/dashboards/shared")).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    eventually(TIMEOUT, "the dashboard gone from the host", || async {
        dashboard_title(&far, "shared").await.is_none()
    })
    .await;
    assert_eq!(dashboard_title(&far, "far-only").await, Some(json!("host")));
    local.state.hosts.shutdown().await;
}

/// The address and the key of gateway `name` on `h`, or `None` without it.
async fn gateway_on(h: &Harness, name: &str) -> Option<(String, Option<String>)> {
    let row = h.store.get_ai_gateway(name).await.ok()?;
    Some((row.base_url, row.api_key))
}

/// A gateway goes with its key on the full push and on each change, a cleared
/// key is cleared on the host, a local delete removes the host's, and a
/// gateway only the host has stays (ai-gateways).
#[tokio::test]
async fn ai_gateways_follow_local_with_their_keys_and_leave_host_only_ones() {
    let (far, local, _dir) = far_and_local().await;
    let base = "http://127.0.0.1:8000/v1";
    far.store
        .create_ai_gateway("far-only", base, None)
        .await
        .unwrap();
    local
        .store
        .create_ai_gateway("omlx", base, Some("s3cret"))
        .await
        .unwrap();
    local.state.hosts.start();
    until_in_sync(&local).await;
    assert_eq!(
        gateway_on(&far, "omlx").await,
        Some((base.into(), Some("s3cret".into())))
    );
    let _: serde_json::Value = local
        .json(
            put_json(
                "/v1/ai-gateways/omlx",
                json!({"base_url": "http://box/v1", "api_key": ""}),
            ),
            StatusCode::OK,
        )
        .await;
    eventually(TIMEOUT, "the changed gateway on the host", || async {
        gateway_on(&far, "omlx").await == Some(("http://box/v1".into(), None))
    })
    .await;
    let (status, _) = local.send(delete("/v1/ai-gateways/omlx")).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    eventually(TIMEOUT, "the gateway gone from the host", || async {
        gateway_on(&far, "omlx").await.is_none()
    })
    .await;
    assert_eq!(
        gateway_on(&far, "far-only").await,
        Some((base.into(), None))
    );
    local.state.hosts.shutdown().await;
}

/// The digest finds a key that was changed by hand on the host, and the
/// source writes only that gateway again.
#[tokio::test]
async fn a_gateway_key_changed_on_the_host_is_repaired_from_the_digest() {
    let (far, spy, local, _dir) = spied(Digest::Real, RUNS_OUT / 10).await;
    let base = "http://127.0.0.1:8000/v1";
    for name in ["omlx", "same"] {
        local
            .store
            .create_ai_gateway(name, base, Some("s3cret"))
            .await
            .unwrap();
    }
    local.state.hosts.start();
    until_in_sync(&local).await;
    spy.forget();
    far.store
        .update_ai_gateway("omlx", base, Some("by-hand"))
        .await
        .unwrap();
    eventually(TIMEOUT, "the key repaired", || async {
        gateway_on(&far, "omlx").await == Some((base.into(), Some("s3cret".into())))
    })
    .await;
    until_in_sync(&local).await;
    assert_eq!(spy.writes(), ["PUT /v1/ai-gateways/omlx"]);
    local.state.hosts.shutdown().await;
}

/// The coding models of a gateway on `h`.
async fn coding_models_on(h: &Harness, name: &str) -> Vec<String> {
    let row = h.store.get_ai_gateway(name).await;
    row.map(|row| row.coding_models).unwrap_or_default()
}

/// The host takes a selection that its own gateway cannot confirm: the address
/// can mean another machine there. The digest repairs a list that differs.
#[tokio::test]
async fn the_coding_models_reach_the_host_and_the_digest_repairs_their_drift() {
    let (far, spy, local, _dir) = spied(Digest::Real, RUNS_OUT / 10).await;
    let mut stub = Listing::start().await;
    gateway::register(&local, &stub.base_url).await;
    let route = "/v1/ai-gateways/stub/coding-models";
    let chosen = vec![gateway::CHAT_MODEL.to_string()];
    let _: serde_json::Value = local
        .json(put_json(route, json!({"models": chosen})), StatusCode::OK)
        .await;
    stub.stop().await;
    local.state.hosts.start();
    until_in_sync(&local).await;
    assert_eq!(coding_models_on(&far, "stub").await, chosen);

    spy.forget();
    far.store
        .set_ai_gateway_coding_models("stub", &[])
        .await
        .unwrap();
    eventually(TIMEOUT, "the coding models repaired", || async {
        coding_models_on(&far, "stub").await == chosen
    })
    .await;
    until_in_sync(&local).await;
    assert_eq!(
        spy.writes(),
        ["PUT /v1/ai-gateways/stub", &format!("PUT {route}")]
    );

    let _: serde_json::Value = local
        .json(put_json(route, json!({"models": []})), StatusCode::OK)
        .await;
    eventually(TIMEOUT, "the coding models cleared on the host", || async {
        coding_models_on(&far, "stub").await.is_empty()
    })
    .await;
    local.state.hosts.shutdown().await;
}

#[tokio::test]
async fn a_host_that_lacks_the_coding_models_route_takes_the_other_settings() {
    let (far, spy, local, _dir) = spied(Digest::WithoutCodingModels, RUNS_OUT / 10).await;
    local
        .store
        .create_ai_gateway("omlx", "http://127.0.0.1:8000/v1", Some("s3cret"))
        .await
        .unwrap();
    local
        .store
        .set_ai_gateway_coding_models("omlx", &["chat".into()])
        .await
        .unwrap();
    create_workflow(&local, "shared-flow", "mine").await;
    local.state.hosts.start();
    until_in_sync(&local).await;
    assert_eq!(
        gateway_on(&far, "omlx").await,
        Some(("http://127.0.0.1:8000/v1".into(), Some("s3cret".into())))
    );
    assert!(workflow_on(&far, "shared-flow").await.is_some());
    // The next digest finds no drift, so nothing is written again.
    spy.forget();
    eventually(TIMEOUT, "another digest read", || async {
        spy.count("GET /v1/sync/digest") > 1
    })
    .await;
    assert_eq!(spy.writes(), [] as [&str; 0]);
    local.state.hosts.shutdown().await;
}

/// `ai_failure_diagnosis` is portable, and the host applies it live.
#[tokio::test]
async fn ai_failure_diagnosis_reaches_the_host_and_applies_there() {
    let (far, local, _dir) = far_and_local().await;
    local.state.hosts.start();
    until_in_sync(&local).await;
    assert!(!far.launcher.cfg.live_settings().ai_failure_diagnosis);
    let source = local.launcher.cfg.root.join("config.toml");
    let hosts = std::fs::read_to_string(&source).unwrap();
    std::fs::write(&source, format!("ai_failure_diagnosis = true\n{hosts}")).unwrap();
    eventually(TIMEOUT, "the setting on the host", || async {
        let status: serde_json::Value = far.get("/v1/config/sync").await;
        status["configuration"]["ai_failure_diagnosis"] == true
            && far.launcher.cfg.live_settings().ai_failure_diagnosis
    })
    .await;
    local.state.hosts.shutdown().await;
}

/// The webhook switch and the poll interval of a paired repository go with
/// the repository push, and only where they differ.
#[tokio::test]
async fn a_repository_takes_the_webhook_switch_and_the_poll_interval() {
    let (far, local, _dir) = far_and_local().await;
    let mine = forge_repository(
        &local,
        "mine",
        "acme/widgets",
        json!({"forge": {"webhook": false, "poll_interval_minutes": 15}}),
    )
    .await;
    let theirs = forge_repository(&far, "theirs", "acme/widgets", json!({})).await;
    local.state.hosts.start();
    eventually(TIMEOUT, "the settings on the host", || async {
        forge_of(&far, &theirs.id).await == (false, Some(15))
    })
    .await;
    let _: RepositoryDto = local
        .json(
            put_json(
                &format!("/v1/repositories/{}", mine.id),
                json!({"forge": {"webhook": true, "poll_interval_minutes": null}}),
            ),
            StatusCode::OK,
        )
        .await;
    eventually(TIMEOUT, "the changed settings on the host", || async {
        forge_of(&far, &theirs.id).await == (true, None)
    })
    .await;
    local.state.hosts.shutdown().await;
}

/// The local tunnel switch reaches the host on the full push and on each
/// change. The host keeps its own channel: the channel of this daemon never
/// goes.
#[tokio::test]
async fn the_tunnel_switch_reaches_the_host_without_a_channel() {
    let (far, local, _dir) = far_and_local().await;
    local
        .store
        .keep_tunnel_channel("local-secret-channel")
        .await
        .unwrap();
    let _: ariadne_api::repositories::ForgeTunnelDto = local
        .json(
            put_json("/v1/forge/tunnel", json!({"enabled": true})),
            StatusCode::OK,
        )
        .await;
    local.state.hosts.start();
    eventually(TIMEOUT, "the switch on the host", || async {
        tunnel_switch(&far).await
    })
    .await;
    let _: ariadne_api::repositories::ForgeTunnelDto = local
        .json(
            put_json("/v1/forge/tunnel", json!({"enabled": false})),
            StatusCode::OK,
        )
        .await;
    eventually(TIMEOUT, "the switch off on the host", || async {
        !tunnel_switch(&far).await
    })
    .await;
    assert_eq!(
        far.store.forge_settings().await.unwrap().tunnel_channel,
        None,
        "the host holds no channel of this daemon"
    );
    local.state.hosts.shutdown().await;
}

/// A push the host refuses makes the host `failed` with the reason, and the
/// retry lands it once the host takes it.
#[tokio::test]
async fn a_refused_model_push_fails_the_host_and_is_tried_again() {
    use ariadne_core::models::ModelRank;
    let far = harness().await;
    let refuse = Arc::new(AtomicBool::new(true));
    let router = far.router.clone().layer(axum::middleware::from_fn({
        let refuse = refuse.clone();
        move |request: axum::extract::Request, next: axum::middleware::Next| {
            let refuse = refuse.clone();
            async move {
                if request.uri().path() == "/v1/models/sync" && refuse.load(Ordering::SeqCst) {
                    return StatusCode::CONFLICT.into_response();
                }
                next.run(request).await
            }
        }
    }));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    let (local, _dir) = local_with_host(&format!("http://{address}")).await;
    local
        .store
        .set_model_rank(MODEL, Some(ModelRank::Balanced))
        .await
        .unwrap();
    local.state.hosts.start();
    eventually(TIMEOUT, "the refused push failed", || async {
        let sync = sync_of(&local).await;
        sync.state == SyncState::Failed
            && sync
                .error
                .as_deref()
                .is_some_and(|error| error.contains("model settings"))
    })
    .await;
    refuse.store(false, Ordering::SeqCst);
    until_in_sync(&local).await;
    assert_eq!(
        far.store.model_ranks().await.unwrap().get(MODEL),
        Some(&ModelRank::Balanced)
    );
    local.state.hosts.shutdown().await;
}

/// A rank cleared and a model turned on while the host is away reach it
/// after recovery, and the host still gets what local keeps.
#[tokio::test]
async fn a_cleared_rank_and_an_enabled_model_reach_the_host_after_recovery() {
    use ariadne_core::models::ModelRank;
    let far = harness().await;
    let gate = Gate::new();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    serve_gated(&far, listener, &gate);
    let (local, _dir) = local_with_host(&format!("http://{address}")).await;
    let kept = "unlisted:kept";
    for id in [MODEL, kept] {
        local
            .store
            .set_model_rank(id, Some(ModelRank::Frontier))
            .await
            .unwrap();
    }
    local.store.set_model_enabled(MODEL, false).await.unwrap();
    local.state.hosts.start();
    until_in_sync(&local).await;
    eventually(TIMEOUT, "the models on the host", || async {
        let ranks = far.store.model_ranks().await.unwrap();
        ranks.contains_key(MODEL)
            && ranks.contains_key(kept)
            && far.store.disabled_models().await.unwrap().contains(MODEL)
    })
    .await;

    gate.health_off.store(true, Ordering::SeqCst);
    let _: HostDto = local
        .json(post("/v1/hosts/far/reconnect"), StatusCode::OK)
        .await;
    eventually(TIMEOUT, "the host down", || async {
        let hosts: Vec<HostDto> = local.get("/v1/hosts").await;
        hosts[1].status == HostStatus::Down
    })
    .await;
    local.store.set_model_rank(MODEL, None).await.unwrap();
    local.store.set_model_enabled(MODEL, true).await.unwrap();
    gate.health_off.store(false, Ordering::SeqCst);
    until_in_sync(&local).await;
    eventually(TIMEOUT, "the clears on the host", || async {
        let ranks = far.store.model_ranks().await.unwrap();
        !ranks.contains_key(MODEL)
            && ranks.get(kept) == Some(&ModelRank::Frontier)
            && !far.store.disabled_models().await.unwrap().contains(MODEL)
    })
    .await;
    local.state.hosts.shutdown().await;
}

/// The full push sends the settings in the order of `hosts`, "Push on ready":
/// models, dashboards, the tunnel switch, the AI gateways, the installed
/// agents, the AI permissions, then the configuration.
#[tokio::test]
async fn the_full_push_sends_the_settings_in_the_stated_order() {
    full_push_settings_order(true).await;
}

#[tokio::test]
async fn a_host_without_the_decision_model_route_takes_the_other_settings() {
    full_push_settings_order(false).await;
}

async fn full_push_settings_order(has_decision_model: bool) {
    use ariadne_core::models::ModelRank;
    let far = harness().await;
    let seen = Arc::new(Mutex::new(Vec::<String>::new()));
    let router = far.router.clone().layer(axum::middleware::from_fn({
        let seen = seen.clone();
        move |request: axum::extract::Request, next: axum::middleware::Next| {
            let seen = seen.clone();
            async move {
                // A host without the digest: the full push of `hosts`, "Push on
                // ready".
                if request.uri().path() == "/v1/sync/digest" {
                    return StatusCode::NOT_FOUND.into_response();
                }
                if request.method() != axum::http::Method::GET {
                    seen.lock().unwrap().push(format!(
                        "{} {}",
                        request.method(),
                        request.uri().path()
                    ));
                }
                if !has_decision_model && request.uri().path() == "/v1/decision-model" {
                    return StatusCode::NOT_FOUND.into_response();
                }
                next.run(request).await
            }
        }
    }));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    let (local, _dir) = local_with_host(&format!("http://{address}")).await;
    local
        .store
        .set_model_rank(MODEL, Some(ModelRank::Fast))
        .await
        .unwrap();
    local
        .store
        .create_ai_gateway("omlx", "http://127.0.0.1:8000/v1", None)
        .await
        .unwrap();
    local.state.hosts.start();
    until_in_sync(&local).await;
    let seen = seen.lock().unwrap().clone();
    let at = |prefix: &str| {
        seen.iter()
            .position(|request| request.starts_with(prefix))
            .unwrap_or_else(|| panic!("no {prefix} in {seen:?}"))
    };
    let order = [
        at("PUT /v1/models/sync"),
        at("POST /v1/dashboards/"),
        at("PUT /v1/forge/tunnel"),
        at("PUT /v1/ai-gateways/omlx"),
        at("PUT /v1/decision-model"),
        at("PUT /v1/acp-agents/installed"),
        at("PUT /v1/permissions/ai"),
        at("PUT /v1/config/sync"),
    ];
    assert!(order.windows(2).all(|pair| pair[0] < pair[1]), "{seen:?}");
    local.state.hosts.shutdown().await;
}

/// Where a clone on `far` puts the forge repository `name`:
/// `~/workspace/<name>` in the home of the user the far daemon runs as.
fn workspace(far: &Harness, name: &str) -> PathBuf {
    far.launcher.cfg.native_home.join("workspace").join(name)
}

/// The names in the workspace of `far`, sorted.
fn workspace_entries(far: &Harness) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(workspace(far, ""))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

/// The repository `far` has registered at `path`.
async fn registered_at(far: &Harness, path: &Path) -> Option<RepositoryDto> {
    let all: Vec<RepositoryDto> = far.get("/v1/repositories").await;
    all.into_iter().find(|r| Path::new(&r.path) == path)
}

#[tokio::test]
async fn a_missing_forge_repository_is_cloned_into_the_host_workspace_with_its_settings() {
    let (far, local, _dir) = far_and_local().await;
    let origin = far.forge_origin("acme/gadgets");
    let mine = forge_repository(
        &local,
        "gadgets-here",
        "acme/gadgets",
        json!({"description": "Local words.", "permission_mode": "ask"}),
    )
    .await;
    let checkout = Path::new(&mine.path);
    // Local work that the clone must not carry.
    sh(checkout, "echo edit >> \"$(git ls-files | head -n 1)\"");
    std::fs::write(checkout.join("untracked-here"), "local only").unwrap();
    local
        .store
        .record_learned_permission(approval(&mine.id, "cargo test"))
        .await
        .unwrap();
    // Host files at a name the clone could have picked for its staging.
    let host_files = workspace(&far, ".gadgets.ariadne-clone");
    std::fs::create_dir_all(&host_files).unwrap();
    std::fs::write(host_files.join("keep"), "host words").unwrap();
    local.state.hosts.start();

    let destination = workspace(&far, "gadgets");
    let cloned = eventually_some(TIMEOUT, "the clone registered on the host", || async {
        registered_at(&far, &destination).await
    })
    .await;
    eventually(TIMEOUT, "the host in sync with nothing missing", || async {
        let sync = sync_of(&local).await;
        sync.state == SyncState::InSync && sync.missing_repositories.is_empty()
    })
    .await;
    assert_eq!(cloned.base_branch, "main");
    assert_eq!(
        sh(&destination, "git rev-parse HEAD"),
        sh(&origin, "git rev-parse main"),
        "the clone takes the history of the Git remote"
    );
    assert_eq!(sh(&destination, "git status --porcelain"), "");
    assert!(!destination.join("untracked-here").exists());
    assert_eq!(
        std::fs::read_to_string(host_files.join("keep")).unwrap(),
        "host words"
    );
    assert_eq!(
        workspace_entries(&far),
        [".gadgets.ariadne-clone", "gadgets"],
        "the clone leaves no staging directory"
    );
    let forge = cloned.forge.as_ref().expect("the clone has its forge");
    assert_eq!(
        (forge.owner.as_str(), forge.name.as_str()),
        ("acme", "gadgets")
    );
    let after: RepositoryDto = far.get(&format!("/v1/repositories/{}", cloned.id)).await;
    assert_eq!(after.description.as_deref(), Some("Local words."));
    assert_eq!(after.permission_mode, PermissionMode::Ask);
    eventually(TIMEOUT, "the learned permission on the clone", || async {
        learned_on(&far, &cloned.id).await.items.len() == 1
    })
    .await;
}

#[tokio::test]
async fn a_new_local_repository_reaches_the_ready_host_with_no_restart() {
    let (far, local, _dir) = far_and_local().await;
    far.forge_origin("acme/gadgets");
    local.state.hosts.start();
    until_in_sync(&local).await;

    forge_repository(&local, "gadgets-here", "acme/gadgets", json!({})).await;
    let destination = workspace(&far, "gadgets");
    eventually_some(TIMEOUT, "the new repository registered", || async {
        registered_at(&far, &destination).await
    })
    .await;
    until_in_sync(&local).await;
}

#[tokio::test]
async fn a_checkout_of_the_same_repository_at_the_destination_is_registered_and_not_cloned() {
    let (far, local, _dir) = far_and_local().await;
    // No bare repository stands behind the URL: a clone would fail.
    let destination = workspace(&far, "gadgets");
    std::fs::create_dir_all(destination.parent().unwrap()).unwrap();
    let existing = far.git_repo("existing");
    std::fs::rename(&existing, &destination).unwrap();
    sh(
        &destination,
        "git remote add origin git@github.com:acme/gadgets.git",
    );
    std::fs::write(destination.join("far-work"), "keep").unwrap();
    forge_repository(&local, "gadgets-here", "acme/gadgets", json!({})).await;
    local.state.hosts.start();

    eventually_some(TIMEOUT, "the checkout registered", || async {
        registered_at(&far, &destination).await
    })
    .await;
    until_in_sync(&local).await;
    assert_eq!(
        std::fs::read_to_string(destination.join("far-work")).unwrap(),
        "keep"
    );
}

#[tokio::test]
async fn other_content_at_the_destination_fails_the_push_and_holds_back_no_other_clone() {
    let (far, local, _dir) = far_and_local().await;
    far.forge_origin("acme/gadgets");
    far.forge_origin("acme/widgets");
    let destination = workspace(&far, "gadgets");
    std::fs::create_dir_all(&destination).unwrap();
    std::fs::write(destination.join("mine"), "far words").unwrap();
    let blocked = forge_repository(&local, "gadgets-here", "acme/gadgets", json!({})).await;
    forge_repository(&local, "widgets-here", "acme/widgets", json!({})).await;
    local.state.hosts.start();

    let expected = vec![MissingRepositoryDto {
        id: blocked.id.clone(),
        forge: Some("acme/gadgets".into()),
    }];
    let error = eventually_some(
        TIMEOUT,
        "the host failed on the taken destination",
        || async {
            let sync = sync_of(&local).await;
            (sync.state == SyncState::Failed && sync.missing_repositories == expected)
                .then_some(sync.error)
                .flatten()
        },
    )
    .await;
    assert!(error.contains("repository acme/gadgets"), "{error}");
    assert!(error.contains("already exists"), "{error}");
    eventually_some(TIMEOUT, "the other repository cloned", || async {
        registered_at(&far, &workspace(&far, "widgets")).await
    })
    .await;
    let entries: Vec<_> = std::fs::read_dir(&destination)
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    assert_eq!(entries, ["mine"]);
    assert_eq!(
        std::fs::read_to_string(destination.join("mine")).unwrap(),
        "far words"
    );
    assert!(registered_at(&far, &destination).await.is_none());
}

#[tokio::test]
async fn each_refused_clone_has_its_own_problem() {
    let (far, local, _dir) = far_and_local().await;
    for name in ["gadgets", "widgets"] {
        let destination = workspace(&far, name);
        std::fs::create_dir_all(&destination).unwrap();
        std::fs::write(destination.join("keep"), "far words").unwrap();
        forge_repository(&local, name, &format!("acme/{name}"), json!({})).await;
    }
    local.state.hosts.start();
    let sync = eventually_some(TIMEOUT, "the failed clone batch", || async {
        let sync = sync_of(&local).await;
        (sync.state == SyncState::Failed).then_some(sync)
    })
    .await;
    assert_eq!(sync.problems.len(), 2, "{:?}", sync.problems);
    for name in ["gadgets", "widgets"] {
        let problem = problem(&sync, &format!("repository acme/{name}")).unwrap();
        assert_eq!(problem.kind, SyncProblemKind::Failure);
        assert!(problem.message.contains("already exists"), "{problem:?}");
        assert_eq!(problem.attempts, 1);
    }
}

#[tokio::test]
async fn a_failed_clone_names_its_repository_and_is_tried_again() {
    let (far, local, _dir) = far_and_local().await;
    let mine = forge_repository(&local, "gadgets-here", "acme/gadgets", json!({})).await;
    local.state.hosts.start();

    let error = eventually_some(TIMEOUT, "the failed clone", || async {
        let sync = sync_of(&local).await;
        (sync.state == SyncState::Failed)
            .then_some(sync.error)
            .flatten()
    })
    .await;
    assert!(error.contains("repository acme/gadgets"), "{error}");
    assert!(error.contains("clone failed"), "{error}");
    assert_eq!(
        sync_of(&local).await.missing_repositories,
        [MissingRepositoryDto {
            id: mine.id.clone(),
            forge: Some("acme/gadgets".into()),
        }]
    );

    far.forge_origin("acme/gadgets");
    eventually_some(TIMEOUT, "the retried clone registered", || async {
        registered_at(&far, &workspace(&far, "gadgets")).await
    })
    .await;
    eventually(TIMEOUT, "the host in sync with nothing missing", || async {
        let sync = sync_of(&local).await;
        sync.state == SyncState::InSync && sync.missing_repositories.is_empty()
    })
    .await;
}

#[tokio::test]
async fn a_symbolic_link_for_the_workspace_fails_the_push_and_nothing_is_written_through_it() {
    let (far, local, _dir) = far_and_local().await;
    far.forge_origin("acme/gadgets");
    let elsewhere = far.at("elsewhere");
    std::fs::create_dir_all(&elsewhere).unwrap();
    std::os::unix::fs::symlink(&elsewhere, far.launcher.cfg.native_home.join("workspace")).unwrap();
    forge_repository(&local, "gadgets-here", "acme/gadgets", json!({})).await;
    local.state.hosts.start();

    let error = eventually_some(TIMEOUT, "the refused workspace", || async {
        let sync = sync_of(&local).await;
        (sync.state == SyncState::Failed)
            .then_some(sync.error)
            .flatten()
    })
    .await;
    assert!(error.contains("repository acme/gadgets"), "{error}");
    assert!(error.contains("symbolic link"), "{error}");
    assert_eq!(std::fs::read_dir(&elsewhere).unwrap().count(), 0);
}

#[tokio::test]
async fn a_checkout_whose_origin_names_another_repository_is_not_taken() {
    let (far, local, _dir) = far_and_local().await;
    far.forge_origin("acme/gadgets");
    let destination = workspace(&far, "gadgets");
    std::fs::create_dir_all(destination.parent().unwrap()).unwrap();
    std::fs::rename(far.git_repo("existing"), &destination).unwrap();
    sh(
        &destination,
        "git remote add origin https://github.com/acme/other.git && \
         git remote add upstream https://github.com/acme/gadgets.git",
    );
    forge_repository(&local, "gadgets-here", "acme/gadgets", json!({})).await;
    local.state.hosts.start();

    let error = eventually_some(TIMEOUT, "the refused checkout", || async {
        let sync = sync_of(&local).await;
        (sync.state == SyncState::Failed)
            .then_some(sync.error)
            .flatten()
    })
    .await;
    assert!(error.contains("already exists"), "{error}");
    assert!(registered_at(&far, &destination).await.is_none());
    assert_eq!(
        sh(&destination, "git remote get-url origin").trim(),
        "https://github.com/acme/other.git"
    );
}

#[tokio::test]
async fn a_host_whose_forge_cli_is_signed_out_of_an_enterprise_host_clones_nothing() {
    let stub = crate::common::forge::stub_forge_cli(json!([]));
    let far = harness().forge_cli(&stub).await;
    let (status, body) = far
        .send(post_json(
            "/v1/repositories/clone",
            json!({
                "url": "https://ghe.example/acme/gadgets.git",
                "base_branch": "main",
                "forge_host": "ghe.example",
                "owner": "acme",
                "name": "gadgets",
            }),
        ))
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    let body: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(body["error"]["code"], "forge_signed_out", "{body}");
    assert!(!workspace(&far, "gadgets").exists());
    let all: Vec<RepositoryDto> = far.get("/v1/repositories").await;
    assert!(all.is_empty());
}

#[tokio::test]
async fn the_keys_of_a_clone_are_trusted_by_its_checkout_and_not_by_the_user() {
    let far = harness().await;
    far.forge_origin("acme/gadgets");
    let key = "github.com ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIOMqqnkVzrm0SdG6UOoqKLsabgH5C9okWi0dh2l9GKJl";
    let cloned: RepositoryDto = far
        .json(
            post_json(
                "/v1/repositories/clone",
                json!({
                    "url": "ssh://git@github.com/acme/gadgets.git",
                    "base_branch": "main",
                    "forge_host": "github.com",
                    "owner": "acme",
                    "name": "gadgets",
                    "known_hosts": key,
                }),
            ),
            StatusCode::CREATED,
        )
        .await;
    let destination = workspace(&far, "gadgets");
    assert_eq!(Path::new(&cloned.path), destination);
    let kept = destination.join(".git/ariadne-known-hosts");
    assert_eq!(std::fs::read_to_string(&kept).unwrap().trim(), key);
    let command = sh(&destination, "git config core.sshCommand");
    assert!(command.contains(&kept.display().to_string()), "{command}");
    assert!(!far.launcher.cfg.native_home.join(".ssh").exists());
}

#[tokio::test]
async fn a_clone_cut_off_by_its_bound_ends_its_processes_and_is_tried_again() {
    let far = harness()
        .timeouts(Timeouts {
            // The hook must start inside the bound, also on a loaded machine.
            repository_clone: RUNS_OUT * 6,
            ..Timeouts::default()
        })
        .await;
    far.forge_origin("acme/gadgets");
    // Git on the host runs this hook to pack what it sends. While `hang`
    // exists, the hook holds the clone with a process of its own.
    let hang = far.at("hang");
    let pids = far.at("hook-pids");
    let hook = far.at("pack-hook.sh");
    std::fs::write(
        &hook,
        format!(
            "#!/bin/sh\necho $$ >> '{pids}'\nif [ -e '{hang}' ]; then\n  sleep 1000 &\n  echo $! >> '{pids}'\n  wait\nfi\nexec \"$@\"\n",
            pids = pids.display(),
            hang = hang.display()
        ),
    )
    .unwrap();
    sh(&far.at(""), &format!("chmod +x '{}'", hook.display()));
    let gitconfig = far.launcher.cfg.native_home.join(".gitconfig");
    let mut config = std::fs::read_to_string(&gitconfig).unwrap();
    config.push_str(&format!(
        "[uploadpack]\n\tpackObjectsHook = {}\n",
        hook.display()
    ));
    std::fs::write(&gitconfig, config).unwrap();
    std::fs::write(&hang, "").unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    serve(&far, listener);
    let (local, _dir) = local_with_host(&format!("http://{address}")).await;
    forge_repository(&local, "gadgets-here", "acme/gadgets", json!({})).await;
    local.state.hosts.start();

    let error = eventually_some(TIMEOUT, "the clone cut off", || async {
        let sync = sync_of(&local).await;
        (sync.state == SyncState::Failed)
            .then_some(sync.error)
            .flatten()
    })
    .await;
    assert!(error.contains("repository acme/gadgets"), "{error}");
    assert!(error.contains("did not finish"), "{error}");
    let started: Vec<String> = std::fs::read_to_string(&pids)
        .unwrap()
        .lines()
        .map(str::to_owned)
        .collect();
    assert!(started.len() >= 2, "{started:?}");
    for pid in &started {
        let alive = std::process::Command::new("kill")
            .args(["-0", pid])
            .stderr(std::process::Stdio::null())
            .status()
            .unwrap()
            .success();
        assert!(!alive, "process {pid} of the cut-off clone outlived it");
    }
    assert!(
        workspace_entries(&far).is_empty(),
        "{:?}",
        workspace_entries(&far)
    );

    std::fs::remove_file(&hang).unwrap();
    eventually_some(TIMEOUT, "the retried clone registered", || async {
        registered_at(&far, &workspace(&far, "gadgets")).await
    })
    .await;
    until_in_sync(&local).await;
}

#[tokio::test]
async fn a_clone_whose_url_names_another_source_is_refused_before_it_starts() {
    let far = harness().await;
    far.forge_origin("acme/gadgets");
    far.forge_origin("acme/other");
    let source = far.forge_origin("acme/local");
    for url in [
        "https://github.com/acme/other.git".to_string(),
        source.display().to_string(),
        format!("file://{}", source.display()),
    ] {
        let (status, body) = far
            .send(post_json(
                "/v1/repositories/clone",
                json!({
                    "url": url,
                    "base_branch": "main",
                    "forge_host": "github.com",
                    "owner": "acme",
                    "name": "gadgets",
                }),
            ))
            .await;
        assert_eq!(
            status,
            StatusCode::BAD_REQUEST,
            "{url}: {}",
            String::from_utf8_lossy(&body)
        );
    }
    assert!(!workspace(&far, "gadgets").exists());
    let all: Vec<RepositoryDto> = far.get("/v1/repositories").await;
    assert!(all.is_empty());
}

#[tokio::test]
async fn a_checkout_whose_git_rewrites_its_url_to_a_mirror_keeps_its_forge() {
    let (far, local, _dir) = far_and_local().await;
    let mirror = far.forge_origin("mirrors/gadgets");
    let destination = workspace(&far, "gadgets");
    std::fs::create_dir_all(destination.parent().unwrap()).unwrap();
    std::fs::rename(far.git_repo("existing"), &destination).unwrap();
    // The rewrite is the checkout's own, so every Git of the host reads it:
    // the clone, the registration and each later settings update.
    sh(
        &destination,
        &format!(
            "git remote add origin https://github.com/acme/gadgets.git && \
             git config 'url.{}.insteadOf' https://github.com/acme/gadgets.git",
            mirror.display()
        ),
    );
    forge_repository(
        &local,
        "gadgets-here",
        "acme/gadgets",
        json!({"description": "Local words."}),
    )
    .await;
    local.state.hosts.start();

    let registered = eventually_some(TIMEOUT, "the checkout registered", || async {
        registered_at(&far, &destination).await
    })
    .await;
    eventually(TIMEOUT, "the host in sync with nothing missing", || async {
        let sync = sync_of(&local).await;
        sync.state == SyncState::InSync && sync.missing_repositories.is_empty()
    })
    .await;
    let after: RepositoryDto = far
        .get(&format!("/v1/repositories/{}", registered.id))
        .await;
    assert_eq!(after.description.as_deref(), Some("Local words."));
    let forge = after.forge.expect("the settings update kept the forge");
    assert_eq!(
        (forge.owner.as_str(), forge.name.as_str()),
        ("acme", "gadgets")
    );
}

#[tokio::test]
async fn the_ssh_of_a_clone_refuses_unknown_keys_and_writes_no_known_hosts() {
    let stub = crate::common::ssh::stub_ssh(json!({}));
    let far = harness().ssh(&stub).await;
    let (status, _) = far
        .send(post_json(
            "/v1/repositories/clone",
            json!({
                "url": "ssh://git@github.com:2222/acme/gadgets.git",
                "base_branch": "main",
                "forge_host": "github.com",
                "owner": "acme",
                "name": "gadgets",
            }),
        ))
        .await;
    assert_eq!(status, StatusCode::BAD_GATEWAY);
    let run = stub
        .runs()
        .into_iter()
        .find(|run| run.args.iter().any(|arg| arg == "git@github.com"))
        .expect("Git ran the daemon's ssh");
    for policy in [
        "BatchMode=yes",
        "StrictHostKeyChecking=yes",
        "UpdateHostKeys=no",
    ] {
        assert!(
            run.args.iter().any(|arg| arg == policy),
            "{policy}: {:?}",
            run.args
        );
    }
    assert!(!far.launcher.cfg.native_home.join(".ssh").exists());
    assert!(!workspace(&far, "gadgets").exists());
}

/// A far daemon whose Git, while `hold` exists, holds each clone in the
/// hook that packs what it sends, and writes `started` once it does.
async fn far_with_held_clones() -> (Harness, PathBuf, PathBuf) {
    let far = harness().await;
    far.forge_origin("acme/gadgets");
    let hold = far.at("hold");
    let started = far.at("started");
    let hook = far.at("pack-hook.sh");
    std::fs::write(
        &hook,
        format!(
            "#!/bin/sh\nif [ -e '{hold}' ]; then\n  touch '{started}'\n  while [ -e '{hold}' ]; do sleep 0.05; done\nfi\nexec \"$@\"\n",
            hold = hold.display(),
            started = started.display()
        ),
    )
    .unwrap();
    sh(&far.at(""), &format!("chmod +x '{}'", hook.display()));
    let gitconfig = far.launcher.cfg.native_home.join(".gitconfig");
    let mut config = std::fs::read_to_string(&gitconfig).unwrap();
    config.push_str(&format!(
        "[uploadpack]\n\tpackObjectsHook = {}\n",
        hook.display()
    ));
    std::fs::write(&gitconfig, config).unwrap();
    std::fs::write(&hold, "").unwrap();
    (far, hold, started)
}

#[tokio::test]
async fn a_workspace_replaced_during_the_clone_is_not_followed() {
    let (far, hold, started) = far_with_held_clones().await;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    serve(&far, listener);
    let (local, _dir) = local_with_host(&format!("http://{address}")).await;
    forge_repository(&local, "gadgets-here", "acme/gadgets", json!({})).await;
    local.state.hosts.start();

    eventually(TIMEOUT, "the clone held", || async { started.exists() }).await;
    let path = far.launcher.cfg.native_home.join("workspace");
    let moved = far.launcher.cfg.native_home.join("workspace-moved");
    let elsewhere = far.at("elsewhere");
    std::fs::create_dir_all(&elsewhere).unwrap();
    std::fs::rename(&path, &moved).unwrap();
    std::os::unix::fs::symlink(&elsewhere, &path).unwrap();
    std::fs::remove_file(&hold).unwrap();

    eventually(TIMEOUT, "the push failed", || async {
        sync_of(&local).await.state == SyncState::Failed
    })
    .await;
    assert_eq!(std::fs::read_dir(&elsewhere).unwrap().count(), 0);
    assert_eq!(std::fs::read_dir(&moved).unwrap().count(), 0);
    let clones = far.launcher.cfg.run_dir.join("clones");
    eventually(TIMEOUT, "the staging directory emptied", || async {
        std::fs::read_dir(&clones).unwrap().all(|slot| {
            // What an attempt leaves: an empty `checkout` and an empty `keys`.
            std::fs::read_dir(slot.unwrap().path())
                .unwrap()
                .all(|entry| {
                    let entry = entry.unwrap();
                    matches!(entry.file_name().to_str().unwrap(), "checkout" | "keys")
                        && std::fs::read_dir(entry.path()).unwrap().count() == 0
                })
        })
    })
    .await;
    assert!(
        registered_at(&far, &workspace(&far, "gadgets"))
            .await
            .is_none()
    );
}

#[tokio::test]
async fn an_empty_directory_made_at_the_destination_during_the_clone_is_not_replaced() {
    let (far, hold, started) = far_with_held_clones().await;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    serve(&far, listener);
    let (local, _dir) = local_with_host(&format!("http://{address}")).await;
    forge_repository(&local, "gadgets-here", "acme/gadgets", json!({})).await;
    local.state.hosts.start();

    eventually(TIMEOUT, "the clone held", || async { started.exists() }).await;
    let destination = workspace(&far, "gadgets");
    std::fs::create_dir(&destination).unwrap();
    std::fs::remove_file(&hold).unwrap();

    let error = eventually_some(TIMEOUT, "the push failed", || async {
        let sync = sync_of(&local).await;
        (sync.state == SyncState::Failed)
            .then_some(sync.error)
            .flatten()
    })
    .await;
    assert!(
        error.contains("appeared during the clone") || error.contains("already exists"),
        "{error}"
    );
    assert_eq!(std::fs::read_dir(&destination).unwrap().count(), 0);
    eventually(TIMEOUT, "no staging directory left", || async {
        workspace_entries(&far) == ["gadgets"]
    })
    .await;
}

#[tokio::test]
async fn a_remote_with_several_urls_is_cloned_from_its_first() {
    let (far, local, _dir) = far_and_local().await;
    far.forge_origin("acme/gadgets");
    far.forge_origin("acme/other");
    let mine = forge_repository(&local, "gadgets-here", "acme/gadgets", json!({})).await;
    sh(
        Path::new(&mine.path),
        "git remote set-url --add origin https://github.com/acme/other.git",
    );
    local.state.hosts.start();

    let destination = workspace(&far, "gadgets");
    let cloned = eventually_some(TIMEOUT, "the clone of the first URL", || async {
        registered_at(&far, &destination).await
    })
    .await;
    until_in_sync(&local).await;
    assert_eq!(
        sh(&destination, "git config --get-all remote.origin.url").trim(),
        "https://github.com/acme/gadgets.git"
    );
    let forge = cloned.forge.expect("the clone has its forge");
    assert_eq!(forge.name, "gadgets");
    assert!(!workspace(&far, "other").exists());
}

#[tokio::test]
async fn a_checkout_whose_first_url_names_another_repository_is_not_taken() {
    let (far, local, _dir) = far_and_local().await;
    let destination = workspace(&far, "gadgets");
    std::fs::create_dir_all(destination.parent().unwrap()).unwrap();
    std::fs::rename(far.git_repo("existing"), &destination).unwrap();
    sh(
        &destination,
        "git remote add origin https://github.com/acme/other.git && \
         git remote set-url --add origin https://github.com/acme/gadgets.git",
    );
    forge_repository(&local, "gadgets-here", "acme/gadgets", json!({})).await;
    local.state.hosts.start();

    let error = eventually_some(TIMEOUT, "the refused checkout", || async {
        let sync = sync_of(&local).await;
        (sync.state == SyncState::Failed)
            .then_some(sync.error)
            .flatten()
    })
    .await;
    assert!(error.contains("already exists"), "{error}");
    assert!(registered_at(&far, &destination).await.is_none());
}

#[tokio::test]
async fn a_staging_root_that_cannot_hold_the_clone_refuses_it_and_writes_nothing() {
    let far = harness().await;
    far.forge_origin("acme/gadgets");
    let root = far.launcher.cfg.run_dir.join("clones");
    std::fs::create_dir_all(root.parent().unwrap()).unwrap();
    std::fs::write(&root, "not a directory").unwrap();
    let (status, body) = far
        .send(post_json(
            "/v1/repositories/clone",
            json!({
                "url": "https://github.com/acme/gadgets.git",
                "base_branch": "main",
                "forge_host": "github.com",
                "owner": "acme",
                "name": "gadgets",
            }),
        ))
        .await;
    assert_eq!(status, StatusCode::BAD_GATEWAY);
    let body = String::from_utf8_lossy(&body);
    assert!(body.contains("cannot hold the clone"), "{body}");
    assert!(
        workspace_entries(&far).is_empty(),
        "{:?}",
        workspace_entries(&far)
    );
    assert_eq!(std::fs::read_to_string(&root).unwrap(), "not a directory");
}

// ---- the digest and the changed items (daemon-link, part B) ----

/// How the far daemon answers `GET /v1/sync/digest`.
#[derive(Clone, Copy)]
enum Digest {
    Real,
    /// A host with the current digest format that predates the default decision model.
    WithoutDecisionModel,
    /// A host that predates the coding models of a gateway.
    WithoutCodingModels,
    /// A host that has no such route.
    Missing,
    /// A host whose digest has a format this daemon does not know.
    Format(u32),
}

/// What stands in front of the far daemon: it writes down each request, and
/// answers the digest as `digest` says.
#[derive(Clone)]
struct Spy {
    seen: Arc<Mutex<Vec<String>>>,
    digest: Arc<Mutex<Digest>>,
    connections: Arc<std::sync::atomic::AtomicUsize>,
    /// A `PUT` path the host refuses with a 500 while it is set.
    refuse: Arc<Mutex<Option<String>>>,
    /// A `PUT` path the host accepts and does not keep, with the answer it
    /// gives, while it is set.
    swallow: Arc<Mutex<Option<(String, String, usize)>>>,
    /// The directory of the agents on the `PATH` of both daemons, kept for as
    /// long as the spy is.
    _agents: Arc<(tempfile::TempDir, crate::common::acp::StubAcpAgent)>,
}

/// A listener that counts the connections it accepts.
struct Counting {
    listener: tokio::net::TcpListener,
    connections: Arc<std::sync::atomic::AtomicUsize>,
}

impl axum::serve::Listener for Counting {
    type Io = tokio::net::TcpStream;
    type Addr = std::net::SocketAddr;

    async fn accept(&mut self) -> (Self::Io, Self::Addr) {
        let accepted = axum::serve::Listener::accept(&mut self.listener).await;
        self.connections.fetch_add(1, Ordering::SeqCst);
        accepted
    }

    fn local_addr(&self) -> std::io::Result<Self::Addr> {
        self.listener.local_addr()
    }
}

impl Spy {
    /// How many requests `METHOD path` the far daemon has seen.
    fn count(&self, request: &str) -> usize {
        self.seen
            .lock()
            .unwrap()
            .iter()
            .filter(|seen| *seen == request)
            .count()
    }

    /// Every request that is not a `GET`.
    fn writes(&self) -> Vec<String> {
        self.seen
            .lock()
            .unwrap()
            .iter()
            .filter(|seen| !seen.starts_with("GET "))
            .cloned()
            .collect()
    }

    fn forget(&self) {
        self.seen.lock().unwrap().clear();
    }
}

/// The far daemon behind a [`Spy`], and a local daemon whose host `far`
/// points at it.
async fn spied(
    digest: Digest,
    interval: std::time::Duration,
) -> (Harness, Spy, Harness, tempfile::TempDir) {
    spied_retrying(digest, interval, RUNS_OUT).await
}

/// [`spied`], with a failed push tried again after `retry`.
async fn spied_retrying(
    digest: Digest,
    interval: std::time::Duration,
    retry: std::time::Duration,
) -> (Harness, Spy, Harness, tempfile::TempDir) {
    use crate::common::acp::{script, stub_acp_agent};
    let agents = tempfile::tempdir().unwrap();
    let agent = stub_acp_agent(agents.path(), script());
    let far = harness().installed(&agent, &["goose", "opencode"]).await;
    let spy = Spy {
        seen: Arc::new(Mutex::new(Vec::new())),
        digest: Arc::new(Mutex::new(digest)),
        connections: Arc::new(std::sync::atomic::AtomicUsize::new(0)),
        refuse: Arc::new(Mutex::new(None)),
        swallow: Arc::new(Mutex::new(None)),
        _agents: Arc::new((agents, agent)),
    };
    let router = far.router.clone().layer(axum::middleware::from_fn({
        let spy = spy.clone();
        move |request: axum::extract::Request, next: axum::middleware::Next| {
            let spy = spy.clone();
            async move {
                let path = request.uri().path().to_string();
                spy.seen
                    .lock()
                    .unwrap()
                    .push(format!("{} {path}", request.method()));
                if request.method() == axum::http::Method::PUT {
                    if spy.refuse.lock().unwrap().as_deref() == Some(path.as_str()) {
                        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
                    }
                    let kept = {
                        let mut kept = spy.swallow.lock().unwrap();
                        match kept.as_mut() {
                            Some((swallowed, answer, times))
                                if *swallowed == path && *times > 0 =>
                            {
                                *times -= 1;
                                Some(answer.clone())
                            }
                            _ => None,
                        }
                    };
                    if let Some(answer) = kept {
                        return ([("content-type", "application/json")], answer).into_response();
                    }
                }
                let digest = *spy.digest.lock().unwrap();
                if path == "/v1/decision-model" && matches!(digest, Digest::WithoutDecisionModel) {
                    return StatusCode::NOT_FOUND.into_response();
                }
                if path.ends_with("/coding-models") && matches!(digest, Digest::WithoutCodingModels)
                {
                    return StatusCode::NOT_FOUND.into_response();
                }
                if path == "/v1/sync/digest" {
                    match digest {
                        Digest::Real => {}
                        Digest::Missing => return StatusCode::NOT_FOUND.into_response(),
                        Digest::Format(format) => {
                            return axum::Json(
                                json!({"format": format, "digest": "x", "items": {}}),
                            )
                            .into_response();
                        }
                        Digest::WithoutDecisionModel | Digest::WithoutCodingModels => {
                            let mut request = request;
                            request
                                .headers_mut()
                                .remove(axum::http::header::ACCEPT_ENCODING);
                            let response = next.run(request).await;
                            assert_eq!(response.status(), StatusCode::OK);
                            let body = axum::body::to_bytes(response.into_body(), usize::MAX)
                                .await
                                .unwrap();
                            let mut answer: ariadne_api::hosts::SyncDigestDto =
                                serde_json::from_slice(&body).unwrap();
                            let gone = match digest {
                                Digest::WithoutDecisionModel => "decision_model",
                                _ => "coding_models:",
                            };
                            answer.items.retain(|key, _| !key.starts_with(gone));
                            return axum::Json(answer).into_response();
                        }
                    }
                }
                next.run(request).await
            }
        }
    }));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let counting = Counting {
        listener,
        connections: spy.connections.clone(),
    };
    tokio::spawn(async move { axum::serve(counting, router).await.unwrap() });
    let (local, dir) = local_with_agents(
        &format!("http://{address}"),
        interval,
        Some(&spy._agents.1),
        retry,
    )
    .await;
    (far, spy, local, dir)
}

async fn workflow_on(h: &Harness, name: &str) -> Option<WorkflowDto> {
    let (status, body) = h.send(get(&format!("/v1/workflows/{name}"))).await;
    (status == StatusCode::OK).then(|| serde_json::from_slice(&body).unwrap())
}

/// A workflow document named `name`, whose one column says `words`.
fn flow(name: &str, words: &str) -> String {
    format!(
        "name: {name}\nsteps:\n  - id: build\n    title: Build\n    description: {words}\n    skills: [coding]\n"
    )
}

async fn create_workflow(h: &Harness, name: &str, words: &str) {
    let mut events = h.bus.subscribe();
    let _: WorkflowDto = h
        .json(
            post_json(
                "/v1/workflows",
                json!({"name": name, "document": flow(name, words)}),
            ),
            StatusCode::CREATED,
        )
        .await;
    // The route commits before the bus publishes. Finish setup publication
    // before host startup, so the initial push sees only the stored state.
    next_event(
        &mut events,
        |event| matches!(&event.event, DomainEvent::WorkflowCreated(workflow) if workflow.name == name),
    )
    .await;
}

/// One request to a harness router, with the headers given: the status, the
/// headers and the body as the daemon wrote them.
async fn raw(
    h: &Harness,
    path: &str,
    headers: &[(&str, &str)],
) -> (StatusCode, axum::http::HeaderMap, Vec<u8>) {
    use tower::ServiceExt;
    let mut request = axum::http::Request::builder().uri(path);
    for (name, value) in headers {
        request = request.header(*name, *value);
    }
    let response = h
        .router
        .clone()
        .oneshot(request.body(axum::body::Body::empty()).unwrap())
        .await
        .unwrap();
    let (parts, body) = response.into_parts();
    // A stream has no end: read its headers and leave it.
    let body = if parts.headers.get("content-type").is_some_and(|value| {
        value
            .to_str()
            .is_ok_and(|value| value.starts_with("text/event-stream"))
    }) {
        Vec::new()
    } else {
        axum::body::to_bytes(body, usize::MAX)
            .await
            .unwrap()
            .to_vec()
    };
    (parts.status, parts.headers, body)
}

/// A host that has no digest, or one of an unknown format, gets the full
/// push of `hosts`, "Push on ready": an item the host already holds is written
/// again, and the digest is not read again.
#[tokio::test]
async fn a_host_without_the_digest_gets_the_full_push() {
    let (far, spy, local, _dir) = spied(Digest::Missing, RUNS_OUT / 10).await;
    for h in [&far, &local] {
        create_workflow(h, "same-flow", "same").await;
    }
    local.state.hosts.start();
    until_in_sync(&local).await;
    assert_eq!(spy.count("PUT /v1/workflows/same-flow"), 1);
    // Several intervals of the digest read, if there were one.
    assert_quiet(async || {
        assert_eq!(spy.count("GET /v1/sync/digest"), 1);
    })
    .await;
    local.state.hosts.shutdown().await;
}

#[tokio::test]
async fn a_host_with_a_digest_that_predates_the_default_reaches_in_sync() {
    let (far, spy, local, _dir) = spied(Digest::WithoutDecisionModel, RUNS_OUT / 10).await;
    create_workflow(&local, "shared-flow", "mine").await;
    local.state.hosts.start();
    let default_put = "PUT /v1/decision-model";
    eventually(
        TIMEOUT,
        "the host in sync or an unexpected default push",
        || async { spy.count(default_put) > 0 || sync_of(&local).await.state == SyncState::InSync },
    )
    .await;
    assert_eq!(spy.count(default_put), 0);
    assert_eq!(
        workflow_on(&far, "shared-flow").await.unwrap().document,
        flow("shared-flow", "mine")
    );

    let reads = spy.count("GET /v1/sync/digest");
    eventually(TIMEOUT, "another digest read", || async {
        spy.count("GET /v1/sync/digest") > reads
    })
    .await;
    until_in_sync(&local).await;
    assert_eq!(spy.count(default_put), 0);
    local.state.hosts.shutdown().await;
}

#[tokio::test]
async fn an_unknown_digest_format_falls_back_to_the_full_push() {
    let (far, spy, local, _dir) = spied(Digest::Format(4), RUNS_OUT / 10).await;
    for h in [&far, &local] {
        create_workflow(h, "same-flow", "same").await;
    }
    local.state.hosts.start();
    until_in_sync(&local).await;
    assert_eq!(spy.count("PUT /v1/workflows/same-flow"), 1);
    assert_quiet(async || {
        assert_eq!(spy.count("GET /v1/sync/digest"), 1);
    })
    .await;
    local.state.hosts.shutdown().await;
}

/// A host of the previous revision hashes a default skill by its document, so its
/// format 1 digest is not compared with this one.
#[tokio::test]
async fn a_previous_digest_format_falls_back_to_the_full_push() {
    let (far, spy, local, _dir) = spied(Digest::Format(2), RUNS_OUT / 10).await;
    for h in [&far, &local] {
        create_workflow(h, "same-flow", "same").await;
    }
    local.state.hosts.start();
    until_in_sync(&local).await;
    assert_eq!(spy.count("PUT /v1/workflows/same-flow"), 1);
    assert_quiet(async || {
        assert_eq!(spy.count("GET /v1/sync/digest"), 1);
    })
    .await;
    local.state.hosts.shutdown().await;
}

/// A `ready` host gets only the items whose digest differs. An item that
/// only the host has is not touched.
#[tokio::test]
async fn a_ready_host_gets_only_the_items_whose_digest_differs() {
    let (far, spy, local, _dir) = spied(Digest::Real, TIMEOUT).await;
    for h in [&far, &local] {
        create_workflow(h, "same-flow", "same").await;
    }
    create_workflow(&far, "other-flow", "far words").await;
    create_workflow(&local, "other-flow", "local words").await;
    local.state.hosts.start();
    until_in_sync(&local).await;
    eventually(TIMEOUT, "the differing workflow on the host", || async {
        workflow_on(&far, "other-flow")
            .await
            .is_some_and(|item| item.document == flow("other-flow", "local words"))
    })
    .await;
    assert_eq!(spy.count("PUT /v1/workflows/same-flow"), 0);
    assert_eq!(spy.count("PUT /v1/workflows/other-flow"), 1);
    assert!(
        spy.writes()
            .iter()
            .all(|write| !write.starts_with("PUT /v1/skills/")),
        "{:?}",
        spy.writes()
    );
}

#[tokio::test]
async fn a_host_only_item_is_not_touched() {
    let (far, spy, local, _dir) = spied(Digest::Real, TIMEOUT).await;
    create_workflow(&far, "far-only", "kept").await;
    let _: SkillDto = far
        .json(
            post_json(
                "/v1/skills",
                json!({"name": "far-only", "document": skill("far-only", "kept")}),
            ),
            StatusCode::CREATED,
        )
        .await;
    local.state.hosts.start();
    until_in_sync(&local).await;
    assert_quiet(async || {
        assert!(workflow_on(&far, "far-only").await.is_some());
        assert_eq!(skill_on(&far, "far-only").await.unwrap().summary, "kept");
        assert!(
            spy.writes().iter().all(|write| !write.contains("far-only")),
            "{:?}",
            spy.writes()
        );
    })
    .await;
    local.state.hosts.shutdown().await;
}

/// A host whose items all match is `in_sync`, and nothing is written to it
/// again, whatever the kinds of its items.
#[tokio::test]
async fn matching_digests_are_in_sync() {
    use ariadne_core::models::ModelRank;
    let (far, spy, local, _dir) = spied(Digest::Real, RUNS_OUT / 10).await;
    let mine = forge_repository(
        &local,
        "mine",
        "acme/widgets",
        json!({"description": "words"}),
    )
    .await;
    let _theirs = forge_repository(&far, "theirs", "acme/widgets", json!({})).await;
    local
        .store
        .record_learned_permission(approval(&mine.id, "cargo test"))
        .await
        .unwrap();
    local
        .store
        .set_model_rank(MODEL, Some(ModelRank::Fast))
        .await
        .unwrap();
    let _: AiPermissionsStatusDto = local
        .json(
            put_json(
                "/v1/permissions/ai",
                json!({"allow_threshold": 0.125, "deny_threshold": 0.875}),
            ),
            StatusCode::OK,
        )
        .await;
    local.state.hosts.start();
    until_in_sync(&local).await;
    // The pushes landed and the digest read after them agreed.
    eventually(TIMEOUT, "the digest read after the pushes", || async {
        spy.count("GET /v1/sync/digest") >= 3
    })
    .await;
    let writes = spy.writes().len();
    let reads = spy.count("GET /v1/sync/digest");
    eventually(TIMEOUT, "three more digest reads", || async {
        spy.count("GET /v1/sync/digest") >= reads + 3
    })
    .await;
    assert_eq!(spy.writes().len(), writes, "{:?}", spy.writes());
    assert_eq!(settled(sync_of(&local).await), HostSyncDto::in_sync());
    local.state.hosts.shutdown().await;
}

/// A change made by hand on the host is repaired within the interval: the
/// source value is written over it, and an item the host lost is written
/// again.
#[tokio::test]
async fn a_change_made_on_the_host_is_pushed_again_within_the_interval() {
    let (far, _spy, local, _dir) = spied(Digest::Real, RUNS_OUT / 10).await;
    create_workflow(&local, "shared-flow", "mine").await;
    local.state.hosts.start();
    until_in_sync(&local).await;
    eventually(TIMEOUT, "the workflow on the host", || async {
        workflow_on(&far, "shared-flow").await.is_some()
    })
    .await;
    let _: WorkflowDto = far
        .json(
            put_json(
                "/v1/workflows/shared-flow",
                json!({"document": flow("shared-flow", "edited")}),
            ),
            StatusCode::OK,
        )
        .await;
    eventually(TIMEOUT, "the source document on the host again", || async {
        workflow_on(&far, "shared-flow")
            .await
            .is_some_and(|item| item.document == flow("shared-flow", "mine"))
    })
    .await;
    let _ = far.send(delete("/v1/workflows/shared-flow")).await;
    eventually(
        TIMEOUT,
        "the deleted workflow on the host again",
        || async {
            workflow_on(&far, "shared-flow")
                .await
                .is_some_and(|item| item.document == flow("shared-flow", "mine"))
        },
    )
    .await;
    local.state.hosts.shutdown().await;
}

/// The flag list of a managed agent that someone edits on the host is
/// written back with a `PUT /v1/config/sync`. A worker-only flag list is
/// left alone, and causes no push again.
#[tokio::test]
async fn a_host_edit_of_a_managed_flag_is_repaired_with_a_put() {
    let (far, spy, local, _dir) = spied(Digest::Real, RUNS_OUT / 10).await;
    local.state.hosts.start();
    until_in_sync(&local).await;
    let _: serde_json::Value = local
        .json(
            put_json("/v1/agents/goose", json!({"extra_flags": ["--shared"]})),
            StatusCode::OK,
        )
        .await;
    let flags = || async {
        let status: serde_json::Value = far.get("/v1/config/sync").await;
        status["configuration"]["agent_flags"]["goose"].clone()
    };
    eventually(TIMEOUT, "the flags on the host", || async {
        flags().await == json!(["--shared"])
    })
    .await;
    let puts = spy.count("PUT /v1/config/sync");
    let _: serde_json::Value = far
        .json(
            put_json("/v1/agents/goose", json!({"extra_flags": ["--edited"]})),
            StatusCode::OK,
        )
        .await;
    eventually(TIMEOUT, "the source flags back on the host", || async {
        flags().await == json!(["--shared"])
    })
    .await;
    assert!(spy.count("PUT /v1/config/sync") > puts);
    local.state.hosts.shutdown().await;
}

#[tokio::test]
async fn a_worker_command_or_worker_only_flag_list_causes_no_push_again() {
    let (far, spy, local, _dir) = spied(Digest::Real, RUNS_OUT / 10).await;
    local.state.hosts.start();
    until_in_sync(&local).await;
    let _: serde_json::Value = far
        .json(
            put_json(
                "/v1/agents/goose",
                json!({"extra_flags": ["--worker-only"]}),
            ),
            StatusCode::OK,
        )
        .await;
    let reads = spy.count("GET /v1/sync/digest");
    eventually(TIMEOUT, "four digest reads", || async {
        spy.count("GET /v1/sync/digest") >= reads + 4
    })
    .await;
    let puts = spy.count("PUT /v1/config/sync");
    let reads = spy.count("GET /v1/sync/digest");
    eventually(TIMEOUT, "four more digest reads", || async {
        spy.count("GET /v1/sync/digest") >= reads + 4
    })
    .await;
    assert_eq!(spy.count("PUT /v1/config/sync"), puts);
    let status: serde_json::Value = far.get("/v1/config/sync").await;
    assert_eq!(
        status["configuration"]["agent_flags"]["goose"],
        json!(["--worker-only"])
    );
    local.state.hosts.shutdown().await;
}

/// A call to the host goes through one client, so through the connections it
/// already holds: more calls open no more connection (daemon-link, "Open
/// connections of the client").
#[tokio::test]
async fn calls_to_a_host_reuse_one_connection() {
    let (_far, spy, local, _dir) = spied(Digest::Real, TIMEOUT).await;
    local.state.hosts.start();
    until_in_sync(&local).await;
    let _: serde_json::Value = local.get("/v1/hosts/far/models").await;
    let opened = spy.connections.load(Ordering::SeqCst);
    for _ in 0..8 {
        let _: serde_json::Value = local.get("/v1/hosts/far/models").await;
    }
    assert_eq!(spy.connections.load(Ordering::SeqCst), opened);
    local.state.hosts.shutdown().await;
}

/// A repository update pushes that repository alone, with no read of the
/// host repository list.
#[tokio::test]
async fn an_updated_repository_pushes_only_itself() {
    let (far, spy, local, _dir) = spied(Digest::Real, TIMEOUT).await;
    let mine = forge_repository(&local, "mine", "acme/widgets", json!({})).await;
    let theirs = forge_repository(&far, "theirs", "acme/widgets", json!({})).await;
    local.state.hosts.start();
    until_in_sync(&local).await;
    spy.forget();
    let _: RepositoryDto = local
        .json(
            put_json(
                &format!("/v1/repositories/{}", mine.id),
                json!({"description": "new words"}),
            ),
            StatusCode::OK,
        )
        .await;
    eventually(TIMEOUT, "the description on the host", || async {
        let far_side: RepositoryDto = far.get(&format!("/v1/repositories/{}", theirs.id)).await;
        far_side.description.as_deref() == Some("new words")
    })
    .await;
    assert_quiet(async || {
        assert_eq!(
            spy.count(&format!("PUT /v1/repositories/{}", theirs.id)),
            1,
            "{:?}",
            spy.writes()
        );
        assert_eq!(spy.count("GET /v1/repositories"), 0);
    })
    .await;
    local.state.hosts.shutdown().await;
}

/// A created repository reads the host list once, pairs again, and pushes
/// only the repository whose pair is new. A repository with no checkout on
/// the host is counted missing again.
#[tokio::test]
async fn a_created_repository_pairs_once_and_recounts_the_missing() {
    let (far, spy, local, _dir) = spied(Digest::Real, TIMEOUT).await;
    let first = forge_repository(&local, "first", "acme/widgets", json!({})).await;
    let first_far = forge_repository(&far, "first", "acme/widgets", json!({})).await;
    let _ = first;
    let second_far = forge_repository(&far, "second", "acme/gadgets", json!({})).await;
    local.state.hosts.start();
    until_in_sync(&local).await;
    spy.forget();
    let second = forge_repository(
        &local,
        "second",
        "acme/gadgets",
        json!({"description": "second words"}),
    )
    .await;
    let lonely = plain_repository(&local, "lonely").await;
    eventually(TIMEOUT, "the second repository on the host", || async {
        let far_side: RepositoryDto = far
            .get(&format!("/v1/repositories/{}", second_far.id))
            .await;
        far_side.description.as_deref() == Some("second words")
    })
    .await;
    eventually(TIMEOUT, "the missing repository counted", || async {
        sync_of(&local)
            .await
            .missing_repositories
            .iter()
            .any(|missing| missing.id == lonely.id)
    })
    .await;
    assert_quiet(async || {
        assert_eq!(
            spy.count("GET /v1/repositories"),
            2,
            "one read for each created repository"
        );
        assert_eq!(
            spy.count(&format!("PUT /v1/repositories/{}", first_far.id)),
            0
        );
        assert_eq!(
            spy.count(&format!("PUT /v1/repositories/{}", second_far.id)),
            1
        );
    })
    .await;
    let _ = second;
    local.state.hosts.shutdown().await;
}

/// A new base branch changes what the pair rests on: the host list is read
/// again before the push.
#[tokio::test]
async fn a_changed_base_branch_pairs_again_before_its_push() {
    let (far, spy, local, _dir) = spied(Digest::Real, TIMEOUT).await;
    let mine = forge_repository(&local, "mine", "acme/widgets", json!({})).await;
    let theirs = forge_repository(&far, "theirs", "acme/widgets", json!({})).await;
    local.state.hosts.start();
    until_in_sync(&local).await;
    spy.forget();
    let _: RepositoryDto = local
        .json(
            put_json(
                &format!("/v1/repositories/{}", mine.id),
                json!({"base_branch": "next"}),
            ),
            StatusCode::OK,
        )
        .await;
    eventually(TIMEOUT, "the base branch on the host", || async {
        let far_side: RepositoryDto = far.get(&format!("/v1/repositories/{}", theirs.id)).await;
        far_side.base_branch == "next"
    })
    .await;
    let seen = spy.seen.lock().unwrap().clone();
    let read = seen
        .iter()
        .position(|seen| seen == "GET /v1/repositories")
        .expect("a read");
    let put = seen
        .iter()
        .position(|seen| *seen == format!("PUT /v1/repositories/{}", theirs.id))
        .expect("a push");
    assert!(read < put, "{seen:?}");
    local.state.hosts.shutdown().await;
}

/// A JSON answer of 1 KiB or more is gzip where the request accepts it. A
/// small one is not, and an event stream never is.
#[tokio::test]
async fn a_large_json_answer_is_gzip_and_a_stream_is_not() {
    let far = harness().await;
    let (status, headers, body) = raw(
        &far,
        "/api-docs/openapi.json",
        &[("accept-encoding", "gzip")],
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers["content-encoding"], "gzip");
    assert_eq!(&body[..2], &[0x1f, 0x8b], "a gzip body");
    let (_, headers, body) = raw(&far, "/api-docs/openapi.json", &[]).await;
    assert!(headers.get("content-encoding").is_none());
    assert!(body.starts_with(b"{"));
    let (_, headers, _) = raw(&far, "/v1/health", &[("accept-encoding", "gzip")]).await;
    assert!(headers.get("content-encoding").is_none(), "{headers:?}");
    let (status, headers, _) = raw(
        &far,
        "/v1/events/stream",
        &[("accept-encoding", "gzip"), ("accept", "text/event-stream")],
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(headers.get("content-encoding").is_none(), "{headers:?}");
}

/// The digest has a key for each synced item, an `ETag`, and `304` for an
/// equal `If-None-Match`.
#[tokio::test]
async fn the_digest_covers_each_synced_item_and_answers_304_unchanged() {
    use ariadne_core::models::ModelRank;
    let far = harness().await;
    let repository = forge_repository(&far, "theirs", "acme/widgets", json!({})).await;
    far.store
        .record_learned_permission(approval(&repository.id, "cargo test"))
        .await
        .unwrap();
    far.store
        .set_model_rank(MODEL, Some(ModelRank::Fast))
        .await
        .unwrap();
    far.store
        .set_model_enabled("other-model", false)
        .await
        .unwrap();
    far.store
        .create_ai_gateway("omlx", "http://127.0.0.1:8000/v1", None)
        .await
        .unwrap();
    create_workflow(&far, "shared-flow", "mine").await;
    let current: serde_json::Value = far.get("/v1/config/sync").await;
    let _: serde_json::Value = far
        .json(
            put_json("/v1/config/sync", current["configuration"].clone()),
            StatusCode::OK,
        )
        .await;

    let (status, headers, body) = raw(&far, "/v1/sync/digest", &[]).await;
    assert_eq!(status, StatusCode::OK);
    let digest: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(digest["format"], 3);
    let whole = digest["digest"].as_str().unwrap();
    assert_eq!(whole.len(), 64);
    assert_eq!(headers["etag"], format!("\"{whole}\""));
    let keys: Vec<&str> = digest["items"]
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    let has = |prefix: &str| keys.iter().any(|key| key.starts_with(prefix));
    for prefix in [
        "skill:",
        "workflow:shared-flow",
        &format!("repository:{}", repository.id),
        &format!("learned:{}:Bash:command:", repository.id),
        &format!("model_rank:{MODEL}"),
        "model_disabled:other-model",
        "dashboard:",
        "ai_gateway:omlx",
        "coding_models:omlx",
        "decision_model",
        "tunnel",
        "ai",
        "config",
    ] {
        assert!(has(prefix), "no {prefix} in {keys:?}");
    }

    let tag = headers["etag"].to_str().unwrap().to_string();
    let (status, headers, body) = raw(&far, "/v1/sync/digest", &[("if-none-match", &tag)]).await;
    assert_eq!(status, StatusCode::NOT_MODIFIED);
    assert!(body.is_empty());
    assert_eq!(headers["etag"].to_str().unwrap(), tag);

    create_workflow(&far, "another-flow", "mine").await;
    let (status, headers, _) = raw(&far, "/v1/sync/digest", &[("if-none-match", &tag)]).await;
    assert_eq!(status, StatusCode::OK);
    assert_ne!(headers["etag"].to_str().unwrap(), tag);
}

#[tokio::test]
async fn openapi_carries_the_digest_route() {
    let far = harness().await;
    let (_, _, body) = raw(&far, "/api-docs/openapi.json", &[]).await;
    let document: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert!(document["paths"]["/v1/sync/digest"]["get"].is_object());
}

/// A changed `config.toml` is found by the one scan of the daemon and queues
/// the configuration push on the host, with no digest read to find it.
#[tokio::test]
async fn a_changed_config_file_queues_the_configuration_push() {
    let (far, _spy, local, _dir) = spied(Digest::Real, TIMEOUT).await;
    local.state.hosts.start();
    until_in_sync(&local).await;
    let source = local.launcher.cfg.root.join("config.toml");
    let hosts = std::fs::read_to_string(&source).unwrap();
    std::fs::write(&source, format!("telemetry_logs_days = 3\n{hosts}")).unwrap();
    eventually(TIMEOUT, "the setting on the host", || async {
        let status: serde_json::Value = far.get("/v1/config/sync").await;
        status["configuration"]["telemetry_logs_days"] == 3
    })
    .await;
    local.state.hosts.shutdown().await;
}

/// A write of an agent's flags changes only the store: it queues the
/// configuration push itself.
#[tokio::test]
async fn an_agent_flag_write_queues_the_configuration_push() {
    let (far, _spy, local, _dir) = spied(Digest::Real, TIMEOUT).await;
    local.state.hosts.start();
    until_in_sync(&local).await;
    let _: serde_json::Value = local
        .json(
            put_json("/v1/agents/goose", json!({"extra_flags": ["--shared"]})),
            StatusCode::OK,
        )
        .await;
    eventually(TIMEOUT, "the flags on the host", || async {
        let status: serde_json::Value = far.get("/v1/config/sync").await;
        status["configuration"]["agent_flags"]["goose"] == json!(["--shared"])
    })
    .await;
    local.state.hosts.shutdown().await;
}

/// A configuration that waits for a restart keeps the host `pending_restart`,
/// and the pusher reads `GET /v1/config/sync` with each digest read.
#[tokio::test]
async fn a_pending_restart_stays_until_the_host_reports_in_sync() {
    let (far, spy, local, _dir) = spied(Digest::Real, RUNS_OUT / 10).await;
    let source = local.launcher.cfg.root.join("config.toml");
    let hosts = std::fs::read_to_string(&source).unwrap();
    std::fs::write(
        &source,
        format!("[[acp_agents]]\nid = \"portable-x\"\ncommand = [\"sh\"]\n{hosts}"),
    )
    .unwrap();
    local.state.hosts.start();
    eventually(TIMEOUT, "the host waits for a restart", || async {
        sync_of(&local).await.state == SyncState::PendingRestart
    })
    .await;
    let reads = spy.count("GET /v1/config/sync");
    eventually(
        TIMEOUT,
        "a read of the configuration with a digest read",
        || async { spy.count("GET /v1/config/sync") > reads + 2 },
    )
    .await;
    assert_eq!(sync_of(&local).await.state, SyncState::PendingRestart);
    let _ = far;
    local.state.hosts.shutdown().await;
}

#[tokio::test]
async fn a_failed_restart_is_retried_after_a_digest_read() {
    let (far, spy, local, _dir) = spied_retrying(Digest::Real, RUNS_OUT / 10, RUNS_OUT * 2).await;
    local.state.hosts.start();
    until_in_sync(&local).await;
    let source = local.launcher.cfg.root.join("config.toml");
    let original = std::fs::read_to_string(&source).unwrap();
    std::fs::write(
        &source,
        format!("acp_registry_url = \"https://example.invalid/restart.json\"\n{original}"),
    )
    .unwrap();
    eventually(TIMEOUT, "the worker waits for restart", || async {
        sync_of(&local).await.state == SyncState::PendingRestart
    })
    .await;
    let puts = spy.count("PUT /v1/config/sync");
    far.launcher
        .cfg
        .portable
        .restart_failed("test restart failure".into());
    eventually(TIMEOUT, "the source reports the failed restart", || async {
        sync_of(&local).await.state == SyncState::Failed
    })
    .await;
    let reads = spy.count("GET /v1/sync/digest");
    eventually(TIMEOUT, "a digest read before the retry", || async {
        spy.count("GET /v1/sync/digest") > reads
    })
    .await;
    assert_eq!(spy.count("PUT /v1/config/sync"), puts);
    eventually(TIMEOUT, "the retry transfers the configuration", || async {
        spy.count("PUT /v1/config/sync") > puts
    })
    .await;
    local.state.hosts.shutdown().await;
}

/// A host that accepts a write and does not keep it stays different: the
/// host is not `in_sync`, and the pusher writes once for each digest read at
/// most, never in a tight loop.
#[tokio::test]
async fn a_host_that_cannot_keep_a_value_is_never_in_sync_and_is_not_written_in_a_loop() {
    let (far, spy, local, _dir) = spied(Digest::Real, RUNS_OUT / 10).await;
    create_workflow(&far, "stuck", "far words").await;
    create_workflow(&local, "stuck", "local words").await;
    let answer = far.get::<serde_json::Value>("/v1/workflows/stuck").await;
    *spy.swallow.lock().unwrap() =
        Some(("/v1/workflows/stuck".into(), answer.to_string(), usize::MAX));
    local.state.hosts.start();
    eventually(TIMEOUT, "two writes of the value", || async {
        spy.count("PUT /v1/workflows/stuck") >= 2
    })
    .await;
    let reads = spy.count("GET /v1/sync/digest");
    eventually(TIMEOUT, "six more digest reads", || async {
        spy.count("GET /v1/sync/digest") >= reads + 6
    })
    .await;
    assert_ne!(sync_of(&local).await.state, SyncState::InSync);
    assert!(
        spy.count("PUT /v1/workflows/stuck") <= spy.count("GET /v1/sync/digest"),
        "one write for each digest read at most"
    );
    local.state.hosts.shutdown().await;
}

/// A push that failed and waits for its retry does not write an old value
/// over the one that replaced it.
#[tokio::test]
async fn a_retry_writes_the_current_value_and_not_the_one_that_failed() {
    let (far, spy, local, _dir) = spied(Digest::Real, TIMEOUT).await;
    create_workflow(&local, "moving", "one").await;
    *spy.refuse.lock().unwrap() = Some("/v1/workflows/moving".into());
    local.state.hosts.start();
    eventually(TIMEOUT, "the failed push", || async {
        sync_of(&local).await.state == SyncState::Failed
    })
    .await;
    let _: WorkflowDto = local
        .json(
            put_json(
                "/v1/workflows/moving",
                json!({"document": flow("moving", "two")}),
            ),
            StatusCode::OK,
        )
        .await;
    *spy.refuse.lock().unwrap() = None;
    eventually(TIMEOUT, "the current value on the host", || async {
        workflow_on(&far, "moving")
            .await
            .is_some_and(|item| item.document == flow("moving", "two"))
    })
    .await;
    until_in_sync(&local).await;
    assert_quiet(async || {
        assert_eq!(
            workflow_on(&far, "moving").await.unwrap().document,
            flow("moving", "two")
        );
    })
    .await;
    local.state.hosts.shutdown().await;
}

/// A workflow deleted and made again while both changes wait in the queue
/// is never deleted on the host: the later change supersedes the deletion
/// (hosts, "Change that supersedes a deletion").
#[tokio::test]
async fn a_workflow_made_again_supersedes_its_queued_deletion() {
    let far = harness().await;
    let gate = Gate::new();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    serve_gated(&far, listener, &gate);
    let (local, _dir) = local_with_host(&format!("http://{address}")).await;
    create_workflow(&local, "again", "one").await;
    local.state.hosts.start();
    until_in_sync(&local).await;
    eventually(TIMEOUT, "the workflow on the host", || async {
        workflow_on(&far, "again").await.is_some()
    })
    .await;

    // The host holds the push of a skill, so both changes are queued
    // before either runs.
    gate.hold();
    let _: SkillDto = local
        .json(
            post_json(
                "/v1/skills",
                json!({"name": "lead", "document": skill("lead", "held")}),
            ),
            StatusCode::CREATED,
        )
        .await;
    eventually(TIMEOUT, "the push of the skill held", || async {
        let held = gate.held_requests.lock().unwrap();
        held.iter().any(|request| request == "PUT /v1/skills/lead")
    })
    .await;
    let (status, _) = local.send(delete("/v1/workflows/again")).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    create_workflow(&local, "again", "two").await;
    gate.release();

    until_in_sync(&local).await;
    eventually(TIMEOUT, "the new workflow on the host", || async {
        workflow_on(&far, "again")
            .await
            .is_some_and(|item| item.document == flow("again", "two"))
    })
    .await;
    assert!(
        !gate
            .answered
            .lock()
            .unwrap()
            .iter()
            .any(|request| request == "DELETE /v1/workflows/again"),
        "the host was asked to delete the new workflow"
    );
    local.state.hosts.shutdown().await;
}

/// A daemon with several hosts makes one scan, not one for each host
/// (daemon-link, "One scan for each daemon"). With a `host_check` that never
/// comes, the scan has made its first pass and no other.
#[tokio::test]
async fn one_scan_for_each_daemon_not_for_each_host() {
    let mut endpoints = Vec::new();
    let mut fars = Vec::new();
    for _ in 0..3 {
        let far = harness().await;
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        endpoints.push(format!("http://{}", listener.local_addr().unwrap()));
        serve(&far, listener);
        fars.push(far);
    }
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    std::fs::create_dir_all(&home).unwrap();
    let hosts: String = endpoints
        .iter()
        .enumerate()
        .map(|(at, endpoint)| format!("[hosts.far{at}]\nendpoint = \"{endpoint}\"\n"))
        .collect();
    std::fs::write(home.join("host-fixture.toml"), hosts).unwrap();
    std::fs::write(home.join("config.toml"), "").unwrap();
    let local = harness()
        .home(home)
        .timeouts(Timeouts {
            host_unanswered: TIMEOUT,
            host_check: TIMEOUT,
            ..Timeouts::default()
        })
        .await;
    local.state.hosts.start();
    eventually(TIMEOUT, "the first pass of the scan", || async {
        local.state.hosts.scan_passes() >= 1
    })
    .await;
    eventually(TIMEOUT, "every host in sync", || async {
        let hosts: Vec<HostDto> = local.get("/v1/hosts").await;
        hosts.len() == 4
            && hosts
                .iter()
                .all(|host| host.sync.state == SyncState::InSync)
    })
    .await;
    // The pass of a second scan would have come with the first.
    assert_quiet(async || {
        assert_eq!(local.state.hosts.scan_passes(), 1);
    })
    .await;
    local.state.hosts.shutdown().await;
}

/// The digest is read again after a push, and a repair that follows a read
/// is read too. A repair that holds ends in `in_sync`.
#[tokio::test]
async fn a_repair_after_a_differing_digest_is_read_again_and_holds() {
    let (far, spy, local, _dir) = spied(Digest::Real, TIMEOUT).await;
    create_workflow(&far, "stuck", "far words").await;
    create_workflow(&local, "stuck", "local words").await;
    let answer = far.get::<serde_json::Value>("/v1/workflows/stuck").await;
    // The first write is not kept. The second one is.
    *spy.swallow.lock().unwrap() = Some(("/v1/workflows/stuck".into(), answer.to_string(), 1));
    local.state.hosts.start();
    until_in_sync(&local).await;
    assert_eq!(
        workflow_on(&far, "stuck").await.unwrap().document,
        flow("stuck", "local words")
    );
    assert_eq!(spy.count("PUT /v1/workflows/stuck"), 2);
    // The read after the repair agreed: no timed read was needed.
    assert!(spy.count("GET /v1/sync/digest") >= 3);
    local.state.hosts.shutdown().await;
}

/// A repair that does not hold is not written again until the timed read:
/// the host stays `pending`.
#[tokio::test]
async fn a_repair_that_does_not_hold_waits_for_the_timed_read() {
    let (far, spy, local, _dir) = spied(Digest::Real, TIMEOUT).await;
    create_workflow(&far, "stuck", "far words").await;
    create_workflow(&local, "stuck", "local words").await;
    let answer = far.get::<serde_json::Value>("/v1/workflows/stuck").await;
    *spy.swallow.lock().unwrap() =
        Some(("/v1/workflows/stuck".into(), answer.to_string(), usize::MAX));
    local.state.hosts.start();
    eventually(TIMEOUT, "the write and its repair", || async {
        spy.count("PUT /v1/workflows/stuck") >= 2
    })
    .await;
    // Listen: the timed read is 30 seconds away.
    assert_quiet(async || {
        assert_eq!(spy.count("PUT /v1/workflows/stuck"), 2);
        assert_eq!(sync_of(&local).await.state, SyncState::Pending);
    })
    .await;
    local.state.hosts.shutdown().await;
}

/// A push that lands while the host waits for a restart is checked with a
/// digest read, like any other.
#[tokio::test]
async fn a_push_is_checked_while_a_restart_waits() {
    let (far, spy, local, _dir) = spied(Digest::Real, TIMEOUT).await;
    let source = local.launcher.cfg.root.join("config.toml");
    let hosts = std::fs::read_to_string(&source).unwrap();
    std::fs::write(
        &source,
        format!("[[acp_agents]]\nid = \"portable-x\"\ncommand = [\"sh\"]\n{hosts}"),
    )
    .unwrap();
    local.state.hosts.start();
    eventually(TIMEOUT, "the host waits for a restart", || async {
        sync_of(&local).await.state == SyncState::PendingRestart
    })
    .await;
    // The timed read is 30 seconds away: listen for any read that is due.
    let reads = spy.count("GET /v1/sync/digest");
    assert_quiet(async || {
        assert_eq!(
            spy.count("GET /v1/sync/digest"),
            reads,
            "a read came with no change"
        );
    })
    .await;
    create_workflow(&local, "after", "words").await;
    eventually(TIMEOUT, "the workflow on the host", || async {
        workflow_on(&far, "after").await.is_some()
    })
    .await;
    eventually(TIMEOUT, "the digest read after the push", || async {
        spy.count("GET /v1/sync/digest") > reads
    })
    .await;
    local.state.hosts.shutdown().await;
}

/// A push that lands while another push has failed is checked too, and the
/// failed one is left to its retry timer.
#[tokio::test]
async fn a_push_is_checked_while_another_push_has_failed() {
    let (far, spy, local, _dir) = spied(Digest::Real, TIMEOUT).await;
    create_workflow(&local, "bad", "words").await;
    *spy.refuse.lock().unwrap() = Some("/v1/workflows/bad".into());
    local.state.hosts.start();
    eventually(TIMEOUT, "the failed push", || async {
        sync_of(&local).await.state == SyncState::Failed
    })
    .await;
    // The read after the first push, and the read that opened the sync.
    eventually(TIMEOUT, "the two reads before the new push", || async {
        spy.count("GET /v1/sync/digest") >= 2
    })
    .await;
    let reads = spy.count("GET /v1/sync/digest");
    assert_quiet(async || {
        assert_eq!(
            spy.count("GET /v1/sync/digest"),
            reads,
            "a read came with no change"
        );
    })
    .await;
    create_workflow(&local, "good", "words").await;
    eventually(TIMEOUT, "the workflow on the host", || async {
        workflow_on(&far, "good").await.is_some()
    })
    .await;
    eventually(TIMEOUT, "the digest read after the push", || async {
        spy.count("GET /v1/sync/digest") > reads
    })
    .await;
    assert_eq!(sync_of(&local).await.state, SyncState::Failed);
    local.state.hosts.shutdown().await;
}

/// A configuration change after the host is in sync is checked with a
/// digest read, also where the host answers that a restart waits.
#[tokio::test]
async fn a_configuration_push_that_leaves_a_restart_waiting_is_checked() {
    let (_far, spy, local, _dir) = spied(Digest::Real, TIMEOUT).await;
    local.state.hosts.start();
    until_in_sync(&local).await;
    // The timed read is 30 seconds away: listen for any read that is due.
    let reads = spy.count("GET /v1/sync/digest");
    assert_quiet(async || {
        assert_eq!(
            spy.count("GET /v1/sync/digest"),
            reads,
            "a read came with no change"
        );
    })
    .await;
    let puts = spy.count("PUT /v1/config/sync");
    let source = local.launcher.cfg.root.join("config.toml");
    let hosts = std::fs::read_to_string(&source).unwrap();
    std::fs::write(
        &source,
        format!("[[acp_agents]]\nid = \"portable-x\"\ncommand = [\"sh\"]\n{hosts}"),
    )
    .unwrap();
    eventually(TIMEOUT, "the host waits for a restart", || async {
        sync_of(&local).await.state == SyncState::PendingRestart
    })
    .await;
    assert!(spy.count("PUT /v1/config/sync") > puts);
    eventually(TIMEOUT, "the digest read after the push", || async {
        spy.count("GET /v1/sync/digest") > reads
    })
    .await;
    local.state.hosts.shutdown().await;
}

/// A failed repository push waits for its retry timer: a digest read after
/// another push does not try it again, with its own read of the host list.
#[tokio::test]
async fn a_failed_repository_push_waits_for_its_retry() {
    let (far, spy, local, _dir) = spied(Digest::Real, TIMEOUT).await;
    let mine = forge_repository(&local, "mine", "acme/widgets", json!({})).await;
    let theirs = forge_repository(&far, "theirs", "acme/widgets", json!({})).await;
    local.state.hosts.start();
    until_in_sync(&local).await;
    *spy.refuse.lock().unwrap() = Some(format!("/v1/repositories/{}", theirs.id));
    spy.forget();
    let _: RepositoryDto = local
        .json(
            put_json(
                &format!("/v1/repositories/{}", mine.id),
                json!({"description": "new words"}),
            ),
            StatusCode::OK,
        )
        .await;
    eventually(TIMEOUT, "the failed push", || async {
        sync_of(&local).await.state == SyncState::Failed
    })
    .await;
    let reads = spy.count("GET /v1/sync/digest");
    create_workflow(&local, "other", "words").await;
    eventually(TIMEOUT, "the digest read after the other push", || async {
        spy.count("GET /v1/sync/digest") > reads
    })
    .await;
    // The retry of one repository needs no read of the host list.
    assert_quiet(async || {
        assert_eq!(spy.count("GET /v1/repositories"), 0, "{:?}", spy.writes());
    })
    .await;
    local.state.hosts.shutdown().await;
}

/// Two repositories changed on the host, and the host refuses one of them:
/// the other is still repaired within the interval, while the refused one
/// waits for its own retry.
#[tokio::test]
async fn a_refused_repository_holds_back_no_repair_of_another() {
    let (far, spy, local, _dir) = spied_retrying(Digest::Real, RUNS_OUT / 10, TIMEOUT).await;
    forge_repository(&local, "one", "acme/widgets", json!({"description": "one"})).await;
    forge_repository(&local, "two", "acme/gadgets", json!({"description": "two"})).await;
    let one_far = forge_repository(&far, "one", "acme/widgets", json!({})).await;
    let two_far = forge_repository(&far, "two", "acme/gadgets", json!({})).await;
    local.state.hosts.start();
    until_in_sync(&local).await;
    *spy.refuse.lock().unwrap() = Some(format!("/v1/repositories/{}", one_far.id));
    let description = async |id: &str| {
        let repository: RepositoryDto = far.get(&format!("/v1/repositories/{id}")).await;
        repository.description
    };
    let edit = async |id: &str, words: &str| {
        let _: RepositoryDto = far
            .json(
                put_json(
                    &format!("/v1/repositories/{id}"),
                    json!({"description": words}),
                ),
                StatusCode::OK,
            )
            .await;
    };
    edit(&one_far.id, "edited").await;
    edit(&two_far.id, "edited").await;
    eventually(TIMEOUT, "the refused repository failed", || async {
        sync_of(&local).await.state == SyncState::Failed
    })
    .await;
    eventually(TIMEOUT, "the other repository repaired", || async {
        description(&two_far.id).await.as_deref() == Some("two")
    })
    .await;
    // The refused one keeps failing, and its retry is 30 seconds away.
    edit(&two_far.id, "edited again").await;
    eventually(TIMEOUT, "the other repository repaired again", || async {
        description(&two_far.id).await.as_deref() == Some("two")
    })
    .await;
    assert_eq!(description(&one_far.id).await.as_deref(), Some("edited"));
    assert_eq!(sync_of(&local).await.state, SyncState::Failed);
    local.state.hosts.shutdown().await;
}

/// A retry of a repository push that cannot read the local store stays
/// failed and is tried again: only a repository that is gone is skipped.
/// The host has no digest, so nothing else would repair it.
#[tokio::test]
async fn a_repository_retry_that_cannot_read_the_store_stays_failed() {
    let (far, spy, local, _dir) = spied(Digest::Missing, TIMEOUT).await;
    let mine = forge_repository(&local, "mine", "acme/widgets", json!({})).await;
    let theirs = forge_repository(&far, "theirs", "acme/widgets", json!({})).await;
    local.state.hosts.start();
    until_in_sync(&local).await;
    *spy.refuse.lock().unwrap() = Some(format!("/v1/repositories/{}", theirs.id));
    let _: RepositoryDto = local
        .json(
            put_json(
                &format!("/v1/repositories/{}", mine.id),
                json!({"description": "new words"}),
            ),
            StatusCode::OK,
        )
        .await;
    eventually(TIMEOUT, "the refused push", || async {
        sync_of(&local).await.state == SyncState::Failed
    })
    .await;
    // The store cannot be read, and the host would now take the push.
    let database =
        sqlx::SqlitePool::connect(&format!("sqlite://{}", local.at("test.db").display()))
            .await
            .unwrap();
    sqlx::query("ALTER TABLE repositories RENAME TO repositories_away")
        .execute(&database)
        .await
        .unwrap();
    *spy.refuse.lock().unwrap() = None;
    eventually(TIMEOUT, "the retry that cannot read the store", || async {
        let sync = sync_of(&local).await;
        sync.state == SyncState::Failed
            && sync
                .error
                .is_some_and(|error| error.contains("reading the local store"))
    })
    .await;
    sqlx::query("ALTER TABLE repositories_away RENAME TO repositories")
        .execute(&database)
        .await
        .unwrap();
    eventually(TIMEOUT, "the description on the host", || async {
        let far_side: RepositoryDto = far.get(&format!("/v1/repositories/{}", theirs.id)).await;
        far_side.description.as_deref() == Some("new words")
    })
    .await;
    until_in_sync(&local).await;
    local.state.hosts.shutdown().await;
}

/// A created repository that the host clones takes one read of the host
/// list: the clone answers the registration, which pairs with no second
/// read (daemon-link, "Cloned repository in the list").
#[tokio::test]
async fn a_created_repository_that_the_host_clones_reads_the_list_once() {
    let (far, spy, local, _dir) = spied(Digest::Real, TIMEOUT).await;
    far.forge_origin("acme/gadgets");
    local.state.hosts.start();
    until_in_sync(&local).await;
    spy.forget();
    forge_repository(
        &local,
        "gadgets-here",
        "acme/gadgets",
        json!({"description": "Local words."}),
    )
    .await;
    let destination = workspace(&far, "gadgets");
    let cloned = eventually_some(TIMEOUT, "the clone registered on the host", || async {
        registered_at(&far, &destination).await
    })
    .await;
    eventually(TIMEOUT, "the settings on the clone", || async {
        let far_side: RepositoryDto = far.get(&format!("/v1/repositories/{}", cloned.id)).await;
        far_side.description.as_deref() == Some("Local words.")
    })
    .await;
    until_in_sync(&local).await;
    assert_eq!(spy.count("POST /v1/repositories/clone"), 1);
    assert_eq!(spy.count("GET /v1/repositories"), 1, "{:?}", spy.writes());
    local.state.hosts.shutdown().await;
}

/// A deletion that waits for its retry behind another held retry is
/// checked against the local state when it runs: a workflow made again in
/// the meantime goes to the host, and is never deleted there (hosts, "Change
/// that supersedes a deletion").
#[tokio::test]
async fn a_deletion_retry_after_the_item_is_made_again_writes_the_item() {
    let far = harness().await;
    let gate = Gate::new();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    serve_gated(&far, listener, &gate);
    let (local, _dir) = local_with_host(&format!("http://{address}")).await;
    create_workflow(&local, "first", "one").await;
    create_workflow(&local, "gone", "one").await;
    local.state.hosts.start();
    until_in_sync(&local).await;
    // A repository of the host defaults to each workflow, so the host
    // refuses to delete either.
    let mut users = Vec::new();
    for name in ["first", "gone"] {
        let repository = plain_repository(&far, &format!("uses-{name}")).await;
        let _: RepositoryDto = far
            .json(
                put_json(
                    &format!("/v1/repositories/{}", repository.id),
                    json!({"default_workflow": name}),
                ),
                StatusCode::OK,
            )
            .await;
        users.push(repository);
    }
    for name in ["first", "gone"] {
        let (status, _) = local.send(delete(&format!("/v1/workflows/{name}"))).await;
        assert_eq!(status, StatusCode::NO_CONTENT);
    }
    eventually(TIMEOUT, "both deletions refused", || async {
        let answered = gate.answered.lock().unwrap();
        answered
            .iter()
            .any(|seen| seen == "DELETE /v1/workflows/first")
            && answered
                .iter()
                .any(|seen| seen == "DELETE /v1/workflows/gone")
    })
    .await;
    // The retry of the first deletion waits at the host. The second waits
    // behind it in the same round.
    gate.hold_only(&["DELETE /v1/workflows/first"]);
    eventually(TIMEOUT, "the retry of the first deletion held", || async {
        gate.held_requests
            .lock()
            .unwrap()
            .iter()
            .any(|seen| seen == "DELETE /v1/workflows/first")
    })
    .await;
    // The host would now take the second deletion, and the workflow is made
    // again here.
    let _: RepositoryDto = far
        .json(
            put_json(
                &format!("/v1/repositories/{}", users[1].id),
                json!({"default_workflow": "develop-review-merge"}),
            ),
            StatusCode::OK,
        )
        .await;
    let deletes_before = gate
        .answered
        .lock()
        .unwrap()
        .iter()
        .filter(|seen| *seen == "DELETE /v1/workflows/gone")
        .count();
    create_workflow(&local, "gone", "two").await;
    gate.release();

    eventually(TIMEOUT, "the workflow made again on the host", || async {
        workflow_on(&far, "gone")
            .await
            .is_some_and(|item| item.document == flow("gone", "two"))
    })
    .await;
    assert_quiet(async || {
        let deletes_after = gate
            .answered
            .lock()
            .unwrap()
            .iter()
            .filter(|seen| *seen == "DELETE /v1/workflows/gone")
            .count();
        assert_eq!(
            deletes_after, deletes_before,
            "the host deleted the workflow made again"
        );
        assert!(workflow_on(&far, "gone").await.is_some());
    })
    .await;
    local.state.hosts.shutdown().await;
}

/// A far daemon that discovered the model `stub:remote-model` and the agent
/// `remote-only`, and a local daemon with neither whose `host_check` is far
/// longer than any wait of a test: only a wake-up can reach the host in time.
async fn far_with_models_and_slow_local() -> (Harness, Harness, tempfile::TempDir, tempfile::TempDir)
{
    far_agent_and_slow_local("remote-only").await
}

/// [`far_with_models_and_slow_local`], with the agent of the host named.
async fn far_agent_and_slow_local(
    agent: &str,
) -> (Harness, Harness, tempfile::TempDir, tempfile::TempDir) {
    let stub_dir = tempfile::tempdir().unwrap();
    let mut offer = crate::common::acp::script();
    offer["config_options"] = json!([{
        "id": "model-id", "name": "Model", "category": "model", "type": "select",
        "currentValue": "remote-model",
        "options": [
            {"value": "remote-model", "name": "Remote"},
            {"value": "spare-model", "name": "Spare"},
        ],
    }]);
    let stub = crate::common::acp::stub_acp_agent(stub_dir.path(), offer);
    let far = harness()
        .home(crate::common::acp::registry_home_as(&stub, agent))
        .discover_agents()
        .await;
    crate::common::acp::discovery_accepted(&far, &stub, agent).await;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    serve(&far, listener);
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::write(
        home.join("host-fixture.toml"),
        format!("[hosts.far]\nendpoint = \"http://{address}\"\n"),
    )
    .unwrap();
    std::fs::write(home.join("config.toml"), "").unwrap();
    let local = harness()
        .home(home)
        .timeouts(Timeouts {
            host_unanswered: TIMEOUT,
            host_check: TIMEOUT * 20,
            ..Timeouts::default()
        })
        .await;
    (far, local, dir, stub_dir)
}

/// A model only a ready host discovered can be ranked and turned off on
/// `local`, and each write reaches the host at once, not at the next
/// `host_check`.
#[tokio::test]
async fn a_model_only_a_ready_host_carries_is_written_and_synced_at_once() {
    let (far, local, _dir, _stub) = far_with_models_and_slow_local().await;
    local.state.hosts.start();
    eventually(TIMEOUT, "the host ready", || async {
        let hosts: Vec<HostDto> = local.get("/v1/hosts").await;
        hosts[1].status == HostStatus::Ready
    })
    .await;
    let model = "remote-only:remote-model";

    let _: ariadne_api::models::ModelDto = local
        .json(
            put_json("/v1/models/rank", json!({"id": model, "rank": "local"})),
            StatusCode::OK,
        )
        .await;
    eventually(TIMEOUT, "the rank on the host", || async {
        far.get::<Vec<ariadne_api::models::ModelDto>>("/v1/models")
            .await
            .iter()
            .any(|m| m.id == model && m.rank.is_some_and(|r| r.as_str() == "local"))
    })
    .await;

    let _: ariadne_api::models::ModelDto = local
        .json(
            put_json("/v1/models/enabled", json!({"id": model, "enabled": false})),
            StatusCode::OK,
        )
        .await;
    eventually(TIMEOUT, "the flag on the host", || async {
        far.get::<Vec<ariadne_api::models::ModelDto>>("/v1/models")
            .await
            .iter()
            .any(|m| m.id == model && !m.enabled)
    })
    .await;

    let _: ariadne_api::models::BatchUpdateModelsResponse = local
        .json(
            put_json(
                "/v1/models/batch",
                json!({"models": [{"id": model, "rank": "fast", "enabled": true}]}),
            ),
            StatusCode::OK,
        )
        .await;
    eventually(TIMEOUT, "the batch on the host", || async {
        far.get::<Vec<ariadne_api::models::ModelDto>>("/v1/models")
            .await
            .iter()
            .any(|m| m.id == model && m.enabled && m.rank.is_some_and(|r| r.as_str() == "fast"))
    })
    .await;
}

/// A gateway that only the host has gives rows that only the host lists. Their
/// rank is fixed here too, and the switch works.
#[tokio::test]
async fn a_gateway_row_that_only_a_ready_host_lists_takes_no_rank() {
    let (far, local, _dir, _stub) = far_agent_and_slow_local("claude-acp").await;
    let gateway = Listing::start().await;
    gateway::register(&far, &gateway.base_url).await;
    let _: serde_json::Value = far
        .json(
            put_json(
                "/v1/ai-gateways/stub/coding-models",
                json!({"models": [gateway::CHAT_MODEL]}),
            ),
            StatusCode::OK,
        )
        .await;
    local.state.hosts.start();
    eventually(TIMEOUT, "the host ready", || async {
        let hosts: Vec<HostDto> = local.get("/v1/hosts").await;
        hosts[1].status == HostStatus::Ready
    })
    .await;
    let row = "claude-acp:stub/chat-stub";
    for request in [
        put_json("/v1/models/rank", json!({"id": row, "rank": "fast"})),
        put_json(
            "/v1/models/batch",
            json!({"models": [{"id": "claude-acp:remote-model", "rank": "fast"},
                              {"id": row, "rank": "fast"}]}),
        ),
        put_json(
            "/v1/models/batch",
            json!({"models": [{"id": row, "rank": null}]}),
        ),
    ] {
        let error = local.error(request, StatusCode::CONFLICT).await;
        assert_eq!(error.error.code, "model_rank_fixed");
    }
    let ranks = local.store.model_ranks().await.unwrap();
    assert!(!ranks.contains_key(row), "{ranks:?}");
    assert!(!ranks.contains_key("claude-acp:remote-model"), "{ranks:?}");
    let answer: serde_json::Value = local
        .json(
            put_json(
                "/v1/models/batch",
                json!({"models": [{"id": row, "enabled": false}]}),
            ),
            StatusCode::OK,
        )
        .await;
    assert_eq!(
        answer["models"],
        json!([{"id": row, "enabled": false, "rank": "local"}])
    );
}

/// Neither `local` nor a ready host carries the model or the agent: 404 and
/// 400 as before.
#[tokio::test]
async fn an_id_no_daemon_carries_is_still_refused() {
    let (_far, local, _dir, _stub) = far_with_models_and_slow_local().await;
    local.state.hosts.start();
    eventually(TIMEOUT, "the host ready", || async {
        let hosts: Vec<HostDto> = local.get("/v1/hosts").await;
        hosts[1].status == HostStatus::Ready
    })
    .await;
    for uri in ["/v1/models/rank", "/v1/models/enabled"] {
        let body = json!({"id": "remote-only:nothing", "rank": "fast", "enabled": false});
        let _ = local
            .error(put_json(uri, body), StatusCode::NOT_FOUND)
            .await;
    }
    let _ = local
        .error(
            put_json("/v1/agents/nobody", json!({"extra_flags": []})),
            StatusCode::BAD_REQUEST,
        )
        .await;
}

/// An agent only a ready host lists takes flags on `local`, and the flags
/// reach the host.
#[tokio::test]
async fn an_agent_only_a_ready_host_lists_takes_flags() {
    let (_far, local, _dir, _stub) = far_with_models_and_slow_local().await;
    local.state.hosts.start();
    eventually(TIMEOUT, "the host ready", || async {
        let hosts: Vec<HostDto> = local.get("/v1/hosts").await;
        hosts[1].status == HostStatus::Ready
    })
    .await;
    let config: ariadne_api::agents::AgentConfigDto = local
        .json(
            put_json("/v1/agents/remote-only", json!({"extra_flags": ["--x"]})),
            StatusCode::OK,
        )
        .await;
    assert_eq!(config.extra_flags, ["--x"]);
}

/// Make the host refuse to delete the skill `name`: a workflow that only the
/// host has names it.
async fn refuse_deletion_of(far: &Harness, name: &str) {
    let document = format!(
        "name: far-{name}\nsteps:\n  - id: build\n    title: Build\n    description: Do the work.\n    skills: [{name}]\n"
    );
    let _: WorkflowDto = far
        .json(
            post_json(
                "/v1/workflows",
                json!({"name": format!("far-{name}"), "document": document}),
            ),
            StatusCode::CREATED,
        )
        .await;
}

/// Let the host delete the skill `name` again.
async fn allow_deletion_of(far: &Harness, name: &str) {
    let (status, _) = far.send(delete(&format!("/v1/workflows/far-{name}"))).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
}

/// The problem of the item `item`, if the sync lists one.
fn problem<'a>(sync: &'a HostSyncDto, item: &str) -> Option<&'a SyncProblemDto> {
    sync.problems.iter().find(|problem| problem.item == item)
}

/// A local skill `name`, in sync on the host, whose deletion the host refuses.
async fn refused_skill(far: &Harness, local: &Harness, name: &str) {
    let _: SkillDto = local
        .json(
            post_json(
                "/v1/skills",
                json!({"name": name, "document": skill(name, "local")}),
            ),
            StatusCode::CREATED,
        )
        .await;
    eventually(TIMEOUT, "the skill on the host", || async {
        skill_on(far, name).await.is_some()
    })
    .await;
    refuse_deletion_of(far, name).await;
    let (status, _) = local.send(delete(&format!("/v1/skills/{name}"))).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
}

/// The milliseconds from the time `from` to the time `to`, both RFC 3339.
fn millis_between(from: &str, to: &str) -> i64 {
    let from = chrono::DateTime::parse_from_rfc3339(from).unwrap();
    let to = chrono::DateTime::parse_from_rfc3339(to).unwrap();
    (to - from).num_milliseconds()
}

#[tokio::test]
async fn every_failed_push_is_a_problem_until_a_push_repairs_it() {
    let (far, local, _dir) = far_and_local().await;
    assert_eq!(sync_of(&local).await.last_in_sync_at, None);
    local.state.hosts.start();
    until_in_sync(&local).await;
    let first_in_sync = sync_of(&local).await.last_in_sync_at.unwrap();
    assert_eq!(sync_of(&local).await.next_retry_at, None);

    refused_skill(&far, &local, "first").await;
    // The host can be in sync again between the push of the skill and the
    // refused deletion. From the first failure on it is not.
    let last_in_sync = eventually_some(TIMEOUT, "the first failure", || async {
        let sync = sync_of(&local).await;
        (sync.state == SyncState::Failed).then_some(sync.last_in_sync_at)
    })
    .await;
    refused_skill(&far, &local, "second").await;
    // Both refused pushes are listed, and each retry counts.
    let sync = eventually_some(TIMEOUT, "both failures, each tried again", || async {
        let sync = sync_of(&local).await;
        let tried = |item| problem(&sync, item).is_some_and(|problem| problem.attempts >= 2);
        (tried("skill first") && tried("skill second")).then_some(sync)
    })
    .await;
    assert_eq!(sync.state, SyncState::Failed);
    assert_eq!(sync.problems.len(), 2, "{:?}", sync.problems);
    for problem in &sync.problems {
        assert_eq!(problem.kind, SyncProblemKind::Failure);
        assert!(!problem.message.is_empty());
        assert!(!problem.message.starts_with("skill"), "{}", problem.message);
        chrono::DateTime::parse_from_rfc3339(&problem.at).unwrap();
    }
    // `error` keeps the reason of the last failure, with its prefix.
    let error = sync.error.clone().unwrap();
    assert!(
        sync.problems
            .iter()
            .any(|problem| error == format!("{}: {}", problem.item, problem.message)),
        "{error}"
    );
    chrono::DateTime::parse_from_rfc3339(sync.next_retry_at.as_deref().unwrap()).unwrap();
    assert_eq!(sync.last_in_sync_at, Some(last_in_sync.unwrap()));

    // The repaired push leaves the list; the other stays.
    let mut rx = local.bus.subscribe();
    allow_deletion_of(&far, "first").await;
    let repaired = loop {
        let event = next_event(
            &mut rx,
            |event| matches!(&event.event, DomainEvent::HostUpdated(host) if host.name == "far"),
        )
        .await;
        let DomainEvent::HostUpdated(host) = event.event else {
            unreachable!()
        };
        if problem(&host.sync, "skill first").is_none() {
            break host.sync;
        }
    };
    assert!(problem(&repaired, "skill second").is_some(), "{repaired:?}");

    allow_deletion_of(&far, "second").await;
    until_in_sync(&local).await;
    let sync = sync_of(&local).await;
    assert_eq!(sync.problems, Vec::new());
    assert_eq!(sync.next_retry_at, None);
    let again = sync.last_in_sync_at.unwrap();
    assert!(millis_between(&first_in_sync, &again) > 0, "{again}");
}

#[tokio::test]
async fn the_problems_of_a_host_that_leaves_ready_stay_until_a_push_repairs_them() {
    let far = harness().await;
    let gate = Gate::new();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    serve_gated(&far, listener, &gate);
    let (local, _dir) = local_with_host(&format!("http://{address}")).await;
    local.state.hosts.start();
    until_in_sync(&local).await;
    refused_skill(&far, &local, "shared").await;
    eventually(TIMEOUT, "the refused push listed", || async {
        problem(&sync_of(&local).await, "skill shared").is_some()
    })
    .await;

    let mut events = local.bus.subscribe();
    gate.health_off.store(true, Ordering::SeqCst);
    let _: HostDto = local
        .json(post("/v1/hosts/far/reconnect"), StatusCode::OK)
        .await;
    // The update that shows the host down shows its sync too: no client
    // reads a down host as `failed`.
    let sync = loop {
        let host = next_host(&mut events).await;
        if host.status == HostStatus::Down {
            break host.sync;
        }
    };
    assert_eq!(sync.state, SyncState::Pending);
    assert_eq!(sync.error, None);
    assert_eq!(sync.next_retry_at, None);
    let kept = problem(&sync, "skill shared").unwrap();
    assert_eq!(kept.kind, SyncProblemKind::Failure);

    allow_deletion_of(&far, "shared").await;
    gate.health_off.store(false, Ordering::SeqCst);
    until_in_sync(&local).await;
    assert_eq!(sync_of(&local).await.problems, Vec::new());
    assert!(skill_on(&far, "shared").await.is_none());
}

/// A warning shows only while the sync is `in_sync` or `pending_restart`
/// (hosts, "Skill warnings as problems"), so the update that shows the host
/// down lists none.
#[tokio::test]
async fn a_host_that_leaves_ready_lists_no_warning() {
    let far = harness().await;
    let gate = Gate::new();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    serve_gated(&far, listener, &gate);
    let (local, _dir) = local_with_host(&format!("http://{address}")).await;
    let document = format!(
        "{}\n[external](../external.txt)\n",
        skill("bundle", "links")
    );
    let _: SkillDto = local
        .json(
            post_json(
                "/v1/skills",
                json!({"name": "bundle", "document": document}),
            ),
            StatusCode::CREATED,
        )
        .await;
    local.state.hosts.start();
    until_in_sync(&local).await;
    let before = sync_of(&local).await;
    assert_eq!(before.problems.len(), 1);
    assert_eq!(before.problems[0].kind, SyncProblemKind::Warning);

    let mut events = local.bus.subscribe();
    gate.health_off.store(true, Ordering::SeqCst);
    let _: HostDto = local
        .json(post("/v1/hosts/far/reconnect"), StatusCode::OK)
        .await;
    let sync = loop {
        let host = next_host(&mut events).await;
        if host.status == HostStatus::Down {
            break host.sync;
        }
    };
    assert_eq!(sync.problems, Vec::new());
    assert_eq!(sync.last_in_sync_at, before.last_in_sync_at);
}

/// The next update of the host `far`.
async fn next_host(events: &mut Receiver<BusEvent>) -> HostDto {
    let event = next_event(
        events,
        |event| matches!(&event.event, DomainEvent::HostUpdated(host) if host.name == "far"),
    )
    .await;
    let DomainEvent::HostUpdated(host) = event.event else {
        unreachable!()
    };
    host
}

/// The gate holds the push of a new skill while it is deleted, so the push
/// ends on a skill that is gone. No update lists a problem for it.
#[tokio::test]
async fn a_skill_deleted_during_its_push_is_no_problem() {
    let far = harness().await;
    let gate = Gate::new();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    serve_gated(&far, listener, &gate);
    let (local, _dir) = local_with_host(&format!("http://{address}")).await;
    local.state.hosts.start();
    until_in_sync(&local).await;

    let mut held = gate.held_events.subscribe();
    gate.hold_only(&["PUT /v1/skills/shared"]);
    let _: SkillDto = local
        .json(
            post_json(
                "/v1/skills",
                json!({"name": "shared", "document": skill("shared", "local")}),
            ),
            StatusCode::CREATED,
        )
        .await;
    tokio::time::timeout(TIMEOUT, held.recv())
        .await
        .expect("the push of the skill reaches the host")
        .unwrap();
    let mut events = local.bus.subscribe();
    let (status, _) = local.send(delete("/v1/skills/shared")).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    gate.held.store(false, Ordering::SeqCst);
    gate.permits.add_permits(1);

    loop {
        let sync = next_host(&mut events).await.sync;
        assert_eq!(sync.problems, Vec::new(), "{sync:?}");
        if sync.state == SyncState::InSync {
            break;
        }
    }
    assert!(skill_on(&far, "shared").await.is_none());
}

#[tokio::test]
async fn a_sync_request_pushes_everything_at_once() {
    let far = harness().await;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    serve(&far, listener);
    // No retry of its own comes within the test.
    let (local, _dir) = local_with_agents(
        &format!("http://{address}"),
        RUNS_OUT / 10,
        None,
        TIMEOUT * 4,
    )
    .await;
    local.state.hosts.start();
    until_in_sync(&local).await;
    refused_skill(&far, &local, "shared").await;
    eventually(TIMEOUT, "the refused push listed", || async {
        sync_of(&local).await.state == SyncState::Failed
    })
    .await;
    allow_deletion_of(&far, "shared").await;

    let host: HostDto = local
        .json(post("/v1/hosts/far/sync"), StatusCode::ACCEPTED)
        .await;
    assert_eq!(host.name, "far");
    until_in_sync(&local).await;
    assert!(skill_on(&far, "shared").await.is_none());
    assert_eq!(sync_of(&local).await.problems, Vec::new());
}

#[tokio::test]
async fn a_sync_request_keeps_warnings_for_matching_skills() {
    let (_far, spy, local, _dir) = spied(Digest::Real, TIMEOUT).await;
    let document = format!(
        "{}\n[external](../external.txt)\n",
        skill("bundle", "links")
    );
    let _: SkillDto = local
        .json(
            post_json(
                "/v1/skills",
                json!({"name": "bundle", "document": document}),
            ),
            StatusCode::CREATED,
        )
        .await;
    local.state.hosts.start();
    until_in_sync(&local).await;
    let before = sync_of(&local).await;
    assert_eq!(before.problems.len(), 1);
    assert_eq!(before.problems[0].kind, SyncProblemKind::Warning);
    spy.forget();

    let _: HostDto = local
        .json(post("/v1/hosts/far/sync"), StatusCode::ACCEPTED)
        .await;
    until_in_sync(&local).await;
    let after = sync_of(&local).await;
    assert_eq!(after.problems, before.problems);
    assert_eq!(after.error, before.error);
    assert_eq!(spy.count("PUT /v1/skills/bundle"), 0);
}

#[tokio::test]
async fn a_repository_batch_clears_a_repaired_problem_while_another_stays() {
    let (far, spy, local, _dir) = spied_retrying(Digest::Real, TIMEOUT, TIMEOUT).await;
    let first = forge_repository(
        &local,
        "first",
        "acme/first",
        json!({"description": "first"}),
    )
    .await;
    let second = forge_repository(
        &local,
        "second",
        "acme/second",
        json!({"description": "second"}),
    )
    .await;
    let first_far = forge_repository(&far, "first", "acme/first", json!({})).await;
    let second_far = forge_repository(&far, "second", "acme/second", json!({})).await;
    let first_path = format!("/v1/repositories/{}", first_far.id);
    let second_path = format!("/v1/repositories/{}", second_far.id);
    let first_item = format!("repository {}", first.id);
    let second_item = format!("repository {}", second.id);
    *spy.refuse.lock().unwrap() = Some(first_path.clone());
    local.state.hosts.start();
    eventually(TIMEOUT, "first settings refused", || async {
        problem(&sync_of(&local).await, &first_item).is_some()
    })
    .await;

    let _: RepositoryDto = far
        .json(
            put_json(&second_path, json!({"description": "drift"})),
            StatusCode::OK,
        )
        .await;
    *spy.refuse.lock().unwrap() = Some(second_path);
    let _: HostDto = local
        .json(post("/v1/hosts/far/sync"), StatusCode::ACCEPTED)
        .await;
    let sync = eventually_some(TIMEOUT, "second settings refused", || async {
        let sync = sync_of(&local).await;
        problem(&sync, &second_item).is_some().then_some(sync)
    })
    .await;
    let repaired: RepositoryDto = far.get(&first_path).await;
    assert_eq!(repaired.description.as_deref(), Some("first"));
    assert!(problem(&sync, &first_item).is_none(), "{:?}", sync.problems);
}

#[tokio::test]
async fn a_sync_request_resets_the_retry_backoff() {
    let (far, local, _dir) = far_and_local().await;
    local.state.hosts.start();
    until_in_sync(&local).await;
    refused_skill(&far, &local, "shared").await;
    // The first wait of the backoff, as `local_with_host` sets it.
    let base = i64::try_from((RUNS_OUT / 3).as_millis()).unwrap();
    // The wait from the last failure to the next retry.
    let wait = |sync: &HostSyncDto| {
        millis_between(
            &problem(sync, "skill shared").unwrap().at,
            sync.next_retry_at.as_deref().unwrap(),
        )
    };
    let attempts = eventually_some(TIMEOUT, "the backoff doubled twice", || async {
        let sync = sync_of(&local).await;
        let failed = sync.next_retry_at.is_some() && problem(&sync, "skill shared").is_some();
        (failed && wait(&sync) >= 4 * base - 1)
            .then(|| problem(&sync, "skill shared").unwrap().attempts)
    })
    .await;

    let _: HostDto = local
        .json(post("/v1/hosts/far/sync"), StatusCode::ACCEPTED)
        .await;
    let reset = eventually_some(TIMEOUT, "the push of the request failed", || async {
        let sync = sync_of(&local).await;
        let tried = sync.next_retry_at.is_some()
            && problem(&sync, "skill shared").is_some_and(|problem| problem.attempts > attempts);
        tried.then(|| wait(&sync))
    })
    .await;
    assert!(
        reset < 2 * base,
        "{reset} ms, against a first wait of {base} ms"
    );
}

#[tokio::test]
async fn the_sync_route_refuses_local_an_unknown_host_and_one_not_ready() {
    // Nothing answers there, and the hosts are not started: `far` is not `ready`.
    let (local, _dir) = local_with_host("http://127.0.0.1:9").await;
    for (path, status, code) in [
        (
            "/v1/hosts/local/sync",
            StatusCode::BAD_REQUEST,
            "invalid_request",
        ),
        ("/v1/hosts/nowhere/sync", StatusCode::NOT_FOUND, "not_found"),
        ("/v1/hosts/far/sync", StatusCode::CONFLICT, "host_not_ready"),
    ] {
        let (got, body) = local.send(post(path)).await;
        assert_eq!(got, status, "{path}");
        let body: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(body["error"]["code"], code, "{body}");
        assert!(
            body["error"]["message"]
                .as_str()
                .is_some_and(|m| !m.is_empty())
        );
    }
    let (_, body) = local.send(post("/v1/hosts/far/sync")).await;
    let body: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert!(
        body["error"]["message"]
            .as_str()
            .unwrap()
            .contains("connecting"),
        "{body}"
    );
}

#[tokio::test]
async fn openapi_carries_the_sync_route_and_the_problems() {
    let h = harness().await;
    let doc: serde_json::Value = h.get("/api-docs/openapi.json").await;
    let route = &doc["paths"]["/v1/hosts/{name}/sync"]["post"];
    assert!(route.is_object(), "{}", doc["paths"]);
    let accepted = route["responses"]["202"].to_string();
    assert!(accepted.contains("HostDto"), "{accepted}");
    for status in ["400", "404", "409"] {
        assert_eq!(
            route["responses"][status]["content"]["application/json"]["schema"]["$ref"],
            "#/components/schemas/ErrorBody",
            "{route}"
        );
    }
    let sync = doc["components"]["schemas"]["HostSyncDto"].to_string();
    for field in ["problems", "last_in_sync_at", "next_retry_at"] {
        assert!(sync.contains(field), "{sync}");
    }
    let problem = doc["components"]["schemas"]["SyncProblemDto"].to_string();
    for field in ["kind", "item", "message", "at", "attempts"] {
        assert!(problem.contains(field), "{problem}");
    }
}

#[tokio::test]
async fn a_sync_request_during_a_retry_drops_the_problem_the_retry_repaired() {
    let far = harness().await;
    let gate = Gate::new();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    serve_gated(&far, listener, &gate);
    let (local, _dir) = local_with_host(&format!("http://{address}")).await;
    local.state.hosts.start();
    until_in_sync(&local).await;
    // `first` fails first, so each retry round tries it before `second`.
    refused_skill(&far, &local, "first").await;
    eventually(TIMEOUT, "the first failure listed", || async {
        problem(&sync_of(&local).await, "skill first").is_some()
    })
    .await;
    refused_skill(&far, &local, "second").await;
    eventually(TIMEOUT, "both failures listed", || async {
        let sync = sync_of(&local).await;
        problem(&sync, "skill first").is_some() && problem(&sync, "skill second").is_some()
    })
    .await;

    let mut held = gate.held_events.subscribe();
    gate.hold_only(&["DELETE /v1/skills/first", "DELETE /v1/skills/second"]);
    let mut next_held = async || {
        tokio::time::timeout(TIMEOUT, held.recv())
            .await
            .expect("a held retry")
            .unwrap()
    };
    // Hold a retry of `first`. A retry of `second` from a round under way
    // goes on, refused.
    while next_held().await != "DELETE /v1/skills/first" {
        gate.permits.add_permits(1);
    }
    // Repair `first`, then let its held retry land.
    allow_deletion_of(&far, "first").await;
    gate.permits.add_permits(1);
    // The same round then sends `second`, which the gate holds.
    assert_eq!(next_held().await, "DELETE /v1/skills/second");
    assert!(
        gate.answered
            .lock()
            .unwrap()
            .iter()
            .any(|answer| answer == "DELETE /v1/skills/first")
    );
    assert!(skill_on(&far, "first").await.is_none());

    let mut rx = local.bus.subscribe();
    let _: HostDto = local
        .json(post("/v1/hosts/far/sync"), StatusCode::ACCEPTED)
        .await;
    // The event of the cancelled retry already leaves the repaired problem out.
    let event = next_event(
        &mut rx,
        |event| matches!(&event.event, DomainEvent::HostUpdated(host) if host.name == "far"),
    )
    .await;
    let DomainEvent::HostUpdated(host) = event.event else {
        unreachable!()
    };
    assert_eq!(host.sync.state, SyncState::Pending);
    assert_eq!(host.sync.error, None);
    assert!(
        problem(&host.sync, "skill first").is_none(),
        "{:?}",
        host.sync
    );
    assert!(
        problem(&host.sync, "skill second").is_some(),
        "{:?}",
        host.sync
    );
    gate.release();
}

#[tokio::test]
async fn the_default_reaches_the_host_and_the_digest_repairs_its_drift() {
    use serde_json::Value;
    let (far, spy, local, _dir) = spied(Digest::Real, RUNS_OUT / 10).await;
    let stub = Listing::start().await;
    gateway::register(&local, &stub.base_url).await;
    let route = "/v1/decision-model";
    let blank = json!({"gateway": null, "model": null});
    let chosen = json!({"gateway": "stub", "model": gateway::MODEL});
    let _: Value = local
        .json(put_json(route, chosen.clone()), StatusCode::OK)
        .await;
    local.state.hosts.start();
    until_in_sync(&local).await;
    assert_eq!(far.get::<Value>(route).await, chosen);

    spy.forget();
    let _: Value = far
        .json(put_json(route, blank.clone()), StatusCode::OK)
        .await;
    eventually(TIMEOUT, "the default restored on the host", || async {
        far.get::<Value>(route).await == chosen
    })
    .await;
    assert_eq!(spy.writes(), ["PUT /v1/decision-model"]);

    let _: Value = local
        .json(put_json(route, blank.clone()), StatusCode::OK)
        .await;
    eventually(TIMEOUT, "the default cleared on the host", || async {
        far.get::<Value>(route).await == blank
    })
    .await;
    local.state.hosts.shutdown().await;
}

/// `GET /v1/repositories/{id}` of `h`.
async fn repository_of(h: &Harness, id: &str) -> RepositoryDto {
    h.get(&format!("/v1/repositories/{id}")).await
}

#[tokio::test]
async fn the_two_repository_options_reach_the_host() {
    let (far, local, _dir) = far_and_local().await;
    let mine = forge_repository(
        &local,
        "widgets-here",
        "acme/widgets",
        json!({"landing": "pr"}),
    )
    .await;
    let theirs = forge_repository(&far, "widgets-there", "acme/widgets", json!({})).await;
    assert_eq!(theirs.landing, Landing::Merge);
    local.state.hosts.start();
    until_in_sync(&local).await;
    let synced = repository_of(&far, &theirs.id).await;
    assert_eq!(synced.landing, Landing::Pr);
    assert_eq!(synced.specification, SpecificationTool::Openspec);

    let _: RepositoryDto = local
        .json(
            put_json(
                &format!("/v1/repositories/{}", mine.id),
                json!({"landing": "merge"}),
            ),
            StatusCode::OK,
        )
        .await;
    eventually(TIMEOUT, "the changed landing on the host", || async {
        repository_of(&far, &theirs.id).await.landing == Landing::Merge
    })
    .await;

    // The digest covers the option: a change made on the host is repaired.
    let _: RepositoryDto = far
        .json(
            put_json(
                &format!("/v1/repositories/{}", theirs.id),
                json!({"landing": "pr"}),
            ),
            StatusCode::OK,
        )
        .await;
    eventually(TIMEOUT, "the host edit repaired", || async {
        repository_of(&far, &theirs.id).await.landing == Landing::Merge
    })
    .await;
    local.state.hosts.shutdown().await;
}

/// Every request but a `GET` that the far daemon takes, as `METHOD path` with
/// its body.
type Writes = Arc<Mutex<Vec<(String, serde_json::Value)>>>;

/// `router`, writing down each request that is no `GET` into `writes`.
fn recording_writes(router: axum::Router, writes: Writes) -> axum::Router {
    router.layer(axum::middleware::from_fn(
        move |request: axum::extract::Request, next: axum::middleware::Next| {
            let writes = writes.clone();
            async move {
                if request.method() == axum::http::Method::GET {
                    return next.run(request).await;
                }
                let what = format!("{} {}", request.method(), request.uri().path());
                let (parts, body) = request.into_parts();
                let body = axum::body::to_bytes(body, usize::MAX).await.unwrap();
                let sent = serde_json::from_slice(&body).unwrap_or_default();
                writes.lock().unwrap().push((what, sent));
                next.run(axum::extract::Request::from_parts(
                    parts,
                    axum::body::Body::from(body),
                ))
                .await
            }
        },
    ))
}

#[tokio::test]
async fn a_host_of_the_release_before_gets_no_option_and_one_problem() {
    let far = harness().await;
    let before = Arc::new(AtomicBool::new(true));
    let writes = Writes::default();
    let router = recording_writes(
        crate::common::of_the_release_before(far.router.clone(), before.clone()),
        writes.clone(),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    let (local, _dir) = local_with_host(&endpoint).await;

    let settings = json!({
        "landing": "pr", "default_workflow": "develop-review-pr",
        "description": "mine", "permission_mode": "ask",
    });
    forge_repository(&local, "widgets-here", "acme/widgets", settings).await;
    let theirs = forge_repository(&far, "widgets-there", "acme/widgets", json!({})).await;
    for name in ["first-flow", "second-flow", "third-flow"] {
        create_workflow(&local, name, "mine").await;
    }
    local.state.hosts.start();

    // Each other setting goes there as before.
    eventually(TIMEOUT, "the other settings on the host", || async {
        let sync = sync_of(&local).await;
        repository_of(&far, &theirs.id).await.description.as_deref() == Some("mine")
            && sync.state == SyncState::Failed
    })
    .await;
    // A later change of a workflow goes nowhere. The skill that follows it
    // shows that its push has run.
    create_workflow(&local, "later-flow", "mine").await;
    let _: SkillDto = local
        .json(
            post_json(
                "/v1/skills",
                json!({"name": "later", "document": skill("later", "after the workflow")}),
            ),
            StatusCode::CREATED,
        )
        .await;
    eventually(TIMEOUT, "the later skill on the host", || async {
        skill_on(&far, "later").await.is_some()
    })
    .await;

    let sync = sync_of(&local).await;
    assert_eq!(sync.problems.len(), 1, "{:?}", sync.problems);
    assert_eq!(sync.problems[0].item, "workflows");
    assert_eq!(sync.problems[0].kind, SyncProblemKind::Failure);
    assert!(
        sync.problems[0]
            .message
            .contains("update Ariadne on host far"),
        "{}",
        sync.problems[0].message
    );
    let kept = repository_of(&far, &theirs.id).await;
    assert_eq!(kept.permission_mode, PermissionMode::Ask);
    assert_eq!(kept.default_workflow, "develop-review-merge");
    assert_eq!(kept.landing, Landing::Merge);
    assert!(workflow_on(&far, "first-flow").await.is_none());
    let seen = writes.lock().unwrap().clone();
    assert!(
        seen.iter().all(|(what, _)| !what.contains("/v1/workflows")),
        "{seen:?}"
    );
    let put = format!("PUT /v1/repositories/{}", theirs.id);
    let sent: Vec<_> = seen.iter().filter(|(what, _)| *what == put).collect();
    assert!(!sent.is_empty(), "{seen:?}");
    for (_, body) in sent {
        // A daemon of the release before refuses a field it does not know.
        assert!(body.get("landing").is_none(), "{body}");
        assert!(body.get("specification").is_none(), "{body}");
        assert!(body["default_workflow"].is_null(), "{body}");
    }

    // The host is updated.
    before.store(false, Ordering::SeqCst);
    until_in_sync(&local).await;
    assert_eq!(sync_of(&local).await.problems, Vec::new());
    assert!(workflow_on(&far, "later-flow").await.is_some());
    let updated = repository_of(&far, &theirs.id).await;
    assert_eq!(updated.landing, Landing::Pr);
    assert_eq!(updated.default_workflow, "develop-review-pr");
    local.state.hosts.shutdown().await;
}

/// A workflow document `name` with one include of `included`.
fn including(name: &str, included: &str) -> String {
    format!("name: {name}\nsteps:\n  - include: {included}\n")
}

async fn create_document(h: &Harness, name: &str, document: &str) {
    let _: WorkflowDto = h
        .json(
            post_json("/v1/workflows", json!({"name": name, "document": document})),
            StatusCode::CREATED,
        )
        .await;
}

/// `a-ship` is the first name, and it includes `z-finish`. The host refuses an
/// include that it does not have, so the full push sends `z-finish` first.
#[tokio::test]
async fn an_included_workflow_is_pushed_first() {
    let far = harness().await;
    let writes = Writes::default();
    let router = recording_writes(far.router.clone(), writes.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    let (local, _dir) = local_with_host(&endpoint).await;
    create_document(&local, "z-finish", &flow("z-finish", "land it")).await;
    create_document(&local, "a-ship", &including("a-ship", "z-finish")).await;
    local.state.hosts.start();

    until_in_sync(&local).await;
    assert_eq!(sync_of(&local).await.problems, Vec::new());
    let order: Vec<String> = writes
        .lock()
        .unwrap()
        .iter()
        .filter(|(what, _)| what == "POST /v1/workflows")
        .map(|(_, body)| body["name"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(order, ["z-finish", "a-ship"]);
    assert_eq!(
        workflow_on(&far, "a-ship").await.unwrap().document,
        including("a-ship", "z-finish")
    );
    local.state.hosts.shutdown().await;
}

/// A workflow that only the host has includes the pushed one, and the new text
/// would break it: the host keeps its document, and says so once.
#[tokio::test]
async fn a_workflow_that_the_host_refuses_is_one_problem() {
    let far = harness().await;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = format!("http://{}", listener.local_addr().unwrap());
    serve(&far, listener);
    let before = flow("finish", "as before").replace("id: build", "id: land");
    create_document(&far, "finish", &before).await;
    create_document(
        &far,
        "far-ship",
        &format!("{}  - include: finish\n", flow("far-ship", "build it")),
    )
    .await;
    let (local, _dir) = local_with_host(&endpoint).await;
    create_document(&local, "finish", &flow("finish", "with a build")).await;
    local.state.hosts.start();

    eventually(TIMEOUT, "the refused push", || async {
        sync_of(&local).await.state == SyncState::Failed
    })
    .await;
    let sync = sync_of(&local).await;
    assert_eq!(sync.problems.len(), 1, "{:?}", sync.problems);
    assert_eq!(sync.problems[0].item, "workflow finish");
    assert_eq!(sync.problems[0].kind, SyncProblemKind::Failure);
    assert!(
        sync.problems[0]
            .message
            .contains("workflow far-ship includes finish"),
        "{}",
        sync.problems[0].message
    );
    assert_eq!(workflow_on(&far, "finish").await.unwrap().document, before);
    local.state.hosts.shutdown().await;
}

/// A host without `task-tree-v1` reads the text form alone, so a full push and
/// a later change send it no workflow.
#[tokio::test]
async fn a_host_of_the_release_before_gets_no_workflow() {
    let far = harness().await;
    let writes = Writes::default();
    let router = recording_writes(
        crate::common::of_the_release_before(far.router.clone(), Arc::new(AtomicBool::new(true))),
        writes.clone(),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    let (local, _dir) = local_with_host(&endpoint).await;
    create_document(&local, "finish", &flow("finish", "land it")).await;
    create_document(&local, "ship", &including("ship", "finish")).await;
    local.state.hosts.start();
    eventually(TIMEOUT, "the full push", || async {
        sync_of(&local).await.state == SyncState::Failed
    })
    .await;

    // The skill that follows the later change shows that its push has run.
    create_document(&local, "later", &flow("later", "after the push")).await;
    let _: SkillDto = local
        .json(
            post_json(
                "/v1/skills",
                json!({"name": "later", "document": skill("later", "after the workflow")}),
            ),
            StatusCode::CREATED,
        )
        .await;
    eventually(TIMEOUT, "the later skill on the host", || async {
        skill_on(&far, "later").await.is_some()
    })
    .await;

    let seen = writes.lock().unwrap().clone();
    assert!(
        seen.iter().all(|(what, _)| !what.contains("/v1/workflows")),
        "{seen:?}"
    );
    let sync = sync_of(&local).await;
    let items: Vec<&str> = sync.problems.iter().map(|p| p.item.as_str()).collect();
    assert_eq!(items, ["workflows"], "{:?}", sync.problems);
    local.state.hosts.shutdown().await;
}

/// A source of the release before pushes the text form. The words of the
/// refusal are all that it can show, so they say to update the source.
#[tokio::test]
async fn a_text_form_workflow_of_an_old_source_is_refused() {
    let far = harness().await;
    let documents = async || -> Vec<(String, String)> {
        let listed: Vec<WorkflowDto> = far.get("/v1/workflows").await;
        listed.into_iter().map(|w| (w.name, w.document)).collect()
    };
    let before = documents().await;
    let text = |name: &str| format!("workflow {name}\n  solo[Solo]\n    skills: coding\n");
    for request in [
        put_json(
            "/v1/workflows/develop-review-merge",
            json!({"document": text("develop-review-merge")}),
        ),
        post_json(
            "/v1/workflows",
            json!({"name": "old-flow", "document": text("old-flow")}),
        ),
    ] {
        let refusal = far.error(request, StatusCode::BAD_REQUEST).await;
        let message = refusal.error.message;
        assert!(message.contains("line 1"), "{message}");
        assert!(message.contains("update that daemon"), "{message}");
    }
    assert_eq!(documents().await, before);
}
