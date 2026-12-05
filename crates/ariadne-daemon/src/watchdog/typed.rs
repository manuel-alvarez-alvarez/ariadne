//! Lossless state observations for infrastructure incidents (042 rules 91 to 93).
use crate::{bus::BusEvent, timeouts::Timeouts};
use ariadne_api::{
    hosts::{HostDto, HostStatus, SyncState},
    repositories::{ForgeTunnelDto, TunnelState},
    stream::DomainEvent,
};
use ariadne_store::Store;
use serde_json::{Value, json};
use std::collections::HashMap;
use tokio::time::Instant;

pub(crate) async fn observation(
    store: &Store,
    kind: &str,
    subject: Value,
    evidence: Option<Value>,
) {
    if evidence.is_some() && !store.watchdog_enabled() {
        return;
    }
    let key = format!("{kind}:{}", subject["id"].as_str().unwrap_or_default());
    let result = match evidence {
        Some(evidence) => store
            .observe_watchdog_incident(kind, &subject, &key, &evidence)
            .await
            .map(|_| ()),
        None => {
            store
                .close_watchdog_incidents(&key, "cause_ended", None)
                .await
        }
    };
    if let Err(error) = result {
        tracing::warn!(target: "ariadne_daemon::watchdog", %error, kind, "cannot record infrastructure incident");
    }
}

/// Detect a loop that returns or panics. Cancellation belongs to its shutdown owner.
pub(crate) async fn guard(store: Store, name: &str, work: impl std::future::Future<Output = ()>) {
    use futures_util::FutureExt;
    let error = match std::panic::AssertUnwindSafe(work).catch_unwind().await {
        Ok(()) => "background loop ended".to_owned(),
        Err(payload) => payload
            .downcast_ref::<String>()
            .cloned()
            .or_else(|| {
                payload
                    .downcast_ref::<&str>()
                    .map(|text| (*text).to_owned())
            })
            .unwrap_or_else(|| "background loop panicked".into()),
    };
    tracing::error!(incident="background_loop_failed", loop_name=name, %error, "background loop stopped");
    background(&store, name, Some(error)).await;
}

pub(crate) async fn background(store: &Store, name: &str, error: Option<String>) {
    observation(
        store,
        "background_loop_failed",
        json!({"type":"daemon","id":name,"label":name}),
        error.map(|error| json!({"loop":name,"error":error})),
    )
    .await;
}

