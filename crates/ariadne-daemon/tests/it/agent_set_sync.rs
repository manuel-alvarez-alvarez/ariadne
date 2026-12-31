//! The set of agents that a source sends to its hosts (agent-install, "Set
//! route of a host" to "Source versions after a local change").
//!
//! A test of one host sends the set itself. A test of the source has two
//! daemons: the far one on a loopback port, and a source that points at it.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::http::StatusCode;
use axum::response::IntoResponse as _;
use futures_util::future::BoxFuture;
use serde_json::{Value, json};
use tokio::sync::Semaphore;

use ariadne_api::agents::{AcpAgentDto, AgentSetRowDto, AgentSetState, AgentSetStatusDto};
use ariadne_api::hosts::{HostDto, HostSyncDto, SyncDigestDto, SyncProblemKind, SyncState};
use ariadne_api::skills::SkillDto;
use ariadne_api::stream::DomainEvent;
use ariadne_daemon::acp_discovery::{AgentRegistry, IndexFetch};
use ariadne_daemon::agent_install::ArchiveLimits;
use ariadne_daemon::timeouts::Timeouts;

use crate::agent_install::{
    Answer, Archives, Index, Runners, agent, archive, binary, code, files, index, install, launch,
    package, program, refresh, runs, stub, upgrade, uri,
};
use crate::common::acp::{StubAcpAgent, script};
use crate::common::{
    Harness, HarnessBuilder, PLATFORM, QUIET, RUNS_OUT, TIMEOUT, delete, eventually, get, harness,
    post, put_json,
};

const SET: &str = "/v1/acp-agents/installed";
const ONE: &str = "https://archives.test/one.tar.gz";
const TWO: &str = "https://archives.test/two.tar.gz";

// -- one host -----------------------------------------------------------------

/// A host with an empty index: it knows an agent only from a set.
fn host(archives: &Arc<Archives>) -> HarnessBuilder {
    harness()
        .acp_index(index(&[]))
        .archives(archives.clone())
        .timeouts(quick())
}

/// Every wait that the sync has, short.
fn quick() -> Timeouts {
    Timeouts {
        host_check: RUNS_OUT / 10,
        host_sync_retry: RUNS_OUT / 5,
        sync_digest_interval: RUNS_OUT / 10,
        host_unanswered: RUNS_OUT,
        ..Timeouts::default()
    }
}

/// The body that sends `entries`.
fn set(entries: &[Value]) -> Value {
    let agents: Vec<Value> = entries
        .iter()
        .map(|entry| json!({"id": entry["id"], "version": entry["version"], "entry": entry}))
        .collect();
    json!({ "agents": agents })
}

async fn send(h: &Harness, entries: &[Value]) -> AgentSetStatusDto {
    h.json(put_json(SET, set(entries)), StatusCode::ACCEPTED)
        .await
}

async fn status(h: &Harness) -> Vec<AgentSetRowDto> {
    h.get::<AgentSetStatusDto>(SET).await.agents
}

fn row(id: &str, version: &str, state: AgentSetState, error: Option<&str>) -> AgentSetRowDto {
    AgentSetRowDto {
        id: id.into(),
        version: version.into(),
        state,
        error: error.map(str::to_string),
    }
}

async fn until(h: &Harness, id: &str, state: AgentSetState) {
    eventually(TIMEOUT, &format!("{id} to be {state:?}"), || async {
        status(h)
            .await
            .iter()
            .any(|row| row.id == id && row.state == state)
    })
    .await;
}

/// The version of the record of `id`.
async fn version(h: &Harness, id: &str) -> Option<String> {
    let record = h.store.installed_agent(id).await.unwrap();
    record.map(|record| record.version)
}

async fn until_version(h: &Harness, id: &str, wanted: Option<&str>) {
    eventually(TIMEOUT, &format!("{id} at {wanted:?}"), || async {
        version(h, id).await.as_deref() == wanted
    })
    .await;
}

async fn kill(h: &Harness, session: &str) {
    let _: Value = h
        .json(
            post(&format!("/v1/sessions/{session}/kill")),
            StatusCode::OK,
        )
        .await;
}

/// `h` after a stop and a start of its daemon, as far as its agents go.
async fn restarted(h: &mut Harness, archives: &Arc<Archives>, timeouts: Timeouts) {
    h.state.agent_registry.shutdown().await;
    let cfg = &h.launcher.cfg;
    let registry = AgentRegistry::test_registry(
        &cfg.acp_agents,
        cfg.root.clone(),
        h.store.clone(),
        &std::ffi::OsString::new(),
        &index(&[]),
    )
    .with_timeouts(timeouts)
    .with_archives(archives.clone(), ArchiveLimits::default(), PLATFORM)
    .with_events(h.bus.clone());
    registry.discover().await;
    registry.start_set().await;
    h.state.agent_registry = registry;
    h.router = ariadne_daemon::http::router(h.state.clone());
}

