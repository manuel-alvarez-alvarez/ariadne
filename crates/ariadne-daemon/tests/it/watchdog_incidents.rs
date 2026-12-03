use super::common::forge::stub_forge_cli;
use super::common::{RUNS_OUT, TIMEOUT, eventually, harness, with_forge};
use serde_json::json;

#[tokio::test]
async fn a_forge_rate_limit_opens_and_a_good_fetch_ends_it() {
    let stub = stub_forge_cli(json!([
        {"args":["pr","list"],"exit":1,"stderr":"gh: API rate limit exceeded for user ID 1. (HTTP 403)"},
        {"args":["api","rate_limit"],"exit":1,"stderr":"not found"}
    ]));
    let h = harness()
        .forge_cli(&stub)
        .timeouts(ariadne_daemon::timeouts::Timeouts {
            forge_rate_limit_pause: RUNS_OUT,
            forge_poll: RUNS_OUT / 2,
            ..Default::default()
        })
        .await;
    h.store
        .update_watchdog_setting(Some(true), Some("codex-acp:model"), None)
        .await
        .unwrap();
    let repo = h.repository(&h.git_repo("repo")).await;
    with_forge(&h, &repo).await;
    eventually(TIMEOUT, "the rate limit incident", async || {
        !h.store
            .watchdog_incidents(None, Some("forge_rate_limited"), 100)
            .await
            .unwrap()
            .is_empty()
    })
    .await;
    let row = h
        .store
        .watchdog_incidents(None, Some("forge_rate_limited"), 100)
        .await
        .unwrap()
        .remove(0);
    assert_eq!(row.subject["id"], repo.id);
    assert_eq!(row.evidence["outcome"], "rate_limited");
    assert!(
        row.evidence["error"]
            .as_str()
            .unwrap()
            .contains("rate limit exceeded")
    );
    assert!(
        h.store
            .watchdog_incidents(None, Some("forge_fetch_failed"), 100)
            .await
            .unwrap()
            .is_empty()
    );
    stub.reprogram(json!([
        {"args":["pr","list"],"exit":0,"stdout":"[]"},
        {"args":["api","repos/acme/widgets/issues?state=open&per_page=100"],"exit":0,"stdout":"[]"}
    ]));
    h.state.forge_poll.wake(&repo.id);
    eventually(TIMEOUT, "the rate limit incident to close", async || {
        h.store.watchdog_incident(&row.id).await.unwrap().state == "closed"
    })
    .await;
    assert_eq!(
        h.store
            .watchdog_incident(&row.id)
            .await
            .unwrap()
            .close_reason
            .as_deref(),
        Some("cause_ended")
    );
}

#[tokio::test]
async fn a_refused_webhook_records_its_repository_or_the_daemon() {
    use ariadne_daemon::webhooks::WebhookListen;
    let h = harness().await;
    h.store
        .update_watchdog_setting(Some(true), Some("codex-acp:model"), None)
        .await
        .unwrap();
    let repo = h.repository(&h.git_repo("webhook")).await;
    let listen = WebhookListen::bind(&h.launcher.cfg, h.store.clone(), h.state.forge_poll.clone())
        .await
        .unwrap();
    let client = reqwest::Client::new();
    for (id, kind, subject_id) in [
        (&repo.id[..], "repository", &repo.id[..]),
        ("missing", "daemon", "daemon"),
    ] {
        let response = client
            .post(format!("http://{}/webhooks/github/{id}", listen.address()))
            .body("{}")
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), reqwest::StatusCode::UNAUTHORIZED);
        let rows = h
            .store
            .watchdog_incidents(None, Some("webhook_refused"), 100)
            .await
            .unwrap();
        let row = rows
            .iter()
            .find(|row| row.subject["id"] == subject_id)
            .expect("the refused webhook incident");
        assert_eq!(row.subject["type"], kind);
        assert_eq!(row.evidence["status"], 401);
        assert!(row.evidence.get("body").is_none());
    }
}

