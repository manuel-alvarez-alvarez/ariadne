//! What the user commands on an agent: its install, its upgrade and its
//! uninstall (agent-install). One agent has one of them at a time.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use futures_util::future::BoxFuture;
use tokio_util::sync::CancellationToken;
use tokio_util::task::TaskTracker;
use tokio_util::task::task_tracker::TaskTrackerToken;

use ariadne_api::agents::{
    AcpAgentDto, AcpAgentStatus, AgentOperationAction, AgentOperationDto, AgentOperationPhase,
    AgentOperationState,
};
use ariadne_core::models::agent_of;
use ariadne_store::{InstalledAgent, SessionFilter, StoreError};

use super::{Failure, Reporter, TEMPORARY};
use crate::acp_discovery::{AgentRegistry, not_installed};
use crate::acp_index::{self, IndexAgent};

/// The operations of a daemon, shared by every clone of its registry.
#[derive(Clone, Default)]
pub(crate) struct Operations {
    state: Arc<Mutex<State>>,
    /// Cancelled when the daemon stops.
    stop: CancellationToken,
    /// Counts the work that runs, so a stop can wait for it.
    running: TaskTracker,
    /// Told when an agent has no operation any more, or its last live
    /// session ended: the set of a source may have work for it.
    pub(super) wake: Arc<tokio::sync::Notify>,
}

#[derive(Default)]
struct State {
    /// The agents that have an operation now, an uninstall included.
    claimed: HashMap<String, Option<Work>>,
    /// What each agent shows: the operation that runs or that failed last.
    shown: BTreeMap<String, AgentOperationDto>,
    /// Counts each start and each end of an operation.
    turns: u64,
}

/// The version that an operation installs, and what stops that operation
/// alone.
struct Work {
    version: String,
    stop: CancellationToken,
}

impl Operations {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Ready once the daemon stops.
    pub(crate) async fn stopped(&self) {
        self.stop.cancelled().await;
    }

    /// The same value twice says that no operation started or ended between.
    pub(crate) fn turns(&self) -> u64 {
        self.state().turns
    }

    pub(crate) fn shown(&self) -> BTreeMap<String, AgentOperationDto> {
        self.state().shown.clone()
    }

    fn claim(&self, id: &str) -> Result<Claim, Refusal> {
        let mut state = self.state();
        if state.claimed.contains_key(id) {
            return Err(Refusal::Busy(id.to_string()));
        }
        state.claimed.insert(id.to_string(), None);
        Ok(Claim {
            operations: self.clone(),
            id: id.to_string(),
        })
    }

    pub(super) fn is_claimed(&self, id: &str) -> bool {
        self.state().claimed.contains_key(id)
    }

    /// Stop each install and upgrade that `keep` does not want, by its agent
    /// and its version.
    pub(super) fn stop_unless(&self, keep: impl Fn(&str, &str) -> bool) {
        for (id, work) in &self.state().claimed {
            if let Some(work) = work
                && !keep(id, &work.version)
            {
                work.stop.cancel();
            }
        }
    }

    /// Held by each operation until its end. It never waits, also not for a
    /// stop: its caller can hold the set, which the work that ends needs.
    pub(super) fn track(&self) -> TaskTrackerToken {
        self.running.token()
    }

    pub(super) fn is_stopped(&self) -> bool {
        self.stop.is_cancelled()
    }

    fn change(&self, id: &str, change: impl FnOnce(&mut AgentOperationDto)) {
        if let Some(operation) = self.state().shown.get_mut(id) {
            change(operation);
        }
    }
}

/// The one operation of an agent. Dropped, the agent can have another.
pub(super) struct Claim {
    operations: Operations,
    id: String,
}