/// The archives of the versions 1.0.0 and 2.0.0 of an agent, both `stub`.
fn both(stub: &StubAcpAgent) -> Arc<Archives> {
    let archives = Archives::of(ONE, archive(stub));
    archives.put(TWO, archive(stub));
    archives
}

/// A host that has goose 1.0.0 from a set.
async fn with_goose(archives: &Arc<Archives>) -> Harness {
    let h = host(archives).await;
    send(&h, &[binary("goose", "1.0.0", ONE)]).await;
    until(&h, "goose", AgentSetState::Installed).await;
    h
}

#[tokio::test]
async fn a_bad_set_changes_nothing_and_a_good_one_answers_at_once() {
    let (_dir, stub) = stub(script());
    let gate = Arc::new(Semaphore::new(0));
    let archives = Archives::of(ONE, archive(&stub).gated(&gate));
    let h = host(&archives).await;

    // The answer comes while the download has no end in sight.
    let goose = binary("goose", "1.0.0", ONE);
    let taken = send(&h, std::slice::from_ref(&goose)).await;
    let pending = [row("goose", "1.0.0", AgentSetState::Pending, None)];
    assert_eq!(taken.agents, pending);

    let good = binary("good", "1.0.0", ONE);
    let mut shell = binary("shell", "1.0.0", ONE);
    shell["distribution"]["binary"][PLATFORM]["cmd"] = json!("sh");
    for (bad, named) in [
        (binary("../up", "1.0.0", ONE), "../up"),
        (binary("latest", "1.0", ONE), "latest"),
        (good.clone(), "good"),
        (shell, "shell"),
    ] {
        let refusal = h
            .error(
                put_json(SET, set(&[good.clone(), bad])),
                StatusCode::BAD_REQUEST,
            )
            .await;
        let message = refusal.error.message;
        assert!(message.contains(named), "{message}");
        assert_eq!(status(&h).await, pending, "after {named}");
    }

    gate.add_permits(1);
    until(&h, "goose", AgentSetState::Installed).await;
    assert_eq!(version(&h, "good").await, None);
}

#[tokio::test]
async fn two_agents_of_a_set_can_share_a_version() {
    let (_dir, stub) = stub(script());
    let archives = both(&stub);
    let h = host(&archives).await;
    let agents = [binary("one", "1.0.0", ONE), binary("two", "1.0.0", TWO)];
    send(&h, &agents).await;
    until(&h, "one", AgentSetState::Installed).await;
    until(&h, "two", AgentSetState::Installed).await;
}

#[tokio::test]
async fn a_set_whose_entry_names_another_id_or_version_is_refused() {
    let h = host(&Arc::default()).await;
    let entry = binary("goose", "1.0.0", ONE);
    for (id, version) in [("other", "1.0.0"), ("goose", "2.0.0")] {
        let body = json!({"agents": [{"id": id, "version": version, "entry": entry}]});
        let refusal = h.error(put_json(SET, body), StatusCode::BAD_REQUEST).await;
        let message = refusal.error.message;
        assert!(message.contains(&format!("agent {id}")), "{message}");
        assert_eq!(h.store.synced_agent_set().await.unwrap(), None);
    }
}

#[tokio::test]
async fn a_host_installs_the_versions_of_the_set_for_its_platform() {
    let (_dir, stub) = stub(script());
    let archives = both(&stub);
    let h = host(&archives).platform("darwin-aarch64").await;
    let entry = |version: &str, url: &str| {
        let mut entry = binary("goose", version, "https://archives.test/linux.tar.gz");
        entry["distribution"]["binary"]["darwin-aarch64"] =
            json!({"archive": url, "cmd": "./agent"});
        entry
    };
    send(&h, &[entry("1.0.0", ONE)]).await;
    until(&h, "goose", AgentSetState::Installed).await;
    assert_eq!(archives.asked(), [ONE]);

    // A later version, and an older one again: the set decides, not the
    // order of the versions.
    for (wanted, url) in [("2.0.0", TWO), ("1.0.0", ONE)] {
        send(&h, &[entry(wanted, url)]).await;
        until(&h, "goose", AgentSetState::Installed).await;
        assert_eq!(version(&h, "goose").await.as_deref(), Some(wanted));
        eventually(TIMEOUT, "the replaced version to go", || async {
            files(&h, "goose") == [wanted]
        })
        .await;
    }
}

