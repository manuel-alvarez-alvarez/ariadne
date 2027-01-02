//! The install, the upgrade and the uninstall of registry agents
//! (agent-install), through the routes of the daemon. The archives and the
//! index come from stand-ins, and `npm` and `uv` are scripts, so no test needs
//! a network.

use crate::common;

use std::collections::BTreeMap;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use axum::http::StatusCode;
use futures_util::StreamExt as _;
use futures_util::future::BoxFuture;
use serde_json::{Value, json};
use sha2::{Digest as _, Sha256};
use tokio::sync::{Semaphore, oneshot};

use ariadne_api::agents::{AcpAgentDto, AcpAgentStatus, AgentOperationPhase, AgentOperationState};
use ariadne_api::stream::DomainEvent;
use ariadne_daemon::acp_discovery::IndexFetch;
use ariadne_daemon::agent_install::{
    ArchiveFetch, ArchiveLimits, ArchiveResponse, is_musl, platform_key,
};
use ariadne_daemon::timeouts::Timeouts;
use ariadne_store::{AgentPin, AgentSession};

use common::acp::{StubAcpAgent, pid_is_alive, registry_home_as, script, stub_acp_agent};
use common::{
    Harness, HarnessBuilder, PLATFORM, RUNS_OUT, STUB, TIMEOUT, delete, eventually,
    eventually_some, get, harness, post, post_json, put_json,
};

const URL: &str = "https://archives.test/agent.tar.gz";

// -- stand-ins ----------------------------------------------------------------

/// One answer of the archive server.
#[derive(Clone)]
pub(crate) struct Answer {
    status: u16,
    location: Option<String>,
    length: Option<u64>,
    chunks: Vec<Vec<u8>>,
    /// Holds every chunk after the first until the test adds a permit.
    gate: Option<Arc<Semaphore>>,
}

impl Answer {
    pub(crate) fn bytes(bytes: Vec<u8>) -> Self {
        Self {
            status: 200,
            location: None,
            length: Some(bytes.len() as u64),
            chunks: bytes
                .chunks(bytes.len() / 2 + 1)
                .map(<[u8]>::to_vec)
                .collect(),
            gate: None,
        }
    }

    fn redirect(to: &str) -> Self {
        Self {
            status: 302,
            location: Some(to.into()),
            length: None,
            chunks: Vec::new(),
            gate: None,
        }
    }

    pub(crate) fn gated(mut self, gate: &Arc<Semaphore>) -> Self {
        self.gate = Some(gate.clone());
        self
    }
}

/// The archives by URL, and every URL that was asked for.
#[derive(Default)]
pub(crate) struct Archives {
    answers: Mutex<BTreeMap<String, Answer>>,
    asked: Mutex<Vec<String>>,
}

impl Archives {
    pub(crate) fn of(url: &str, answer: Answer) -> Arc<Self> {
        let archives = Arc::new(Self::default());
        archives.put(url, answer);
        archives
    }

    pub(crate) fn put(&self, url: &str, answer: Answer) {
        self.answers.lock().unwrap().insert(url.into(), answer);
    }

    pub(crate) fn asked(&self) -> Vec<String> {
        self.asked.lock().unwrap().clone()
    }
}

impl ArchiveFetch for Archives {
    fn get<'a>(&'a self, url: &'a str) -> BoxFuture<'a, anyhow::Result<ArchiveResponse>> {
        Box::pin(async move {
            self.asked.lock().unwrap().push(url.into());
            let answer = self.answers.lock().unwrap().get(url).cloned();
            let answer = answer.ok_or_else(|| anyhow::anyhow!("no archive at {url}"))?;
            let gate = answer.gate;
            let chunks = answer.chunks.into_iter().enumerate();
            Ok(ArchiveResponse {
                status: answer.status,
                location: answer.location,
                length: answer.length,
                body: futures_util::stream::iter(chunks)
                    .then(move |(at, chunk)| {
                        let gate = gate.clone();
                        async move {
                            if let Some(gate) = gate.filter(|_| at > 0) {
                                gate.acquire().await?.forget();
                            }
                            Ok(chunk)
                        }
                    })
                    .boxed(),
            })
        })
    }
}

/// The index that a refresh downloads.
pub(crate) struct Index(pub(crate) Mutex<String>);

impl IndexFetch for Index {
    fn fetch<'a>(
        &'a self,
        _url: &'a str,
        _timeout: std::time::Duration,
    ) -> BoxFuture<'a, anyhow::Result<String>> {
        Box::pin(async move { Ok(self.0.lock().unwrap().clone()) })
    }
}

pub(crate) fn index(entries: &[Value]) -> String {
    json!({"version": "1.0.0", "agents": entries}).to_string()
}

/// An entry with a build for [`PLATFORM`] at `url`.
pub(crate) fn binary(id: &str, version: &str, url: &str) -> Value {
    json!({"id": id, "version": version, "name": format!("The {id}"), "distribution": {
        "binary": {PLATFORM: {"archive": url, "cmd": "./agent", "args": ["acp"]}}
    }})
}

pub(crate) fn package(kind: &str, id: &str, package: &str) -> Value {
    json!({"id": id, "version": "1.2.3", "distribution": {
        kind: {"package": package, "args": ["acp"]}
    }})
}

/// The text of a program that runs `stub`.
pub(crate) fn program(stub: &StubAcpAgent) -> String {
    format!("#!/bin/sh\nexec '{}' \"$@\"\n", stub.bin)
}

/// One item of an archive that a test writes byte by byte, with no check of
/// the name or the target.
enum Item<'a> {
    File(&'a str, &'a [u8]),
    Link(&'a str, &'a str),
    HardLink(&'a str, &'a str),
    Pipe(&'a str),
    /// An item of any kind, with a body.
    Other(tar::EntryType, &'a [u8]),
}

fn tar(items: &[Item]) -> Vec<u8> {
    let mut tar = tar::Builder::new(Vec::new());
    let mut append = |kind, name: &str, target: &str, bytes: &[u8]| {
        let mut header = tar::Header::new_gnu();
        header.set_entry_type(kind);
        header.set_size(bytes.len() as u64);
        header.set_mode(0o644);
        let old = header.as_old_mut();
        old.name[..name.len()].copy_from_slice(name.as_bytes());
        old.linkname[..target.len()].copy_from_slice(target.as_bytes());
        header.set_cksum();
        tar.append(&header, bytes).unwrap();
    };
    for item in items {
        let (kind, name, target, bytes) = match item {
            Item::File(name, bytes) => (tar::EntryType::Regular, name, "", *bytes),
            Item::Link(name, target) => (tar::EntryType::Symlink, name, *target, &[][..]),
            Item::HardLink(name, target) => (tar::EntryType::Link, name, *target, &[][..]),
            Item::Pipe(name) => (tar::EntryType::Fifo, name, "", &[][..]),
            Item::Other(kind, bytes) => (*kind, &"other", "", *bytes),
        };
        // A header holds 100 bytes of a path, and a temporary directory of
        // macOS can need more.
        let mut short = |kind, path: &str| {
            if path.len() <= 100 {
                return path.to_string();
            }
            append(kind, "long", "", path.as_bytes());
            String::new()
        };
        let name = short(tar::EntryType::GNULongName, name);
        let target = short(tar::EntryType::GNULongLink, target);
        append(kind, &name, &target, bytes);
    }
    tar.into_inner().unwrap()
}

/// A sparse item with the path of the tree itself, which is skipped. Its hole
/// has 2^60 bytes, and the archive stores none of them.
fn hole() -> Vec<u8> {
    let mut header = tar::Header::new_gnu();
    header.set_entry_type(tar::EntryType::GNUSparse);
    header.set_path("./").unwrap();
    header.set_size(0);
    header.set_mode(0o644);
    let gnu = header.as_gnu_mut().unwrap();
    gnu.sparse[0].set_offset(1 << 60);
    gnu.sparse[0].set_length(0);
    gnu.set_real_size(1 << 60);
    header.set_cksum();
    let mut tar = tar::Builder::new(Vec::new());
    tar.append(&header, &[][..]).unwrap();
    tar.into_inner().unwrap()
}

fn gz(bytes: &[u8]) -> Vec<u8> {
    let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    gz.write_all(bytes).unwrap();
    gz.finish().unwrap()
}

fn bz2(bytes: &[u8]) -> Vec<u8> {
    let mut bz2 = bzip2::write::BzEncoder::new(Vec::new(), bzip2::Compression::default());
    bz2.write_all(bytes).unwrap();
    bz2.finish().unwrap()
}

fn zip(items: &[Item]) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default();
    for item in items {
        match item {
            Item::File(name, bytes) => {
                zip.start_file(*name, options).unwrap();
                zip.write_all(bytes).unwrap();
            }
            Item::Link(name, target) => zip.add_symlink(*name, *target, options).unwrap(),
            _ => panic!("a zip archive has no such item"),
        }
    }
    zip.finish().unwrap().into_inner()
}

/// An archive whose one file `agent` runs `stub`.
pub(crate) fn archive(stub: &StubAcpAgent) -> Answer {
    Answer::bytes(gz(&tar(&[Item::File("agent", program(stub).as_bytes())])))
}

// -- what a test asks ---------------------------------------------------------

/// The stub agent that an installed program runs, in a directory of its own.
pub(crate) fn stub(script: Value) -> (tempfile::TempDir, StubAcpAgent) {
    let dir = tempfile::tempdir().unwrap();
    let stub = stub_acp_agent(dir.path(), script);
    (dir, stub)
}

/// A script whose agent is rejected: it offers no model.
fn no_model() -> Value {
    let mut script = script();
    script["config_options"] = json!([]);
    script
}

/// A daemon whose index has `entry` alone, with its archives from `archives`.
fn with(entry: Value, archives: &Arc<Archives>) -> HarnessBuilder {
    harness()
        .acp_index(index(&[entry]))
        .archives(archives.clone())
}