#[tokio::test]
async fn body_limit_refusals_before_extraction_record_the_subject() {
    use ariadne_daemon::webhooks::WebhookListen;
    let h = harness().await;
    h.store
        .update_watchdog_setting(Some(true), Some("codex-acp:model"), None)
        .await
        .unwrap();
    let repo = h.repository(&h.git_repo("webhook")).await;
    let listen = WebhookListen::bind(&h.launcher.cfg, h.store.clone(), h.state.forge_poll.clone())
        .await
        .unwrap();
    for id in [&repo.id[..], "missing"] {
        let response = reqwest::Client::new()
            .post(format!("http://{}/webhooks/github/{id}", listen.address()))
            .body(vec![b'x'; 1024 * 1024 + 1])
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), reqwest::StatusCode::PAYLOAD_TOO_LARGE);
        let rows = h
            .store
            .watchdog_incidents(None, Some("webhook_refused"), 100)
            .await
            .unwrap();
        let subject_id = if id == "missing" { "daemon" } else { id };
        let row = rows
            .iter()
            .find(|row| row.subject["id"] == subject_id)
            .expect("body refusal incident");
        assert_eq!(row.evidence["status"], 413);
    }
}

#[tokio::test]
async fn a_failed_incident_write_is_an_item_and_never_an_incident() {
    use ariadne_daemon::webhooks::WebhookListen;
    let h = harness().await;
    h.store
        .update_watchdog_setting(Some(true), Some("codex-acp:model"), None)
        .await
        .unwrap();
    let pool = sqlx::SqlitePool::connect(&format!(
        "sqlite://{}",
        h.dir.path().join("test.db").display()
    ))
    .await
    .unwrap();
    sqlx::query("CREATE TRIGGER refuse_incident BEFORE INSERT ON watchdog_incidents BEGIN SELECT RAISE(FAIL, 'incident write refused'); END").execute(&pool).await.unwrap();
    let listen = WebhookListen::bind(&h.launcher.cfg, h.store.clone(), h.state.forge_poll.clone())
        .await
        .unwrap();
    let url = format!("http://{}/webhooks/github/missing", listen.address());
    let client = reqwest::Client::new();
    assert_eq!(
        client.post(&url).body("{}").send().await.unwrap().status(),
        reqwest::StatusCode::UNAUTHORIZED
    );
    let attention: serde_json::Value = h.get("/v1/attention").await;
    let item = attention["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["id"] == "watchdog:incident_code")
        .expect("incident recording failure item");
    assert!(
        item["summary"]
            .as_str()
            .unwrap()
            .contains("incident write refused")
    );
    assert!(
        h.store
            .watchdog_incidents(None, None, 100)
            .await
            .unwrap()
            .is_empty()
    );
    sqlx::query("DROP TRIGGER refuse_incident")
        .execute(&pool)
        .await
        .unwrap();
    client.post(&url).body("{}").send().await.unwrap();
    let attention: serde_json::Value = h.get("/v1/attention").await;
    assert!(
        attention["items"]
            .as_array()
            .unwrap()
            .iter()
            .all(|item| item["id"] != "watchdog:incident_code")
    );
}

#[tokio::test]
async fn host_and_tunnel_incidents_follow_their_states() {
    use ariadne_api::hosts::{HostDto, HostKind, HostStatus, HostSyncDto, SyncState};
    use ariadne_api::repositories::{ForgeTunnelDto, TunnelState};
    let h = harness()
        .timeouts(ariadne_daemon::timeouts::Timeouts {
            watchdog_infrastructure_wait: RUNS_OUT,
            host_check: RUNS_OUT / 4,
            ..Default::default()
        })
        .await;
    h.store
        .update_watchdog_setting(Some(true), Some("codex-acp:model"), None)
        .await
        .unwrap();
    h.state.hosts.start();
    let mut host = HostDto {
        name: "builder".into(),
        color: None,
        kind: HostKind::Direct,
        endpoint: None,
        status: HostStatus::Down,
        error: Some("probe failed".into()),
        remote: None,
        sync: HostSyncDto::in_sync(),
        stats: None,
        pressure: None,
        held: false,
        held_reason: None,
    };
    host.sync.state = SyncState::Failed;
    host.sync.error = Some("push failed".into());
    h.bus.host_updated(host.clone());
    let mut tunnel = ForgeTunnelDto {
        enabled: true,
        state: TunnelState::Down,
        url: None,
        listen: None,
        since: "2000-01-01T00:00:00.000Z".into(),
        error: Some("connect failed".into()),
    };
    h.bus.forge_settings_updated(tunnel.clone());
    for kind in ["host_sync_failed", "host_down", "tunnel_down"] {
        eventually(TIMEOUT, kind, async || {
            !h.store
                .watchdog_incidents(None, Some(kind), 100)
                .await
                .unwrap()
                .is_empty()
        })
        .await;
    }
    host.status = HostStatus::Ready;
    host.sync = HostSyncDto::in_sync();
    h.bus.host_updated(host);
    tunnel.state = TunnelState::Up;
    h.bus.forge_settings_updated(tunnel);
    eventually(TIMEOUT, "all state incidents to close", async || {
        h.store
            .watchdog_incidents(None, None, 100)
            .await
            .unwrap()
            .is_empty()
    })
    .await;
    let rows = h
        .store
        .watchdog_incidents(Some("all"), None, 100)
        .await
        .unwrap();
    assert_eq!(rows.len(), 3);
    assert!(
        rows.iter()
            .all(|row| row.close_reason.as_deref() == Some("cause_ended"))
    );
    h.state.hosts.shutdown().await;
}

#[tokio::test]
async fn a_short_host_reconnect_records_nothing() {
    use ariadne_api::hosts::{HostDto, HostKind, HostStatus, HostSyncDto};
    let h = harness().await;
    h.store
        .update_watchdog_setting(Some(true), Some("codex-acp:model"), None)
        .await
        .unwrap();
    h.state.hosts.start();
    let mut host = HostDto {
        name: "builder".into(),
        color: None,
        kind: HostKind::Direct,
        endpoint: None,
        status: HostStatus::Down,
        error: None,
        remote: None,
        sync: HostSyncDto::in_sync(),
        stats: None,
        pressure: None,
        held: false,
        held_reason: None,
    };
    h.bus.host_updated(host.clone());
    host.status = HostStatus::Ready;
    h.bus.host_updated(host);
    // The following sync failure is a barrier on the same lossless stream.
    let mut barrier = h.state.hosts.list().remove(0);
    barrier.name = "barrier".into();
    barrier.sync.state = ariadne_api::hosts::SyncState::Failed;
    h.bus.host_updated(barrier);
    eventually(TIMEOUT, "the following host observation", async || {
        !h.store
            .watchdog_incidents(None, Some("host_sync_failed"), 100)
            .await
            .unwrap()
            .is_empty()
    })
    .await;
    assert!(
        h.store
            .watchdog_incidents(Some("all"), Some("host_down"), 100)
            .await
            .unwrap()
            .is_empty()
    );
    h.state.hosts.shutdown().await;
}

#[tokio::test]
async fn webhook_failures_record_nothing_while_the_switch_is_off() {
    use ariadne_daemon::webhooks::WebhookListen;
    let h = harness().await;
    let listen = WebhookListen::bind(&h.launcher.cfg, h.store.clone(), h.state.forge_poll.clone())
        .await
        .unwrap();
    let url = format!("http://{}/webhooks/github/missing", listen.address());
    let client = reqwest::Client::new();
    assert_eq!(
        client.post(&url).body("{}").send().await.unwrap().status(),
        reqwest::StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        client
            .post(&url)
            .body(vec![b'x'; 1024 * 1024 + 1])
            .send()
            .await
            .unwrap()
            .status(),
        reqwest::StatusCode::PAYLOAD_TOO_LARGE
    );
    assert!(
        h.store
            .watchdog_incidents(Some("all"), None, 100)
            .await
            .unwrap()
            .is_empty()
    );
}

#[tokio::test]
async fn an_api_internal_error_names_the_route_template() {
    use super::common::get;
    let h = harness().await;
    h.store
        .update_watchdog_setting(Some(true), Some("codex-acp:model"), None)
        .await
        .unwrap();
    let pool = sqlx::SqlitePool::connect(&format!(
        "sqlite://{}",
        h.dir.path().join("test.db").display()
    ))
    .await
    .unwrap();
    sqlx::query("ALTER TABLE dashboards RENAME TO held_dashboards")
        .execute(&pool)
        .await
        .unwrap();
    let (status, _) = h.send(get("/v1/dashboards/absent")).await;
    assert_eq!(status, axum::http::StatusCode::INTERNAL_SERVER_ERROR);
    let rows = h
        .store
        .watchdog_incidents(None, Some("api_internal_error"), 100)
        .await
        .unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].subject["type"], "location");
    assert_eq!(rows[0].subject["id"], "/v1/dashboards/{name}");
    assert_eq!(rows[0].evidence["status"], 500);
}