impl Claim {
    /// End the operation, and show `failed` in its place. Both in one step:
    /// a client that reads the end can start the next operation at once.
    pub(super) fn finish(mut self, failed: Option<String>) {
        // The drop finds no id, so it cannot end a later claim.
        let id = std::mem::take(&mut self.id);
        let mut state = self.operations.state();
        state.claimed.remove(&id);
        state.turns += 1;
        match failed {
            None => {
                state.shown.remove(&id);
            }
            Some(error) => {
                if let Some(operation) = state.shown.get_mut(&id) {
                    operation.state = AgentOperationState::Failed;
                    operation.error = Some(error);
                    operation.received_bytes = None;
                    operation.total_bytes = None;
                    operation.finished_at = Some(now());
                }
            }
        }
    }
}

impl Drop for Claim {
    fn drop(&mut self) {
        self.operations.state().claimed.remove(&self.id);
        self.operations.wake.notify_one();
    }
}

/// Why an operation did not start.
#[derive(Debug, thiserror::Error)]
pub(crate) enum Refusal {
    #[error("no agent `{0}` is in the ACP registry")]
    Unknown(String),
    #[error("agent {0} is not installed; run \"ariadne agent install {0}\"")]
    NotInstalled(String),
    #[error(
        "agent {0} is an [[acp_agents]] entry of config.toml; Ariadne does not install its program"
    )]
    Custom(String),
    #[error("agent {id} {version} is installed; run \"ariadne agent upgrade {id}\" for {newer}")]
    Installed {
        id: String,
        version: String,
        newer: String,
    },
    #[error("agent {id} {version} is the newest version of the index")]
    Current { id: String, version: String },
    #[error("an operation of agent {0} runs")]
    Busy(String),
    #[error("agent {id} runs in the live sessions {sessions}")]
    InUse { id: String, sessions: String },
    #[error(
        "another daemon manages the agents of this host; install, upgrade or uninstall agent {0} on that daemon"
    )]
    Managed(String),
    #[error(transparent)]
    Store(#[from] StoreError),
}

fn now() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

/// Writes how far one operation is, and publishes it.
struct Progress<'a> {
    registry: &'a AgentRegistry,
    id: &'a str,
    /// When the bytes were published last.
    published: Mutex<Option<Instant>>,
}

impl Reporter for Progress<'_> {
    fn phase(&self, phase: AgentOperationPhase) -> BoxFuture<'_, ()> {
        Box::pin(async move {
            self.registry.operations.change(self.id, |operation| {
                operation.phase = phase;
                operation.received_bytes = None;
                operation.total_bytes = None;
            });
            self.registry.publish(self.id).await;
        })
    }

    fn received(&self, received: u64, total: Option<u64>) -> BoxFuture<'_, ()> {
        Box::pin(async move {
            self.registry.operations.change(self.id, |operation| {
                operation.received_bytes = Some(received);
                operation.total_bytes = total;
            });
            let due = {
                let mut last = self
                    .published
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner);
                let wait = self.registry.timeouts.agent_download_progress;
                let due = last.is_none_or(|at| at.elapsed() >= wait);
                if due {
                    *last = Some(Instant::now());
                }
                due
            };
            if due {
                self.registry.publish(self.id).await;
            }
        })
    }
}

impl AgentRegistry {
    /// Start the install of `id`. True where an operation started, false
    /// where the version of the index is here already.
    pub(crate) async fn install(&self, id: &str) -> Result<(bool, AcpAgentDto), Refusal> {
        let mut set = self.own_agents(id).await?;
        let indexed = self.indexed(id);
        self.refuse_unmanaged(id, indexed.is_some()).await?;
        let claim = self.claim(id).await?;
        let agent = match self.store.installed_agent(id).await? {
            None => indexed.ok_or_else(|| Refusal::Unknown(id.to_string()))?,
            Some(record) if self.installer.program(&record).is_file() => {
                return match indexed.filter(|i| acp_index::is_newer(&i.version, &record.version)) {
                    Some(newer) => Err(Refusal::Installed {
                        id: id.to_string(),
                        version: record.version,
                        newer: newer.version,
                    }),
                    None => Ok((false, self.shown_agent(id, &record.entry).await?)),
                };
            }
            // The files are gone: the version of the record comes back.
            Some(record) => entry_of(&record)?,
        };
        self.leave_set(&mut set).await?;
        let dto = self
            .begin(AgentOperationAction::Install, agent, claim)
            .await?;
        Ok((true, dto))
    }