#[tokio::test]
async fn a_host_removes_an_agent_outside_the_set_after_its_session() {
    let (_dir, stub) = stub(script());
    let archives = both(&stub);
    // Neither agent came with a set.
    let h = harness()
        .acp_index(index(&[
            binary("used", "1.0.0", ONE),
            binary("free", "1.0.0", ONE),
        ]))
        .installed(&stub, &["used", "free"])
        .discover_agents()
        .timeouts(quick())
        .archives(archives)
        .await;
    let session = launch(&h, "used").await.unwrap();
    runs(&stub, &session).await;
    send(&h, &[]).await;
    until_version(&h, "free", None).await;
    eventually(TIMEOUT, "the files to go", || async {
        files(&h, "free").is_empty()
    })
    .await;
    let waits = [row("used", "1.0.0", AgentSetState::Removing, None)];
    assert_eq!(status(&h).await, waits);
    assert_eq!(files(&h, "used"), ["1.0.0"]);

    kill(&h, &session.id).await;
    until_version(&h, "used", None).await;
    eventually(TIMEOUT, "the files to go", || async {
        files(&h, "used").is_empty() && status(&h).await.is_empty()
    })
    .await;
}

#[tokio::test]
async fn a_custom_entry_of_the_host_stays() {
    let (_dir, stub) = stub(script());
    let archives = both(&stub);
    let h = harness()
        .home(crate::common::acp::registry_home_as(&stub, "goose"))
        .acp_index(index(&[binary("goose", "1.0.0", ONE)]))
        .installed(&stub, &["goose"])
        .discover_agents()
        .timeouts(quick())
        .archives(archives.clone())
        .await;
    let taken = send(&h, &[binary("goose", "2.0.0", TWO)]).await;
    let custom = [row("goose", "2.0.0", AgentSetState::Custom, None)];
    assert_eq!(taken.agents, custom);
    // The record behind it stays too, also where the set has no such agent.
    // The install of the other agent proves that the host did its work.
    send(&h, &[binary("other", "1.0.0", ONE)]).await;
    until(&h, "other", AgentSetState::Installed).await;
    assert_eq!(status(&h).await.len(), 1);
    assert_eq!(version(&h, "goose").await.as_deref(), Some("1.0.0"));
    assert_eq!(archives.asked(), [ONE]);
    let goose = agent(&h, "goose").await;
    assert_eq!(goose.command, std::slice::from_ref(&stub.bin));
}

#[tokio::test]
async fn the_status_names_each_state() {
    let (_dir, stub) = stub(script());
    let gate = Arc::new(Semaphore::new(0));
    let archives = Archives::of(ONE, archive(&stub));
    archives.put(TWO, archive(&stub).gated(&gate));
    let h = harness()
        .home(crate::common::acp::registry_home_as(&stub, "own"))
        .acp_index(index(&[binary("leaves", "1.0.0", ONE)]))
        .installed(&stub, &["leaves"])
        .discover_agents()
        .timeouts(quick())
        .archives(archives)
        .await;
    assert_eq!(status(&h).await, [], "a daemon with no saved set");

    let session = launch(&h, "leaves").await.unwrap();
    runs(&stub, &session).await;
    let elsewhere = json!({"id": "elsewhere", "version": "1.0.0", "distribution": {
        "binary": {"windows-x86_64": {"archive": ONE, "cmd": "agent"}}
    }});
    let mut wrong = binary("wrong", "1.0.0", ONE);
    wrong["distribution"]["binary"][PLATFORM]["sha256"] = json!("00");
    send(
        &h,
        &[
            binary("here", "1.0.0", ONE),
            binary("own", "1.0.0", ONE),
            binary("slow", "1.0.0", TWO),
            elsewhere,
            package("npx", "node", "agent@1.2.3"),
            wrong,
        ],
    )
    .await;
    until(&h, "here", AgentSetState::Installed).await;
    until(&h, "wrong", AgentSetState::Failed).await;
    assert_eq!(
        status(&h).await,
        [
            row("here", "1.0.0", AgentSetState::Installed, None),
            row("own", "1.0.0", AgentSetState::Custom, None),
            row("slow", "1.0.0", AgentSetState::Pending, None),
            row(
                "elsewhere",
                "1.0.0",
                AgentSetState::Blocked,
                Some("elsewhere has no build for linux-x86_64")
            ),
            row(
                "node",
                "1.2.3",
                AgentSetState::Blocked,
                Some("node needs Node.js and npm, and this machine does not have them")
            ),
            row(
                "wrong",
                "1.0.0",
                AgentSetState::Failed,
                Some("Checksum mismatch for wrong")
            ),
            row("leaves", "1.0.0", AgentSetState::Removing, None),
        ]
    );
    gate.add_permits(1);
    until(&h, "slow", AgentSetState::Installed).await;
    kill(&h, &session.id).await;
}

#[tokio::test]
async fn a_blocked_agent_installs_when_its_runner_appears() {
    let (_dir, stub) = stub(script());
    let machine = Runners::new();
    machine.npm_package("agent", json!("agent"), &["agent"], &program(&stub));
    let node = machine.path().join("node");
    let away = machine.path().join("node-away");
    std::fs::rename(&node, &away).unwrap();
    let h = host(&Arc::default()).runners_on_path(machine.path()).await;
    send(&h, &[package("npx", "node", "agent@1.2.3")]).await;
    until(&h, "node", AgentSetState::Blocked).await;
    std::fs::rename(&away, &node).unwrap();
    until(&h, "node", AgentSetState::Installed).await;
}