#[tokio::test]
async fn a_background_pass_failure_ends_after_a_successful_pass() {
    let h = harness().await;
    h.store
        .update_watchdog_setting(Some(true), Some("codex-acp:model"), None)
        .await
        .unwrap();
    let pool = sqlx::SqlitePool::connect(&format!(
        "sqlite://{}",
        h.dir.path().join("test.db").display()
    ))
    .await
    .unwrap();
    sqlx::query("ALTER TABLE agent_sessions RENAME TO held_sessions")
        .execute(&pool)
        .await
        .unwrap();
    let _: serde_json::Value = h.get("/v1/attention").await;
    let rows = h
        .store
        .watchdog_incidents(None, Some("background_loop_failed"), 100)
        .await
        .unwrap();
    assert!(!rows.is_empty());
    assert!(rows.iter().all(|row| {
        row.subject["type"] == "daemon"
            && row.evidence["error"]
                .as_str()
                .unwrap()
                .contains("agent_sessions")
    }));
    sqlx::query("ALTER TABLE held_sessions RENAME TO agent_sessions")
        .execute(&pool)
        .await
        .unwrap();
    let _: serde_json::Value = h.get("/v1/attention").await;
    assert!(
        h.store
            .watchdog_incidents(None, Some("background_loop_failed"), 100)
            .await
            .unwrap()
            .is_empty()
    );
}