    /// Start the upgrade of `id` to the version of the index.
    pub(crate) async fn upgrade(&self, id: &str) -> Result<AcpAgentDto, Refusal> {
        let mut set = self.own_agents(id).await?;
        let indexed = self.indexed(id);
        self.refuse_unmanaged(id, indexed.is_some()).await?;
        let claim = self.claim(id).await?;
        let record = self
            .store
            .installed_agent(id)
            .await?
            .ok_or_else(|| Refusal::NotInstalled(id.to_string()))?;
        let newer = indexed
            .filter(|agent| acp_index::is_newer(&agent.version, &record.version))
            .ok_or_else(|| Refusal::Current {
                id: id.to_string(),
                version: record.version.clone(),
            })?;
        self.leave_set(&mut set).await?;
        self.begin(AgentOperationAction::Upgrade, newer, claim)
            .await
    }

    /// Remove the record, the kept catalog and the files of `id`. The flags,
    /// the pins and the model settings of the agent stay.
    pub(crate) async fn uninstall(&self, id: &str) -> Result<AcpAgentDto, Refusal> {
        drop(self.own_agents(id).await?);
        let custom = self.is_custom(id);
        let claim = self.claim(id).await?;
        let Some(record) = self.store.installed_agent(id).await? else {
            return Err(match custom || self.indexed(id).is_some() {
                true => Refusal::NotInstalled(id.to_string()),
                false => Refusal::Unknown(id.to_string()),
            });
        };
        let _discovery = self.discovery.lock().await;
        // Again: a source can have come while this waited.
        let mut set = self.own_agents(id).await?;
        {
            // No launch reads the record while it goes.
            let _files = self.files.write().await;
            let sessions: Vec<String> = self
                .live_versions()
                .await?
                .into_iter()
                .filter(|live| live.agent == id)
                .map(|live| live.session)
                .collect();
            if !sessions.is_empty() {
                return Err(Refusal::InUse {
                    id: id.to_string(),
                    sessions: sessions.join(", "),
                });
            }
            self.leave_set(&mut set).await?;
            // The catalog of an id that a custom entry holds is the custom
            // agent's.
            self.store.delete_installed_agent(id, !custom).await?;
            remove_tree(&self.installer.agent_dir(id)).await;
        }
        drop(set);
        self.rebuild(None).await?;
        claim.finish(None);
        let agent = self.shown_agent(id, &record.entry).await?;
        self.announce(agent.clone());
        Ok(agent)
    }

    /// Take the one operation of `id`. A cleanup looks at the claims with the
    /// lock of the files, so a claim waits for a cleanup that runs.
    pub(super) async fn claim(&self, id: &str) -> Result<Claim, Refusal> {
        let _files = self.files.read().await;
        self.operations.claim(id)
    }

    /// End every operation, and wait until each one removed its files.
    pub async fn shutdown(&self) {
        self.operations.stop.cancel();
        self.operations.running.close();
        self.operations.running.wait().await;
    }

    async fn refuse_unmanaged(&self, id: &str, indexed: bool) -> Result<(), Refusal> {
        if self.is_custom(id) {
            return Err(Refusal::Custom(id.to_string()));
        }
        if !indexed && self.store.installed_agent(id).await?.is_none() {
            return Err(Refusal::Unknown(id.to_string()));
        }
        Ok(())
    }