#[tokio::test]
async fn a_restarted_host_continues_its_set() {
    let (_dir, stub) = stub(script());
    let gate = Arc::new(Semaphore::new(0));
    let archives = Archives::of(ONE, archive(&stub).gated(&gate));
    let mut h = host(&archives).await;
    send(&h, &[binary("goose", "1.0.0", ONE)]).await;
    eventually(TIMEOUT, "the download to start", || async {
        !archives.asked().is_empty()
    })
    .await;
    archives.put(ONE, archive(&stub));
    restarted(&mut h, &archives, quick()).await;
    until(&h, "goose", AgentSetState::Installed).await;
    assert_eq!(files(&h, "goose"), ["1.0.0"]);
}

#[tokio::test]
async fn a_new_set_replaces_an_install_that_runs() {
    let (_dir, stub) = stub(script());
    let gate = Arc::new(Semaphore::new(0));
    let archives = Archives::of(ONE, archive(&stub).gated(&gate));
    archives.put(TWO, archive(&stub).gated(&gate));
    let h = host(&archives).await;
    let started = |url: &'static str| {
        let archives = archives.clone();
        async move {
            eventually(TIMEOUT, "the download to start", || async {
                archives.asked().iter().any(|asked| asked == url)
            })
            .await;
        }
    };
    send(&h, &[binary("goose", "1.0.0", ONE)]).await;
    started(ONE).await;
    // The same version again keeps the download that runs.
    let same = [binary("goose", "1.0.0", ONE), binary("other", "1.0.0", TWO)];
    send(&h, &same).await;
    started(TWO).await;
    assert_eq!(archives.asked(), [ONE, TWO]);

    // Another version stops it, though no byte arrives. Nobody reads an
    // error of the stopped one.
    archives.put(TWO, archive(&stub));
    let taken = send(&h, &[binary("goose", "2.0.0", TWO)]).await;
    let pending = [row("goose", "2.0.0", AgentSetState::Pending, None)];
    assert_eq!(taken.agents, pending);
    until(&h, "goose", AgentSetState::Installed).await;
    assert_eq!(version(&h, "goose").await.as_deref(), Some("2.0.0"));
    assert_eq!(files(&h, "goose"), ["2.0.0"]);
    assert_eq!(agent(&h, "goose").await.operation, None);
    eventually(TIMEOUT, "the stopped install to leave nothing", || async {
        files(&h, "other").is_empty()
    })
    .await;
    assert_eq!(version(&h, "other").await, None);
}

/// An index server that answers when the test says so. A refresh waits for
/// it with the lock that a record is written under.
struct Held(Arc<Semaphore>, Arc<AtomicBool>);

impl IndexFetch for Held {
    fn fetch<'a>(&'a self, _: &'a str, _: Duration) -> BoxFuture<'a, anyhow::Result<String>> {
        Box::pin(async move {
            self.1.store(true, Ordering::SeqCst);
            self.0.acquire().await?.forget();
            Ok(index(&[]))
        })
    }
}

/// A refresh of `h` that holds the records until `gate` has a permit.
async fn held_refresh(h: &Harness, asked: &AtomicBool) -> tokio::task::JoinHandle<StatusCode> {
    let refresh = sent(h, post("/v1/acp-agents/refresh"));
    eventually(TIMEOUT, "the refresh to hold the records", || async {
        asked.load(Ordering::SeqCst)
    })
    .await;
    refresh
}

/// The status of the answer to `request`, which a task of its own waits for.
fn sent(
    h: &Harness,
    request: axum::http::Request<axum::body::Body>,
) -> tokio::task::JoinHandle<StatusCode> {
    let router = h.router.clone();
    tokio::spawn(async move {
        let answer = tower::ServiceExt::oneshot(router, request).await;
        answer.unwrap().status()
    })
}

/// The files of `id` are in place. Only its record is missing, and that waits
/// for the refresh that runs.
async fn until_placed(h: &Harness, id: &str) {
    eventually(TIMEOUT, &format!("the files of {id}"), || async {
        files(h, id) == ["1.0.0"]
    })
    .await;
}

#[tokio::test]
async fn a_late_result_of_an_old_set_writes_no_record() {
    let (_dir, stub) = stub(script());
    let (gate, asked) = (
        Arc::new(Semaphore::new(0)),
        Arc::new(AtomicBool::new(false)),
    );
    let archives = both(&stub);
    let h = host(&archives)
        .index_fetch(Arc::new(Held(gate.clone(), asked.clone())))
        .await;
    let refresh = held_refresh(&h, &asked).await;
    send(&h, &[binary("goose", "1.0.0", ONE)]).await;
    until_placed(&h, "goose").await;
    send(&h, &[]).await;
    gate.add_permits(1);
    assert_eq!(refresh.await.unwrap(), StatusCode::OK);
    eventually(TIMEOUT, "the files of the old set to go", || async {
        assert_eq!(version(&h, "goose").await, None);
        files(&h, "goose").is_empty()
    })
    .await;
    assert_eq!(status(&h).await, []);
}