#[tokio::test]
async fn a_far_host_incident_waits_for_every_task_to_be_reachable() {
    let h = harness().await;
    h.store
        .update_watchdog_setting(Some(true), Some("codex-acp:model"), None)
        .await
        .unwrap();
    h.state.hosts.start();
    let first = h.cast().await;
    let second = h
        .task_on(
            &first.goal,
            &first.repo,
            "second",
            super::common::test_pin(),
        )
        .await;
    h.task_runs_on_host(&first.task, "worker").await;
    h.task_runs_on_host(&second, "worker").await;
    h.store.set_host_unreachable("worker", true).await.unwrap();
    eventually(TIMEOUT, "the far host incident", async || {
        !h.store
            .watchdog_incidents(None, Some("far_host_unreachable"), 100)
            .await
            .unwrap()
            .is_empty()
    })
    .await;
    let mut events = h.bus.subscribe();
    h.store
        .set_far_task_unreachable(&first.task.id, false)
        .await
        .unwrap();
    super::common::next_event(&mut events, |event| matches!(&event.event, ariadne_api::stream::DomainEvent::TaskUpdated(update) if update.task.id == first.task.id && !update.task.host_unreachable)).await;
    let mut barrier = h.state.hosts.list().remove(0);
    barrier.name = "barrier".into();
    barrier.sync.state = ariadne_api::hosts::SyncState::Failed;
    h.bus.host_updated(barrier);
    eventually(TIMEOUT, "the observation barrier", async || {
        !h.store
            .watchdog_incidents(None, Some("host_sync_failed"), 100)
            .await
            .unwrap()
            .is_empty()
    })
    .await;
    assert!(
        !h.store
            .watchdog_incidents(None, Some("far_host_unreachable"), 100)
            .await
            .unwrap()
            .is_empty()
    );
    h.store
        .set_far_task_unreachable(&second.id, false)
        .await
        .unwrap();
    eventually(TIMEOUT, "the far host cause to end", async || {
        h.store
            .watchdog_incidents(None, Some("far_host_unreachable"), 100)
            .await
            .unwrap()
            .is_empty()
    })
    .await;
    h.state.hosts.shutdown().await;
}

#[tokio::test]
async fn a_relay_reconnect_failure_ends_when_the_session_is_retired() {
    let h = harness().await;
    h.store
        .update_watchdog_setting(Some(true), Some("codex-acp:model"), None)
        .await
        .unwrap();
    h.state.hosts.start();
    let session = h.lone_session("relay").await;
    h.store
        .set_session_place(&session.id, "tmux")
        .await
        .unwrap();
    h.store
        .set_session_status(&session.id, ariadne_core::SessionStatus::Idle)
        .await
        .unwrap();
    let directory = h.launcher.cfg.root.join("relays");
    std::fs::create_dir_all(&directory).unwrap();
    let socket =
        std::os::unix::net::UnixListener::bind(directory.join(format!("{}.sock", session.id)))
            .unwrap();
    let runtime = ariadne_daemon::acp::AcpRuntime::new(h.store.clone()).with_places(
        h.launcher.cfg.root.clone(),
        env!("CARGO_BIN_EXE_ariadned").into(),
        Some("none".into()),
    );
    assert_eq!(runtime.reconnect_relays().await.unwrap(), 0);
    let rows = h
        .store
        .watchdog_incidents(None, Some("relay_failed"), 100)
        .await
        .unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].subject["id"], session.id);
    h.store
        .set_session_status(&session.id, ariadne_core::SessionStatus::Exited)
        .await
        .unwrap();
    eventually(TIMEOUT, "the retired relay cause to end", async || {
        h.store
            .watchdog_incidents(None, Some("relay_failed"), 100)
            .await
            .unwrap()
            .is_empty()
    })
    .await;
    drop(socket);
    h.state.hosts.shutdown().await;
}