pub(crate) fn uri(id: &str, action: &str) -> String {
    format!("/v1/acp-agents/{id}/{action}")
}

async fn listed(h: &Harness) -> Vec<AcpAgentDto> {
    h.get("/v1/acp-agents").await
}

pub(crate) async fn agent(h: &Harness, id: &str) -> AcpAgentDto {
    let agents = listed(h).await;
    let found = agents.iter().find(|agent| agent.id == id);
    found
        .unwrap_or_else(|| panic!("no {id} in {agents:#?}"))
        .clone()
}

/// The agent once its operation ended.
async fn ended(h: &Harness, id: &str) -> AcpAgentDto {
    eventually_some(TIMEOUT, "the operation to end", || async {
        Some(agent(h, id).await).filter(|agent| {
            let operation = agent.operation.as_ref();
            operation.is_none_or(|op| op.state == AgentOperationState::Failed)
        })
    })
    .await
}

pub(crate) async fn install(h: &Harness, id: &str) -> AcpAgentDto {
    let _: AcpAgentDto = h
        .json(post(&uri(id, "install")), StatusCode::ACCEPTED)
        .await;
    ended(h, id).await
}

pub(crate) async fn upgrade(h: &Harness, id: &str) -> AcpAgentDto {
    let _: AcpAgentDto = h
        .json(post(&uri(id, "upgrade")), StatusCode::ACCEPTED)
        .await;
    ended(h, id).await
}

pub(crate) async fn refresh(h: &Harness) -> Vec<AcpAgentDto> {
    h.json(post("/v1/acp-agents/refresh"), StatusCode::OK).await
}

/// Install `id`, and answer the cause of its failure.
async fn cause(h: &Harness, id: &str) -> String {
    let agent = install(h, id).await;
    assert!(agent.install.is_none(), "{agent:#?}");
    agent.operation.unwrap().error.unwrap()
}

/// The version of an installed agent that is ready.
fn ready(agent: &AcpAgentDto) -> &str {
    assert_eq!(agent.operation, None, "{agent:#?}");
    assert_eq!(agent.status, AcpAgentStatus::Ready, "{agent:#?}");
    &agent.install.as_ref().unwrap().version
}

fn agent_dir(h: &Harness, id: &str) -> PathBuf {
    h.launcher.cfg.root.join("agents").join(id)
}

/// The names in the directory of `id`.
pub(crate) fn files(h: &Harness, id: &str) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(agent_dir(h, id))
        .into_iter()
        .flatten()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

/// The code of a refusal.
pub(crate) async fn code(
    h: &Harness,
    request: axum::http::Request<axum::body::Body>,
    status: u16,
) -> String {
    let refusal = h
        .error(request, StatusCode::from_u16(status).unwrap())
        .await;
    refusal.error.code
}

/// Start an orchestrator on `id`.
pub(crate) async fn launch(h: &Harness, id: &str) -> anyhow::Result<AgentSession> {
    let repo = h.repository(&h.git_repo(&format!("repo-{id}"))).await;
    let pin = AgentPin {
        model: format!("{id}:old-model"),
        effort: None,
    };
    let goal = h.goal_on(&repo, pin).await;
    h.launcher.spawn_orchestrator(&goal.id).await
}

/// The stub's process of `session`, once it runs.
pub(crate) async fn runs(stub: &StubAcpAgent, session: &AgentSession) {
    eventually(TIMEOUT, "the agent to run", || async {
        !stub.prompts_for(&session.id).is_empty()
    })
    .await;
}

// -- which agents exist -------------------------------------------------------

#[tokio::test]
async fn a_registry_program_on_the_path_is_not_an_agent() {
    let (_dir, stub) = stub(script());
    let h = harness()
        .runners_on_path(stub.path_with(&["goose", "agent"]))
        .discover_agents()
        .await;
    let goose = agent(&h, "goose").await;
    assert_eq!(goose.status, AcpAgentStatus::NotInstalled);
    assert_eq!(goose.install, None);
    let flags: Vec<Value> = h.get("/v1/agents").await;
    assert_eq!(flags.len(), 1, "{flags:#?}");
    assert_eq!(flags[0]["agent_id"], STUB);
    assert_eq!(stub.methods(), Vec::<String>::new(), "it was never started");
}

#[tokio::test]
async fn a_custom_entry_replaces_the_installed_agent_and_is_never_installed() {
    let (_dir, stub) = stub(script());
    let archives = Archives::of(URL, archive(&stub));
    let h = with(binary("goose", "1.0.0", URL), &archives)
        .home(registry_home_as(&stub, "goose"))
        .installed(&stub, &["goose"])
        .discover_agents()
        .await;
    let custom = agent(&h, "goose").await;
    assert_eq!(custom.command, std::slice::from_ref(&stub.bin));
    assert_eq!((custom.kind, custom.index_version), (None, None));
    assert_eq!((custom.install, custom.upgrade_version), (None, None));
    for action in ["install", "upgrade"] {
        let request = post(&uri("goose", action));
        assert_eq!(code(&h, request, 409).await, "custom_agent");
    }
    assert_eq!(archives.asked(), Vec::<String>::new());

    // The installed agent behind it can still go. The custom one stays.
    let _: AcpAgentDto = h
        .json(delete(&uri("goose", "install")), StatusCode::OK)
        .await;
    assert!(!agent_dir(&h, "goose").exists());
    assert_eq!(
        agent(&h, "goose").await.command,
        std::slice::from_ref(&stub.bin)
    );
}

#[tokio::test]
async fn an_entry_with_an_unsafe_id_or_version_is_skipped() {
    let mut good = binary("good-1", "1.0.0", URL);
    good["unknown"] = json!({"key": 1});
    let mut second = binary("good-1", "2.0.0", URL);
    second["name"] = json!("Second");
    let mut entries: Vec<Value> = ["../evil", "Upper", "1st", "", "a_b", "a/b"]
        .iter()
        .map(|id| binary(id, "1.0.0", URL))
        .collect();
    for (at, version) in ["latest", "1.0", "1.0.0-rc1", "../..", "1..0"]
        .iter()
        .enumerate()
    {
        entries.push(binary(&format!("version-{at}"), version, URL));
    }
    entries.extend([json!("no object"), good, second]);
    let h = harness().acp_index(index(&entries)).await;
    let agents = listed(&h).await;
    let ids: Vec<&str> = agents.iter().map(|agent| agent.id.as_str()).collect();
    assert_eq!(ids, [STUB, "good-1"]);
    assert_eq!(agents[1].index_version.as_deref(), Some("1.0.0"));
    let request = post("/v1/acp-agents/..%2Fevil/install");
    assert_eq!(code(&h, request, 404).await, "unknown_agent");
}

#[tokio::test]
async fn an_entry_that_names_a_shell_cannot_be_installed() {
    let mut command = binary("command", "1.0.0", URL);
    command["distribution"]["binary"][PLATFORM]["cmd"] = json!("./bin/sh");
    let mut argument = binary("argument", "1.0.0", URL);
    argument["distribution"]["binary"][PLATFORM]["args"] = json!(["-c", "true"]);
    let mut split = package("npx", "split", "env@1.0.0");
    split["distribution"]["npx"]["args"] = json!(["-S", "agent"]);
    let machine = Runners::new();
    machine.npm_package("hidden", json!({"bash": "x"}), &["bash"], "");
    let entries = [
        command,
        argument,
        split,
        package("npx", "hidden", "hidden@1.0.0"),
    ];
    let h = harness()
        .acp_index(index(&entries))
        .runners_on_path(machine.path())
        .await;
    for id in ["command", "argument", "split"] {
        assert_eq!(
            code(&h, post(&uri(id, "install")), 404).await,
            "unknown_agent"
        );
    }
    // A package names its program only once it is here.
    let error = cause(&h, "hidden").await;
    assert!(error.contains("shell"), "{error}");
    assert_eq!(files(&h, "hidden"), Vec::<String>::new());
}

#[tokio::test]
async fn an_agent_that_left_the_index_still_starts() {
    let (_dir, stub) = stub(script());
    let h = with(binary("goose", "1.0.0", URL), &Arc::default())
        .installed(&stub, &["goose"])
        .index_fetch(Arc::new(Index(Mutex::new(index(&[])))))
        .await;
    let agents = refresh(&h).await;
    let goose = agents.iter().find(|agent| agent.id == "goose").unwrap();
    assert_eq!(ready(goose), "1.0.0");
    assert_eq!(goose.name, "The goose");
    assert_eq!(goose.index_version, None);
    let session = launch(&h, "goose").await.unwrap();
    runs(&stub, &session).await;
}

// -- kind and platform --------------------------------------------------------

#[tokio::test]
async fn the_kind_is_binary_then_npx_then_uvx() {
    let build = json!({PLATFORM: {"archive": URL, "cmd": "agent"}});
    let npx = json!({"package": "a@1.0.0"});
    let entry = |id: &str, ways: Value| json!({"id": id, "version": "1.0.0", "distribution": ways});
    let h = harness()
        .acp_index(index(&[
            entry("all", json!({"binary": build, "npx": npx, "uvx": npx})),
            entry(
                "other",
                json!({"binary": {"darwin-aarch64": build[PLATFORM]}, "npx": npx}),
            ),
            entry(
                "no-cmd",
                json!({"binary": {PLATFORM: {"archive": URL}}, "uvx": npx, "npx": npx}),
            ),
            entry("python", json!({"uvx": npx})),
            entry(
                "none",
                json!({"binary": {"darwin-aarch64": build[PLATFORM]}}),
            ),
        ]))
        .await;
    let kinds: Vec<Option<&str>> = listed(&h).await[1..]
        .iter()
        .map(|agent| agent.kind.map(|kind| kind.as_str()))
        .collect();
    assert_eq!(
        kinds,
        [Some("binary"), Some("npx"), Some("npx"), Some("uvx"), None]
    );
}