/// A stop waits for the work that runs, and the end of that work waits for
/// the set. So a command that starts meanwhile must not hold the set.
#[tokio::test]
async fn a_stop_ends_while_a_command_starts() {
    let (_dir, stub) = stub(script());
    let (gate, asked) = (
        Arc::new(Semaphore::new(0)),
        Arc::new(AtomicBool::new(false)),
    );
    let h = harness()
        .acp_index(index(&[
            binary("first", "1.0.0", ONE),
            binary("second", "1.0.0", TWO),
        ]))
        .archives(both(&stub))
        .index_fetch(Arc::new(Held(gate.clone(), asked.clone())))
        .timeouts(quick())
        .await;
    let refresh = held_refresh(&h, &asked).await;
    let first = sent(&h, post(&uri("first", "install"))).await;
    assert_eq!(first.unwrap(), StatusCode::ACCEPTED);
    until_placed(&h, "first").await;

    let mut stop = std::pin::pin!(h.state.agent_registry.shutdown());
    assert!(futures_util::poll!(&mut stop).is_pending());
    let second = sent(&h, post(&uri("second", "install")));
    eventually(TIMEOUT, "the second operation", || async {
        agent(&h, "second").await.operation.is_some() || second.is_finished()
    })
    .await;
    gate.add_permits(1);
    let ended = tokio::time::timeout(TIMEOUT, stop).await;
    ended.expect("the stop ends");
    assert_eq!(second.await.unwrap(), StatusCode::ACCEPTED);
    assert_eq!(refresh.await.unwrap(), StatusCode::OK);
    assert_eq!(version(&h, "first").await, None);
    assert_eq!(version(&h, "second").await, None);
}

/// The same while the host starts the agents of a set.
#[tokio::test]
async fn a_stop_ends_while_the_host_applies_a_set() {
    let (_dir, stub) = stub(script());
    let (gate, asked) = (
        Arc::new(Semaphore::new(0)),
        Arc::new(AtomicBool::new(false)),
    );
    let archives = both(&stub);
    let mut h = host(&archives)
        .index_fetch(Arc::new(Held(gate.clone(), asked.clone())))
        .await;
    let refresh = held_refresh(&h, &asked).await;
    let mut agents = vec![binary("first", "1.0.0", ONE)];
    send(&h, &agents).await;
    until_placed(&h, "first").await;

    let later = ["a", "b", "c", "d", "e", "f"];
    agents.extend(later.map(|id| binary(id, "1.0.0", TWO)));
    let mut events = h.bus.subscribe();
    send(&h, &agents).await;
    // The host has started one agent and is not done with the others.
    loop {
        if let DomainEvent::AcpAgentUpdated(agent) = events.recv().await.unwrap().event
            && agent.id == "a"
        {
            break;
        }
    }
    let registry = h.state.agent_registry.clone();
    let mut stop = std::pin::pin!(registry.shutdown());
    assert!(futures_util::poll!(&mut stop).is_pending());
    gate.add_permits(1);
    let ended = tokio::time::timeout(TIMEOUT, stop).await;
    ended.expect("the stop ends");
    assert_eq!(refresh.await.unwrap(), StatusCode::OK);
    assert_eq!(version(&h, "first").await, None);

    // The next start continues the set.
    restarted(&mut h, &archives, quick()).await;
    for id in ["first"].into_iter().chain(later) {
        until(&h, id, AgentSetState::Installed).await;
    }
}

#[tokio::test]
async fn a_new_set_ends_a_removal_that_waits() {
    let (_dir, stub) = stub(script());
    let archives = both(&stub);
    let h = with_goose(&archives).await;
    let session = launch(&h, "goose").await.unwrap();
    runs(&stub, &session).await;
    send(&h, &[]).await;
    until(&h, "goose", AgentSetState::Removing).await;
    send(&h, &[binary("goose", "2.0.0", TWO)]).await;
    until(&h, "goose", AgentSetState::Installed).await;
    kill(&h, &session.id).await;
    // The end of the session takes the old version, and not the agent.
    eventually(TIMEOUT, "the old version to go", || async {
        files(&h, "goose") == ["2.0.0"]
    })
    .await;
    assert_eq!(version(&h, "goose").await.as_deref(), Some("2.0.0"));
}

