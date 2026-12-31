//! Runtime discovery for ACP agents and their session configuration catalogs.

use std::collections::{BTreeMap, HashSet};
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::time::Duration;

use agent_client_protocol::schema::ProtocolVersion;
use agent_client_protocol::v1::{ConnectionTo, schema as v1};
use agent_client_protocol::{Agent, Client};
use anyhow::{Context, Result, anyhow, bail};
use futures_util::future::{BoxFuture, join_all};
use serde::{Deserialize, Serialize};
use tokio::process::Command;
use tokio::sync::{RwLock, oneshot};
use tokio_util::sync::CancellationToken;

use ariadne_api::agents::{
    AcpAgentDto, AcpAgentSource, AcpAgentStatus, AcpCapabilitiesDto, AcpDegradation,
    AgentInstallDto, AgentInstallKind, AgentOperationDto,
};
use ariadne_api::ai_gateways::AiGatewayModelDto;
use ariadne_api::models::{EffortDto, ModelDto};
use ariadne_api::stream::DomainEvent;
use ariadne_client::endpoint::AcpAgentConfig;
use ariadne_core::models::agent_of;
use ariadne_store::{InstalledAgent, Store, StoreError, StoredAiGateway};

use crate::acp::{GatewayModel, apply_agent_launch_environment, find_config_option};
use crate::acp_calls::{auth_required, call};
use crate::acp_index::{self, IndexAgent};
use crate::acp_transport::pipes;
use crate::agent_install::{
    ArchiveFetch, ArchiveLimits, Failure, Installer, Operations, SyncedSet,
};
use crate::ai_gateways::{self, CodingModels};
use crate::bus::EventBus;
use crate::timeouts::Timeouts;

/// The snapshot of the published ACP registry index Ariadne ships, vendored
/// under `acp-registry/` on the date its README records. It says what every
/// ACP agent is installed from; the store says which of them is here.
pub const SHIPPED_INDEX: &str = include_str!("../acp-registry/registry.json");

/// Update this date with the vendored snapshot and its README.
const SHIPPED_INDEX_DATE: &str = "2026-12-28T00:00:00Z";

#[derive(Clone)]
pub struct AgentRegistry {
    entries: Arc<std::sync::RwLock<Vec<RegistryEntry>>>,
    custom: Arc<Vec<AcpAgentConfig>>,
    /// The index the daemon ships.
    index: Arc<str>,
    /// The agents of the index in use.
    indexed: Arc<std::sync::RwLock<Arc<Vec<IndexAgent>>>>,
    /// Held while the entries and their results are replaced.
    pub(crate) discovery: Arc<tokio::sync::Mutex<()>>,
    results: Arc<RwLock<Vec<Discovery>>>,
    probe_cwd: Arc<PathBuf>,
    /// Where each agent's catalog is kept across restarts, under its version.
    pub(crate) store: Store,
    pub(crate) timeouts: Timeouts,
    /// How a registry index's bytes are fetched: [`HttpsFetch`] outside
    /// tests.
    fetch: Arc<dyn IndexFetch>,
    pub(crate) installer: Installer,
    pub(crate) operations: Operations,
    /// What a source commands on this host (agent-install, "Check of a whole
    /// set").
    pub(crate) set: SyncedSet,
    /// Read by a launch until its session names the version it runs, and
    /// written by whoever moves or removes a version directory (agent-install,
    /// "Lock of a launch and a deletion").
    pub(crate) files: Arc<RwLock<()>>,
    /// The models of the AI gateways that agents run on (ai-gateways).
    coding: CodingModels,
    /// Who is told that an agent changed; nobody before the daemon has a bus.
    events: Option<EventBus>,
}

/// A held list read says that it waits, then waits for its release.
#[doc(hidden)]
pub type ListHold = (oneshot::Sender<()>, oneshot::Receiver<()>);

#[derive(Clone)]
struct RegistryEntry {
    id: String,
    command: Vec<String>,
    source: AcpAgentSource,
    /// The environment that the index gives an installed agent.
    env: BTreeMap<String, String>,
    /// The version of an installed agent, and None for a configured one.
    version: Option<String>,
    /// Why this entry is refused outright, where it is: a configuration
    /// error, permanent until the config changes. A duplicate id is already
    /// another entry's, and only that one may answer for it. A refused entry
    /// is never probed and never resolved, and its rejection carries this
    /// reason.
    refused: Option<String>,
    /// The icon URL for the agent: configured on `[[acp_agents]]`, else the
    /// ACP registry index's URL for its id, if any.
    icon: Option<String>,
}

impl RegistryEntry {
    /// The entry of an installed agent: it starts the program of its record.
    fn installed(record: &InstalledAgent, program: &Path, icon: Option<String>) -> Self {
        Self {
            id: record.id.clone(),
            command: std::iter::once(program.to_string_lossy().into_owned())
                .chain(record.args())
                .collect(),
            source: AcpAgentSource::Registry,
            env: record.env(),
            version: Some(record.version.clone()),
            refused: None,
            icon,
        }
    }

    /// Why an installed agent cannot start, where its program is gone.
    fn missing(&self) -> Option<String> {
        let version = self.version.as_ref()?;
        let program = self.command.first()?;
        (!Path::new(program).is_file()).then(|| {
            format!(
                "the files of {id} {version} are missing; run \"ariadne agent install {id}\"",
                id = self.id
            )
        })
    }
}

/// What a launch starts for one agent.
pub(crate) struct AgentProgram {
    pub(crate) command: Vec<String>,
    pub(crate) env: BTreeMap<String, String>,
}

/// The agent list entry of an index agent that is not installed.
pub(crate) fn not_installed(agent: &IndexAgent, platform: &str) -> AcpAgentDto {
    AcpAgentDto {
        id: agent.id.clone(),
        command: Vec::new(),
        source: AcpAgentSource::Registry,
        status: AcpAgentStatus::NotInstalled,
        capabilities: AcpCapabilitiesDto::default(),
        degraded: Vec::new(),
        rejection_reason: None,
        icon: agent.icon.clone(),
        name: agent.name.clone(),
        description: agent.description.clone(),
        kind: agent.distribution(platform).map(|way| way.kind()),
        index_version: Some(agent.version.clone()),
        install: None,
        upgrade_version: None,
        pinned: false,
        operation: None,
    }
}