#[tokio::test]
async fn an_entry_with_no_kind_fails_and_names_the_platform() {
    let h = with(binary("goose", "1.0.0", URL), &Arc::default())
        .platform("linux-aarch64")
        .await;
    assert_eq!(
        cause(&h, "goose").await,
        "goose has no build for linux-aarch64"
    );
    assert_eq!(files(&h, "goose"), Vec::<String>::new());
}

#[tokio::test]
async fn each_system_has_its_platform_key_and_musl_uses_only_musl() {
    for (os, arch, musl, key) in [
        ("macos", "aarch64", false, "darwin-aarch64"),
        ("macos", "x86_64", false, "darwin-x86_64"),
        ("linux", "aarch64", false, "linux-aarch64"),
        ("linux", "x86_64", false, "linux-x86_64"),
        ("linux", "aarch64", true, "linux-aarch64-musl"),
        ("linux", "x86_64", true, "linux-x86_64-musl"),
    ] {
        assert_eq!(platform_key(os, arch, musl).as_deref(), Some(key));
    }
    for arch in ["x86_64", "aarch64"] {
        let root = tempfile::tempdir().unwrap();
        assert!(!is_musl(root.path()));
        std::fs::create_dir(root.path().join("lib")).unwrap();
        std::fs::write(root.path().join(format!("lib/ld-musl-{arch}.so.1")), "").unwrap();
        assert!(is_musl(root.path()));
    }
    let h = with(binary("goose", "1.0.0", URL), &Arc::default())
        .platform("linux-x86_64-musl")
        .await;
    assert_eq!(agent(&h, "goose").await.kind, None);
}

// -- complete or nothing ------------------------------------------------------

#[tokio::test]
async fn a_failed_install_leaves_no_directory() {
    let (_dir, stub) = stub(script());
    let archives = Archives::of(URL, Answer::bytes(b"no archive".to_vec()));
    let h = with(binary("goose", "1.0.0", URL), &archives).await;
    let error = cause(&h, "goose").await;
    assert!(error.starts_with("archive is not valid"), "{error}");
    assert_eq!(files(&h, "goose"), Vec::<String>::new());

    // A daemon that stops ends the install, and leaves nothing either.
    let gate = Arc::new(Semaphore::new(0));
    archives.put(URL, archive(&stub).gated(&gate));
    let _: AcpAgentDto = h
        .json(post(&uri("goose", "install")), StatusCode::ACCEPTED)
        .await;
    eventually(TIMEOUT, "the download to start", || async {
        !files(&h, "goose").is_empty()
    })
    .await;
    h.launcher.registry.shutdown().await;
    assert_eq!(files(&h, "goose"), Vec::<String>::new());
    assert_eq!(agent(&h, "goose").await.install, None);
}

/// `uv` writes the path of the environment into its scripts, unless it is
/// asked for a relocatable one. The stand-in does the same.
#[tokio::test]
async fn a_uvx_agent_starts_after_the_rename_of_its_directory() {
    let (_dir, stub) = stub(script());
    let machine = Runners::new();
    machine.python_package("py-agent", &["py-agent"], &program(&stub));
    let h = harness()
        .acp_index(index(&[package("uvx", "py", "py-agent==1.2.3")]))
        .runners_on_path(machine.path())
        .await;
    assert_eq!(ready(&install(&h, "py").await), "1.2.3");
    assert_eq!(files(&h, "py"), ["1.2.3"]);
    let session = launch(&h, "py").await.unwrap();
    runs(&stub, &session).await;
}

#[tokio::test]
async fn a_start_removes_temporary_and_unrecorded_directories() {
    let (_dir, stub) = stub(script());
    let h = harness()
        .acp_index(index(&[
            binary("goose", "1.0.0", URL),
            binary("used", "1.0.0", URL),
        ]))
        .installed(&stub, &["goose", "used"])
        .await;
    let session = launch(&h, "used").await.unwrap();
    runs(&stub, &session).await;
    h.store.delete_installed_agent("used", true).await.unwrap();
    for left in [
        "goose/.tmp-abc/out",
        "goose/9.9.9",
        "gone/1.0.0",
        "used/2.0.0",
    ] {
        std::fs::create_dir_all(h.launcher.cfg.root.join("agents").join(left)).unwrap();
    }
    h.launcher.registry.discover().await;
    assert_eq!(files(&h, "goose"), ["1.0.0"]);
    assert_eq!(files(&h, "used"), ["1.0.0"], "a live session uses it");
    assert_eq!(files(&h, "gone"), Vec::<String>::new());
}

// -- binary install -----------------------------------------------------------

#[tokio::test]
async fn an_archive_or_a_redirect_over_plain_http_is_refused() {
    let (_dir, stub) = stub(script());
    let plain = "http://archives.test/agent.tar.gz";
    let archives = Archives::of(plain, archive(&stub));
    archives.put(URL, Answer::redirect(plain));
    let h = harness()
        .acp_index(index(&[
            binary("direct", "1.0.0", plain),
            binary("redirected", "1.0.0", URL),
        ]))
        .archives(archives.clone())
        .await;
    for id in ["direct", "redirected"] {
        assert_eq!(cause(&h, id).await, "download needs HTTPS");
    }
    assert_eq!(archives.asked(), [URL], "nothing goes out over http");
}

#[tokio::test]
async fn ten_redirects_install_and_the_eleventh_fails() {
    let (_dir, stub) = stub(script());
    let archives = Archives::of(URL, archive(&stub));
    let hop = |at: usize| format!("https://hops.test/{at}.tar.gz");
    archives.put(&hop(1), Answer::redirect(URL));
    for at in 2..=11 {
        // A relative location counts from the URL that gave it.
        archives.put(&hop(at), Answer::redirect(&format!("/{}.tar.gz", at - 1)));
    }
    let h = harness()
        .acp_index(index(&[
            binary("ten", "1.0.0", &hop(10)),
            binary("eleven", "1.0.0", &hop(11)),
        ]))
        .archives(archives)
        .await;
    assert_eq!(ready(&install(&h, "ten").await), "1.0.0");
    assert_eq!(cause(&h, "eleven").await, "too many redirects");
}

#[tokio::test]
async fn an_archive_over_a_size_limit_fails() {
    let zeros = vec![0; 100_000];
    let small = gz(&tar(&[Item::File("agent", &zeros)]));
    assert!(small.len() < 2_000);
    let mut silent = Answer::bytes(vec![7; 3_000]);
    silent.length = None;
    let archives = Archives::of(URL, Answer::bytes(small));
    // The readers hold a name, a header and the directory of a zip in memory,
    // and they decompress the body of an item that is skipped.
    let name = vec![b'a'; 20_000];
    let mut pax = b"20012 path=".to_vec();
    pax.extend([&name[..], b"\n"].concat());
    let other = |kind, bytes: &[u8]| tar(&[Item::Other(kind, bytes), Item::File("agent", b"text")]);
    let names: Vec<String> = (0..60).map(|n| format!("{n:0>90}")).collect();
    let links: Vec<Item> = names.iter().map(|name| Item::Link(name, "agent")).collect();
    let many: Vec<Item> = names[..10]
        .iter()
        .map(|name| Item::File(name, b""))
        .collect();
    let large = [
        ("long-name", gz(&other(tar::EntryType::GNULongName, &name))),
        ("long-link", gz(&other(tar::EntryType::GNULongLink, &name))),
        ("pax", gz(&other(tar::EntryType::XHeader, &pax))),
        (
            "global-pax",
            gz(&other(tar::EntryType::XGlobalHeader, &zeros)),
        ),
        ("skipped", gz(&other(tar::EntryType::Fifo, &zeros))),
        ("hole", gz(&hole())),
        ("links", gz(&tar(&links))),
        ("directory", zip(&many)),
    ];
    archives.put("https://a.test/told", Answer::bytes(vec![7; 3_000]));
    archives.put("https://a.test/silent", silent);
    let mut entries = vec![
        binary("told", "1.0.0", "https://a.test/told"),
        binary("silent", "1.0.0", "https://a.test/silent"),
        binary("expands", "1.0.0", URL),
    ];
    for (id, bytes) in &large {
        let end = if *id == "directory" { "zip" } else { "tar.gz" };
        let url = format!("https://a.test/{id}.{end}");
        archives.put(&url, Answer::bytes(bytes.clone()));
        entries.push(binary(id, "1.0.0", &url));
    }
    let h = harness()
        .acp_index(index(&entries))
        .archives(archives)
        .archive_limits(ArchiveLimits {
            download: 2_900,
            extracted: 99_999,
            metadata: 1_200,
        })
        .await;
    assert_eq!(cause(&h, "told").await, "archive is larger than 500 MiB");
    assert_eq!(cause(&h, "silent").await, "archive is larger than 500 MiB");
    assert_eq!(cause(&h, "expands").await, "archive is too large");
    assert_eq!(files(&h, "expands"), Vec::<String>::new());
    for (id, _) in &large {
        assert_eq!(cause(&h, id).await, "archive is too large", "{id}");
        assert_eq!(files(&h, id), Vec::<String>::new(), "{id}");
    }
    let limits = ArchiveLimits::default();
    assert_eq!((limits.download, limits.extracted), (500 << 20, 2 << 30));
    assert_eq!(limits.metadata, 16 << 20);
}

#[tokio::test]
async fn a_download_with_no_byte_for_the_limit_stops() {
    let (_dir, stub) = stub(script());
    let never = Arc::new(Semaphore::new(0));
    let archives = Archives::of(URL, archive(&stub).gated(&never));
    let h = with(binary("goose", "1.0.0", URL), &archives)
        .timeouts(Timeouts {
            agent_download_stall: RUNS_OUT,
            ..Timeouts::default()
        })
        .await;
    assert_eq!(cause(&h, "goose").await, "download stopped");
    assert_eq!(Timeouts::default().agent_download_stall.as_secs(), 30);
}