struct Detector {
    store: Store,
    hosts: HashMap<String, HostDto>,
    down: HashMap<String, Instant>,
    tunnel: Option<ForgeTunnelDto>,
    tunnel_down: Option<Instant>,
    wait: std::time::Duration,
}
impl Detector {
    async fn host(&mut self, host: HostDto) {
        if host.name == "local" {
            return;
        }
        if host.status == HostStatus::Ready {
            self.down.remove(&host.name);
            observation(&self.store, "host_down", subject("host", &host.name), None).await;
        } else {
            self.down
                .entry(host.name.clone())
                .or_insert_with(Instant::now);
        }
        let evidence = (host.sync.state == SyncState::Failed).then(|| json!({"sync":host.sync}));
        if evidence.is_some() {
            tracing::warn!(incident="host_sync_failed", host=%host.name, "host sync failed");
        }
        observation(
            &self.store,
            "host_sync_failed",
            subject("host", &host.name),
            evidence,
        )
        .await;
        self.hosts.insert(host.name.clone(), host);
    }
    async fn tunnel(&mut self, tunnel: ForgeTunnelDto) {
        if !tunnel.enabled || tunnel.state == TunnelState::Up {
            self.tunnel_down = None;
            observation(
                &self.store,
                "tunnel_down",
                subject("daemon", "daemon"),
                None,
            )
            .await;
        } else if self.tunnel_down.is_none() {
            self.tunnel_down = Some(Instant::now());
        }
        self.tunnel = Some(tunnel);
    }
    async fn tick(&mut self) {
        if !self.store.watchdog_enabled() {
            return;
        }
        let unreachable = match self.store.watchdog_unreachable_hosts().await {
            Ok(hosts) => hosts,
            Err(error) => {
                self.store
                    .watchdog_incident_code_error(Some(error.to_string()));
                return;
            }
        };
        for host in &unreachable {
            tracing::warn!(
                incident = "far_host_unreachable",
                host,
                "far host unreachable"
            );
            observation(
                &self.store,
                "far_host_unreachable",
                subject("host", host),
                Some(json!({"host_unreachable":true})),
            )
            .await;
        }
        match self
            .store
            .watchdog_incidents(None, Some("far_host_unreachable"), i64::MAX)
            .await
        {
            Ok(rows) => {
                for row in rows {
                    let host = row.subject["id"].as_str().unwrap_or_default();
                    if !unreachable.iter().any(|name| name == host) {
                        observation(&self.store, "far_host_unreachable", row.subject, None).await;
                    }
                }
            }
            Err(error) => self
                .store
                .watchdog_incident_code_error(Some(error.to_string())),
        }

        for (name, since) in &self.down {
            if since.elapsed() >= self.wait {
                tracing::warn!(incident = "host_down", host = name, "host remains down");
                observation(
                    &self.store,
                    "host_down",
                    subject("host", name),
                    Some(json!({"host":self.hosts.get(name),"tasks":self.tasks_on(name).await})),
                )
                .await;
            }
        }
        if self
            .tunnel_down
            .is_some_and(|since| since.elapsed() >= self.wait)
        {
            tracing::warn!(incident = "tunnel_down", "webhook tunnel remains down");
            observation(
                &self.store,
                "tunnel_down",
                subject("daemon", "daemon"),
                Some(json!({"tunnel":self.tunnel})),
            )
            .await;
        }
    }
    /// The tasks of this daemon on `host` that have not ended, so the
    /// watchdog can move each one off a down host (042 rule 91).
    async fn tasks_on(&self, host: &str) -> Vec<Value> {
        let references = match self.store.source_task_references(host).await {
            Ok(references) => references,
            Err(error) => {
                self.store
                    .watchdog_incident_code_error(Some(error.to_string()));
                return Vec::new();
            }
        };
        references
            .into_iter()
            .filter_map(|reference| {
                let cache: Value = serde_json::from_str(&reference.cache).unwrap_or_default();
                let status = cache["status"].as_str().unwrap_or("pending").to_owned();
                (!matches!(status.as_str(), "finished" | "cancelled"))
                    .then(|| json!({"id": reference.id, "title": cache["title"], "status": status}))
            })
            .collect()
    }
    async fn event(&mut self, event: DomainEvent) {
        match event {
            DomainEvent::WatchdogUpdated(setting) if setting.enabled => {
                for host in self.hosts.values().cloned().collect::<Vec<_>>() {
                    self.host(host).await;
                }
                self.tick().await;
            }
            DomainEvent::HostUpdated(host) => self.host(host).await,
            DomainEvent::HostDeleted(host) => {
                self.down.remove(&host.name);
                self.hosts.remove(&host.name);
                for kind in ["host_down", "host_sync_failed"] {
                    observation(&self.store, kind, subject("host", &host.name), None).await;
                }
            }
            DomainEvent::ForgeSettingsUpdated(tunnel) => self.tunnel(tunnel).await,
            // The event snapshot opens the incident, so a quick recovery
            // loses no observation. The stored state of every task on the
            // host decides the close.
            DomainEvent::TaskUpdated(update) => {
                let host = &update.task.host;
                let unreachable = if update.task.host_unreachable {
                    Ok(true)
                } else {
                    self.store.watchdog_host_unreachable(host).await
                };
                match unreachable {
                    Ok(unreachable) => {
                        if unreachable {
                            tracing::warn!(
                                incident = "far_host_unreachable",
                                host,
                                "far host unreachable"
                            );
                        }
                        observation(
                            &self.store,
                            "far_host_unreachable",
                            subject("host", host),
                            unreachable.then(|| json!({"host_unreachable":true})),
                        )
                        .await;
                    }
                    Err(error) => self
                        .store
                        .watchdog_incident_code_error(Some(error.to_string())),
                }
            }
            DomainEvent::SessionUpdated(session) if !session.status.is_live() => {
                observation(
                    &self.store,
                    "relay_failed",
                    subject("session", &session.id),
                    None,
                )
                .await;
            }
            _ => {}
        }
    }
}
fn subject(kind: &str, id: &str) -> Value {
    json!({"type":kind,"id":id,"label":id})
}