    /// The agent as the list has it, or as an agent that is not installed
    /// where neither the index nor a record holds it any more.
    pub(super) async fn shown_agent(&self, id: &str, entry: &str) -> Result<AcpAgentDto, Refusal> {
        if let Some(agent) = self.agent(id).await {
            return Ok(agent);
        }
        let agent = serde_json::from_str(entry)
            .ok()
            .and_then(|entry| IndexAgent::read(&entry).ok())
            .ok_or_else(|| Refusal::Unknown(id.to_string()))?;
        let mut agent = not_installed(&agent, &self.installer.platform);
        agent.index_version = None;
        Ok(agent)
    }

    pub(super) async fn begin(
        &self,
        action: AgentOperationAction,
        agent: IndexAgent,
        claim: Claim,
    ) -> Result<AcpAgentDto, Refusal> {
        let phase = match agent.distribution(&self.installer.platform) {
            Some(acp_index::Distribution::Binary(_)) => AgentOperationPhase::Downloading,
            _ => AgentOperationPhase::Installing,
        };
        let stop = self.operations.stop.child_token();
        {
            let mut state = self.operations.state();
            let work = Work {
                version: agent.version.clone(),
                stop: stop.clone(),
            };
            state.claimed.insert(agent.id.clone(), Some(work));
            state.turns += 1;
            state.shown.insert(
                agent.id.clone(),
                AgentOperationDto {
                    action,
                    version: agent.version.clone(),
                    state: AgentOperationState::Running,
                    phase,
                    received_bytes: None,
                    total_bytes: None,
                    error: None,
                    started_at: now(),
                    finished_at: None,
                },
            );
        }
        let started = self
            .shown_agent(&agent.id, &agent.entry.to_string())
            .await?;
        self.announce(started.clone());
        let registry = self.clone();
        let running = self.operations.track();
        tokio::spawn(async move {
            let _running = running;
            registry.run(action, agent, claim, &stop).await;
        });
        Ok(started)
    }

    async fn run(
        &self,
        action: AgentOperationAction,
        agent: IndexAgent,
        claim: Claim,
        stop: &CancellationToken,
    ) {
        let failed = match self.perform(action, &agent, stop).await {
            Ok(()) | Err(Failure::Stopped) => None,
            // Whatever it met, nobody wants its version any more.
            Err(Failure::Failed(_)) if stop.is_cancelled() => None,
            Err(Failure::Failed(cause)) => {
                tracing::warn!(
                    agent = agent.id,
                    version = agent.version,
                    cause,
                    "installing an agent failed"
                );
                Some(cause)
            }
        };
        self.remove_unused(&agent.id, true).await;
        if let Some(cause) = &failed {
            self.set_failed(&agent, cause).await;
        }
        claim.finish(failed);
        self.publish(&agent.id).await;
        // A session that ended meanwhile left the agent to this operation.
        self.remove_unused(&agent.id, false).await;
    }

    async fn perform(
        &self,
        action: AgentOperationAction,
        agent: &IndexAgent,
        stop: &CancellationToken,
    ) -> Result<(), Failure> {
        let progress = Progress {
            registry: self,
            id: &agent.id,
            published: Mutex::default(),
        };
        let staged = self.installer.install(agent, stop, &progress).await?;
        let record = {
            let _files = self.files.write().await;
            staged.place()?
        };
        let stored = |error: StoreError| Failure::Failed(error.to_string());
        if action == AgentOperationAction::Install {
            {
                let _discovery = self.discovery.lock().await;
                let _set = self.still_wanted(stop).await?;
                self.store
                    .put_installed_agent(&record)
                    .await
                    .map_err(stored)?;
                self.rebuild(None).await.map_err(stored)?;
            }
            progress.phase(AgentOperationPhase::Probing).await;
            let probed = self.probe_record(&record, stop).await?;
            let _discovery = self.discovery.lock().await;
            return self.rebuild(Some(probed)).await.map_err(stored);
        }
        progress.phase(AgentOperationPhase::Probing).await;
        let probed = self.probe_record(&record, stop).await?;
        let _discovery = self.discovery.lock().await;
        // An agent without a sign-in is rejected at every version, and it
        // must still be able to upgrade.
        let passed = probed.agent.status == AcpAgentStatus::Ready
            || (probed.agent.capabilities.protocol_v1 && self.is_rejected(&agent.id).await);
        if !passed {
            return Err(Failure::Failed(
                probed
                    .agent
                    .rejection_reason
                    .unwrap_or_else(|| "the new version did not answer".into()),
            ));
        }
        let _set = self.still_wanted(stop).await?;
        self.store
            .put_installed_agent(&record)
            .await
            .map_err(stored)?;
        self.rebuild(Some(probed)).await.map_err(stored)
    }