#[tokio::test]
async fn a_checksum_is_compared_without_case_and_a_wrong_one_fails() {
    let (_dir, stub) = stub(script());
    let answer = archive(&stub);
    let sum = hex::encode_upper(Sha256::digest(answer.chunks.concat()));
    let archives = Archives::of(URL, answer);
    let mut good = binary("good", "1.0.0", URL);
    good["distribution"]["binary"][PLATFORM]["sha256"] = json!(sum);
    let mut wrong = binary("wrong", "1.0.0", URL);
    wrong["distribution"]["binary"][PLATFORM]["sha256"] = json!("0".repeat(64));
    let h = harness()
        .acp_index(index(&[good, wrong]))
        .archives(archives)
        .await;
    assert_eq!(ready(&install(&h, "good").await), "1.0.0");
    assert_eq!(cause(&h, "wrong").await, "Checksum mismatch for wrong");
    assert_eq!(files(&h, "wrong"), Vec::<String>::new());
}

#[tokio::test]
async fn a_target_without_a_checksum_installs() {
    let (_dir, stub) = stub(script());
    let archives = Archives::of(URL, archive(&stub));
    let h = with(binary("goose", "1.0.0", URL), &archives).await;
    assert_eq!(ready(&install(&h, "goose").await), "1.0.0");
    assert_eq!(files(&h, "goose"), ["1.0.0"]);
}

#[tokio::test]
async fn each_archive_format_and_a_raw_binary_install() {
    let (_dir, stub) = stub(script());
    let text = program(&stub);
    let items = [Item::File("agent", text.as_bytes())];
    let archives = Arc::new(Archives::default());
    let mut entries = Vec::new();
    for (at, (end, bytes)) in [
        (".zip", zip(&items)),
        (".tar.gz", gz(&tar(&items))),
        (".tgz", gz(&tar(&items))),
        (".tar.bz2", bz2(&tar(&items))),
        (".tbz2", bz2(&tar(&items))),
        ("", text.clone().into_bytes()),
        // The query selects nothing.
        (".zip?as=.tar.gz", zip(&items)),
    ]
    .into_iter()
    .enumerate()
    {
        let url = format!("https://archives.test/v1.0/agent{end}");
        archives.put(&url, Answer::bytes(bytes));
        entries.push(binary(&format!("format-{at}"), "1.0.0", &url));
    }
    let count = entries.len();
    let h = harness()
        .acp_index(index(&entries))
        .archives(archives)
        .await;
    for at in 0..count {
        assert_eq!(ready(&install(&h, &format!("format-{at}")).await), "1.0.0");
    }
}

#[tokio::test]
async fn an_unsafe_archive_writes_nothing_outside() {
    use Item::{File, HardLink, Link, Pipe};
    let good = File("agent", b"#!/bin/sh\n");
    let outside = tempfile::tempdir().unwrap();
    let target = outside.path().join("target");
    std::fs::write(&target, "before").unwrap();
    let (dir, file) = (
        outside.path().display().to_string(),
        target.display().to_string(),
    );
    let up = "../".repeat(12);
    let climbing = format!("{up}{}", &file[1..]);
    let cases: Vec<(&str, Vec<Item>)> = vec![
        ("absolute", vec![File(&file, b"after")]),
        ("parent", vec![File("../../escaped", b"after")]),
        ("inner-parent", vec![File("a/../../escaped", b"after")]),
        ("absolute-link", vec![Link("link", &file)]),
        ("parent-link", vec![Link("a/link", "../../escaped")]),
        ("climbing-link", vec![Link("link", &climbing)]),
        // A file behind a link, before and after the link.
        (
            "through-link",
            vec![Link("d", &dir), File("d/target", b"after")],
        ),
        (
            "before-link",
            vec![File("d/target", b"after"), Link("d", &dir)],
        ),
        (
            "over-link",
            vec![Link("target", &climbing), File("target/x", b"after")],
        ),
        // Two links that are safe alone, and lead out together.
        (
            "two-links",
            vec![
                File("a/b/file", b""),
                Link("a/up", "b/../.."),
                Link("out", "a/up/../escaped"),
            ],
        ),
        ("cycle", vec![Link("x", "y"), Link("y", "x")]),
        ("hard-link", vec![HardLink("hard", &file)]),
        ("hard-parent", vec![HardLink("hard", &climbing)]),
        // The link is safe where it is, and not where the hard link puts it.
        (
            "moved-link",
            vec![
                File("a/b", b""),
                Link("a/safe", "../a/b"),
                HardLink("moved", "a/safe"),
            ],
        ),
    ];
    let archives = Arc::new(Archives::default());
    let mut entries = Vec::new();
    let mut add = |id: String, end: &str, bytes: Vec<u8>| {
        let url = format!("https://archives.test/{id}{end}");
        archives.put(&url, Answer::bytes(bytes));
        entries.push(binary(&id, "1.0.0", &url));
        id
    };
    let mut refused = Vec::new();
    for (name, items) in cases {
        let hard = items.iter().any(|item| matches!(item, HardLink(..)));
        let mut items = items;
        items.push(File("agent", b"#!/bin/sh\n"));
        refused.push(add(format!("tar-{name}"), ".tar.gz", gz(&tar(&items))));
        if !hard {
            refused.push(add(format!("zip-{name}"), ".zip", zip(&items)));
        }
    }
    refused.push(add(
        "zip-backslash".into(),
        ".zip",
        zip(&[File("..\\..\\escaped", b"after")]),
    ));
    // A pipe is skipped, and a link that stays inside is kept.
    let kept = add(
        "kept".into(),
        ".tar.gz",
        gz(&tar(&[good, Pipe("pipe"), Link("bin/link", "../agent")])),
    );
    let h = harness()
        .acp_index(index(&entries))
        .archives(archives)
        .await;
    for id in &refused {
        assert_eq!(cause(&h, id).await, "unsafe archive", "{id}");
        assert_eq!(files(&h, id), Vec::<String>::new(), "{id}");
    }
    assert_eq!(std::fs::read_to_string(&target).unwrap(), "before");
    assert_eq!(std::fs::read_dir(outside.path()).unwrap().count(), 1);
    assert!(!h.launcher.cfg.root.join("agents/escaped").exists());

    let kept = install(&h, &kept).await;
    assert!(kept.install.is_some(), "{kept:#?}");
    let version = agent_dir(&h, "kept").join("1.0.0");
    assert!(!version.join("pipe").exists());
    assert_eq!(
        std::fs::read_link(version.join("bin/link")).unwrap(),
        Path::new("../agent")
    );
}

#[tokio::test]
async fn the_program_of_a_target_is_checked_and_executable() {
    let (_dir, stub) = stub(script());
    let text = program(&stub);
    // The archive gives it no execute permission.
    let bytes = gz(&tar(&[Item::File("dist/agent", text.as_bytes())]));
    let archives = Archives::of(URL, Answer::bytes(bytes));
    let entries: Vec<Value> = [
        ("windows", ".\\dist\\agent"),
        ("absolute", "/bin/true"),
        ("parent", "dist/../../agent"),
        ("missing", "./dist/other"),
        ("directory", "dist"),
    ]
    .iter()
    .map(|(id, cmd)| {
        let mut entry = binary(id, "1.0.0", URL);
        entry["distribution"]["binary"][PLATFORM]["cmd"] = json!(cmd);
        entry
    })
    .collect();
    let h = harness()
        .acp_index(index(&entries))
        .archives(archives)
        .await;
    let agent = install(&h, "windows").await;
    assert_eq!(ready(&agent), "1.0.0");
    let program = agent_dir(&h, "windows").join("1.0.0/dist/agent");
    assert_eq!(agent.command[0], program.display().to_string());
    assert!(ariadne_core::probe::is_executable(&program));
    assert_eq!(cause(&h, "absolute").await, "unsafe cmd");
    assert_eq!(cause(&h, "parent").await, "unsafe cmd");
    assert_eq!(cause(&h, "missing").await, "cmd not found: ./dist/other");
    assert_eq!(cause(&h, "directory").await, "cmd not found: dist");
}

// -- package install ----------------------------------------------------------

/// A machine with `npm`, `node` and `uv`: scripts that log how they are
/// called, and that copy the packages of the test in place of a download.
pub(crate) struct Runners {
    dir: tempfile::TempDir,
}

impl Runners {
    pub(crate) fn new() -> Self {
        let runners = Self {
            dir: tempfile::tempdir().unwrap(),
        };
        std::fs::create_dir(runners.at("bin")).unwrap();
        let root = runners.dir.path().display();
        runners.script("node", "exit 0");
        runners.script(
            "npm",
            &format!("echo \"$*\" >> '{root}/calls'\ncp -R '{root}/npm/.' ."),
        );
        // The scripts of an environment name its interpreter: by its place
        // at the install, or from their own place where it is relocatable.
        runners.script(
            "uv",
            &format!(
                "echo \"$*\" >> '{root}/calls'\n\
                 case \"$1\" in\n\
                 venv)\n\
                   for out; do :; done\n\
                   mkdir -p \"$out/bin\"\n\
                   ln -s '{root}/python' \"$out/bin/python\"\n\
                   case \"$*\" in *--relocatable*) touch \"$out/relocatable\" ;; esac ;;\n\
                 pip)\n\
                   out=${{4%/bin/python}}\n\
                   cp -R '{root}/python-lib/.' \"$out\"\n\
                   for name in $(cat '{root}/python-scripts'); do\n\
                     if [ -e \"$out/relocatable\" ]; then\n\
                       printf '#!/bin/sh\\nexec \"${{0%%/*}}/python\" \"$@\"\\n' > \"$out/bin/$name\"\n\
                     else\n\
                       printf '#!/bin/sh\\nexec \"%s\" \"$@\"\\n' \"$4\" > \"$out/bin/$name\"\n\
                     fi\n\
                     chmod 755 \"$out/bin/$name\"\n\
                   done ;;\n\
                 esac"
            ),
        );
        runners
    }

    fn at(&self, name: &str) -> PathBuf {
        self.dir.path().join(name)
    }

    pub(crate) fn path(&self) -> PathBuf {
        self.at("bin")
    }

