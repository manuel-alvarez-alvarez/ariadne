//! The per-daemon watchdog setting and incident records (042).
use crate::{Result, Store};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct WatchdogSetting {
    pub enabled: bool,
    pub model: Option<String>,
    pub effort: Option<String>,
}

impl Store {
    /// The local switch, cached at open and refreshed by each setting read or update.
    pub fn watchdog_enabled(&self) -> bool {
        self.watchdog_enabled
            .load(std::sync::atomic::Ordering::Acquire)
    }

    /// Whether a task or a source reference still cannot reach this host.
    pub async fn watchdog_host_unreachable(&self, host: &str) -> Result<bool> {
        Ok(sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM tasks WHERE host=? AND host_unreachable=1 UNION ALL SELECT 1 FROM source_task_references WHERE host=? AND stale=1)")
            .bind(host).bind(host).fetch_one(self.r()).await?)
    }

    /// Keep detector failures outside SQLite so a failed write can reach the user.
    pub fn watchdog_incident_code_error(&self, error: Option<String>) {
        if error.is_some()
            && !self
                .watchdog_enabled
                .load(std::sync::atomic::Ordering::Acquire)
        {
            return;
        }
        let changed = {
            let mut last = self.watchdog_incident_error.lock().unwrap();
            let changed = last.as_ref().map(|(_, text)| text) != error.as_ref();
            if changed {
                *last = error.map(|text| (crate::now(), text));
            }
            changed
        };
        if changed {
            self.publish(crate::Change::AttentionChanged);
        }
    }

    /// The last detector failure, including when SQLite cannot answer.
    pub fn watchdog_incident_code_failure(&self) -> Option<(String, String)> {
        self.watchdog_incident_error.lock().unwrap().clone()
    }

    /// Publish a change of the daemon-owned watchdog session.
    pub fn notify_watchdog_updated(&self) {
        self.publish(crate::Change::WatchdogUpdated);
    }

    /// Serialize launches, resumes and switches of the daemon-owned seat.
    pub async fn lock_watchdog_session(&self) -> tokio::sync::MutexGuard<'_, ()> {
        self.watchdog_session_order.lock().await
    }

    /// Serialize the read, catalog validation and update across daemon clients.
    pub async fn lock_watchdog_setting(&self) -> tokio::sync::MutexGuard<'_, ()> {
        self.watchdog_setting_order.lock().await
    }

    fn publish_watchdog_incident(&self, row: WatchdogIncident) {
        let attention =
            row.state == "with_user" || (row.state == "closed" && row.with_user_at.is_some());
        self.publish(crate::Change::WatchdogIncident(row));
        if attention {
            self.publish(crate::Change::AttentionChanged);
        }
    }

    pub async fn watchdog_setting(&self) -> Result<WatchdogSetting> {
        let setting: WatchdogSetting =
            sqlx::query_as("SELECT enabled, model, effort FROM watchdog_settings WHERE id = 1")
                .fetch_one(self.r())
                .await?;
        self.watchdog_enabled
            .store(setting.enabled, std::sync::atomic::Ordering::Release);
        Ok(setting)
    }

    /// Change only the fields supplied by the caller.
    pub async fn update_watchdog_setting(
        &self,
        enabled: Option<bool>,
        model: Option<&str>,
        effort: Option<Option<&str>>,
    ) -> Result<WatchdogSetting> {
        sqlx::query("UPDATE watchdog_settings SET enabled = COALESCE(?, enabled), model = COALESCE(?, model), effort = CASE WHEN ? THEN ? ELSE effort END WHERE id = 1")
            .bind(enabled).bind(model).bind(effort.is_some()).bind(effort.flatten()).execute(self.w()).await?;
        if enabled == Some(false) {
            self.watchdog_incident_code_error(None);
        }
        self.publish(crate::Change::WatchdogUpdated);
        self.watchdog_setting().await
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct WatchdogIncident {
    pub id: String,
    pub kind: String,
    #[sqlx(json)]
    pub subject: serde_json::Value,
    pub fold_key: String,
    pub count: i64,
    pub first_seen_at: String,
    pub last_seen_at: String,
    #[sqlx(json)]
    pub evidence: serde_json::Value,
    pub state: String,
    pub disposition: Option<String>,
    pub deadline_at: String,
    pub told_at: Option<String>,
    pub with_user_at: Option<String>,
    pub closed_at: Option<String>,
    pub close_reason: Option<String>,
    pub answered_by: Option<String>,
    pub summary: Option<String>,
    pub required_action: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct WatchdogAction {
    pub id: String,
    pub incident_id: Option<String>,
    pub action: String,
    #[sqlx(json)]
    pub subject: serde_json::Value,
    #[sqlx(json)]
    pub arguments: serde_json::Value,
    pub outcome: String,
    pub reason: Option<String>,
    pub at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct WatchdogNotes {
    pub body: String,
    pub updated_at: String,
    pub updated_by: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct WatchdogMute {
    pub id: String,
    pub location: String,
    pub reason: String,
    pub created_at: String,
}

impl Store {
    /// Record one observation. The write transaction checks the switch and folds atomically.
    pub async fn observe_watchdog_incident(
        &self,
        kind: &str,
        subject: &serde_json::Value,
        fold_key: &str,
        evidence: &serde_json::Value,
    ) -> Result<Option<WatchdogIncident>> {
        let result = self
            .observe_watchdog_incident_inner(kind, subject, fold_key, evidence)
            .await;
        if !matches!(result, Ok(None)) {
            self.watchdog_incident_code_error(result.as_ref().err().map(ToString::to_string));
        }
        result
    }

    async fn observe_watchdog_incident_inner(
        &self,
        kind: &str,
        subject: &serde_json::Value,
        fold_key: &str,
        evidence: &serde_json::Value,
    ) -> Result<Option<WatchdogIncident>> {
        let mut tx = self.w().begin().await?;
        let enabled: bool = sqlx::query_scalar("SELECT enabled FROM watchdog_settings WHERE id=1")
            .fetch_one(&mut *tx)
            .await?;
        self.watchdog_enabled
            .store(enabled, std::sync::atomic::Ordering::Release);
        if !enabled {
            return Ok(None);
        }
        let at = crate::now();
        let id = ariadne_core::id::new_id();
        let minutes = if kind == "permission" { 2 } else { 10 };
        let deadline = (chrono::Utc::now() + chrono::Duration::minutes(minutes))
            .to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
        let row: WatchdogIncident = sqlx::query_as("INSERT INTO watchdog_incidents(id,kind,subject,fold_key,first_seen_at,last_seen_at,evidence,deadline_at) VALUES(?,?,?,?,?,?,?,?) ON CONFLICT(fold_key) WHERE state != 'closed' DO UPDATE SET count=count+1,last_seen_at=excluded.last_seen_at,evidence=excluded.evidence RETURNING *")
            .bind(id).bind(kind).bind(subject.to_string()).bind(fold_key).bind(&at).bind(&at).bind(evidence.to_string()).bind(deadline).fetch_one(&mut *tx).await?;
        tx.commit().await?;
        if row.count == 1 {
            self.publish_watchdog_incident(row.clone());
        } else {
            self.publish(crate::Change::WatchdogFold(kind.into()));
        }
        Ok(Some(row))
    }

    pub async fn watchdog_incident(&self, id: &str) -> Result<WatchdogIncident> {
        sqlx::query_as("SELECT * FROM watchdog_incidents WHERE id=?")
            .bind(id)
            .fetch_optional(self.r())
            .await?
            .ok_or_else(|| crate::not_found("watchdog incident", id))
    }

    pub async fn watchdog_incidents(
        &self,
        state: Option<&str>,
        kind: Option<&str>,
        limit: i64,
    ) -> Result<Vec<WatchdogIncident>> {
        Ok(sqlx::query_as("SELECT * FROM watchdog_incidents WHERE ((? IS NULL AND state != 'closed') OR state=? OR ?='all') AND (? IS NULL OR kind=?) ORDER BY first_seen_at DESC,id DESC LIMIT ?")
            .bind(state).bind(state).bind(state).bind(kind).bind(kind).bind(limit).fetch_all(self.r()).await?)
    }

    pub async fn close_watchdog_incidents(
        &self,
        fold_key: &str,
        reason: &str,
        answered_by: Option<&str>,
    ) -> Result<()> {
        let result = self
            .close_watchdog_incidents_inner(fold_key, reason, answered_by)
            .await;
        if !matches!(result, Ok(false)) {
            self.watchdog_incident_code_error(result.as_ref().err().map(ToString::to_string));
        }
        result.map(|_| ())
    }

    async fn close_watchdog_incidents_inner(
        &self,
        fold_key: &str,
        reason: &str,
        answered_by: Option<&str>,
    ) -> Result<bool> {
        let rows: Vec<WatchdogIncident> = sqlx::query_as("UPDATE watchdog_incidents SET state='closed',closed_at=?,close_reason=?,answered_by=? WHERE fold_key=? AND state != 'closed' RETURNING *")
            .bind(crate::now()).bind(reason).bind(answered_by).bind(fold_key).fetch_all(self.w()).await?;
        let changed = !rows.is_empty();
        for row in rows {
            self.publish_watchdog_incident(row);
        }
        Ok(changed)
    }

    pub async fn watchdog_notes(&self) -> Result<WatchdogNotes> {
        Ok(
            sqlx::query_as("SELECT body,updated_at,updated_by FROM watchdog_notes WHERE id=1")
                .fetch_one(self.r())
                .await?,
        )
    }

    pub async fn write_watchdog_notes(
        &self,
        body: &str,
        updated_by: &str,
    ) -> Result<WatchdogNotes> {
        if body.len() > 32768 {
            return Err(crate::StoreError::Invalid(
                "watchdog notes exceed 32 KiB".into(),
            ));
        }
        let row = sqlx::query_as("UPDATE watchdog_notes SET body=?,updated_at=?,updated_by=? WHERE id=1 RETURNING body,updated_at,updated_by")
            .bind(body).bind(crate::now()).bind(updated_by).fetch_one(self.w()).await?;
        self.publish(crate::Change::WatchdogNotesUpdated);
        Ok(row)
    }

    pub async fn watchdog_mutes(&self) -> Result<Vec<WatchdogMute>> {
        Ok(
            sqlx::query_as("SELECT * FROM watchdog_mutes ORDER BY created_at DESC,id DESC")
                .fetch_all(self.r())
                .await?,
        )
    }

    pub async fn clear_watchdog_mute(&self, id: &str) -> Result<()> {
        let result = sqlx::query("DELETE FROM watchdog_mutes WHERE id=?")
            .bind(id)
            .execute(self.w())
            .await?;
        if result.rows_affected() == 0 {
            return Err(crate::not_found("watchdog mute", id));
        }
        self.publish(crate::Change::WatchdogMutesUpdated);
        Ok(())
    }

    pub async fn watchdog_actions(&self, incident_id: &str) -> Result<Vec<WatchdogAction>> {
        Ok(
            sqlx::query_as("SELECT * FROM watchdog_actions WHERE incident_id=? ORDER BY at,id")
                .bind(incident_id)
                .fetch_all(self.r())
                .await?,
        )
    }

    /// Advance expired incidents independently of the watchdog session.
    pub async fn backstop_watchdog_incidents(&self) -> Result<Vec<WatchdogIncident>> {
        let at = crate::now();
        let rows: Vec<WatchdogIncident>=sqlx::query_as("UPDATE watchdog_incidents SET state='with_user',disposition='backstop',with_user_at=? WHERE state != 'closed' AND disposition IS NULL AND deadline_at <= ? RETURNING *")
            .bind(&at).bind(&at).fetch_all(self.w()).await?;
        for row in &rows {
            self.publish_watchdog_incident(row.clone());
        }
        Ok(rows)
    }
}

impl Store {
    /// Keep the first decision. A disposition does not close its incident.
    pub async fn decide_watchdog_incident(
        &self,
        id: &str,
        disposition: &str,
        summary: Option<&str>,
        required_action: Option<&str>,
    ) -> Result<WatchdogIncident> {
        let at = crate::now();
        let row:Option<WatchdogIncident>=sqlx::query_as("UPDATE watchdog_incidents SET disposition=?,summary=?,required_action=?,state=CASE WHEN ?='raised' THEN 'with_user' ELSE state END,with_user_at=CASE WHEN ?='raised' THEN ? ELSE with_user_at END WHERE id=? AND disposition IS NULL AND state != 'closed' RETURNING *")
            .bind(disposition).bind(summary).bind(required_action).bind(disposition).bind(disposition).bind(at).bind(id).fetch_optional(self.w()).await?;
        let row = row.ok_or_else(|| {
            crate::StoreError::Conflict("The incident already has a decision or is closed.".into())
        })?;
        self.publish_watchdog_incident(row.clone());
        Ok(row)
    }

    pub async fn record_watchdog_action(&self, action: WatchdogAction) -> Result<()> {
        sqlx::query("INSERT INTO watchdog_actions(id,incident_id,action,subject,arguments,outcome,reason,at) VALUES(?,?,?,?,?,?,?,?)")
            .bind(action.id).bind(&action.incident_id).bind(action.action).bind(action.subject.to_string()).bind(action.arguments.to_string()).bind(action.outcome).bind(action.reason).bind(action.at).execute(self.w()).await?;
        Ok(())
    }

    pub async fn mute_watchdog_location(
        &self,
        location: &str,
        reason: &str,
    ) -> Result<WatchdogMute> {
        let row=sqlx::query_as("INSERT INTO watchdog_mutes(id,location,reason,created_at) VALUES(?,?,?,?) ON CONFLICT(location) DO UPDATE SET reason=excluded.reason RETURNING *")
            .bind(ariadne_core::id::new_id()).bind(location).bind(reason).bind(crate::now()).fetch_one(self.w()).await?;
        self.publish(crate::Change::WatchdogMutesUpdated);
        Ok(row)
    }

    /// Run from the daemon's periodic maintenance pass.
    pub async fn maintain_watchdog_incidents(&self) -> Result<()> {
        let cutoff = (chrono::Utc::now() - chrono::Duration::days(30))
            .to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
        sqlx::query("DELETE FROM watchdog_incidents WHERE state='closed' AND closed_at <= ?")
            .bind(cutoff)
            .execute(self.w())
            .await?;
        let cutoff = (chrono::Utc::now() - chrono::Duration::hours(1))
            .to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
        let rows: Vec<WatchdogIncident>=sqlx::query_as("UPDATE watchdog_incidents SET state='closed',closed_at=?,close_reason='cause_ended' WHERE state != 'closed' AND kind IN ('webhook_refused','api_internal_error','log') AND last_seen_at <= ? RETURNING *")
            .bind(crate::now()).bind(cutoff).fetch_all(self.w()).await?;
        for row in rows {
            self.publish_watchdog_incident(row);
        }
        self.backstop_watchdog_incidents().await?;
        Ok(())
    }
}