#[tokio::test]
async fn a_managed_host_refuses_and_a_host_without_a_source_accepts() {
    let (_dir, stub) = stub(script());
    let archives = both(&stub);
    let goose = binary("goose", "1.0.0", ONE);
    let managed = Timeouts {
        agent_managed: RUNS_OUT,
        ..quick()
    };
    let make = |timeouts: Timeouts| {
        harness()
            .acp_index(index(std::slice::from_ref(&goose)))
            .archives(archives.clone())
            .timeouts(timeouts)
    };
    let commands = || {
        [
            post(&uri("goose", "install")),
            post(&uri("goose", "upgrade")),
            delete(&uri("goose", "install")),
        ]
    };
    // A set manages the host, and so does the read of its digest alone.
    let pushed = make(quick()).await;
    send(&pushed, &[]).await;
    let read = make(quick()).await;
    let _: SyncDigestDto = read.get("/v1/sync/digest").await;
    for h in [&pushed, &read] {
        for command in commands() {
            assert_eq!(code(h, command, 409).await, "agent_managed");
        }
    }

    // Its source went away.
    let h = make(managed).await;
    send(&h, &[]).await;
    eventually(TIMEOUT, "the host to be its own again", || async {
        let (status, _) = h.send(post(&uri("goose", "install"))).await;
        status == StatusCode::ACCEPTED
    })
    .await;
    until_version(&h, "goose", Some("1.0.0")).await;
}

/// A host that its source left, with goose 1.0.0 from the set.
async fn left(archives: &Arc<Archives>) -> Harness {
    let h = host(archives)
        .timeouts(Timeouts {
            agent_managed: RUNS_OUT,
            ..quick()
        })
        .await;
    send(&h, &[binary("goose", "1.0.0", ONE)]).await;
    until(&h, "goose", AgentSetState::Installed).await;
    h
}

async fn uninstall_when_free(h: &Harness, id: &str) {
    eventually(TIMEOUT, "the uninstall to be accepted", || async {
        h.send(delete(&uri(id, "install"))).await.0 == StatusCode::OK
    })
    .await;
}

#[tokio::test]
async fn a_local_change_survives_a_restart_until_the_source_connects() {
    let (_dir, stub) = stub(script());
    let archives = both(&stub);
    let mut h = left(&archives).await;
    // A refused command keeps the set.
    eventually(TIMEOUT, "the refusal of the host itself", || async {
        h.send(post(&uri("nobody", "install"))).await.0 == StatusCode::NOT_FOUND
    })
    .await;
    assert!(h.store.synced_agent_set().await.unwrap().is_some());

    uninstall_when_free(&h, "goose").await;
    assert_eq!(h.store.synced_agent_set().await.unwrap(), None);
    restarted(&mut h, &archives, quick()).await;
    tokio::time::sleep(QUIET).await;
    assert_eq!(version(&h, "goose").await, None);
    assert_eq!(status(&h).await, []);
    let digest: SyncDigestDto = h.get("/v1/sync/digest").await;
    assert!(!digest.items.contains_key("acp_agents"), "{digest:?}");

    send(&h, &[binary("goose", "1.0.0", ONE)]).await;
    until(&h, "goose", AgentSetState::Installed).await;
    let digest: SyncDigestDto = h.get("/v1/sync/digest").await;
    assert!(digest.items.contains_key("acp_agents"), "{digest:?}");
}

// -- the source ---------------------------------------------------------------

/// What stands in front of the far daemon.
#[derive(Clone, Default)]
struct Front {
    /// Every request is refused: the host is away.
    away: Arc<AtomicBool>,
    /// The host has no route for a set, as an older version.
    older: Arc<AtomicBool>,
}

/// A source whose host `far` is the daemon `far` behind `front`.
async fn source(far: &Harness, front: &Front, make: HarnessBuilder, config: &str) -> Harness {
    source_with(far, front, make, config, quick()).await
}

async fn source_with(
    far: &Harness,
    front: &Front,
    make: HarnessBuilder,
    config: &str,
    timeouts: Timeouts,
) -> Harness {
    let router = far.router.clone().layer(axum::middleware::from_fn({
        let front = front.clone();
        move |request: axum::extract::Request, next: axum::middleware::Next| {
            let front = front.clone();
            async move {
                if front.away.load(Ordering::SeqCst) {
                    return StatusCode::SERVICE_UNAVAILABLE.into_response();
                }
                if front.older.load(Ordering::SeqCst) && request.uri().path() == SET {
                    return StatusCode::NOT_FOUND.into_response();
                }
                next.run(request).await
            }
        }
    }));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    let home: PathBuf = far.dir.path().join("source");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::write(home.join("config.toml"), config).unwrap();
    std::fs::write(
        home.join("host-fixture.toml"),
        format!("[hosts.far]\nendpoint = \"http://{address}\"\n"),
    )
    .unwrap();
    let h = make.home(home).timeouts(timeouts).await;
    h.state.hosts.start();
    h
}

async fn sync_of(h: &Harness) -> HostSyncDto {
    let hosts: Vec<HostDto> = h.get("/v1/hosts").await;
    assert_eq!(hosts[1].name, "far");
    hosts[1].sync.clone()
}

async fn until_sync(h: &Harness, state: SyncState) {
    let what = format!("the host to be {state:?}");
    eventually(TIMEOUT, &what, || async { sync_of(h).await.state == state }).await;
}

