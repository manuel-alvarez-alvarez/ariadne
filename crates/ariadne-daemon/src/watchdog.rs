//! Watchdog records shared by the routes and producers.
use ariadne_api::watchdog::WatchdogDto;
use ariadne_store::{Result, Store};
pub(crate) fn dto<T: serde::Serialize, R: serde::de::DeserializeOwned>(row: T) -> R {
    serde_json::from_value(serde_json::to_value(row).expect("record serializes"))
        .expect("watchdog contracts agree")
}
pub(crate) async fn setting(store: &Store) -> Result<WatchdogDto> {
    let row: ariadne_store::WatchdogSetting = store.watchdog_setting().await?;
    let count = store.watchdog_incidents(None, None, i64::MAX).await?.len() as i64;
    Ok(WatchdogDto {
        enabled: row.enabled,
        model: row.model,
        effort: row.effort,
        state: if row.enabled { "starting" } else { "off" }.into(),
        session_id: None,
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
