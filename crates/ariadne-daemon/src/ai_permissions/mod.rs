//! The AI permission model, the decision model of an AI gateway that the
//! `ai` permission mode answers with (022).
//!
//! The settings are one row of the store: the switch, the two thresholds,
//! and the gateway (042) and model to ask. Where the row selects neither, the
//! default decision model answers. A decision reads the rows alone; only the
//! status asks the gateway what it lists.

pub(crate) mod decide;
pub(crate) mod derive;
pub(crate) mod operations;

use std::sync::{Arc, Mutex};

use ariadne_api::permissions::{
    AiModelInUseDto, AiModelSource, AiPermissionsState, AiPermissionsStatusDto,
};
use ariadne_store::{AiPermissionSettings, Store, StoreError, StoredAiGateway};

use crate::bus::EventBus;
use crate::timeouts::Timeouts;

/// What the `ai` permission mode needs to answer a request: a model that is
/// on, and the gateway to ask it on.
pub(crate) struct AiPermissionsLive {
    pub(crate) gateway: StoredAiGateway,
    /// The id of the model on the gateway.
    pub(crate) model: String,
    /// Danger at or below this value is allowed, 0 to 1.
    pub(crate) allow_threshold: f64,
    /// Danger at or above this value is denied, 0 to 1.
    pub(crate) deny_threshold: f64,
}

/// The daemon's model: its settings, and the one diagnosis that shares it.
#[derive(Clone)]
pub struct AiPermissions {
    store: Store,
    events: EventBus,
    timeouts: Timeouts,
    /// Held by a change from its read of the row to its write.
    changes: Arc<tokio::sync::Mutex<()>>,
    /// The one advisory failure-diagnosis request now reaching this model,
    /// if any (024, `crate::failure_diagnosis`). A permission decision
    /// aborts it before it asks the same model itself, so a diagnosis never
    /// delays a decision an agent's turn is blocked on.
    diagnosis_request: Arc<Mutex<Option<tokio::task::AbortHandle>>>,
}

impl AiPermissions {
    /// The AI permission model of a daemon, reading its settings from `store`
    /// and publishing on `events`.
    pub fn new(store: Store, events: EventBus, timeouts: Timeouts) -> Self {
        Self {
            store,
            events,
            timeouts,
            changes: Arc::default(),
            diagnosis_request: Arc::default(),
        }
    }