#[tokio::test]
async fn the_source_sends_its_set_without_replaced_agents() {
    let (_dir, stub) = stub(script());
    let far = host(&Arc::default()).await;
    let replaced = binary("goose", "1.0.0", ONE);
    let sent = binary("other", "1.0.0", ONE);
    let make = harness()
        .acp_index(index(&[replaced, sent.clone()]))
        .installed(&stub, &["goose", "other"]);
    let config = "[[acp_agents]]\nid = \"goose\"\ncommand = [\"goose\"]\n";
    let local = source(&far, &Front::default(), make, config).await;
    eventually(TIMEOUT, "the set on the host", || async {
        far.store.synced_agent_set().await.unwrap().is_some()
    })
    .await;
    let taken = far.store.synced_agent_set().await.unwrap().unwrap();
    let taken: Value = serde_json::from_str(&taken).unwrap();
    assert_eq!(json!({ "agents": taken }), set(&[sent]));
    local.state.hosts.shutdown().await;
}

#[tokio::test]
async fn each_change_and_a_drifted_digest_push_the_set() {
    let (_dir, stub) = stub(script());
    let archives = both(&stub);
    let far = host(&archives).await;
    // The digest alone finds a drift, so no read of it may hide a change.
    let make = harness()
        .acp_index(index(&[binary("goose", "1.0.0", ONE)]))
        .index_fetch(Arc::new(Index(Mutex::new(index(&[binary(
            "goose", "2.0.0", TWO,
        )])))))
        .archives(archives);
    let local = source(&far, &Front::default(), make, "").await;
    until_sync(&local, SyncState::InSync).await;
    let empty = far.store.synced_agent_set().await.unwrap();
    assert_eq!(empty.as_deref(), Some("[]"), "the empty set is a set");

    install(&local, "goose").await;
    until_version(&far, "goose", Some("1.0.0")).await;
    refresh(&local).await;
    upgrade(&local, "goose").await;
    until_version(&far, "goose", Some("2.0.0")).await;
    until_sync(&local, SyncState::InSync).await;

    far.store
        .put_synced_agent_set(r#"[{"id":"goose","version":"9.9.9","entry":{}}]"#)
        .await
        .unwrap();
    eventually(TIMEOUT, "the set of the source again", || async {
        let set = far.store.synced_agent_set().await.unwrap().unwrap();
        set.contains("2.0.0")
    })
    .await;

    let _: AcpAgentDto = local
        .json(delete(&uri("goose", "install")), StatusCode::OK)
        .await;
    until_version(&far, "goose", None).await;
    until_sync(&local, SyncState::InSync).await;
    local.state.hosts.shutdown().await;
}

#[tokio::test]
async fn a_blocked_agent_warns_and_a_failed_one_fails_the_host() {
    let (_dir, stub) = stub(script());
    let archives = Archives::of(ONE, Answer::bytes(b"no archive".to_vec()));
    let far = host(&archives).await;
    let make = harness()
        .acp_index(index(&[
            binary("goose", "1.0.0", ONE),
            package("uvx", "py", "agent==1.2.3"),
        ]))
        .installed(&stub, &["goose", "py"]);
    let local = source(&far, &Front::default(), make, "").await;
    until_sync(&local, SyncState::Failed).await;
    let failed = sync_of(&local).await;
    let problem = &failed.problems[0];
    assert_eq!(problem.kind, SyncProblemKind::Failure);
    assert_eq!(problem.item, "agent goose");
    assert!(!problem.message.is_empty());
    let error = failed.error.unwrap();
    assert!(error.starts_with("agent goose: "), "{error}");
    // Each try of the source is a try of the host.
    eventually(TIMEOUT, "the install to be tried again", || async {
        archives.asked().len() > 2
    })
    .await;
    eventually(TIMEOUT, "the attempts to be counted", || async {
        let problems = sync_of(&local).await.problems;
        problems.iter().any(|problem| problem.attempts > 1)
    })
    .await;

    archives.put(ONE, archive(&stub));
    until_sync(&local, SyncState::InSync).await;
    assert_eq!(version(&far, "goose").await.as_deref(), Some("1.0.0"));
    let sync = sync_of(&local).await;
    let cause = "py needs uv, and this machine does not have it";
    assert_eq!(sync.problems.len(), 1, "{sync:?}");
    assert_eq!(sync.problems[0].kind, SyncProblemKind::Warning);
    assert_eq!(sync.problems[0].item, "agent py");
    assert_eq!(sync.problems[0].message, cause);
    assert_eq!(sync.error, Some(format!("agent py: {cause}")));
    local.state.hosts.shutdown().await;
}

/// The first failure waits for its retry when the second one comes.
#[tokio::test]
async fn an_agent_that_fails_after_another_one_is_a_problem_at_once() {
    let (_dir, stub) = stub(script());
    let gate = Arc::new(Semaphore::new(0));
    let bad = || Answer::bytes(b"no archive".to_vec());
    let archives = Archives::of(ONE, bad());
    archives.put(TWO, bad().gated(&gate));
    let far = host(&archives).await;
    let make = harness()
        .acp_index(index(&[
            binary("early", "1.0.0", ONE),
            binary("late", "1.0.0", TWO),
        ]))
        .installed(&stub, &["early", "late"]);
    // No retry comes in this test.
    let timeouts = Timeouts {
        host_sync_retry: 10 * TIMEOUT,
        ..quick()
    };
    let local = source_with(&far, &Front::default(), make, "", timeouts).await;
    let failed = |items: &'static [&'static str]| {
        let local = &local;
        async move {
            eventually(TIMEOUT, &format!("{items:?} to fail"), || async {
                let sync = sync_of(local).await;
                let error = sync.error.unwrap_or_default();
                let problems = sync.problems.iter();
                problems.map(|p| p.item.as_str()).eq(items.iter().copied())
                    && items.iter().all(|item| error.contains(item))
            })
            .await;
        }
    };
    failed(&["agent early"]).await;
    gate.add_permits(1);
    failed(&["agent early", "agent late"]).await;
    let problems = sync_of(&local).await.problems;
    assert!(problems.iter().all(|p| p.attempts == 1), "{problems:?}");
    local.state.hosts.shutdown().await;
}