    pub(crate) fn script(&self, name: &str, body: &str) {
        executable(&self.path().join(name), &format!("#!/bin/sh\n{body}\n"));
    }

    fn calls(&self) -> Vec<String> {
        let calls = std::fs::read_to_string(self.at("calls")).unwrap_or_default();
        calls.lines().map(str::to_string).collect()
    }

    /// The npm package `name` with the `bin` of its `package.json`, and each
    /// of `programs` linked as npm does.
    pub(crate) fn npm_package(&self, name: &str, bin: Value, programs: &[&str], text: &str) {
        let modules = self.at("npm/node_modules");
        let package = modules.join(name);
        std::fs::create_dir_all(&package).unwrap();
        std::fs::create_dir_all(modules.join(".bin")).unwrap();
        let manifest = json!({"name": name, "bin": bin});
        std::fs::write(package.join("package.json"), manifest.to_string()).unwrap();
        for program in programs {
            executable(&package.join(program), text);
            let link = modules.join(".bin").join(program);
            let _ = std::fs::remove_file(&link);
            let target = format!("../{name}/{program}");
            std::os::unix::fs::symlink(target, link).unwrap();
        }
    }

    /// The Python package `name` with its console scripts. Their interpreter
    /// is the program `text`.
    fn python_package(&self, name: &str, scripts: &[&str], text: &str) {
        let info = format!(
            "python-lib/lib/python3.13/site-packages/{}-1.2.3.dist-info",
            name.replace('-', "_")
        );
        std::fs::create_dir_all(self.at(&info)).unwrap();
        let mut entries = "[gui_scripts]\nwindow = a:b\n[console_scripts]\n".to_string();
        for script in scripts {
            entries.push_str(&format!("{script} = package.cli:main\n"));
        }
        std::fs::write(self.at(&info).join("entry_points.txt"), entries).unwrap();
        std::fs::write(self.at("python-scripts"), scripts.join("\n")).unwrap();
        executable(&self.at("python"), text);
    }
}

fn executable(path: &Path, text: &str) {
    use std::os::unix::fs::PermissionsExt as _;
    std::fs::write(path, text).unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

#[tokio::test]
async fn a_package_installs_at_its_exact_version_in_the_version_directory() {
    let (_dir, stub) = stub(script());
    let machine = Runners::new();
    machine.npm_package("@scope/agent", json!("cli.js"), &["agent"], &program(&stub));
    machine.python_package("py-agent", &["py-agent"], &program(&stub));
    let h = harness()
        .acp_index(index(&[
            package("npx", "node", "@scope/agent@1.2.3"),
            package("uvx", "py", "py-agent==1.2.3"),
        ]))
        .runners_on_path(machine.path())
        .await;
    let node = install(&h, "node").await;
    assert_eq!(ready(&node), "1.2.3");
    let version = agent_dir(&h, "node").join("1.2.3");
    let program = version.join("node_modules/.bin/agent");
    assert_eq!(node.command, [program.to_str().unwrap(), "acp"]);
    let manifest = std::fs::read_to_string(version.join("package.json")).unwrap();
    let manifest: Value = serde_json::from_str(&manifest).unwrap();
    assert_eq!(
        manifest["allowScripts"],
        json!({"@scope/agent@1.2.3": true})
    );

    let py = install(&h, "py").await;
    assert_eq!(ready(&py), "1.2.3");
    let program = agent_dir(&h, "py").join("1.2.3/bin/py-agent");
    assert_eq!(py.command, [program.to_str().unwrap(), "acp"]);

    let calls = machine.calls();
    assert_eq!(calls.len(), 3, "{calls:#?}");
    assert!(calls[0].ends_with(" -- @scope/agent@1.2.3"), "{}", calls[0]);
    assert!(calls[0].contains("--global=false"), "{}", calls[0]);
    assert!(calls[2].ends_with(" -- py-agent==1.2.3"), "{}", calls[2]);
    // Each of them works in the directory of its agent alone.
    let root = h.launcher.cfg.root.join("agents");
    for (call, id) in calls.iter().zip(["node", "py", "py"]) {
        let place = format!("{}/.tmp-", root.join(id).display());
        assert!(call.contains(&place), "{call}");
    }
}

#[tokio::test]
async fn a_package_without_an_exact_version_fails() {
    let machine = Runners::new();
    let packages = [
        ("npx", "agent"),
        ("npx", "agent@latest"),
        ("npx", "agent@^1.0.0"),
        ("npx", "agent@1.0"),
        ("npx", "agent@1.0.x"),
        ("npx", "https://evil.test/agent@1.0.0"),
        ("npx", "--prefix=/@1.0.0"),
        ("npx", "@1.0.0"),
        ("uvx", "agent"),
        ("uvx", "agent>=1.0.0"),
        ("uvx", "agent==1.*"),
        ("uvx", "--index==1.0.0"),
    ];
    let entries: Vec<Value> = packages
        .iter()
        .enumerate()
        .map(|(at, (kind, name))| package(kind, &format!("agent-{at}"), name))
        .collect();
    let h = harness()
        .acp_index(index(&entries))
        .runners_on_path(machine.path())
        .await;
    for (at, (_, name)) in packages.iter().enumerate() {
        let error = cause(&h, &format!("agent-{at}")).await;
        assert_eq!(error, format!("{name} names no exact version"));
    }
    assert_eq!(machine.calls(), Vec::<String>::new());
}

#[tokio::test]
async fn a_missing_runner_names_node_and_npm_or_uv() {
    let machine = Runners::new();
    std::fs::remove_file(machine.path().join("node")).unwrap();
    std::fs::remove_file(machine.path().join("uv")).unwrap();
    let h = harness()
        .acp_index(index(&[
            package("npx", "node", "agent@1.0.0"),
            package("uvx", "py", "agent==1.0.0"),
        ]))
        .runners_on_path(machine.path())
        .await;
    assert_eq!(
        cause(&h, "node").await,
        "node needs Node.js and npm, and this machine does not have them"
    );
    assert_eq!(
        cause(&h, "py").await,
        "py needs uv, and this machine does not have it"
    );
}

#[tokio::test]
async fn the_program_of_a_package_comes_from_the_package() {
    let (_dir, stub) = stub(script());
    let text = program(&stub);
    let machine = Runners::new();
    machine.npm_package("@a/text", json!("cli.js"), &["text"], &text);
    machine.npm_package("one", json!({"other": "x"}), &["other"], &text);
    let many = json!({"first": "x", "many": "x"});
    machine.npm_package("@b/many", many.clone(), &["first", "many"], &text);
    machine.npm_package("unclear", many, &["first", "many"], &text);
    machine.npm_package("none", Value::Null, &[], &text);
    machine.python_package("py-agent", &["other", "py-agent"], &text);
    let h = harness()
        .acp_index(index(&[
            package("npx", "text", "@a/text@1.0.0"),
            package("npx", "one", "one@1.0.0"),
            package("npx", "many", "@b/many@1.0.0"),
            package("npx", "unclear", "unclear@1.0.0"),
            package("npx", "none", "none@1.0.0"),
            package("uvx", "py", "py-agent==1.2.3"),
        ]))
        .runners_on_path(machine.path())
        .await;
    for (id, name) in [
        ("text", "text"),
        ("one", "other"),
        ("many", "many"),
        ("py", "py-agent"),
    ] {
        let agent = install(&h, id).await;
        ready(&agent);
        assert!(
            agent.command[0].ends_with(&format!("bin/{name}")),
            "{agent:#?}"
        );
    }
    for id in ["unclear", "none"] {
        let error = format!("{id}@1.0.0 has no program to start");
        assert_eq!(cause(&h, id).await, error);
    }
}

#[tokio::test]
async fn a_package_runner_past_its_limit_ends_with_its_group() {
    let machine = Runners::new();
    let pid = machine.at("pid");
    machine.script(
        "npm",
        &format!(
            "sleep 300 &\necho $! > '{0}.new'\nmv '{0}.new' '{0}'\nwait",
            pid.display()
        ),
    );
    let h = harness()
        .acp_index(index(&[package("npx", "node", "agent@1.0.0")]))
        .runners_on_path(machine.path())
        .timeouts(Timeouts {
            agent_package_install: RUNS_OUT,
            ..Timeouts::default()
        })
        .await;
    assert_eq!(cause(&h, "node").await, "npm ran out of time");
    assert_eq!(files(&h, "node"), Vec::<String>::new());
    let child: u32 = std::fs::read_to_string(pid)
        .unwrap()
        .trim()
        .parse()
        .unwrap();
    eventually(TIMEOUT, "the child of the runner to end", || async {
        !pid_is_alive(child)
    })
    .await;
    assert_eq!(Timeouts::default().agent_package_install.as_secs(), 600);
}

#[tokio::test]
async fn a_failed_runner_gives_its_last_error_line() {
    let machine = Runners::new();
    machine.script(
        "npm",
        "echo first >&2\necho ' the cause ' >&2\necho >&2\nexit 3",
    );
    let h = harness()
        .acp_index(index(&[package("npx", "node", "agent@1.0.0")]))
        .runners_on_path(machine.path())
        .await;
    assert_eq!(cause(&h, "node").await, "the cause");
}

// -- launch -------------------------------------------------------------------

#[tokio::test]
async fn a_launch_uses_the_record_with_no_network_and_no_runner() {
    let (_dir, stub) = stub(script());
    let archives = Arc::new(Archives::default());
    let h = with(binary("goose", "1.0.0", URL), &archives)
        .installed(&stub, &["goose"])
        .await;
    h.store
        .update_agent_config("goose", vec!["--mine".into()])
        .await
        .unwrap();
    let session = launch(&h, "goose").await.unwrap();
    runs(&stub, &session).await;
    assert_eq!(stub.launches_for(&session.id), [["acp", "--mine"]]);
    assert_eq!(archives.asked(), Vec::<String>::new());
}

#[tokio::test]
async fn the_environment_of_the_entry_reaches_the_agent() {
    let (dir, stub) = stub(script());
    let seen = dir.path().join("env");
    let text = format!(
        "#!/bin/sh\nenv > '{}.'$$\nexec '{}' \"$@\"\n",
        seen.display(),
        stub.bin
    );
    let bytes = gz(&tar(&[Item::File("agent", text.as_bytes())]));
    let archives = Archives::of(URL, Answer::bytes(bytes));
    let mut entry = binary("codex-acp", "1.0.0", URL);
    entry["distribution"]["binary"][PLATFORM]["env"] =
        json!({"FROM_THE_INDEX": "yes", "INITIAL_AGENT_MODE": "theirs"});
    let h = with(entry, &archives).await;
    ready(&install(&h, "codex-acp").await);
    let session = launch(&h, "codex-acp").await.unwrap();
    runs(&stub, &session).await;
    // The probe and the launch, each in a file of its own.
    let runs: Vec<String> = std::fs::read_dir(dir.path())
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.file_stem() == seen.file_name() && path.extension().is_some())
        .map(|path| std::fs::read_to_string(path).unwrap())
        .collect();
    assert_eq!(runs.len(), 2);
    for run in runs {
        assert!(
            run.lines().any(|line| line == "FROM_THE_INDEX=yes"),
            "{run}"
        );
        let theirs = "INITIAL_AGENT_MODE=theirs";
        assert!(run.lines().all(|line| line != theirs), "{run}");
    }
}