#[tokio::test]
async fn typed_incidents_survive_a_log_burst() {
    use ariadne_daemon::webhooks::WebhookListen;
    let h = harness().await;
    h.store
        .update_watchdog_setting(Some(true), Some("codex-acp:model"), None)
        .await
        .unwrap();
    let listen = WebhookListen::bind(&h.launcher.cfg, h.store.clone(), h.state.forge_poll.clone())
        .await
        .unwrap();
    for _ in 0..2048 {
        tracing::warn!("generic log burst");
    }
    let client = reqwest::Client::new();
    for _ in 0..3 {
        client
            .post(format!(
                "http://{}/webhooks/github/missing",
                listen.address()
            ))
            .body("{}")
            .send()
            .await
            .unwrap();
    }
    let rows = h
        .store
        .watchdog_incidents(None, Some("webhook_refused"), 100)
        .await
        .unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].count, 3);
}

#[tokio::test]
async fn a_hook_reconcile_error_ends_after_the_next_good_reconcile() {
    let stub = stub_forge_cli(json!([
        {"args":["pr","list"],"exit":0,"stdout":"[]"},
        {"args":["api"],"exit":1,"stderr":"admin rights required"}
    ]));
    let home = tempfile::tempdir().unwrap();
    std::fs::write(
        home.path().join("config.toml"),
        "webhook_public_url = \"https://hooks.example\"\n",
    )
    .unwrap();
    let h = harness()
        .home(home.path().to_path_buf())
        .forge_cli(&stub)
        .timeouts(ariadne_daemon::timeouts::Timeouts {
            forge_poll: RUNS_OUT,
            ..Default::default()
        })
        .await;
    h.store
        .update_watchdog_setting(Some(true), Some("codex-acp:model"), None)
        .await
        .unwrap();
    let repo = h.repository(&h.git_repo("hooks")).await;
    with_forge(&h, &repo).await;
    eventually(TIMEOUT, "the hook failure", async || {
        !h.store
            .watchdog_incidents(None, Some("hook_reconcile_error"), 100)
            .await
            .unwrap()
            .is_empty()
    })
    .await;
    let row = h
        .store
        .watchdog_incidents(None, Some("hook_reconcile_error"), 100)
        .await
        .unwrap()
        .remove(0);
    assert_eq!(row.subject["id"], repo.id);
    assert!(
        row.evidence["error"]
            .as_str()
            .unwrap()
            .contains("admin rights required")
    );
    stub.reprogram(json!([
        {"args":["pr","list"],"exit":0,"stdout":"[]"},
        {"args":["api","repos/acme/widgets/issues?state=open&per_page=100"],"exit":0,"stdout":"[]"},
        {"args":["api"],"exit":0,"stdout":"{\"id\":17}"}
    ]));
    eventually(TIMEOUT, "the hook failure to end", async || {
        h.store.watchdog_incident(&row.id).await.unwrap().state == "closed"
    })
    .await;
}

#[tokio::test]
async fn an_encoded_webhook_repository_keeps_its_subject_before_extraction() {
    use ariadne_daemon::webhooks::WebhookListen;
    let h = harness().await;
    h.store
        .update_watchdog_setting(Some(true), Some("codex-acp:model"), None)
        .await
        .unwrap();
    let repo = h.repository(&h.git_repo("encoded-webhook")).await;
    let encoded = format!("%{:02X}{}", repo.id.as_bytes()[0], &repo.id[1..]);
    let listen = WebhookListen::bind(&h.launcher.cfg, h.store.clone(), h.state.forge_poll.clone())
        .await
        .unwrap();
    let client = reqwest::Client::new();
    for (count, body, status) in [
        (1, b"{}".to_vec(), reqwest::StatusCode::UNAUTHORIZED),
        (
            2,
            vec![b'x'; 1024 * 1024 + 1],
            reqwest::StatusCode::PAYLOAD_TOO_LARGE,
        ),
    ] {
        let response = client
            .post(format!(
                "http://{}/webhooks/github/{encoded}",
                listen.address()
            ))
            .body(body)
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), status);
        let rows = h
            .store
            .watchdog_incidents(None, Some("webhook_refused"), 100)
            .await
            .unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].subject["type"], "repository");
        assert_eq!(rows[0].subject["id"], repo.id);
        assert_eq!(rows[0].evidence["status"], status.as_u16());
        assert_eq!(rows[0].count, count);
    }
}