/// The host has the set already, so its digest alone asks for no push.
#[tokio::test]
async fn a_sync_request_tries_a_failed_agent_again_at_once() {
    let (_dir, stub) = stub(script());
    let archives = Archives::of(ONE, Answer::bytes(b"no archive".to_vec()));
    let far = host(&archives).await;
    let make = harness()
        .acp_index(index(&[binary("goose", "1.0.0", ONE)]))
        .installed(&stub, &["goose"]);
    // Only the request can try it again.
    let timeouts = Timeouts {
        host_sync_retry: 10 * TIMEOUT,
        ..quick()
    };
    let local = source_with(&far, &Front::default(), make, "", timeouts).await;
    until_sync(&local, SyncState::Failed).await;

    let gate = Arc::new(Semaphore::new(0));
    archives.put(ONE, archive(&stub).gated(&gate));
    let _: HostDto = local
        .json(post("/v1/hosts/far/sync"), StatusCode::ACCEPTED)
        .await;
    eventually(TIMEOUT, "the install to be tried again", || async {
        archives.asked().len() == 2
    })
    .await;
    let problems = sync_of(&local).await.problems;
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert_eq!(problems[0].attempts, 1, "the new try has not failed");
    gate.add_permits(1);
    until_sync(&local, SyncState::InSync).await;
    assert_eq!(version(&far, "goose").await.as_deref(), Some("1.0.0"));
    local.state.hosts.shutdown().await;
}

#[tokio::test]
async fn an_older_host_is_told_to_update_and_takes_its_other_settings() {
    let far = host(&Arc::default()).await;
    let front = Front::default();
    front.older.store(true, Ordering::SeqCst);
    let local = source(&far, &front, harness(), "").await;
    let _: SkillDto = local
        .json(
            crate::common::post_json(
                "/v1/skills",
                json!({"name": "shared", "document": "---\nname: shared\ndescription: one\n---\n"}),
            ),
            StatusCode::CREATED,
        )
        .await;
    eventually(TIMEOUT, "the skill on the host", || async {
        far.send(get("/v1/skills/shared")).await.0 == StatusCode::OK
    })
    .await;
    until_sync(&local, SyncState::Failed).await;
    eventually(TIMEOUT, "the one problem of the host", || async {
        let problems = sync_of(&local).await.problems;
        problems.len() == 1
            && problems[0].item == "installed agents"
            && problems[0].message.contains("update the host")
    })
    .await;
    // The update of the host ends it.
    front.older.store(false, Ordering::SeqCst);
    until_sync(&local, SyncState::InSync).await;
    local.state.hosts.shutdown().await;
}

#[tokio::test]
async fn an_unchanged_source_restores_its_set_after_a_local_change() {
    let (_dir, stub) = stub(script());
    let archives = both(&stub);
    let far = host(&archives)
        .timeouts(Timeouts {
            agent_managed: RUNS_OUT,
            ..quick()
        })
        .await;
    let front = Front::default();
    let make = harness()
        .acp_index(index(&[binary("goose", "1.0.0", ONE)]))
        .installed(&stub, &["goose"]);
    let local = source(&far, &front, make, "").await;
    until_sync(&local, SyncState::InSync).await;
    until_version(&far, "goose", Some("1.0.0")).await;

    front.away.store(true, Ordering::SeqCst);
    uninstall_when_free(&far, "goose").await;
    assert_eq!(version(&far, "goose").await, None);
    front.away.store(false, Ordering::SeqCst);
    until_version(&far, "goose", Some("1.0.0")).await;
    until_sync(&local, SyncState::InSync).await;
    local.state.hosts.shutdown().await;
}