/// Why a configured entry is refused, or `None` for one in good standing: its
/// id is empty or carries the catalog's `:` delimiter, or an entry before it
/// already holds it. An installed agent with the id is no reason: the
/// configured entry replaces it.
fn refusal(id: &str, taken: &HashSet<String>) -> Option<String> {
    if id.trim().is_empty() {
        return Some("the id is empty; give the agent a stable id".into());
    }
    if id.contains(':') {
        return Some(format!(
            "the id `{id}` contains `:`, which splits a catalog id from its model; choose another id"
        ));
    }
    taken.contains(id).then(|| {
        format!(
            "the id `{id}` is already another agent's — the first entry keeps it; choose another id"
        )
    })
}

#[derive(Clone)]
pub(crate) struct Discovery {
    pub(crate) agent: AcpAgentDto,
    catalog: Catalog,
    /// The version the agent reported in `initialize`: what its catalog is
    /// kept under. An agent that reports none has its catalog read afresh on
    /// every probe, since nothing tells when it changes.
    version: Option<String>,
}

/// What one `session/new` said about an agent's configuration.
#[derive(Clone, Default, Serialize, Deserialize)]
struct Catalog {
    models: Vec<Choice>,
    thought_level: bool,
    efforts: Vec<Choice>,
    default_effort: Option<String>,
}

/// One agent's catalog as the store keeps it: it stands for the same command
/// at the same version, and for nothing else.
#[derive(Clone)]
struct CachedCatalog {
    command: Vec<String>,
    version: String,
    catalog: Catalog,
}

#[derive(Clone, Serialize, Deserialize)]
struct Choice {
    value: String,
    /// What the agent calls the value, which for a model alias names the
    /// model it runs (model-prices). A catalog kept without names does not
    /// read, so its agent is asked again.
    name: String,
    description: Option<String>,
}

impl AgentRegistry {
    /// The registry of a daemon: the agents that Ariadne installed under
    /// `home`, and the configured agents over them. Probes run in `home`, and
    /// the catalogs they read are kept in `store`. An install finds its
    /// package runner on `path`.
    pub fn new(custom: &[AcpAgentConfig], home: PathBuf, store: Store, path: &OsStr) -> Self {
        Self::test_registry(custom, home, store, path, SHIPPED_INDEX)
    }

    /// The same registry over an index the caller writes, so a test says
    /// which agents there are to find rather than depending on what the
    /// shipped snapshot names today.
    #[doc(hidden)]
    pub fn test_registry(
        custom: &[AcpAgentConfig],
        home: PathBuf,
        store: Store,
        path: &OsStr,
        index: &str,
    ) -> Self {
        let indexed = acp_index::read(index);
        let installer = Installer::new(&home, path.to_os_string());
        // The installed agents join when discovery reads their records.
        let entries = Self::entries(custom, &[], &indexed, &installer);
        let results = entries.iter().map(not_probed).collect();
        Self {
            entries: Arc::new(std::sync::RwLock::new(entries)),
            custom: Arc::new(custom.to_vec()),
            index: Arc::from(index),
            indexed: Arc::new(std::sync::RwLock::new(Arc::new(indexed))),
            discovery: Arc::default(),
            results: Arc::new(RwLock::new(results)),
            probe_cwd: Arc::new(home),
            store,
            timeouts: Timeouts::default(),
            fetch: Arc::new(HttpsFetch),
            installer,
            operations: Operations::default(),
            set: SyncedSet::default(),
            files: Arc::default(),
            coding: CodingModels::default(),
            events: None,
        }
    }