/// The login command runs outside the daemon, so it carries what the launch
/// of the agent sets. The method's own value wins over the same name.
#[tokio::test]
async fn a_terminal_login_command_carries_the_environment_of_the_entry() {
    let mut scripted = script();
    scripted["auth_required_at"] = json!("session/new");
    scripted["auth_methods"] = json!([
        {"id": "terminal", "name": "Terminal", "type": "terminal", "args": ["--login"],
         "env": {"MODE": "login"}}
    ]);
    let (_dir, stub) = stub(scripted);
    let archives = Archives::of(URL, archive(&stub));
    let mut entry = binary("goose", "1.0.0", URL);
    entry["distribution"]["binary"][PLATFORM]["env"] =
        json!({"FROM_THE_INDEX": "yes", "MODE": "agent"});
    let h = with(entry, &archives).await;
    install(&h, "goose").await;
    let session = launch(&h, "goose").await.unwrap();
    let trajectory = format!("/v1/sessions/{}/trajectory", session.id);
    eventually(TIMEOUT, "the login methods", || async {
        let snapshot: serde_json::Value = h.get(&trajectory).await;
        snapshot["session"]["login"].is_object()
    })
    .await;
    let snapshot: serde_json::Value = h.get(&trajectory).await;
    let command = snapshot["session"]["login"]["methods"][0]["command"]
        .as_str()
        .unwrap();
    assert!(
        command.starts_with("env -- 'FROM_THE_INDEX=yes' 'MODE=login' '"),
        "{command}"
    );
    assert!(command.ends_with(" '--login'"), "{command}");
    assert!(!command.contains("ARIADNE"), "{command}");
}

#[tokio::test]
async fn a_launch_of_an_agent_that_is_not_installed_names_the_command() {
    let h = with(binary("goose", "1.0.0", URL), &Arc::default()).await;
    let error = launch(&h, "goose").await.unwrap_err();
    let wanted = "agent goose is not installed; run \"ariadne agent install goose\"";
    assert!(format!("{error:#}").contains(wanted), "{error:#}");
}

#[tokio::test]
async fn an_installed_agent_with_missing_files_is_rejected_and_installs_again() {
    let (_dir, stub) = stub(script());
    let archives = Archives::of(URL, archive(&stub));
    let newer = "https://archives.test/newer.tar.gz";
    let h = with(binary("goose", "1.0.0", URL), &archives)
        .installed(&stub, &["goose"])
        .index_fetch(Arc::new(Index(Mutex::new(index(&[binary(
            "goose", "2.0.0", newer,
        )])))))
        .await;
    std::fs::remove_dir_all(agent_dir(&h, "goose").join("1.0.0")).unwrap();
    refresh(&h).await;
    let missing = "the files of goose 1.0.0 are missing; run \"ariadne agent install goose\"";
    let goose = agent(&h, "goose").await;
    assert_eq!(goose.status, AcpAgentStatus::Rejected);
    assert_eq!(goose.rejection_reason.as_deref(), Some(missing));
    let error = launch(&h, "goose").await.unwrap_err();
    assert!(format!("{error:#}").contains(missing), "{error:#}");

    // The version of the record comes back, not the one of the index.
    let goose = install(&h, "goose").await;
    assert_eq!(ready(&goose), "1.0.0");
    assert_eq!(goose.upgrade_version.as_deref(), Some("2.0.0"));
    assert_eq!(archives.asked(), [URL]);
}

#[tokio::test]
async fn a_launch_records_the_agent_version_of_its_session() {
    let (_dir, stub) = stub(script());
    let h = with(binary("goose", "1.0.0", URL), &Arc::default())
        .installed(&stub, &["goose"])
        .await;
    let session = launch(&h, "goose").await.unwrap();
    let session = h.store.get_session(&session.id).await.unwrap();
    assert_eq!(session.agent_version.as_deref(), Some("1.0.0"));
    let (goal, _) = h.goal().await;
    let custom = h.launcher.spawn_orchestrator(&goal.id).await.unwrap();
    let custom = h.store.get_session(&custom.id).await.unwrap();
    assert_eq!(custom.agent_version, None);
}

// -- operations ---------------------------------------------------------------

/// A daemon with goose 1.0.0 installed as `old`, whose next refresh finds
/// version 2.0.0 at [`URL`].
fn outdated(old: &StubAcpAgent, archives: &Arc<Archives>) -> HarnessBuilder {
    let newer = index(&[binary("goose", "2.0.0", URL)]);
    with(
        binary("goose", "1.0.0", "https://a.test/1.tar.gz"),
        archives,
    )
    .installed(old, &["goose"])
    .index_fetch(Arc::new(Index(Mutex::new(newer))))
}

#[tokio::test]
async fn a_start_a_refresh_and_a_launch_install_nothing() {
    let (_dir, stub) = stub(script());
    let archives = Archives::of(URL, archive(&stub));
    let h = outdated(&stub, &archives).await;
    h.launcher.registry.discover().await;
    refresh(&h).await;
    let session = launch(&h, "goose").await.unwrap();
    runs(&stub, &session).await;
    assert_eq!(archives.asked(), Vec::<String>::new());
    assert_eq!(files(&h, "goose"), ["1.0.0"]);
}

#[tokio::test]
async fn a_refresh_marks_an_agent_with_a_newer_version() {
    let (_dir, stub) = stub(script());
    let same = json!({"id": "same", "version": "1.10.0",
        "distribution": {"npx": {"package": "same@1.10.0"}}});
    let mut older = same.clone();
    older["version"] = json!("1.9.0");
    let h = harness()
        .acp_index(index(&[binary("goose", "1.9.0", URL), same]))
        .installed(&stub, &["goose", "same"])
        .index_fetch(Arc::new(Index(Mutex::new(index(&[
            binary("goose", "1.10.0", URL),
            older,
        ])))))
        .await;
    assert_eq!(agent(&h, "goose").await.upgrade_version, None);
    let agents = refresh(&h).await;
    let of = |id: &str| agents.iter().find(|agent| agent.id == id).unwrap();
    assert_eq!(of("goose").upgrade_version.as_deref(), Some("1.10.0"));
    assert_eq!(ready(of("goose")), "1.9.0");
    assert_eq!(of("same").upgrade_version, None, "1.9.0 is older");
}

#[tokio::test]
async fn one_agent_has_one_operation_and_two_agents_run_together() {
    let (_dir, stub) = stub(script());
    let gate = Arc::new(Semaphore::new(0));
    let archives = Archives::of(URL, archive(&stub).gated(&gate));
    let h = harness()
        .acp_index(index(&[
            binary("one", "1.0.0", URL),
            binary("two", "1.0.0", URL),
        ]))
        .archives(archives.clone())
        .await;
    for id in ["one", "two"] {
        let agent: AcpAgentDto = h
            .json(post(&uri(id, "install")), StatusCode::ACCEPTED)
            .await;
        assert!(agent.operation.is_some());
    }
    eventually(TIMEOUT, "both downloads to run", || async {
        archives.asked().len() == 2
    })
    .await;
    for request in [
        post(&uri("one", "install")),
        post(&uri("one", "upgrade")),
        delete(&uri("one", "install")),
    ] {
        assert_eq!(code(&h, request, 409).await, "agent_busy");
    }
    gate.add_permits(2);
    assert_eq!(ready(&ended(&h, "one").await), "1.0.0");
    assert_eq!(ready(&ended(&h, "two").await), "1.0.0");
}

#[tokio::test]
async fn a_first_install_stays_when_its_probe_is_rejected() {
    let (_dir, stub) = stub(no_model());
    let archives = Archives::of(URL, archive(&stub));
    let h = with(binary("goose", "1.0.0", URL), &archives).await;
    let goose = install(&h, "goose").await;
    assert_eq!(goose.operation, None);
    assert_eq!(goose.status, AcpAgentStatus::Rejected);
    assert_eq!(
        goose.rejection_reason.as_deref(),
        Some("session/new returned no model option")
    );
    assert_eq!(goose.install.unwrap().version, "1.0.0");
    assert_eq!(files(&h, "goose"), ["1.0.0"]);
    assert_eq!(Timeouts::default().agent_install_probe.as_secs(), 60);
}

