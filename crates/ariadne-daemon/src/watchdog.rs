//! Watchdog records shared by the routes and producers.
pub(crate) mod limits;
pub(crate) mod typed;
use ariadne_api::watchdog::WatchdogDto;
use ariadne_store::{Result, Store};
pub(crate) fn dto<T: serde::Serialize, R: serde::de::DeserializeOwned>(row: T) -> R {
    serde_json::from_value(serde_json::to_value(row).expect("record serializes"))
        .expect("watchdog contracts agree")
}
pub(crate) async fn setting(store: &Store) -> Result<WatchdogDto> {
    let row: ariadne_store::WatchdogSetting = store.watchdog_setting().await?;
    let count = store.watchdog_incidents(None, None, i64::MAX).await?.len() as i64;
    let session = store
        .list_sessions(ariadne_store::SessionFilter::default())
        .await?
        .into_iter()
        .filter(|s| s.seat() == Some(ariadne_core::Seat::Watchdog))
        .max_by(|a, b| a.id.cmp(&b.id));
    let mut state = if row.enabled { "starting" } else { "off" };
    if row.enabled
        && let Some(s) = &session
    {
        let events = store.list_session_events(&s.id).await?;
        state = if stopped(s, &events) {
            "given_up"
        } else if s.attention_reason() == Some(ariadne_core::AttentionReason::Exhausted) {
            "exhausted"
        } else if matches!(
            s.status(),
            ariadne_core::SessionStatus::Running | ariadne_core::SessionStatus::Idle
        ) {
            "running"
        } else {
            "starting"
        };
    }
    let session_id = session
        .filter(|s| row.enabled && s.status().is_live())
        .map(|s| s.id);
    Ok(WatchdogDto {
        enabled: row.enabled,
        model: row.model,
        effort: row.effort,
        held_wait_secs: row.held_wait_secs,
        state: state.into(),
        session_id,
        open_incidents: count,
    })
}

pub(crate) async fn forge_observation(
    store: &Store,
    repository_id: &str,
    error: Option<&str>,
) -> Result<()> {
    let key = format!("forge_fetch_failed:{repository_id}");
    if let Some(error) = error {
        let repo = store.get_repository(repository_id).await?;
        store
            .observe_watchdog_incident(
                "forge_fetch_failed",
                &serde_json::json!({"type":"repository","id":repository_id,"label":repo.path}),
                &key,
                &serde_json::json!({"outcome":"failed","error":error}),
            )
            .await?;
    } else {
        store
            .close_watchdog_incidents(&key, "cause_ended", None)
            .await?;
    }
    Ok(())
}

/// Record a rate limit independently of a failed forge fetch. Only a good
/// fetch proves that the cause of the rate limit ended (042 rule 91).
pub(crate) async fn forge_rate_limit_observation(
    store: &Store,
    repository_id: &str,
    outcome: &str,
    error: Option<&str>,
) -> Result<()> {
    if !store.watchdog_enabled() {
        return Ok(());
    }
    let key = format!("forge_rate_limited:{repository_id}");
    if outcome == "rate_limited" {
        let repo = store.get_repository(repository_id).await?;
        store
            .observe_watchdog_incident(
                "forge_rate_limited",
                &serde_json::json!({"type":"repository","id":repository_id,"label":repo.path}),
                &key,
                &serde_json::json!({"outcome":outcome,"error":error}),
            )
            .await?;
    } else if outcome == "ok" {
        store
            .close_watchdog_incidents(&key, "cause_ended", None)
            .await?;
    }
    Ok(())
}

pub(crate) async fn webhook_refused(store: &Store, repository_id: &str, status: u16) -> Result<()> {
    if !store.watchdog_enabled() {
        return Ok(());
    }
    let subject = match store.get_repository(repository_id).await {
        Ok(repo) => serde_json::json!({"type":"repository","id":repository_id,"label":repo.path}),
        Err(ariadne_store::StoreError::NotFound { .. }) => {
            serde_json::json!({"type":"daemon","id":"daemon","label":"daemon"})
        }
        Err(error) => return Err(error),
    };
    store
        .observe_watchdog_incident(
            "webhook_refused",
            &subject,
            &format!(
                "webhook_refused:{}",
                subject["id"].as_str().unwrap_or("daemon")
            ),
            &serde_json::json!({"status":status}),
        )
        .await?;
    Ok(())
}

pub(crate) fn incident_dto(
    row: ariadne_store::WatchdogIncident,
) -> ariadne_api::watchdog::IncidentDto {
    dto(row)
}

pub(crate) fn action_dto(row: ariadne_store::WatchdogAction) -> ariadne_api::watchdog::ActionDto {
    dto(row)
}

pub(crate) fn notes_dto(row: ariadne_store::WatchdogNotes) -> ariadne_api::watchdog::NotesDto {
    dto(row)
}

pub(crate) fn mute_dto(row: ariadne_store::WatchdogMute) -> ariadne_api::watchdog::MuteDto {
    dto(row)
}

/// A terminal watchdog outcome belongs to its launch, not a later console resume.
pub(crate) fn stopped(
    session: &ariadne_store::AgentSession,
    events: &[ariadne_store::AgentEvent],
) -> bool {
    events.iter().rev().any(|e| {
        matches!(
            e.kind.as_str(),
            "watchdog.given_up" | "watchdog_policy_violation"
        ) && serde_json::from_str::<serde_json::Value>(&e.payload)
            .ok()
            .is_some_and(|p| p["launch_id"] == serde_json::json!(session.launch_id))
    })
}
