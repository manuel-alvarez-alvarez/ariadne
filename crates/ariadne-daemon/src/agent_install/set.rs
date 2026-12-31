//! The set of agents that a source sends to this host, and the work that
//! makes the agents of the host equal to it (agent-install, "Set route of a
//! host" to "Source versions after a local change").
//!
//! The work holds no plan. [`AgentRegistry::converge`] compares the saved set
//! with the records and starts what is missing, each time something changed
//! and at each `host_check`. So a restart, a runner that appears and a set
//! that replaces another one need no path of their own.
//!
//! The locks are taken in one order: `discovery`, the set, `files`.

use std::collections::{BTreeMap, HashSet};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Instant;

use tokio::sync::{Mutex as AsyncMutex, MutexGuard as AsyncGuard};
use tokio_util::sync::CancellationToken;

use ariadne_api::agents::{
    AgentOperationAction, AgentSetDto, AgentSetEntryDto, AgentSetRowDto, AgentSetState,
    AgentSetStatusDto,
};
use ariadne_store::{InstalledAgent, Store, StoreError};

use super::Failure;
use super::operations::{Refusal, remove_tree};
use crate::acp_discovery::AgentRegistry;
use crate::acp_index::{IndexAgent, is_agent_id, is_agent_version};

/// The saved set of a host, shared by every clone of its registry.
#[derive(Clone, Default)]
pub(crate) struct SyncedSet {
    saved: Arc<AsyncMutex<Saved>>,
    /// When a source read the digest of this daemon or sent a set last.
    contact: Arc<Mutex<Option<Instant>>>,
}

#[derive(Default)]
pub(super) struct Saved {
    /// None where no source syncs this daemon.
    agents: Option<Vec<IndexAgent>>,
    /// Why the version of the set did not install, by agent id.
    failed: BTreeMap<String, String>,
}

impl Saved {
    fn agent(&self, id: &str) -> Option<&IndexAgent> {
        self.agents.iter().flatten().find(|agent| agent.id == id)
    }

    fn has(&self, id: &str, version: &str) -> bool {
        self.agent(id).is_some_and(|agent| agent.version == version)
    }
}

/// Why a set was not saved.
#[derive(Debug, thiserror::Error)]
pub(crate) enum Refused {
    #[error("{0}")]
    Invalid(String),
    #[error(transparent)]
    Store(#[from] StoreError),
}

/// The set that this daemon sends to each host: every installed agent that no
/// `custom` id replaces.
pub(crate) async fn set_of(store: &Store, custom: &[&str]) -> Result<AgentSetDto, StoreError> {
    let records = store.installed_agents().await?;
    let agents = records
        .into_iter()
        .filter(|record| !custom.contains(&record.id.as_str()))
        .map(|record| {
            Ok(AgentSetEntryDto {
                entry: serde_json::from_str(&record.entry)
                    .map_err(|error| StoreError::Invalid(error.to_string()))?,
                id: record.id,
                version: record.version,
            })
        })
        .collect::<Result<_, StoreError>>()?;
    Ok(AgentSetDto { agents })
}

/// Every agent of `set`, or what is wrong with the first bad one.
fn check(set: &AgentSetDto) -> Result<Vec<IndexAgent>, String> {
    let mut ids = HashSet::new();
    let mut agents = Vec::new();
    for AgentSetEntryDto { id, version, entry } in &set.agents {
        if !is_agent_id(id) {
            return Err(format!("agent `{id}`: the id is not safe in a path"));
        }
        if !is_agent_version(version) {
            return Err(format!(
                "agent {id}: the version `{version}` is not three numbers"
            ));
        }
        if !ids.insert(id) {
            return Err(format!("agent {id}: the set has it twice"));
        }
        let agent = IndexAgent::read(entry)
            .map_err(|reason| format!("agent {id}: its entry is refused: {reason}"))?;
        if agent.id != *id || agent.version != *version {
            return Err(format!(
                "agent {id}: its entry is of {} {}, not of {id} {version}",
                agent.id, agent.version
            ));
        }
        agents.push(agent);
    }
    Ok(agents)
}

impl AgentRegistry {
    /// Continue the work of the saved set, and do the work of each later one
    /// until the daemon stops. A daemon that starts with a set is managed
    /// until its source had the time to come back.
    pub async fn start_set(&self) {
        let saved = match self.store.synced_agent_set().await {
            Ok(saved) => saved,
            Err(error) => {
                tracing::warn!(error = %error, "reading the synced agents failed");
                None
            }
        };
        if let Some(saved) = saved {
            let agents = serde_json::from_str(&saved)
                .map_err(|error| error.to_string())
                .and_then(|agents| check(&AgentSetDto { agents }));
            match agents {
                Ok(agents) => {
                    self.set.saved.lock().await.agents = Some(agents);
                    self.source_came();
                }
                Err(error) => tracing::warn!(error, "reading the synced agents failed"),
            }
        }
        let registry = self.clone();
        let running = self.operations.track();
        tokio::spawn(async move {
            let _running = running;
            let mut tick = tokio::time::interval(registry.timeouts.host_check);
            tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            loop {
                tokio::select! {
                    biased;
                    () = registry.operations.stopped() => return,
                    _ = tick.tick() => {}
                    () = registry.operations.wake.notified() => {}
                }
                if let Err(error) = registry.converge().await {
                    tracing::warn!(error = %error, "applying the synced agents failed");
                }
            }
        });
    }