#[tokio::test]
async fn an_upgrade_replaces_the_record_after_its_probe_passes() {
    let (_old, old) = stub(script());
    let mut newer = script();
    newer["config_options"] = json!([common::acp::option("model-id", "model", "new-model")]);
    let (_new, new) = stub(newer);
    let archives = Archives::of(URL, archive(&new));
    let h = outdated(&old, &archives).await;
    refresh(&h).await;
    let goose = upgrade(&h, "goose").await;
    assert_eq!(ready(&goose), "2.0.0");
    assert_eq!(goose.upgrade_version, None);
    assert_eq!(files(&h, "goose"), ["2.0.0"], "nothing runs the old one");
    let models: Vec<Value> = h.get("/v1/models").await;
    assert!(models.iter().any(|model| model["id"] == "goose:new-model"));
    let session = launch(&h, "goose").await.unwrap();
    runs(&new, &session).await;
}

/// The list reads more than one thing, and a whole upgrade, or its end, can
/// come between two. The read is held after it read the old record.
#[tokio::test]
async fn a_list_read_that_an_upgrade_ends_inside_answers_the_new_version() {
    let (_dir, stub) = stub(script());
    for read_starts_before_the_upgrade in [true, false] {
        let gate = Arc::new(Semaphore::new(0));
        let archives = Archives::of(URL, archive(&stub).gated(&gate));
        let h = outdated(&stub, &archives).await;
        refresh(&h).await;
        let held_read = || async {
            let (waits, held) = oneshot::channel();
            let (release, released) = oneshot::channel();
            let registry = h.launcher.registry.clone();
            let list =
                tokio::spawn(async move { registry.agents_held(Some((waits, released))).await });
            held.await.expect("the read is held");
            (list, release)
        };
        let early = match read_starts_before_the_upgrade {
            true => Some(held_read().await),
            false => None,
        };
        let _: AcpAgentDto = h
            .json(post(&uri("goose", "upgrade")), StatusCode::ACCEPTED)
            .await;
        eventually(TIMEOUT, "the download to run", || async {
            archives.asked().len() == 1
        })
        .await;
        let (list, release) = match early {
            Some(read) => read,
            None => held_read().await,
        };
        gate.add_permits(1);
        assert_eq!(ready(&ended(&h, "goose").await), "2.0.0");
        release.send(()).unwrap();

        let agents = list.await.unwrap();
        let goose = agents.iter().find(|agent| agent.id == "goose").unwrap();
        assert_eq!(
            ready(goose),
            "2.0.0",
            "read before the upgrade: {read_starts_before_the_upgrade}"
        );
    }
}

#[tokio::test]
async fn a_failed_upgrade_probe_keeps_the_old_version() {
    let (_old, old) = stub(script());
    // It speaks ACP, which is not enough where the old version is ready.
    let (_new, new) = stub(no_model());
    let archives = Archives::of(URL, archive(&new));
    let h = outdated(&old, &archives).await;
    refresh(&h).await;
    let goose = upgrade(&h, "goose").await;
    let operation = goose.operation.unwrap();
    assert_eq!(operation.version, "2.0.0");
    assert_eq!(
        operation.error.as_deref(),
        Some("session/new returned no model option")
    );
    assert_eq!(goose.install.unwrap().version, "1.0.0");
    assert_eq!(goose.status, AcpAgentStatus::Ready);
    assert_eq!(goose.upgrade_version.as_deref(), Some("2.0.0"));
    assert_eq!(files(&h, "goose"), ["1.0.0"]);
}

#[tokio::test]
async fn a_rejected_agent_upgrades_when_the_new_version_speaks_acp() {
    let (_dir, stub) = stub(no_model());
    let archives = Archives::of(URL, archive(&stub));
    let h = outdated(&stub, &archives).await;
    refresh(&h).await;
    assert_eq!(agent(&h, "goose").await.status, AcpAgentStatus::Rejected);
    // A program that speaks no ACP does not pass.
    let silent = gz(&tar(&[Item::File("agent", b"#!/bin/sh\nexit 0\n")]));
    archives.put(URL, Answer::bytes(silent));
    let goose = upgrade(&h, "goose").await;
    assert!(goose.operation.unwrap().error.is_some());
    assert_eq!(goose.install.unwrap().version, "1.0.0");

    archives.put(URL, archive(&stub));
    let goose = upgrade(&h, "goose").await;
    assert_eq!(goose.operation, None);
    assert_eq!(goose.install.unwrap().version, "2.0.0");
}

#[tokio::test]
async fn a_running_session_keeps_its_process_and_its_directory() {
    let (_old, old) = stub(script());
    let mut resumable = script();
    resumable["stored_sessions"] = json!(["stub-session"]);
    let (_new, new) = stub(resumable);
    let archives = Archives::of(URL, archive(&new));
    let h = outdated(&old, &archives).await;
    refresh(&h).await;
    let session = launch(&h, "goose").await.unwrap();
    runs(&old, &session).await;
    let pid = old.pid().unwrap();
    assert_eq!(ready(&upgrade(&h, "goose").await), "2.0.0");
    assert!(pid_is_alive(pid));
    assert_eq!(files(&h, "goose"), ["1.0.0", "2.0.0"]);

    let _: Value = h
        .json(
            post(&format!("/v1/sessions/{}/kill", session.id)),
            StatusCode::OK,
        )
        .await;
    eventually(TIMEOUT, "the old version to go", || async {
        files(&h, "goose") == ["2.0.0"]
    })
    .await;
    // The resume runs the version of the record.
    let _: Value = h
        .json(
            post(&format!("/v1/sessions/{}/resume", session.id)),
            StatusCode::OK,
        )
        .await;
    eventually(TIMEOUT, "the new version to run", || async {
        !new.launches_for(&session.id).is_empty()
    })
    .await;
    let session = h.store.get_session(&session.id).await.unwrap();
    assert_eq!(session.agent_version.as_deref(), Some("2.0.0"));
}

// -- routes -------------------------------------------------------------------

#[tokio::test]
async fn install_upgrade_and_uninstall_answer_the_agent() {
    let (_dir, stub) = stub(script());
    let archives = Archives::of(URL, archive(&stub));
    let old = "https://archives.test/old.tar.gz";
    archives.put(old, archive(&stub));
    let h = with(binary("goose", "1.0.0", old), &archives)
        .index_fetch(Arc::new(Index(Mutex::new(index(&[binary(
            "goose", "2.0.0", URL,
        )])))))
        .await;
    let started: AcpAgentDto = h
        .json(post(&uri("goose", "install")), StatusCode::ACCEPTED)
        .await;
    assert_eq!(started.id, "goose");
    let operation = started.operation.unwrap();
    assert_eq!(operation.state, AgentOperationState::Running);
    assert_eq!(operation.version, "1.0.0");
    ended(&h, "goose").await;

    // The version of the index is here: nothing to do.
    let again: AcpAgentDto = h.json(post(&uri("goose", "install")), StatusCode::OK).await;
    assert_eq!(ready(&again), "1.0.0");
    assert_eq!(archives.asked(), [old]);

    refresh(&h).await;
    let started: AcpAgentDto = h
        .json(post(&uri("goose", "upgrade")), StatusCode::ACCEPTED)
        .await;
    assert_eq!(started.operation.unwrap().version, "2.0.0");
    ended(&h, "goose").await;

    let removed: AcpAgentDto = h
        .json(delete(&uri("goose", "install")), StatusCode::OK)
        .await;
    assert_eq!(removed.status, AcpAgentStatus::NotInstalled);
    assert_eq!(removed.install, None);
    assert!(!agent_dir(&h, "goose").exists());
    assert!(h.store.installed_agents().await.unwrap().is_empty());
}

#[tokio::test]
async fn an_uninstall_keeps_the_flags_the_pins_and_the_model_settings() {
    let mut versioned = script();
    versioned["agent_info"] = json!({"name": "goose", "version": "1.0.0"});
    let (_dir, stub) = stub(versioned);
    let archives = Archives::of(URL, archive(&stub));
    let h = with(binary("goose", "1.0.0", URL), &archives).await;
    ready(&install(&h, "goose").await);
    assert_eq!(h.store.list_acp_catalogs().await.unwrap().len(), 1);
    let _: Value = h
        .json(
            put_json("/v1/agents/goose", json!({"extra_flags": ["--mine"]})),
            StatusCode::OK,
        )
        .await;
    h.store
        .set_model_rank(
            "goose:old-model",
            Some(ariadne_core::models::ModelRank::Fast),
        )
        .await
        .unwrap();
    let ranks = h.store.model_ranks().await.unwrap();
    let repo = h.repository(&h.git_repo("repo")).await;
    let pin = AgentPin {
        model: "goose:old-model".into(),
        effort: None,
    };
    h.goal_on(&repo, pin).await;

    let removed: AcpAgentDto = h
        .json(delete(&uri("goose", "install")), StatusCode::OK)
        .await;
    assert!(removed.pinned);
    assert_eq!(h.store.agent_flags("goose").await.unwrap(), ["--mine"]);
    assert_eq!(h.store.model_ranks().await.unwrap(), ranks);
    assert!(h.store.list_acp_catalogs().await.unwrap().is_empty());
}

#[tokio::test]
async fn each_refusal_has_its_status_and_code() {
    let (_dir, stub) = stub(script());
    let h = harness()
        .acp_index(index(&[
            binary("goose", "1.0.0", URL),
            binary("absent", "1.0.0", URL),
        ]))
        .installed(&stub, &["goose"])
        .index_fetch(Arc::new(Index(Mutex::new(index(&[
            binary("goose", "2.0.0", URL),
            binary("absent", "1.0.0", URL),
        ])))))
        .await;
    for (request, status, wanted) in [
        (post(&uri("nobody", "install")), 404, "unknown_agent"),
        (post(&uri("nobody", "upgrade")), 404, "unknown_agent"),
        (delete(&uri("nobody", "install")), 404, "unknown_agent"),
        (post(&uri("absent", "upgrade")), 404, "agent_not_installed"),
        (
            delete(&uri("absent", "install")),
            404,
            "agent_not_installed",
        ),
        (delete(&uri(STUB, "install")), 404, "agent_not_installed"),
        (post(&uri(STUB, "install")), 409, "custom_agent"),
        (post(&uri(STUB, "upgrade")), 409, "custom_agent"),
        (post(&uri("goose", "upgrade")), 409, "agent_current"),
    ] {
        let what = format!("{} {}", request.method(), request.uri());
        assert_eq!(code(&h, request, status).await, wanted, "{what}");
    }
    refresh(&h).await;
    let refusal = h
        .error(post(&uri("goose", "install")), StatusCode::CONFLICT)
        .await;
    assert_eq!(refusal.error.code, "agent_installed");
    let command = "ariadne agent upgrade goose";
    assert!(refusal.error.message.contains(command), "{refusal:?}");

    let session = launch(&h, "goose").await.unwrap();
    let refusal = h
        .error(delete(&uri("goose", "install")), StatusCode::CONFLICT)
        .await;
    assert_eq!(refusal.error.code, "agent_in_use");
    assert!(refusal.error.message.contains(&session.id), "{refusal:?}");
    assert_eq!(files(&h, "goose"), ["1.0.0"]);
}