    /// The turn of one change of the settings. A change checks the row it read
    /// against the gateway, so no other change may write the row meanwhile.
    pub(crate) async fn change(&self) -> tokio::sync::MutexGuard<'_, ()> {
        self.changes.lock().await
    }

    /// The model to ask with the own selection `gateway` and `model`: that
    /// selection, or the default decision model where both are absent. `None`
    /// where there is no whole pair.
    async fn in_use(
        &self,
        gateway: Option<&str>,
        model: Option<&str>,
    ) -> Result<Option<AiModelInUseDto>, StoreError> {
        let (pair, source) = match (gateway, model) {
            (Some(gateway), Some(model)) => (
                Some((gateway.to_string(), model.to_string())),
                AiModelSource::Own,
            ),
            (None, None) => (
                self.store.default_decision_model().await?,
                AiModelSource::Default,
            ),
            _ => (None, AiModelSource::Own),
        };
        Ok(pair.map(|(gateway, model)| AiModelInUseDto {
            gateway,
            model,
            source,
        }))
    }

    /// The settings, and whether the gateway lists the model now.
    pub(crate) async fn status(&self) -> Result<AiPermissionsStatusDto, StoreError> {
        let row = self.store.ai_permission_settings().await?;
        let unavailable_reason = match row.enabled {
            true => {
                self.unavailable(row.gateway.as_deref(), row.model.as_deref())
                    .await?
            }
            false => None,
        };
        self.status_of(row, unavailable_reason).await
    }

    async fn status_of(
        &self,
        row: AiPermissionSettings,
        unavailable_reason: Option<String>,
    ) -> Result<AiPermissionsStatusDto, StoreError> {
        let in_use = self
            .in_use(row.gateway.as_deref(), row.model.as_deref())
            .await?;
        Ok(status_dto(row, in_use, unavailable_reason))
    }

    /// Why the model in use with the own selection `gateway` and `model`
    /// cannot answer, or `None` where the gateway lists it as a decision
    /// model. Asks the gateway, for no longer than
    /// `Timeouts::ai_gateway_models`.
    pub(crate) async fn unavailable(
        &self,
        gateway: Option<&str>,
        model: Option<&str>,
    ) -> Result<Option<String>, StoreError> {
        let in_use = self.in_use(gateway, model).await?;
        let name = in_use
            .as_ref()
            .map(|used| used.gateway.as_str())
            .or(gateway);
        let Some(name) = name else {
            return Ok(Some(match model {
                Some(_) => "no AI gateway is selected".into(),
                None => "no model is selected".into(),
            }));
        };
        let gateway = match self.store.get_ai_gateway(name).await {
            Ok(gateway) => gateway,
            Err(StoreError::NotFound { .. }) => {
                return Ok(Some(format!("AI gateway {name} does not exist")));
            }
            Err(error) => return Err(error),
        };
        let Some(model) = in_use.as_ref().map(|used| used.model.as_str()) else {
            return Ok(Some("no model is selected".into()));
        };
        let listed =
            match crate::ai_gateways::models(&gateway, self.timeouts.ai_gateway_models).await {
                Ok(listed) => listed,
                Err(error) => return Ok(Some(format!("AI gateway {name}: {error}"))),
            };
        Ok(match listed.iter().find(|listed| listed.id == model) {
            None => Some(format!("AI gateway {name} does not list the model {model}")),
            Some(listed) if !listed.decision => Some(format!(
                "the model {model} of AI gateway {name} is not a decision model"
            )),
            Some(_) => None,
        })
    }

    /// What the `ai` permission mode needs, or `None` where the model cannot
    /// answer: it is off, or there is no model to ask or its gateway is gone.
    /// Reads the store alone; a gateway that does not answer shows in the
    /// decision itself.
    pub(crate) async fn live(&self) -> Option<AiPermissionsLive> {
        let row = self.store.ai_permission_settings().await.ok()?;
        if !row.enabled {
            return None;
        }
        let in_use = self
            .in_use(row.gateway.as_deref(), row.model.as_deref())
            .await
            .ok()??;
        Some(AiPermissionsLive {
            gateway: self.store.get_ai_gateway(&in_use.gateway).await.ok()?,
            model: in_use.model,
            allow_threshold: row.allow_threshold,
            deny_threshold: row.deny_threshold,
        })
    }

    /// The maximum time one model scoring request may take.
    pub(crate) fn decision_timeout(&self) -> std::time::Duration {
        self.timeouts.ai_permissions_decision
    }

    /// Hand over the advisory diagnosis request now reaching this model, so
    /// a permission decision about to ask it too can abort it first
    /// (`preempt_diagnosis`). Replaces whatever was registered before —
    /// ending that one is not this call's business, since at most one
    /// diagnosis ever runs at a time.
    pub(crate) fn register_diagnosis_request(&self, handle: tokio::task::AbortHandle) {
        *self
            .diagnosis_request
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(handle);
    }

    /// Forget a diagnosis request that ended on its own, so a decision that
    /// preempts later never aborts an unrelated task that happens to reuse
    /// the slot.
    pub(crate) fn clear_diagnosis_request(&self) {
        *self
            .diagnosis_request
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = None;
    }

    /// Abort a diagnosis request reaching this model right now, so a
    /// permission decision needing the same model never waits behind it —
    /// the one answer a running agent turn is blocked on. A no-op where
    /// none is in flight, or where it already ended on its own.
    pub(crate) fn preempt_diagnosis(&self) {
        if let Some(handle) = self
            .diagnosis_request
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .take()
        {
            handle.abort();
        }
    }

    /// Publish `row` as the status a change left, and answer it.
    pub(crate) async fn announce(
        &self,
        row: AiPermissionSettings,
        unavailable_reason: Option<String>,
    ) -> Result<AiPermissionsStatusDto, StoreError> {
        let status = self.status_of(row, unavailable_reason).await?;
        self.events.ai_permissions_updated(status.clone());
        Ok(status)
    }

    /// Publish the status again after a change of the default decision model,
    /// where the settings select nothing of their own.
    pub(crate) async fn default_changed(&self) -> Result<(), StoreError> {
        let _change = self.change().await;
        let row = self.store.ai_permission_settings().await?;
        if row.gateway.is_none() && row.model.is_none() {
            let status = self.status().await?;
            self.events.ai_permissions_updated(status);
        }
        Ok(())
    }
}

fn status_dto(
    row: AiPermissionSettings,
    in_use: Option<AiModelInUseDto>,
    unavailable_reason: Option<String>,
) -> AiPermissionsStatusDto {
    // A model that is off has no reason to give.
    let unavailable_reason = unavailable_reason.filter(|_| row.enabled);
    AiPermissionsStatusDto {
        enabled: row.enabled,
        allow_threshold: row.allow_threshold,
        deny_threshold: row.deny_threshold,
        gateway: row.gateway,
        model: row.model,
        in_use,
        state: match (row.enabled, &unavailable_reason) {
            (false, _) => AiPermissionsState::Disabled,
            (true, None) => AiPermissionsState::Ready,
            (true, Some(_)) => AiPermissionsState::Unavailable,
        },
        unavailable_reason,
    }
}