    /// A source read the digest of this daemon, or sent it a set.
    pub(crate) fn source_came(&self) {
        *self.contact() = Some(Instant::now());
    }

    fn contact(&self) -> std::sync::MutexGuard<'_, Option<Instant>> {
        let contact = &self.set.contact;
        contact.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(crate) fn set_may_have_work(&self) {
        self.operations.wake.notify_one();
    }

    /// Save `set` in place of the one before, and start its work.
    pub(crate) async fn accept_set(&self, set: AgentSetDto) -> Result<AgentSetStatusDto, Refused> {
        let agents = check(&set).map_err(Refused::Invalid)?;
        let json = serde_json::to_string(&set.agents)
            .map_err(|error| StoreError::Invalid(error.to_string()))?;
        let mut saved = self.set.saved.lock().await;
        self.store.put_synced_agent_set(&json).await?;
        *saved = Saved {
            agents: Some(agents),
            failed: BTreeMap::new(),
        };
        self.source_came();
        self.operations
            .stop_unless(|id, version| saved.has(id, version));
        let status = self.status_of(&saved).await?;
        drop(saved);
        self.set_may_have_work();
        Ok(status)
    }

    pub(crate) async fn set_status(&self) -> Result<AgentSetStatusDto, StoreError> {
        let saved = self.set.saved.lock().await;
        self.status_of(&saved).await
    }

    async fn status_of(&self, saved: &Saved) -> Result<AgentSetStatusDto, StoreError> {
        let Some(set) = &saved.agents else {
            return Ok(AgentSetStatusDto::default());
        };
        let records = self.store.installed_agents().await?;
        let mut agents: Vec<AgentSetRowDto> = set
            .iter()
            .map(|agent| {
                let (state, error) = self.state_of(agent, saved, &records);
                AgentSetRowDto {
                    id: agent.id.clone(),
                    version: agent.version.clone(),
                    state,
                    error,
                }
            })
            .collect();
        agents.extend(self.outside(saved, &records).map(|record| AgentSetRowDto {
            id: record.id.clone(),
            version: record.version.clone(),
            state: AgentSetState::Removing,
            error: None,
        }));
        Ok(AgentSetStatusDto { agents })
    }

    /// Where `agent` of the set is on this host, and why it is not further.
    fn state_of(
        &self,
        agent: &IndexAgent,
        saved: &Saved,
        records: &[InstalledAgent],
    ) -> (AgentSetState, Option<String>) {
        if self.is_custom(&agent.id) {
            return (AgentSetState::Custom, None);
        }
        if self.operations.is_claimed(&agent.id) {
            return (AgentSetState::Pending, None);
        }
        let record = records.iter().find(|record| record.id == agent.id);
        if record.is_some_and(|r| r.version == agent.version && self.installer.program(r).is_file())
        {
            return (AgentSetState::Installed, None);
        }
        if let Some(cause) = self.installer.blocked(agent) {
            return (AgentSetState::Blocked, Some(cause));
        }
        match saved.failed.get(&agent.id) {
            Some(cause) => (AgentSetState::Failed, Some(cause.clone())),
            None => (AgentSetState::Pending, None),
        }
    }