#[tokio::test]
async fn the_list_holds_installed_custom_and_available_agents() {
    let (_dir, stub) = stub(script());
    let mut described = binary("last", "3.0.0", URL);
    described["description"] = json!("The last one");
    described["name"] = Value::Null;
    let h = harness()
        .acp_index(index(&[
            binary("first", "1.0.0", URL),
            binary("installed", "2.0.0", URL),
            described,
        ]))
        .installed(&stub, &["installed"])
        .index_fetch(Arc::new(Index(Mutex::new(index(&[])))))
        .await;
    let agents = listed(&h).await;
    let ids: Vec<&str> = agents.iter().map(|agent| agent.id.as_str()).collect();
    assert_eq!(ids, ["installed", STUB, "first", "last"]);

    let installed = serde_json::to_value(&agents[0]).unwrap();
    assert_eq!(installed["name"], "The installed");
    assert_eq!(installed["kind"], "binary");
    assert_eq!(installed["index_version"], "2.0.0");
    assert_eq!(installed["install"]["version"], "2.0.0");
    assert_eq!(installed["install"]["kind"], "binary");
    let at = installed["install"]["installed_at"].as_str().unwrap();
    chrono::DateTime::parse_from_rfc3339(at).unwrap();
    assert_eq!(installed["pinned"], false);

    let custom = &agents[1];
    assert_eq!((custom.name.as_str(), custom.kind), (STUB, None));
    assert_eq!(custom.index_version, None);

    let last = &agents[3];
    assert_eq!(last.status, AcpAgentStatus::NotInstalled);
    assert_eq!(last.name, "last", "an entry with no name shows its id");
    assert_eq!(last.description.as_deref(), Some("The last one"));
    assert_eq!(last.command, Vec::<String>::new());
    assert_eq!(last.rejection_reason, None);
    assert_eq!((&last.install, &last.upgrade_version), (&None, &None));

    let ids: Vec<String> = refresh(&h).await.into_iter().map(|a| a.id).collect();
    assert_eq!(ids, ["installed", STUB]);
}

/// Every state of `id` that the bus carried until its operation ended.
async fn states(
    events: &mut tokio::sync::broadcast::Receiver<ariadne_daemon::bus::BusEvent>,
    id: &str,
) -> Vec<AcpAgentDto> {
    let mut states = Vec::new();
    loop {
        let event = common::next_event(
            events,
            |event| matches!(&event.event, DomainEvent::AcpAgentUpdated(agent) if agent.id == id),
        )
        .await;
        let DomainEvent::AcpAgentUpdated(agent) = event.event else {
            unreachable!("only that event was asked for");
        };
        let operation = agent.operation.clone();
        states.push(*agent);
        if operation.is_none_or(|op| op.state == AgentOperationState::Failed) {
            return states;
        }
    }
}

#[tokio::test]
async fn an_operation_reports_its_phase_its_bytes_and_its_error() {
    let (_dir, stub) = stub(script());
    let gate = Arc::new(Semaphore::new(0));
    let answer = archive(&stub).gated(&gate);
    let (first, total) = (answer.chunks[0].len() as u64, answer.length);
    let archives = Archives::of(URL, answer);
    let h = with(binary("goose", "1.0.0", URL), &archives).await;
    let mut events = h.bus.subscribe();
    let _: AcpAgentDto = h
        .json(post(&uri("goose", "install")), StatusCode::ACCEPTED)
        .await;
    let operation = eventually_some(TIMEOUT, "the first bytes", || async {
        let operation = agent(&h, "goose").await.operation;
        operation.filter(|op| op.received_bytes == Some(first))
    })
    .await;
    assert_eq!(operation.phase, AgentOperationPhase::Downloading);
    assert_eq!(operation.total_bytes, total);
    assert_eq!((operation.error, operation.finished_at), (None, None));
    gate.add_permits(1);
    let states = states(&mut events, "goose").await;
    let mut phases: Vec<AgentOperationPhase> = states
        .iter()
        .filter_map(|agent| Some(agent.operation.as_ref()?.phase))
        .collect();
    phases.dedup();
    use AgentOperationPhase::{Downloading, Installing, Probing};
    assert_eq!(phases, [Downloading, Installing, Probing]);
    for operation in states.iter().filter_map(|agent| agent.operation.as_ref()) {
        if operation.phase != Downloading {
            assert_eq!(
                (operation.received_bytes, operation.total_bytes),
                (None, None)
            );
        }
    }
    assert_eq!(agent(&h, "goose").await.operation, None);

    // A failure stays, with its cause and its end.
    let _: AcpAgentDto = h
        .json(delete(&uri("goose", "install")), StatusCode::OK)
        .await;
    archives.put(URL, Answer::bytes(b"no archive".to_vec()));
    let failed = install(&h, "goose").await.operation.unwrap();
    assert!(failed.error.is_some());
    assert!(failed.finished_at.is_some());
    assert_eq!(agent(&h, "goose").await.operation, Some(failed));
}

#[tokio::test]
async fn each_change_publishes_the_agent_and_progress_is_limited() {
    let (_dir, stub) = stub(script());
    let mut answer = archive(&stub);
    answer.chunks = answer
        .chunks
        .concat()
        .chunks(1)
        .map(<[u8]>::to_vec)
        .collect();
    assert!(answer.chunks.len() > 50);
    let archives = Archives::of(URL, answer);
    let h = with(binary("goose", "1.0.0", URL), &archives)
        .index_fetch(Arc::new(Index(Mutex::new(index(&[binary(
            "goose", "2.0.0", URL,
        )])))))
        .timeouts(Timeouts {
            // Longer than the download takes.
            agent_download_progress: TIMEOUT,
            ..Timeouts::default()
        })
        .await;
    let mut events = h.bus.subscribe();
    ready(&install(&h, "goose").await);
    let installed = states(&mut events, "goose").await;
    let bytes = |agent: &&AcpAgentDto| {
        let operation = agent.operation.as_ref();
        operation.is_some_and(|op| op.received_bytes.is_some())
    };
    assert_eq!(installed.iter().filter(bytes).count(), 1, "{installed:#?}");
    assert_eq!(ready(installed.last().unwrap()), "1.0.0");

    refresh(&h).await;
    let marked = states(&mut events, "goose").await;
    assert_eq!(marked[0].upgrade_version.as_deref(), Some("2.0.0"));
    let _: AcpAgentDto = h
        .json(delete(&uri("goose", "install")), StatusCode::OK)
        .await;
    let removed = states(&mut events, "goose").await;
    assert_eq!(removed[0].status, AcpAgentStatus::NotInstalled);
    assert_eq!(Timeouts::default().agent_download_progress.as_secs(), 1);
}

#[tokio::test]
async fn an_available_agent_has_no_flags_no_models_and_no_pin() {
    let h = with(binary("goose", "1.0.0", URL), &Arc::default()).await;
    let flags: Vec<Value> = h.get("/v1/agents").await;
    assert!(flags.iter().all(|agent| agent["agent_id"] != "goose"));
    let models: Vec<Value> = h.get("/v1/models").await;
    assert!(models.iter().all(|model| model["agent_id"] != "goose"));
    let request = put_json("/v1/agents/goose", json!({"extra_flags": []}));
    h.error(request, StatusCode::BAD_REQUEST).await;
    let repo = h.repository(&h.git_repo("repo")).await;
    let goal = json!({"title": "Ship it", "repository_id": repo.id, "model": "goose:any",
                      "linked": {"origin_goal_id": "01arz3ndektsv4rrffq69g5fav"}});
    let refusal = h
        .error(post_json("/v1/goals", goal), StatusCode::BAD_REQUEST)
        .await;
    let command = "ariadne agent install goose";
    assert!(refusal.error.message.contains(command), "{refusal:?}");
}

#[tokio::test]
async fn openapi_carries_the_install_routes_fields_and_event() {
    let h = harness().await;
    let (status, body) = h.send(get("/api-docs/openapi.json")).await;
    assert_eq!(status, StatusCode::OK);
    let doc: Value = serde_json::from_slice(&body).unwrap();
    let paths = &doc["paths"];
    let install = &paths["/v1/acp-agents/{id}/install"];
    for (route, status) in [
        (&install["post"], "202"),
        (&install["post"], "200"),
        (&install["delete"], "200"),
        (&paths["/v1/acp-agents/{id}/upgrade"]["post"], "202"),
    ] {
        let schema = &route["responses"][status]["content"]["application/json"]["schema"];
        assert_eq!(schema["$ref"], "#/components/schemas/AcpAgentDto");
    }
    let schemas = &doc["components"]["schemas"];
    for field in [
        "name",
        "description",
        "kind",
        "index_version",
        "install",
        "upgrade_version",
        "pinned",
        "operation",
    ] {
        let property = &schemas["AcpAgentDto"]["properties"][field];
        assert!(property.is_object(), "{field}");
    }
    assert!(schemas["AgentOperationDto"]["properties"]["received_bytes"].is_object());
    assert!(
        schemas["DomainEvent"]
            .to_string()
            .contains("acp_agent_updated")
    );
}