    /// The same registry, telling `events` of each agent that changes. An
    /// ended session is where an old version loses its last user, so its
    /// files go then.
    pub fn with_events(mut self, events: EventBus) -> Self {
        let mut ended = events.subscribe();
        self.events = Some(events);
        let registry = self.clone();
        tokio::spawn(async move {
            loop {
                let event = tokio::select! {
                    () = registry.operations.stopped() => return,
                    event = ended.recv() => event,
                };
                match event {
                    Ok(event) => {
                        if let DomainEvent::SessionUpdated(session) = event.event
                            && !session.status.is_live()
                        {
                            registry
                                .remove_unused(agent_of(&session.model), false)
                                .await;
                            registry.set_may_have_work();
                        }
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {
                        registry.remove_unused_everywhere().await;
                        registry.set_may_have_work();
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => return,
                }
            }
        });
        self
    }

    /// The same registry with a test's archives, limits and platform.
    #[doc(hidden)]
    pub fn with_archives(
        mut self,
        fetch: Arc<dyn ArchiveFetch>,
        limits: ArchiveLimits,
        platform: &str,
    ) -> Self {
        self.installer.fetch = fetch;
        self.installer.limits = limits;
        self.installer.platform = platform.into();
        self
    }

    /// The same registry, fetching a registry index over `fetch` rather
    /// than real HTTPS: a test's own stand-in, which proves this module's
    /// handling of a downloaded index without opening a socket, let alone a
    /// TLS one, to prove it.
    #[doc(hidden)]
    pub fn with_index_fetch(mut self, fetch: Arc<dyn IndexFetch>) -> Self {
        self.fetch = fetch;
        self
    }

    /// The installed agents in index order, then the ones that left the index,
    /// then the configured agents. A configured entry with the id of an
    /// installed agent replaces it in its place: the user's command is the
    /// one to run. Every other id is kept by the first entry that holds it,
    /// in configuration order.
    fn entries(
        custom: &[AcpAgentConfig],
        records: &[InstalledAgent],
        indexed: &[IndexAgent],
        installer: &Installer,
    ) -> Vec<RegistryEntry> {
        let place = |id: &str| indexed.iter().position(|agent| agent.id == id);
        let icon_of = |id: &str| place(id).and_then(|at| indexed[at].icon.clone());
        let mut records: Vec<&InstalledAgent> = records.iter().collect();
        records.sort_by_key(|record| (place(&record.id).unwrap_or(usize::MAX), record.id.clone()));
        let mut entries: Vec<RegistryEntry> = records
            .into_iter()
            .map(|record| {
                let icon = icon_of(&record.id).or_else(|| recorded(record).and_then(|a| a.icon));
                RegistryEntry::installed(record, &installer.program(record), icon)
            })
            .collect();
        let mut taken: HashSet<String> = HashSet::new();
        for agent in custom {
            let refused = refusal(&agent.id, &taken);
            taken.insert(agent.id.clone());
            let replaces = refused.is_none();
            let icon = agent
                .icon
                .as_deref()
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(str::to_string)
                .or_else(|| icon_of(&agent.id));
            let entry = RegistryEntry {
                id: agent.id.clone(),
                command: agent.command.clone(),
                source: AcpAgentSource::Config,
                env: BTreeMap::new(),
                version: None,
                refused,
                icon,
            };
            let installed = entries
                .iter_mut()
                .find(|installed| installed.id == agent.id)
                .filter(|_| replaces);
            match installed {
                Some(installed) => *installed = entry,
                None => entries.push(entry),
            }
        }
        entries
    }

    /// The entries as the records and the index have them now.
    async fn current_entries(&self) -> Result<Vec<RegistryEntry>, StoreError> {
        let records = self.store.installed_agents().await?;
        let indexed = self.index_agents();
        Ok(Self::entries(
            &self.custom,
            &records,
            &indexed,
            &self.installer,
        ))
    }

    fn index_agents(&self) -> Arc<Vec<IndexAgent>> {
        self.indexed.read().unwrap().clone()
    }

    /// The agent that the index has under `id`.
    pub(crate) fn indexed(&self, id: &str) -> Option<IndexAgent> {
        self.index_agents()
            .iter()
            .find(|agent| agent.id == id)
            .cloned()
    }

    /// Whether a configured entry holds `id`.
    pub(crate) fn is_custom(&self, id: &str) -> bool {
        self.custom.iter().any(|agent| agent.id == id)
    }

    /// The same registry, probing and listing agents as long as `timeouts`
    /// says.
    pub fn with_timeouts(mut self, timeouts: Timeouts) -> Self {
        self.timeouts = timeouts;
        self.installer.timeouts = timeouts;
        self
    }

    /// Discovery as a daemon start runs it: every agent is asked to
    /// `initialize`, and only one whose version has no kept catalog opens a
    /// session to read one. The files that nothing uses go first.
    pub async fn discover(&self) -> Vec<AcpAgentDto> {
        self.remove_unused_everywhere().await;
        let _guard = self.discovery.lock().await;
        tokio::join!(self.probe_all(false, None), self.read_gateways());
        self.agents().await
    }

    /// Populate discovery results with the exact snapshot produced by probing
    /// the integration harness's default stub agent (`old-model`, effort `low`,
    /// full ACP v1 + `loadSession` capabilities), without spawning a subprocess.
    ///
    /// For default test harnesses that do not test discovery itself; tests that
    /// exercise discovery call [`Self::discover`] or [`Self::refresh`].
    #[doc(hidden)]
    pub async fn seed_default_stub(&self) {
        let _guard = self.discovery.lock().await;
        let entries = self.current_entries().await.expect("read the records");
        let capabilities = AcpCapabilitiesDto {
            stdio: true,
            protocol_v1: true,
            session_new: true,
            session_load: true,
            model: true,
            thought_level: true,
        };
        let catalog = Catalog {
            models: vec![Choice {
                value: "old-model".into(),
                name: "old-model".into(),
                description: None,
            }],
            thought_level: true,
            efforts: vec![Choice {
                value: "low".into(),
                name: "low".into(),
                description: None,
            }],
            default_effort: Some("low".into()),
        };
        let discovered: Vec<Discovery> = entries
            .iter()
            .map(|entry| {
                if let Some(reason) = &entry.refused {
                    return rejected(entry, reason.clone());
                }
                Discovery {
                    agent: listed(entry, AcpAgentStatus::Ready, capabilities.clone(), None),
                    catalog: catalog.clone(),
                    version: None,
                }
            })
            .collect();
        let mut results = self.results.write().await;
        *self.entries.write().unwrap() = entries;
        *results = discovered;
    }

    /// Discovery on demand: every agent opens a session and its catalog is
    /// read again, for a catalog that moved without a new version — a model
    /// configured, or installed locally.
    pub async fn refresh(&self) -> Vec<AcpAgentDto> {
        let _guard = self.discovery.lock().await;
        tokio::join!(self.probe_all(true, None), self.read_gateways());
        self.agents().await
    }

    /// Download and keep an accepted index before probing. It installs
    /// nothing; each agent that the index has a newer version of is announced.
    pub(crate) async fn download_and_refresh(&self, url: &str) -> Vec<AcpAgentDto> {
        let _guard = self.discovery.lock().await;
        let index = match self.download_index(url).await {
            Ok(index) => Some(index),
            Err(error) => {
                tracing::warn!(error = %error, "downloading the ACP registry index failed");
                None
            }
        };
        let before: BTreeMap<String, Option<String>> = self
            .agents()
            .await
            .into_iter()
            .map(|agent| (agent.id, agent.upgrade_version))
            .collect();
        tokio::join!(self.probe_all(true, index.as_deref()), self.read_gateways());
        let agents = self.agents().await;
        for agent in &agents {
            let older = before.get(&agent.id).and_then(Option::as_ref);
            if agent.upgrade_version.as_ref() != older {
                self.announce(agent.clone());
            }
        }
        agents
    }

    async fn download_index(&self, url: &str) -> Result<String> {
        refuse_insecure_registry_url(url)?;
        let document = self
            .fetch
            .fetch(url, self.timeouts.registry_download)
            .await?;
        acp_index::validate(&document)?;
        self.store.put_acp_registry_index(url, &document).await?;
        Ok(document)
    }

    /// A start reads the kept index without contacting its source.
    async fn selected_index(&self) -> String {
        let kept = match self.store.acp_registry_index().await {
            Ok(kept) => kept,
            Err(error) => {
                tracing::warn!(error = %error, "reading the kept ACP registry index failed");
                None
            }
        };
        if let Some(kept) = kept {
            let fetched = chrono::DateTime::parse_from_rfc3339(&kept.fetched_at);
            let snapshot = chrono::DateTime::parse_from_rfc3339(SHIPPED_INDEX_DATE)
                .expect("the shipped index date is valid");
            if fetched.is_ok_and(|fetched| fetched > snapshot) {
                if let Err(error) = refuse_insecure_registry_url(&kept.url) {
                    tracing::warn!(error = %error, "the kept ACP registry index has no https provenance");
                } else {
                    match acp_index::validate(&kept.document) {
                        Ok(()) => return kept.document,
                        Err(error) => {
                            tracing::warn!(error = %error, "reading the kept ACP registry index failed");
                        }
                    }
                }
            }
        }
        self.index.to_string()
    }

    /// Probe every command concurrently, replace the results as one snapshot,
    /// and keep every catalog read afresh under its agent's version.
    async fn probe_all(&self, reread: bool, downloaded: Option<&str>) {
        let index = match downloaded {
            Some(index) => index.to_string(),
            None => self.selected_index().await,
        };
        *self.indexed.write().unwrap() = Arc::new(acp_index::read(&index));
        let entries = match self.current_entries().await {
            Ok(entries) => entries,
            Err(error) => {
                tracing::warn!(error = %error, "reading the installed agents failed");
                self.entries.read().unwrap().clone()
            }
        };
        // Every kept catalog is on hand, a refresh included: a refresh reads
        // the catalogs again rather than trusting these, but a probe that
        // runs out of time still falls back on the one it did not replace.
        let kept = self.kept_catalogs().await;
        let cwd = self.probe_cwd.clone();
        let probes = entries.iter().cloned().map(|entry| {
            let cwd = cwd.clone();
            let cached = kept
                .get(&entry.id)
                .filter(|cached| cached.command == entry.command)
                .cloned();
            async move {
                if let Some(reason) = &entry.refused {
                    return rejected(&entry, reason.clone());
                }
                probe(&entry, &cwd, cached, reread, self.timeouts.probe).await
            }
        });
        let discovered: Vec<Discovery> = join_all(probes).await;
        for result in &discovered {
            let (AcpAgentStatus::Ready, Some(version)) = (result.agent.status, &result.version)
            else {
                continue;
            };
            let unchanged = !reread
                && kept.get(&result.agent.id).is_some_and(|cached| {
                    &cached.version == version && cached.command == result.agent.command
                });
            if !unchanged {
                self.keep_catalog(&result.agent, version, &result.catalog)
                    .await;
            }
        }

        let mut results = self.results.write().await;
        *self.entries.write().unwrap() = entries;
        *results = discovered;
    }

    /// Read the records again after one changed. Every entry that is still
    /// the same keeps its result, and `probed` is the answer of the one that
    /// changed. The caller holds `discovery`.
    pub(crate) async fn rebuild(&self, probed: Option<Discovery>) -> Result<(), StoreError> {
        let entries = self.current_entries().await?;
        if let Some(probed) = &probed
            && probed.agent.status == AcpAgentStatus::Ready
            && let Some(version) = &probed.version
            && !self.is_custom(&probed.agent.id)
        {
            self.keep_catalog(&probed.agent, version, &probed.catalog)
                .await;
        }
        let mut results = self.results.write().await;
        let rebuilt = entries
            .iter()
            .map(|entry| {
                let same = |result: &&Discovery| {
                    let agent = &result.agent;
                    agent.id == entry.id
                        && agent.source == entry.source
                        && agent.command == entry.command
                };
                match &entry.refused {
                    Some(reason) => rejected(entry, reason.clone()),
                    None => probed
                        .iter()
                        .chain(results.iter())
                        .find(same)
                        .cloned()
                        .unwrap_or_else(|| not_probed(entry)),
                }
            })
            .collect();
        *self.entries.write().unwrap() = entries;
        *results = rebuilt;
        Ok(())
    }

    /// Probe the program of a record that this machine just got.
    pub(crate) async fn probe_record(
        &self,
        record: &InstalledAgent,
        stop: &CancellationToken,
    ) -> Result<Discovery, Failure> {
        let icon = recorded(record).and_then(|agent| agent.icon);
        let entry = RegistryEntry::installed(record, &self.installer.program(record), icon);
        let limit = self.timeouts.agent_install_probe;
        tokio::select! {
            probed = probe(&entry, &self.probe_cwd, None, true, limit) => Ok(probed),
            () = stop.cancelled() => Err(Failure::Stopped),
        }
    }

    /// Whether the last probe of `id` rejected it.
    pub(crate) async fn is_rejected(&self, id: &str) -> bool {
        let results = self.results.read().await;
        results
            .iter()
            .any(|result| result.agent.id == id && result.agent.status == AcpAgentStatus::Rejected)
    }

    /// Tell every client how `id` is now.
    pub(crate) async fn publish(&self, id: &str) {
        if self.events.is_some()
            && let Some(agent) = self.agent(id).await
        {
            self.announce(agent);
        }
    }

    pub(crate) fn announce(&self, agent: AcpAgentDto) {
        if let Some(events) = &self.events {
            events.acp_agent_updated(agent);
        }
    }

    /// Every catalog the store keeps, by agent id. One the store cannot give
    /// back is read again, so it costs a session, never the agent.
    async fn kept_catalogs(&self) -> BTreeMap<String, CachedCatalog> {
        let rows = match self.store.list_acp_catalogs().await {
            Ok(rows) => rows,
            Err(error) => {
                tracing::warn!(error = %error, "reading the kept ACP catalogs failed");
                return BTreeMap::new();
            }
        };
        rows.into_iter()
            .filter_map(|row| {
                let catalog = serde_json::from_str(&row.catalog).ok()?;
                Some((
                    row.agent_id.clone(),
                    CachedCatalog {
                        command: row.command(),
                        version: row.version,
                        catalog,
                    },
                ))
            })
            .collect()
    }

    async fn keep_catalog(&self, agent: &AcpAgentDto, version: &str, catalog: &Catalog) {
        let kept = match serde_json::to_string(catalog) {
            Ok(json) => {
                self.store
                    .put_acp_catalog(&agent.id, &agent.command, version, &json)
                    .await
            }
            Err(error) => Err(ariadne_store::StoreError::Invalid(error.to_string())),
        };
        if let Err(error) = kept {
            tracing::warn!(agent = %agent.id, error = %error, "keeping an ACP agent's catalog failed");
        }
    }

    /// Every installed and configured agent, then every other agent of the
    /// index, as `GET /v1/acp-agents` lists them.
    pub async fn agents(&self) -> Vec<AcpAgentDto> {
        self.agents_held(None).await
    }

    /// [`Self::agents`], where a test holds the read after it read the records.
    #[doc(hidden)]
    pub async fn agents_held(&self, mut hold: Option<ListHold>) -> Vec<AcpAgentDto> {
        // An operation that starts or ends during a read can leave it with no
        // operation and the old record. Then the read starts again
        // (agent-install).
        loop {
            let turns = self.operations.turns();
            let agents = self.read_agents(hold.take()).await;
            if self.operations.turns() == turns {
                return agents;
            }
        }
    }

    async fn read_agents(&self, hold: Option<ListHold>) -> Vec<AcpAgentDto> {
        let facts = self.facts().await;
        if let Some((waits, released)) = hold {
            let _ = waits.send(());
            let _ = released.await;
        }
        let mut agents: Vec<AcpAgentDto> = self
            .results
            .read()
            .await
            .iter()
            .map(|result| result.agent.clone())
            .collect();
        let known: HashSet<String> = agents.iter().map(|agent| agent.id.clone()).collect();
        agents.extend(
            facts
                .indexed
                .iter()
                .filter(|agent| !known.contains(&agent.id))
                .map(|agent| not_installed(agent, &self.installer.platform)),
        );
        for agent in &mut agents {
            facts.complete(agent, &self.installer.platform);
        }
        agents
    }

    /// The agents that a session can be pinned to: installed or configured.
    pub(crate) async fn known(&self) -> Vec<AcpAgentDto> {
        let mut agents = self.agents().await;
        agents.retain(|agent| agent.status != AcpAgentStatus::NotInstalled);
        agents
    }

    /// The one agent of the list with this id.
    pub(crate) async fn agent(&self, id: &str) -> Option<AcpAgentDto> {
        let agents = self.agents().await;
        agents.into_iter().find(|agent| agent.id == id)
    }

    /// Everything the list says that no probe measured. What the store cannot
    /// give back is left out, so a fault there never hides an agent.
    async fn facts(&self) -> Facts {
        let records = self.store.installed_agents().await.unwrap_or_else(|error| {
            tracing::warn!(error = %error, "reading the installed agents failed");
            Vec::new()
        });
        let pinned = self.store.pinned_agents().await.unwrap_or_else(|error| {
            tracing::warn!(error = %error, "reading the pinned agents failed");
            HashSet::new()
        });
        Facts {
            indexed: self.index_agents(),
            records: records
                .into_iter()
                .map(|record| (record.id.clone(), record))
                .collect(),
            pinned,
            operations: self.operations.shown(),
        }
    }

    /// What a launch of `id` starts for `session`. The session row names the
    /// version from here on, which is what keeps its files (agent-install,
    /// "Session through an upgrade").
    pub(crate) async fn launch_program(&self, id: &str, session: &str) -> Result<AgentProgram> {
        let _files = self.files.read().await;
        let Some(entry) = self.entry_of(id) else {
            if self.indexed(id).is_some() {
                bail!("agent {id} is not installed; run \"ariadne agent install {id}\"");
            }
            bail!("the ACP registry holds no agent `{id}`");
        };
        if let Some(reason) = entry.missing() {
            bail!(reason);
        }
        self.store
            .set_session_agent_version(session, entry.version.as_deref())
            .await?;
        Ok(AgentProgram {
            command: entry.command,
            env: entry.env,
        })
    }

    /// The command one registry agent is spawned with, by its stable id.
    /// `None` where no installed or configured agent carries the id. A refused entry — a
    /// duplicate of an earlier entry's — never answers: the id belongs to
    /// its first holder.
    pub fn command_of(&self, id: &str) -> Option<Vec<String>> {
        self.entry_of(id).map(|entry| entry.command.clone())
    }

    /// The icon URL of one agent, by its stable id, installed or not. `None`
    /// where nothing holds the id, or it carries no icon URL.
    pub(crate) fn icon_of(&self, id: &str) -> Option<String> {
        match self.entry_of(id) {
            Some(entry) => entry.icon,
            None => self.indexed(id)?.icon,
        }
    }

    fn entry_of(&self, id: &str) -> Option<RegistryEntry> {
        self.entries
            .read()
            .unwrap()
            .iter()
            .find(|entry| entry.id == id && entry.refused.is_none())
            .cloned()
    }

    /// The cached capabilities of one agent, by id: what the last probe
    /// measured, which is what a launch decision reads. `None` where the id
    /// is not in the registry.
    pub(crate) async fn capabilities_of(&self, id: &str) -> Option<AcpCapabilitiesDto> {
        self.results
            .read()
            .await
            .iter()
            .find(|result| result.agent.id == id)
            .map(|result| result.agent.capabilities.clone())
    }

    /// Convert every accepted discovery choice into the shared model catalog.
    /// Every model the registry knows of: an agent's own, as its last
    /// answer gave them. A ready agent has just said what it offers, and one
    /// whose probe ran out of time carries the catalog the store kept for
    /// its command — the models it offered when it last answered, which
    /// nothing has taken back. An agent that answered and was rejected has
    /// no catalog, and offers nothing.
    ///
    /// The rows of the AI gateways follow the models of their agent. A ready
    /// agent has them with no catalog of its own too, because a gateway needs
    /// no login of the agent. A gateway row replaces an own row of its id.
    pub(crate) async fn models(&self) -> Vec<ModelDto> {
        let results = self.results.read().await;
        results
            .iter()
            .filter(|result| {
                result.agent.status == AcpAgentStatus::Ready || !result.catalog.models.is_empty()
            })
            .flat_map(|result| {
                let gateway_rows = self.coding.rows(&result.agent.id);
                let mut models = own_models(result);
                models.retain(|own| gateway_rows.iter().all(|row| row.id != own.id));
                models.extend(gateway_rows);
                models
            })
            .collect()
    }

    /// The name and the description that `agent_id` gives its model option
    /// `value`.
    pub(crate) async fn model_option(
        &self,
        agent_id: &str,
        value: &str,
    ) -> Option<(String, Option<String>)> {
        let results = self.results.read().await;
        let result = results.iter().find(|result| result.agent.id == agent_id)?;
        let choice = result.catalog.models.iter().find(|c| c.value == value)?;
        Some((choice.name.clone(), choice.description.clone()))
    }

    /// Read the AI gateways again for the rows of their coding models.
    async fn read_gateways(&self) {
        let limit = self.timeouts.ai_gateway_models;
        self.coding.read_all(&self.store, limit).await;
    }

    /// Read one AI gateway again, after it changed or went.
    pub(crate) async fn read_gateway(&self, name: &str) {
        let limit = self.timeouts.ai_gateway_models;
        self.coding.read_one(&self.store, name, limit).await;
    }

    /// Take the new coding models of an AI gateway with no read of it.
    pub(crate) async fn select_coding_models(
        &self,
        gateway: &StoredAiGateway,
        listed: Option<&[AiGatewayModelDto]>,
    ) {
        self.coding.select(gateway, listed).await;
    }

    /// The AI gateway and its model that `pin` runs on, or `None` for a pin on
    /// a model of the agent itself. A pin keeps its gateway after the user
    /// takes the model off the list. It never moves to the agent's vendor.
    pub(crate) async fn gateway_of(
        &self,
        pin: &str,
    ) -> Result<Option<(StoredAiGateway, String)>, StoreError> {
        let Some((gateway, model)) = ai_gateways::named_by(&self.store, pin).await? else {
            return Ok(None);
        };
        if !gateway.coding_models.contains(&model) {
            let results = self.results.read().await;
            if results.iter().flat_map(own_models).any(|own| own.id == pin) {
                return Ok(None);
            }
        }
        Ok(Some((gateway, model)))
    }

    /// What a launch on `pin` needs of its AI gateway, or `None` for a pin on
    /// a model of the agent itself.
    pub(crate) async fn gateway_launch(&self, pin: &str) -> Result<Option<GatewayModel>> {
        let Some((gateway, model)) = self.gateway_of(pin).await? else {
            return Ok(None);
        };
        let limit = self.timeouts.ai_gateway_models;
        ai_gateways::launch(gateway, model, agent_of(pin), limit)
            .await
            .map(Some)
    }
}

/// The models that the agent of `result` offers itself.
fn own_models(result: &Discovery) -> Vec<ModelDto> {
    let catalog = &result.catalog;
    catalog
        .models
        .iter()
        .map(|model| ModelDto {
            id: format!("{}:{}", result.agent.id, model.value),
            agent_id: result.agent.id.clone(),
            description: model.description.clone(),
            efforts: catalog
                .efforts
                .iter()
                .map(|effort| EffortDto {
                    id: effort.value.clone(),
                    description: effort.description.clone(),
                    default: catalog.default_effort.as_deref() == Some(effort.value.as_str()),
                })
                .collect(),
            enabled: true,
            rank: None,
            gateway: None,
        })
        .collect()
}

/// What the list says of the agents beside their probes.
struct Facts {
    indexed: Arc<Vec<IndexAgent>>,
    records: BTreeMap<String, InstalledAgent>,
    pinned: HashSet<String>,
    operations: BTreeMap<String, AgentOperationDto>,
}

impl Facts {
    fn complete(&self, agent: &mut AcpAgentDto, platform: &str) {
        agent.pinned = self.pinned.contains(&agent.id);
        agent.operation = self.operations.get(&agent.id).cloned();
        let indexed = self.indexed.iter().find(|entry| entry.id == agent.id);
        let record = self.records.get(&agent.id);
        // The record still names an agent that left the index.
        let kept = match indexed {
            Some(_) => None,
            None => record.and_then(recorded),
        };
        if let Some(entry) = indexed.or(kept.as_ref()) {
            agent.name = entry.name.clone();
            agent.description = entry.description.clone();
            if agent.source == AcpAgentSource::Registry {
                agent.kind = entry.distribution(platform).map(|way| way.kind());
            }
        }
        if agent.source == AcpAgentSource::Config {
            return;
        }
        agent.index_version = indexed.map(|entry| entry.version.clone());
        agent.install = record.map(|record| AgentInstallDto {
            version: record.version.clone(),
            kind: match record.kind.as_str() {
                "binary" => AgentInstallKind::Binary,
                "npx" => AgentInstallKind::Npx,
                _ => AgentInstallKind::Uvx,
            },
            installed_at: record.installed_at.clone(),
        });
        agent.upgrade_version = agent
            .index_version
            .clone()
            .zip(record)
            .filter(|(newer, record)| acp_index::is_newer(newer, &record.version))
            .map(|(newer, _)| newer);
    }
}

/// The index entry that a record keeps.
fn recorded(record: &InstalledAgent) -> Option<IndexAgent> {
    IndexAgent::read(&serde_json::from_str(&record.entry).ok()?).ok()
}

/// Refuse a registry index URL that is not `https`: the index names the
/// command every ACP agent on this machine is started with, so a plain
/// `http` source — on the wire or a redirect's `Location` reached while
/// following one — is never trusted, loopback included. [`HttpsFetch`]
/// checks the first hop here and every redirect the same way; a test
/// substitutes [`IndexFetch`] entirely rather than being let through this
/// check on a loophole.
fn refuse_insecure_registry_url(url: &str) -> Result<()> {
    let parsed =
        reqwest::Url::parse(url).with_context(|| format!("invalid registry URL: {url}"))?;
    if parsed.scheme() != "https" {
        bail!("the document must be fetched over https: {url}");
    }
    Ok(())
}

/// How the bytes of a published document are fetched: the registry index
/// and the model prices (model-prices). [`HttpsFetch`] is the only
/// implementation a daemon ever runs on: real HTTPS, with every redirect
/// hop checked the same way the first URL is. A test substitutes its own
/// implementation — one that never opens a socket — so what it proves is
/// this module's own logic (the scheme refusal, the storage, the fallback
/// on a failed or refused document), not a second TLS stack built only to
/// be trusted by a test.
#[doc(hidden)]
pub trait IndexFetch: Send + Sync {
    fn fetch<'a>(&'a self, url: &'a str, timeout: Duration) -> BoxFuture<'a, Result<String>>;
}

/// The production [`IndexFetch`]: plain `reqwest`, redirects followed by
/// hand rather than by the client, so a hop to `http` is refused instead of
/// silently taken — `reqwest` follows a redirect regardless of scheme by
/// default, which would undo the check on the URL that was configured.
#[doc(hidden)]
pub struct HttpsFetch;

/// However many redirects [`HttpsFetch`] follows before it gives up: the
/// same ceiling `reqwest`'s own default policy uses.
const MAX_REGISTRY_REDIRECTS: usize = 10;

impl IndexFetch for HttpsFetch {
    fn fetch<'a>(&'a self, url: &'a str, timeout: Duration) -> BoxFuture<'a, Result<String>> {
        Box::pin(async move {
            let client = reqwest::Client::builder()
                .timeout(timeout)
                .redirect(reqwest::redirect::Policy::none())
                .build()?;
            let mut current = url.to_string();
            for _ in 0..MAX_REGISTRY_REDIRECTS {
                let response = client.get(&current).send().await?;
                if !response.status().is_redirection() {
                    let bytes = response.error_for_status()?.bytes().await?;
                    return Ok(String::from_utf8(bytes.to_vec())?);
                }
                let location = response
                    .headers()
                    .get(reqwest::header::LOCATION)
                    .and_then(|value| value.to_str().ok())
                    .ok_or_else(|| anyhow!("redirected from {current} with no Location header"))?;
                let next = reqwest::Url::parse(&current)
                    .and_then(|base| base.join(location))
                    .with_context(|| format!("invalid redirect Location from {current}"))?
                    .to_string();
                refuse_insecure_registry_url(&next)?;
                current = next;
            }
            bail!("too many redirects fetching {url}");
        })
    }
}

fn not_probed(entry: &RegistryEntry) -> Discovery {
    match &entry.refused {
        Some(reason) => rejected(entry, reason.clone()),
        None => rejected(entry, "discovery has not run".into()),
    }
}

fn rejected(entry: &RegistryEntry, reason: String) -> Discovery {
    rejected_with(entry, AcpCapabilitiesDto::default(), reason)
}

fn rejected_with(
    entry: &RegistryEntry,
    capabilities: AcpCapabilitiesDto,
    reason: String,
) -> Discovery {
    Discovery {
        agent: listed(entry, AcpAgentStatus::Rejected, capabilities, Some(reason)),
        catalog: Catalog::default(),
        version: None,
    }
}

/// What one probe says of an agent. [`Facts`] adds the rest when it is
/// listed.
fn listed(
    entry: &RegistryEntry,
    status: AcpAgentStatus,
    capabilities: AcpCapabilitiesDto,
    rejection_reason: Option<String>,
) -> AcpAgentDto {
    AcpAgentDto {
        id: entry.id.clone(),
        command: entry.command.clone(),
        source: entry.source,
        status,
        capabilities,
        degraded: Vec::new(),
        rejection_reason,
        icon: entry.icon.clone(),
        name: entry.id.clone(),
        description: None,
        kind: None,
        index_version: None,
        install: None,
        upgrade_version: None,
        pinned: false,
        operation: None,
    }
}

/// Probe one agent: `initialize` always, and a `session/new` only where
/// `cached` holds no catalog for the version the agent reports — or where
/// `reread` asks for the catalog to be read again whatever is kept.
///
/// A kept catalog is the agent's last word on its models, so a probe that
/// runs out of time hands it back rather than nothing: what the agent
/// offers is replaced by an answer, never by silence.
async fn probe(
    entry: &RegistryEntry,
    cwd: &Path,
    cached: Option<CachedCatalog>,
    reread: bool,
    timeout: Duration,
) -> Discovery {
    let Some((program, args)) = entry.command.split_first() else {
        return rejected(entry, "command is empty".into());
    };
    if let Some(reason) = entry.missing() {
        return rejected(entry, reason);
    }
    let mut command = Command::new(program);
    command
        .args(args)
        .envs(&entry.env)
        .current_dir(cwd)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    apply_agent_launch_environment(&mut command, &entry.id, None, None);
    let child = command.spawn();
    let mut child = match child {
        Ok(child) => child,
        Err(error) => {
            return rejected(
                entry,
                format!("starting `{}`: {error}", entry.command.join(" ")),
            );
        }
    };
    let mut capabilities = AcpCapabilitiesDto::default();
    let (Some(stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else {
        return rejected(entry, "agent did not open stdio".into());
    };
    capabilities.stdio = true;
    // A probe answers nothing: the SDK rejects a request it has no handler
    // for and ignores a notification, which is what `ProbeIncoming` did.
    //
    // The timeout sits inside the probe so a slow agent is still reported
    // with every capability it showed before it stopped answering.
    let mut discovered = None;
    let mut opened_session = None;
    let result = tokio::time::timeout(
        timeout,
        Client
            .v1()
            .name("ariadne-discovery")
            .connect_with(pipes(stdin, stdout), async |cx| {
                let shortcut = cached.clone().filter(|_| !reread);
                discovered = Some(
                    probe_protocol(
                        entry,
                        &cx,
                        cwd,
                        shortcut,
                        &mut opened_session,
                        &mut capabilities,
                    )
                    .await,
                );
                Ok(())
            }),
    )
    .await;
    let (result, timed_out) = match (result, discovered) {
        (_, Some(discovery)) => (discovery, false),
        (Ok(Err(error)), None) => (Err(anyhow!("ACP connection failed: {error}")), false),
        (Ok(Ok(())), None) => (
            Err(anyhow!("the agent closed its stdio during discovery")),
            false,
        ),
        (Err(_), None) => (Err(anyhow!("discovery timed out")), true),
    };
    let _ = child.start_kill();
    let _ = child.wait().await;
    if is_opencode(&entry.id)
        && let Some(session_id) = opened_session
    {
        delete_opencode_catalog_session(entry, cwd, &session_id, timeout).await;
    }
    match result {
        Ok(discovery) => discovery,
        Err(error) => {
            let mut rejection = rejected_with(entry, capabilities, format!("{error:#}"));
            // A probe out of time said nothing about the models. The catalog
            // the store kept for this very command is still the agent's last
            // word, and it stays on offer until an answer replaces it: a busy
            // machine keeps the models its goals are staffed from.
            if timed_out && let Some(kept) = cached {
                rejection.catalog = kept.catalog;
                rejection.version = Some(kept.version);
            }
            rejection
        }
    }
}

async fn probe_protocol(
    entry: &RegistryEntry,
    cx: &ConnectionTo<Agent>,
    cwd: &Path,
    cached: Option<CachedCatalog>,
    opened_session: &mut Option<String>,
    capabilities: &mut AcpCapabilitiesDto,
) -> Result<Discovery> {
    let initialized = call(cx, "initialize", initialize())
        .await
        .context("initialize failed")?;
    capabilities.protocol_v1 = initialized.protocol_version == ProtocolVersion::V1;
    if !capabilities.protocol_v1 {
        bail!("agent did not negotiate ACP version 1");
    }

    let advertised = &initialized.agent_capabilities;
    capabilities.session_load = advertised.load_session;

    let version = initialized
        .agent_info
        .as_ref()
        .map(|info| info.version.clone());
    let catalog = match cached.filter(|cached| version.as_deref() == Some(&cached.version)) {
        // `session/new` answered for this command at this version already.
        Some(cached) => {
            capabilities.session_new = true;
            capabilities.model = true;
            capabilities.thought_level = cached.catalog.thought_level;
            cached.catalog
        }
        None => {
            let closes = advertised.session_capabilities.close.is_some();
            match read_catalog(entry, cx, cwd, closes, opened_session, capabilities).await {
                Err(error) if auth_required(&error) => {
                    // Login belongs to a real session. Discovery has no catalog
                    // to keep, and must probe again once the user has signed in.
                    return Ok(Discovery {
                        agent: listed(entry, AcpAgentStatus::Ready, capabilities.clone(), None),
                        catalog: Catalog::default(),
                        version: None,
                    });
                }
                result => result?,
            }
        }
    };

    // No prompt is sent: every ACP v1 agent answers `session/prompt`, and a
    // prompt here would be a real model turn, billed on every probe.
    let mut degraded = Vec::new();
    if !capabilities.thought_level {
        degraded.push(AcpDegradation::NoEfforts);
    }
    if !capabilities.session_load {
        degraded.push(AcpDegradation::NoRestartResume);
    }
    let ready = listed(entry, AcpAgentStatus::Ready, capabilities.clone(), None);
    Ok(Discovery {
        agent: AcpAgentDto { degraded, ..ready },
        catalog,
        version,
    })
}

/// Open a session to read the agent's catalog, then release the session.
async fn read_catalog(
    entry: &RegistryEntry,
    cx: &ConnectionTo<Agent>,
    cwd: &Path,
    closes: bool,
    opened_session: &mut Option<String>,
    capabilities: &mut AcpCapabilitiesDto,
) -> Result<Catalog> {
    let setup = call(cx, "session/new", v1::NewSessionRequest::new(cwd))
        .await
        .context("session/new failed")?;
    let session_id = setup.session_id.to_string();
    *opened_session = Some(session_id.clone());
    capabilities.session_new = true;
    if closes {
        // Best effort: the catalog is read either way, and the process is
        // gone as soon as the probe ends.
        if let Err(error) = call(
            cx,
            "session/close",
            v1::CloseSessionRequest::new(session_id.clone()),
        )
        .await
        {
            tracing::warn!(agent = %entry.id, session_id = %session_id, error = %error, "closing discovery session failed");
        }
    }
    let options = setup.config_options.unwrap_or_default();
    let model = find_config_option(&options, &["model"], &["model"]);
    capabilities.model = model.is_some();
    let Some(model) = model else {
        bail!("session/new returned no model option");
    };
    let models = choices(model);
    if models.is_empty() {
        bail!("the model option has no choices or current value");
    }
    let thought = find_config_option(
        &options,
        &["thought_level"],
        &["effort", "reasoning", "thought_level"],
    );
    capabilities.thought_level = thought.is_some();
    Ok(Catalog {
        models,
        thought_level: thought.is_some(),
        efforts: thought.map(choices).unwrap_or_default(),
        default_effort: thought
            .and_then(crate::acp::current_value)
            .map(str::to_string),
    })
}

/// Whether `id` names OpenCode: the shipped registry id, `opencode-v2`, or
/// the legacy `opencode-acp` a configured agent may still carry over from
/// before the rename.
pub(crate) fn is_opencode(id: &str) -> bool {
    matches!(id, "opencode" | "opencode-acp" | "opencode-v2")
}

/// Delete the database row left by OpenCode's catalog session. This runs
/// after the ACP probe so a failed or stalled CLI cannot reject its catalog.
async fn delete_opencode_catalog_session(
    entry: &RegistryEntry,
    cwd: &Path,
    session_id: &str,
    timeout: Duration,
) {
    let Some(program) = entry.command.first() else {
        return;
    };
    let mut command = Command::new(program);
    command
        .args(["session", "delete", session_id])
        .envs(&entry.env)
        .current_dir(cwd)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    apply_agent_launch_environment(&mut command, &entry.id, None, None);
    match tokio::time::timeout(timeout, command.status()).await {
        Ok(Ok(status)) if status.success() => {}
        Ok(Ok(status)) => {
            tracing::warn!(agent = %entry.id, session_id, %status, "deleting discovery session failed");
        }
        Ok(Err(error)) => {
            tracing::warn!(agent = %entry.id, session_id, error = %error, "deleting discovery session failed");
        }
        Err(_) => {
            tracing::warn!(agent = %entry.id, session_id, "deleting discovery session timed out");
        }
    }
}

/// What a probe tells an agent it is, on `initialize`.
///
/// A probe reads the catalog and the stored sessions and prompts nothing, so
/// it advertises less than a live session does: the config options it reads
/// the model and effort from, and no compaction, which only a running turn
/// reports.
fn initialize() -> v1::InitializeRequest {
    let capabilities = v1::ClientCapabilities::new().terminal(false).session(
        v1::ClientSessionCapabilities::new()
            .config_options(v1::SessionConfigOptionsCapabilities::new()),
    );
    v1::InitializeRequest::new(ProtocolVersion::V1)
        .client_capabilities(capabilities)
        .client_info(v1::Implementation::new(
            "ariadne-discovery",
            env!("CARGO_PKG_VERSION"),
        ))
}

/// Every value a select option offers, grouped or not, and its current value
/// where it offers no list at all.
fn choices(option: &v1::SessionConfigOption) -> Vec<Choice> {
    let v1::SessionConfigKind::Select(select) = &option.kind else {
        return Vec::new();
    };
    let listed: Vec<&v1::SessionConfigSelectOption> = match &select.options {
        v1::SessionConfigSelectOptions::Ungrouped(options) => options.iter().collect(),
        // A grouped list is the same values under headings the agent draws
        // with; Ariadne pins by value, so the headings are dropped.
        v1::SessionConfigSelectOptions::Grouped(groups) => groups
            .iter()
            .flat_map(|group| group.options.iter())
            .collect(),
        _ => Vec::new(),
    };
    let mut choices: Vec<Choice> = listed
        .into_iter()
        .map(|choice| Choice {
            value: choice.value.0.to_string(),
            name: choice.name.clone(),
            description: choice
                .description
                .clone()
                .or_else(|| Some(choice.name.clone())),
        })
        .collect();
    if choices.is_empty() {
        choices.push(Choice {
            value: select.current_value.0.to_string(),
            name: select.current_value.0.to_string(),
            description: None,
        });
    }
    choices
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_https_registry_url_is_accepted() {
        refuse_insecure_registry_url("https://cdn.agentclientprotocol.com/registry.json").unwrap();
    }

    #[test]
    fn a_plain_http_registry_url_is_refused() {
        assert!(refuse_insecure_registry_url("http://evil.example/registry.json").is_err());
    }

    /// `http` is refused even to a loopback host: nothing excuses the
    /// scheme, and the test stand-in below proves the download logic
    /// without ever needing such an exception.
    #[test]
    fn http_to_a_loopback_host_is_still_refused() {
        assert!(refuse_insecure_registry_url("http://127.0.0.1:4000/index.json").is_err());
        assert!(refuse_insecure_registry_url("http://localhost:4000/index.json").is_err());
    }

    /// `reqwest` follows a redirect regardless of scheme by default, which
    /// would undo the check on the URL that was configured. `HttpsFetch`
    /// disables that and checks each hop itself: a redirect from an
    /// `https` start to an `http` `Location` is refused rather than
    /// followed. The start here is plain `http` on purpose — proving the
    /// hop check needs no TLS stand-in of its own, since what it proves
    /// does not depend on the first request's own scheme, only on what it
    /// does with the `Location` of a redirect.
    #[tokio::test]
    async fn https_fetch_refuses_a_redirect_to_a_plain_http_location() {
        let app = axum::Router::new().route(
            "/start",
            axum::routing::get(|| async {
                (
                    axum::http::StatusCode::FOUND,
                    [(axum::http::header::LOCATION, "http://insecure.example/next")],
                )
            }),
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/start", listener.local_addr().unwrap());
        let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

        let result = HttpsFetch.fetch(&url, Duration::from_secs(5)).await;
        let error = result.expect_err("a redirect to http must be refused");
        assert!(format!("{error:#}").contains("https"), "{error:#}");
        server.abort();
    }
}