    /// The installed agents that the set does not have. The program of a
    /// custom entry runs in place of the record, so that record stays.
    fn outside<'a>(
        &'a self,
        saved: &'a Saved,
        records: &'a [InstalledAgent],
    ) -> impl Iterator<Item = &'a InstalledAgent> {
        records
            .iter()
            .filter(|record| saved.agent(&record.id).is_none() && !self.is_custom(&record.id))
    }

    /// Start each install, upgrade and removal that the saved set still
    /// needs and that can start now.
    async fn converge(&self) -> Result<(), StoreError> {
        let saved = self.set.saved.lock().await;
        let Some(set) = saved
            .agents
            .as_ref()
            .filter(|_| !self.operations.is_stopped())
        else {
            return Ok(());
        };
        let records = self.store.installed_agents().await?;
        for agent in set {
            if self.operations.is_claimed(&agent.id)
                || self.state_of(agent, &saved, &records).0 != AgentSetState::Pending
            {
                continue;
            }
            let Ok(claim) = self.claim(&agent.id).await else {
                continue;
            };
            let older = records
                .iter()
                .any(|record| record.id == agent.id && record.version != agent.version);
            let action = match older {
                true => AgentOperationAction::Upgrade,
                false => AgentOperationAction::Install,
            };
            if let Err(error) = self.begin(action, agent.clone(), claim).await {
                tracing::warn!(agent = agent.id, error = %error, "starting a synced agent failed");
            }
        }
        let outside: Vec<&InstalledAgent> = self
            .outside(&saved, &records)
            .filter(|record| !self.operations.is_claimed(&record.id))
            .collect();
        if outside.is_empty() {
            return Ok(());
        }
        let live = self.live_versions().await?;
        for record in outside {
            if live.iter().any(|live| live.agent == record.id) {
                continue;
            }
            // Not awaited: it waits for a discovery that runs.
            let (registry, id) = (self.clone(), record.id.clone());
            let running = self.operations.track();
            tokio::spawn(async move {
                let _running = running;
                if let Err(error) = registry.remove_outside(&id).await {
                    tracing::warn!(agent = id, error = %error, "removing an agent failed");
                }
            });
        }
        Ok(())
    }

    /// Remove `id`, where the set still does not have it and no session runs
    /// it.
    async fn remove_outside(&self, id: &str) -> Result<(), Refusal> {
        let Ok(claim) = self.claim(id).await else {
            return Ok(());
        };
        let _discovery = self.discovery.lock().await;
        let Some(record) = self.store.installed_agent(id).await? else {
            return Ok(());
        };
        {
            let saved = self.set.saved.lock().await;
            if saved.agents.is_none() || saved.agent(id).is_some() {
                return Ok(());
            }
            // No launch reads the record while it goes.
            let _files = self.files.write().await;
            let live = self.live_versions().await?;
            if live.iter().any(|live| live.agent == id) {
                return Ok(());
            }
            self.store.delete_installed_agent(id, true).await?;
            remove_tree(&self.installer.agent_dir(id)).await;
        }
        self.rebuild(None).await?;
        claim.finish(None);
        self.announce(self.shown_agent(id, &record.entry).await?);
        Ok(())
    }

    /// Whether a source manages this host: it read the digest or pushed a
    /// set within `Timeouts::agent_managed` (agent-install, "Managed host").
    pub(crate) fn source_manages(&self) -> bool {
        let managed = self.timeouts.agent_managed;
        self.contact().is_some_and(|at| at.elapsed() < managed)
    }

    /// The set, for a command of the user on `id`, or the refusal where a
    /// source manages this host. Held, no source can send another one.
    pub(super) async fn own_agents(&self, id: &str) -> Result<AsyncGuard<'_, Saved>, Refusal> {
        let saved = self.set.saved.lock().await;
        match self.source_manages() {
            true => Err(Refusal::Managed(id.to_string())),
            false => Ok(saved),
        }
    }

    /// Forget the set and stop its work: the user commands the agents of this
    /// host from here on, until a source comes back.
    pub(super) async fn leave_set(&self, saved: &mut Saved) -> Result<(), StoreError> {
        if saved.agents.is_some() {
            self.store.delete_synced_agent_set().await?;
            *saved = Saved::default();
            self.operations.stop_unless(|_, _| false);
        }
        Ok(())
    }

    /// Hold the set while an operation writes its record, unless a later set
    /// or the user stopped that operation.
    pub(super) async fn still_wanted(
        &self,
        stop: &CancellationToken,
    ) -> Result<AsyncGuard<'_, Saved>, Failure> {
        let saved = self.set.saved.lock().await;
        match stop.is_cancelled() {
            true => Err(Failure::Stopped),
            false => Ok(saved),
        }
    }

    /// Keep why the version of the set did not install, so that nothing tries
    /// it again before the source does. A missing runner is no failure: the
    /// agent is blocked while it is missing.
    pub(super) async fn set_failed(&self, agent: &IndexAgent, cause: &str) {
        let mut saved = self.set.saved.lock().await;
        if saved.has(&agent.id, &agent.version) && self.installer.blocked(agent).is_none() {
            saved.failed.insert(agent.id.clone(), cause.to_string());
        }
    }
}