    /// Remove each version directory of `id` that neither the record nor a
    /// live session uses. The `owner` of the claim calls it for itself; for
    /// anyone else, an agent with an operation is left to that operation.
    pub(crate) async fn remove_unused(&self, id: &str, owner: bool) {
        // The id of a session can be a configured agent's, which is any text.
        if !acp_index::is_agent_id(id) {
            return;
        }
        let _files = self.files.write().await;
        if !owner && self.operations.is_claimed(id) {
            return;
        }
        let used = async {
            let record = self.store.installed_agent(id).await?;
            let live = self.live_versions().await?;
            Ok::<_, StoreError>(
                live.into_iter()
                    .filter(|live| live.agent == id)
                    .map(|live| live.version)
                    .chain(record.map(|record| record.version))
                    .collect::<HashSet<String>>(),
            )
        };
        // Without that answer every directory stays.
        let used = match used.await {
            Ok(used) => used,
            Err(error) => {
                tracing::warn!(agent = id, error = %error, "reading the used agent versions failed");
                return;
            }
        };
        let dir = self.installer.agent_dir(id);
        let Ok(entries) = std::fs::read_dir(&dir) else {
            return;
        };
        for entry in entries.flatten() {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            let unused = name.starts_with(TEMPORARY)
                || (acp_index::is_agent_version(&name) && !used.contains(name.as_ref()));
            if unused {
                remove_tree(&entry.path()).await;
            }
        }
        // Only an empty directory goes.
        let _ = std::fs::remove_dir(&dir);
    }

    /// What a start does with the directory of the agents: every temporary
    /// directory goes, and every version that nothing uses.
    pub(crate) async fn remove_unused_everywhere(&self) {
        let Ok(entries) = std::fs::read_dir(self.installer.root.as_path()) else {
            return;
        };
        for entry in entries.flatten() {
            let name = entry.file_name();
            if let Some(id) = name.to_str().filter(|id| acp_index::is_agent_id(id)) {
                self.remove_unused(id, false).await;
            }
        }
    }

    /// The installed version that each live session runs.
    pub(super) async fn live_versions(&self) -> Result<Vec<LiveVersion>, StoreError> {
        let sessions = self
            .store
            .list_sessions(SessionFilter {
                live_only: true,
                ..Default::default()
            })
            .await?;
        Ok(sessions
            .into_iter()
            .filter_map(|session| {
                Some(LiveVersion {
                    agent: agent_of(&session.model).to_string(),
                    version: session.agent_version?,
                    session: session.id,
                })
            })
            .collect())
    }
}

/// A live session on an installed agent.
pub(super) struct LiveVersion {
    pub(super) agent: String,
    version: String,
    session: String,
}

/// The index entry that a record keeps.
fn entry_of(record: &InstalledAgent) -> Result<IndexAgent, StoreError> {
    let entry = serde_json::from_str(&record.entry)
        .map_err(|error| StoreError::Invalid(error.to_string()))?;
    IndexAgent::read(&entry).map_err(StoreError::Invalid)
}

pub(super) async fn remove_tree(path: &Path) {
    if let Err(error) = tokio::fs::remove_dir_all(path).await
        && error.kind() != std::io::ErrorKind::NotFound
    {
        tracing::warn!(path = %path.display(), error = %error, "removing agent files failed");
    }
}