/// A detector failure reaches the user without recording another incident.
pub(crate) async fn run(
    store: Store,
    events: tokio::sync::mpsc::UnboundedReceiver<BusEvent>,
    hosts: Vec<HostDto>,
    timeouts: Timeouts,
) {
    use futures_util::FutureExt;
    let _ = std::panic::AssertUnwindSafe(run_inner(store.clone(), events, hosts, timeouts))
        .catch_unwind()
        .await;
    tracing::error!(target:"ariadne_daemon::watchdog", "infrastructure detector stopped");
    store.watchdog_incident_code_error(Some("Infrastructure incident detector stopped.".into()));
}

/// The tap is unbounded and separate from generic log capture. The owner aborts this task at shutdown.
async fn run_inner(
    store: Store,
    mut events: tokio::sync::mpsc::UnboundedReceiver<BusEvent>,
    hosts: Vec<HostDto>,
    timeouts: Timeouts,
) {
    let mut detector = Detector {
        store,
        hosts: HashMap::new(),
        down: HashMap::new(),
        tunnel: None,
        tunnel_down: None,
        wait: timeouts.watchdog_infrastructure_wait,
    };

    for kind in ["host_down", "host_sync_failed"] {
        match detector
            .store
            .watchdog_incidents(None, Some(kind), i64::MAX)
            .await
        {
            Ok(rows) => {
                for row in rows {
                    if !hosts.iter().any(|host| row.subject["id"] == host.name) {
                        observation(&detector.store, kind, row.subject, None).await;
                    }
                }
            }
            Err(error) => detector
                .store
                .watchdog_incident_code_error(Some(error.to_string())),
        }
    }
    for host in hosts {
        detector.host(host).await;
    }
    match detector.store.forge_settings().await {
        Ok(setting) => {
            detector
                .tunnel(ForgeTunnelDto {
                    enabled: setting.tunnel_enabled,
                    state: TunnelState::Off,
                    url: None,
                    listen: None,
                    since: String::new(),
                    error: None,
                })
                .await
        }
        Err(error) => detector
            .store
            .watchdog_incident_code_error(Some(error.to_string())),
    }
    let mut tick = tokio::time::interval(
        timeouts
            .watchdog_infrastructure_wait
            .min(timeouts.host_check),
    );
    loop {
        tokio::select! {
            Some(event) = events.recv() => detector.event(event.event).await,
            _ = tick.tick() => detector.tick().await,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn recovery_closes_an_incident_while_watchdog_is_disabled() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path().join("test.db")).await.unwrap();
        store
            .update_watchdog_setting(Some(true), Some("stub:model"), None)
            .await
            .unwrap();
        let target = subject("daemon", "daemon");
        observation(&store, "tunnel_down", target.clone(), Some(json!({}))).await;
        let row = store
            .watchdog_incidents(None, Some("tunnel_down"), 100)
            .await
            .unwrap()
            .pop()
            .unwrap();
        store
            .update_watchdog_setting(Some(false), None, None)
            .await
            .unwrap();
        observation(&store, "tunnel_down", target, None).await;
        assert_eq!(
            store.watchdog_incident(&row.id).await.unwrap().state,
            "closed"
        );
    }

    #[tokio::test]
    async fn a_loop_that_ends_or_panics_records_its_failure() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path().join("test.db")).await.unwrap();
        store
            .update_watchdog_setting(Some(true), Some("stub:model"), None)
            .await
            .unwrap();
        guard(store.clone(), "loop", async {
            panic!("pass panicked");
        })
        .await;
        let rows = store
            .watchdog_incidents(None, Some("background_loop_failed"), 100)
            .await
            .unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].fold_key, "background_loop_failed:loop");
        assert_eq!(rows[0].evidence["error"], "pass panicked");
        background(&store, "loop", None).await;
        assert_eq!(
            store
                .watchdog_incident(&rows[0].id)
                .await
                .unwrap()
                .close_reason
                .as_deref(),
            Some("cause_ended")
        );
        guard(store.clone(), "loop", async {}).await;
        let rows = store
            .watchdog_incidents(None, Some("background_loop_failed"), 100)
            .await
            .unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].evidence["error"], "background loop ended");
    }
}
