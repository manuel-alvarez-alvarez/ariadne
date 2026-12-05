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

    /// Hosts with an unreachable task or stale source reference, including preexisting state.
    pub async fn watchdog_unreachable_hosts(&self) -> Result<Vec<String>> {
        Ok(sqlx::query_scalar("SELECT host FROM tasks WHERE host_unreachable=1 UNION SELECT host FROM source_task_references WHERE stale=1")
            .fetch_all(self.r()).await?)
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
        let mut closed = Vec::<WatchdogIncident>::new();
        if kind == "log" {
            let muted: bool =
                sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM watchdog_mutes WHERE location=?)")
                    .bind(subject["id"].as_str().unwrap_or_default())
                    .fetch_one(&mut *tx)
                    .await?;
            if muted {
                return Ok(None);
            }
            closed = sqlx::query_as("UPDATE watchdog_incidents SET state='closed',closed_at=?,close_reason='cause_ended' WHERE kind='log' AND state != 'closed' AND julianday(COALESCE(told_at,with_user_at),'+1 hour') <= julianday(?) RETURNING *")
                .bind(crate::now()).bind(crate::now()).fetch_all(&mut *tx).await?;
        }
        let at = crate::now();
        let id = ariadne_core::id::new_id();
        let minutes = if kind == "permission" { 2 } else { 10 };
        let deadline = (chrono::Utc::now() + chrono::Duration::minutes(minutes))
            .to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
        let row: WatchdogIncident = sqlx::query_as("INSERT INTO watchdog_incidents(id,kind,subject,fold_key,first_seen_at,last_seen_at,evidence,deadline_at) VALUES(?,?,?,?,?,?,?,?) ON CONFLICT(fold_key) WHERE state != 'closed' DO UPDATE SET count=count+1,last_seen_at=excluded.last_seen_at,evidence=excluded.evidence RETURNING *")
            .bind(id).bind(kind).bind(subject.to_string()).bind(fold_key).bind(&at).bind(&at).bind(evidence.to_string()).bind(deadline).fetch_one(&mut *tx).await?;
        tx.commit().await?;
        for row in closed {
            self.publish_watchdog_incident(row);
        }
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
        // A cause that ends with nothing open takes no writer, so the paths
        // that close on every success never wait on another write.
        let open: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM watchdog_incidents WHERE fold_key=? AND state != 'closed')",
        )
        .bind(fold_key)
        .fetch_one(self.r())
        .await?;
        if !open {
            return Ok(false);
        }
        let rows: Vec<WatchdogIncident> = sqlx::query_as("UPDATE watchdog_incidents SET state='closed',closed_at=?,close_reason=?,answered_by=? WHERE fold_key=? AND state != 'closed' AND (? != 'switched_off' OR NOT EXISTS(SELECT 1 FROM watchdog_settings WHERE id=1 AND enabled=1)) RETURNING *")
            .bind(crate::now()).bind(reason).bind(answered_by).bind(fold_key).bind(reason).fetch_all(self.w()).await?;
        let changed = !rows.is_empty();
        for row in rows {
            self.publish_watchdog_incident(row);
        }
        Ok(changed)
    }

    /// Close each row that is not closed as `switched_off`, while the switch
    /// is still off (042 rule 37). The one statement reads the setting and
    /// closes the rows, so a caller that read the switch earlier closes no
    /// row of a switch the user turned on since. Answers the closed rows.
    pub async fn close_switched_off_watchdog_incidents(&self) -> Result<Vec<WatchdogIncident>> {
        // Nothing open takes no writer: each pass with the switch off asks.
        let open: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM watchdog_incidents WHERE state != 'closed')",
        )
        .fetch_one(self.r())
        .await?;
        if !open {
            return Ok(Vec::new());
        }
        let rows: Vec<WatchdogIncident> = sqlx::query_as("UPDATE watchdog_incidents SET state='closed',closed_at=?,close_reason='switched_off' WHERE state != 'closed' AND NOT EXISTS(SELECT 1 FROM watchdog_settings WHERE id=1 AND enabled AND model IS NOT NULL) RETURNING *")
            .bind(crate::now()).fetch_all(self.w()).await?;
        for row in &rows {
            self.publish_watchdog_incident(row.clone());
        }
        Ok(rows)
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
        let row:Option<WatchdogIncident>=sqlx::query_as("UPDATE watchdog_incidents SET disposition=?,summary=?,required_action=?,state=CASE WHEN ? IN ('raised','backstop') THEN 'with_user' ELSE state END,with_user_at=CASE WHEN ? IN ('raised','backstop') THEN ? ELSE with_user_at END WHERE id=? AND disposition IS NULL AND state != 'closed' RETURNING *")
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

    /// Find a recorded location, preferring its generic log incident.
    pub async fn watchdog_location_kind(&self, location: &str) -> Result<Option<String>> {
        Ok(sqlx::query_scalar("SELECT kind FROM watchdog_incidents WHERE json_extract(subject,'$.id')=? ORDER BY kind='log' DESC LIMIT 1")
            .bind(location).fetch_optional(self.r()).await?)
    }

    pub async fn mute_watchdog_location(
        &self,
        location: &str,
        reason: &str,
    ) -> Result<WatchdogMute> {
        let mut tx = self.w().begin().await?;
        let row=sqlx::query_as("INSERT INTO watchdog_mutes(id,location,reason,created_at) VALUES(?,?,?,?) ON CONFLICT(location) DO NOTHING RETURNING *")
            .bind(ariadne_core::id::new_id()).bind(location).bind(reason).bind(crate::now()).fetch_optional(&mut *tx).await?
            .ok_or_else(|| crate::StoreError::Conflict("The location is already muted.".into()))?;
        let closed: Vec<WatchdogIncident> = sqlx::query_as("UPDATE watchdog_incidents SET state='closed',closed_at=?,close_reason='muted' WHERE kind='log' AND json_extract(subject,'$.id')=? AND state != 'closed' RETURNING *")
            .bind(crate::now()).bind(location).fetch_all(&mut *tx).await?;
        tx.commit().await?;
        for incident in closed {
            self.publish_watchdog_incident(incident);
        }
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
        let rows: Vec<WatchdogIncident>=sqlx::query_as("UPDATE watchdog_incidents SET state='closed',closed_at=?,close_reason='cause_ended' WHERE state != 'closed' AND kind IN ('webhook_refused','api_internal_error') AND last_seen_at <= ? RETURNING *")
            .bind(crate::now()).bind(cutoff).fetch_all(self.w()).await?;
        for row in rows {
            self.publish_watchdog_incident(row);
        }
        self.backstop_watchdog_incidents().await?;
        self.close_expired_watchdog_logs().await?;
        Ok(())
    }
}

impl Store {
    /// Reserve a durable action slot before its side effect. SQLite serializes competing claims.
    /// The returned refusal already has its audit row.
    pub async fn reserve_watchdog_action(
        &self,
        row: &WatchdogAction,
        subject_key: &str,
        limit: i64,
        window_start: Option<&str>,
    ) -> Result<Option<String>> {
        let mut tx = self.w().begin().await?;
        // Take the writer lock before reading either the progress or the count.
        sqlx::query(
            "INSERT INTO watchdog_progress(subject,version) VALUES(?,0) ON CONFLICT DO NOTHING",
        )
        .bind(subject_key)
        .execute(&mut *tx)
        .await?;
        let progress: i64 =
            sqlx::query_scalar("SELECT version FROM watchdog_progress WHERE subject=?")
                .bind(subject_key)
                .fetch_one(&mut *tx)
                .await?;
        let used: i64 = sqlx::query_scalar("SELECT count(*) FROM watchdog_action_slots s JOIN watchdog_actions a ON a.id=s.action_id WHERE s.action=? AND s.subject=? AND ((? IS NULL AND s.progress=?) OR (? IS NOT NULL AND a.at>?)) AND (s.pending=1 OR a.outcome='done')")
            .bind(&row.action).bind(subject_key).bind(window_start).bind(progress).bind(window_start).bind(window_start).fetch_one(&mut *tx).await?;
        let period = if window_start.is_some() {
            "in the last hour."
        } else {
            "since its last progress."
        };
        let refusal = (used >= limit).then(|| {
            format!(
                "The watchdog used {limit} of {limit} {} calls on {subject_key} {period}",
                row.action
            )
        });
        sqlx::query("INSERT INTO watchdog_actions(id,incident_id,action,subject,arguments,outcome,reason,at) VALUES(?,?,?,?,?,'refused',?,?)")
            .bind(&row.id).bind(&row.incident_id).bind(&row.action).bind(row.subject.to_string()).bind(row.arguments.to_string())
            .bind(refusal.as_deref().unwrap_or("The action did not finish.")).bind(&row.at).execute(&mut *tx).await?;
        if refusal.is_none() {
            sqlx::query("INSERT INTO watchdog_action_slots(action_id,action,subject,progress) VALUES(?,?,?,?)")
                .bind(&row.id).bind(&row.action).bind(subject_key).bind(progress).execute(&mut *tx).await?;
        }
        tx.commit().await?;
        Ok(refusal)
    }

    /// Finish the one reserved audit row. A refusal frees its slot.
    pub async fn finish_watchdog_action(&self, id: &str, refusal: Option<&str>) -> Result<()> {
        let mut tx = self.w().begin().await?;
        sqlx::query("UPDATE watchdog_actions SET outcome=?,reason=? WHERE id=?")
            .bind(if refusal.is_some() { "refused" } else { "done" })
            .bind(refusal)
            .bind(id)
            .execute(&mut *tx)
            .await?;
        sqlx::query("UPDATE watchdog_action_slots SET pending=0 WHERE action_id=?")
            .bind(id)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(())
    }

    /// Mark only rows whose complete prompt reached the agent.
    pub async fn tell_watchdog_incidents(&self, ids: &[String]) -> Result<()> {
        let mut tx = self.w().begin().await?;
        let mut rows = Vec::new();
        for id in ids {
            let row: Option<WatchdogIncident> = sqlx::query_as("UPDATE watchdog_incidents SET state=CASE WHEN state='open' THEN 'told' ELSE state END,told_at=? WHERE id=? AND told_at IS NULL AND (state='open' OR kind='log') RETURNING *")
                .bind(crate::now()).bind(id).fetch_optional(&mut *tx).await?;
            if let Some(row) = &row
                && row.kind == "log"
            {
                sqlx::query("INSERT INTO watchdog_log_delivery(location,incident_id,pending,blocked_until) VALUES(?,?,0,strftime('%Y-%m-%dT%H:%M:%fZ',?,'+1 hour')) ON CONFLICT(location) DO UPDATE SET incident_id=excluded.incident_id,claim_id=NULL,pending=0,blocked_until=excluded.blocked_until")
                    .bind(row.subject["id"].as_str().unwrap_or_default()).bind(id).bind(&row.told_at).execute(&mut *tx).await?;
            }
            rows.extend(row);
        }
        tx.commit().await?;
        for row in rows {
            self.publish_watchdog_incident(row);
        }
        Ok(())
    }
}

impl Store {
    /// Count an agent report, excluding daemon prompts and transcript replays at the caller.
    pub async fn report_watchdog_progress(&self, session_id: &str) -> Result<()> {
        // A report before the first action needs no epoch. Only existing budgets can reset.
        sqlx::query("UPDATE watchdog_progress SET version=version+1 WHERE subject='session:' || ? OR subject IN (SELECT 'task:' || s.task_id FROM agent_sessions s JOIN tasks t ON t.id=s.task_id JOIN task_agents a ON a.id=s.task_agent_id WHERE s.id=? AND a.step IS t.step)")
            .bind(session_id).bind(session_id).execute(self.w()).await?;
        Ok(())
    }
}

impl Store {
    /// Keep the selected question owner across reconnects and relay replay.
    /// The attempt token it returns names this write. The write keeps the
    /// confirmed owner it replaces, if any, for a restore.
    pub async fn route_watchdog_question(&self, id: &str, session_id: &str) -> Result<String> {
        let attempt = ariadne_core::id::new_id();
        let row: Option<WatchdogIncident> = sqlx::query_as(concat!("UPDATE watchdog_incidents SET state='told',evidence=json_set(evidence,'$.route_prior_state',CASE WHEN ", "json_extract(evidence,'$.route_confirmed') IS NOT NULL AND json_extract(evidence,'$.route_confirmed')=json_extract(evidence,'$.route_attempt')", " THEN 'told' ELSE COALESCE(json_extract(evidence,'$.route_prior_state'),state) END,'$.route_prior',CASE WHEN ", "json_extract(evidence,'$.route_confirmed') IS NOT NULL AND json_extract(evidence,'$.route_confirmed')=json_extract(evidence,'$.route_attempt')", " THEN json_extract(evidence,'$.routed_to') END,'$.route_prior_attempt',CASE WHEN ", "json_extract(evidence,'$.route_confirmed') IS NOT NULL AND json_extract(evidence,'$.route_confirmed')=json_extract(evidence,'$.route_attempt')", " THEN json_extract(evidence,'$.route_attempt') END,'$.routed_to',?,'$.route_attempt',?) WHERE id=? AND kind='question' AND disposition IS NULL AND state != 'closed' RETURNING *"))
            .bind(session_id).bind(&attempt).bind(id).fetch_optional(self.w()).await?;
        let row = row.ok_or_else(|| {
            crate::StoreError::Conflict("The question already has a decision.".into())
        })?;
        self.publish_watchdog_incident(row);
        Ok(attempt)
    }

    /// Mark a route as delivered, so a later failed route may restore it.
    pub async fn confirm_watchdog_question_route(&self, id: &str, attempt: &str) -> Result<()> {
        sqlx::query("UPDATE watchdog_incidents SET evidence=json_set(evidence,'$.route_confirmed',?) WHERE id=? AND kind='question' AND json_extract(evidence,'$.route_attempt')=?")
            .bind(attempt).bind(id).bind(attempt).execute(self.w()).await?;
        Ok(())
    }

    /// Undo a route whose send failed, only while it is still the last write.
    /// The question returns to the confirmed owner it replaced, or to none.
    pub async fn restore_watchdog_question_route(&self, id: &str, attempt: &str) -> Result<()> {
        let row: Option<WatchdogIncident> = sqlx::query_as("UPDATE watchdog_incidents SET state=COALESCE(json_extract(evidence,'$.route_prior_state'),state),evidence=CASE WHEN json_extract(evidence,'$.route_prior') IS NULL THEN json_remove(evidence,'$.routed_to','$.route_attempt','$.route_confirmed','$.route_prior','$.route_prior_attempt','$.route_prior_state') ELSE json_set(evidence,'$.routed_to',json_extract(evidence,'$.route_prior'),'$.route_attempt',json_extract(evidence,'$.route_prior_attempt')) END WHERE id=? AND kind='question' AND disposition IS NULL AND state != 'closed' AND json_extract(evidence,'$.route_attempt')=? RETURNING *")
            .bind(id).bind(attempt).fetch_optional(self.w()).await?;
        if let Some(row) = row {
            self.publish_watchdog_incident(row);
        }
        Ok(())
    }
}

impl Store {
    /// Persist an answer before delivery so a replay can finish the same decision.
    pub async fn answer_watchdog_incident(
        &self,
        id: &str,
        answer: &serde_json::Value,
        preserve_disposition: bool,
    ) -> Result<()> {
        let row: Option<WatchdogIncident> = sqlx::query_as("UPDATE watchdog_incidents SET disposition=COALESCE(disposition,'answered'),evidence=json_set(evidence,'$.answer',json(?)) WHERE id=? AND (? OR disposition IS NULL) AND json_extract(evidence,'$.answer') IS NULL AND state != 'closed' RETURNING *")
            .bind(answer.to_string()).bind(id).bind(preserve_disposition).fetch_optional(self.w()).await?;
        let row = row.ok_or_else(|| {
            crate::StoreError::Conflict("The incident already has a decision.".into())
        })?;
        self.publish_watchdog_incident(row);
        Ok(())
    }
}

impl Store {
    /// Reserve all locations under an attempt identifier created before awaiting this call.
    /// A refusal reserves nothing. Cancellation releases only this attempt's claims.
    pub async fn claim_watchdog_delivery(&self, ids: &[String], claim_id: &str) -> Result<bool> {
        let mut tx = self.w().begin().await?;
        // Take SQLite's writer lock before reading, including across pool handles.
        sqlx::query("UPDATE watchdog_settings SET enabled=enabled WHERE id=1")
            .execute(&mut *tx)
            .await?;
        for id in ids {
            let row: Option<WatchdogIncident> =
                sqlx::query_as("SELECT * FROM watchdog_incidents WHERE id=?")
                    .bind(id)
                    .fetch_optional(&mut *tx)
                    .await?;
            let Some(row) = row else {
                return Ok(false);
            };
            if row.kind != "log" {
                continue;
            }
            if row.state != "open" {
                return Ok(false);
            }
            let location = row.subject["id"].as_str().unwrap_or_default();
            let claimed = sqlx::query("INSERT INTO watchdog_log_delivery(location,incident_id,claim_id,pending,blocked_until) VALUES(?,?,?,1,strftime('%Y-%m-%dT%H:%M:%fZ','now','+1 hour')) ON CONFLICT(location) DO UPDATE SET incident_id=excluded.incident_id,claim_id=excluded.claim_id,pending=1,blocked_until=excluded.blocked_until WHERE pending=0 AND blocked_until <= strftime('%Y-%m-%dT%H:%M:%fZ','now')")
                .bind(location).bind(id).bind(claim_id).execute(&mut *tx).await?.rows_affected();
            if claimed == 0 {
                return Ok(false);
            }
        }
        tx.commit().await?;
        Ok(true)
    }

    /// Free this attempt's claims when its prompt did not complete transmission.
    pub async fn release_watchdog_delivery(&self, ids: &[String], claim_id: &str) -> Result<()> {
        for id in ids {
            sqlx::query("DELETE FROM watchdog_log_delivery WHERE incident_id=? AND pending=1 AND claim_id=?")
                .bind(id)
                .bind(claim_id)
                .execute(self.w())
                .await?;
        }
        Ok(())
    }

    /// Start an hour hold for submissions whose outcome the previous process lost.
    pub async fn recover_watchdog_delivery(&self) -> Result<()> {
        sqlx::query("UPDATE watchdog_log_delivery SET pending=0,claim_id=NULL,blocked_until=strftime('%Y-%m-%dT%H:%M:%fZ','now','+1 hour') WHERE pending=1")
            .execute(self.w()).await?;
        Ok(())
    }

    /// Hide held locations before constructing a delivery batch.
    pub async fn watchdog_delivery_ready(&self, id: &str) -> Result<bool> {
        Ok(sqlx::query_scalar("SELECT NOT EXISTS(SELECT 1 FROM watchdog_log_delivery d JOIN watchdog_incidents i ON json_extract(i.subject,'$.id')=d.location WHERE i.id=? AND i.kind='log' AND (d.pending=1 OR d.blocked_until > strftime('%Y-%m-%dT%H:%M:%fZ','now')))")
            .bind(id).fetch_one(self.r()).await?)
    }

    /// End expired generic rows, including rows raised without delivery.
    pub async fn close_expired_watchdog_logs(&self) -> Result<()> {
        let rows: Vec<WatchdogIncident> = sqlx::query_as("UPDATE watchdog_incidents SET state='closed',closed_at=?,close_reason='cause_ended' WHERE kind='log' AND state != 'closed' AND julianday(COALESCE(told_at,with_user_at),'+1 hour') <= julianday(?) RETURNING *")
            .bind(crate::now()).bind(crate::now()).fetch_all(self.w()).await?;
        for row in rows {
            self.publish_watchdog_incident(row);
        }
        Ok(())
    }
}

#[cfg(test)]
mod generic_log_tests {
    use super::*;
    use serde_json::json;

    #[tokio::test]
    async fn log_closure_uses_delivery_or_undelivered_user_raise_time() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path().join("expiry.db")).await.unwrap();
        store
            .update_watchdog_setting(Some(true), Some("stub:model"), None)
            .await
            .unwrap();
        for (location, told, raised, expected) in [
            (
                "late",
                Some("2999-01-01T00:00:00.000Z"),
                Some("2000-01-01T00:00:00.000Z"),
                "told",
            ),
            (
                "delivered",
                Some("2000-01-01T00:00:00.000Z"),
                None,
                "closed",
            ),
            ("raised", None, Some("2000-01-01T00:00:00.000Z"), "closed"),
        ] {
            let row = store
                .observe_watchdog_incident(
                    "log",
                    &json!({"type":"location","id":location}),
                    location,
                    &json!({}),
                )
                .await
                .unwrap()
                .unwrap();
            sqlx::query(
                "UPDATE watchdog_incidents SET state=?,told_at=?,with_user_at=?,last_seen_at='2000-01-01T00:00:00.000Z' WHERE id=?",
            )
            .bind(if told.is_some() { "told" } else { "with_user" })
            .bind(told)
            .bind(raised)
            .bind(&row.id)
            .execute(store.w())
            .await
            .unwrap();
            store.maintain_watchdog_incidents().await.unwrap();
            assert_eq!(
                store.watchdog_incident(&row.id).await.unwrap().state,
                expected
            );
            let repeat = store
                .observe_watchdog_incident("log", &row.subject, location, &json!({}))
                .await
                .unwrap()
                .unwrap();
            if expected == "closed" {
                assert_ne!(repeat.id, row.id);
            } else {
                assert_eq!(repeat.id, row.id);
            }
        }
    }

    #[tokio::test]
    async fn an_expired_location_hold_allows_a_new_claim() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path().join("hold.db")).await.unwrap();
        store
            .update_watchdog_setting(Some(true), Some("stub:model"), None)
            .await
            .unwrap();
        let row = store
            .observe_watchdog_incident(
                "log",
                &json!({"type":"location","id":"hold"}),
                "hold",
                &json!({}),
            )
            .await
            .unwrap()
            .unwrap();
        let ids = vec![row.id];
        assert!(
            store
                .claim_watchdog_delivery(&ids, "attempt")
                .await
                .unwrap()
        );
        store.recover_watchdog_delivery().await.unwrap();
        assert!(
            !store
                .claim_watchdog_delivery(&ids, "attempt")
                .await
                .unwrap()
        );
        sqlx::query("UPDATE watchdog_log_delivery SET blocked_until='2000-01-01T00:00:00.000Z'")
            .execute(store.w())
            .await
            .unwrap();
        assert!(
            store
                .claim_watchdog_delivery(&ids, "attempt")
                .await
                .unwrap()
        );
    }
}

#[cfg(test)]
mod switch_off_cleanup_tests {
    use super::*;

    #[tokio::test]
    async fn stale_switch_off_cleanup_preserves_incidents_observed_after_enable() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path().join("switch.db")).await.unwrap();
        store
            .update_watchdog_setting(Some(true), Some("stub:model"), None)
            .await
            .unwrap();
        let row = store
            .observe_watchdog_incident(
                "log",
                &serde_json::json!({"type":"location","id":"new"}),
                "log:new",
                &serde_json::json!({}),
            )
            .await
            .unwrap()
            .unwrap();
        store
            .close_watchdog_incidents(&row.fold_key, "switched_off", None)
            .await
            .unwrap();
        assert_eq!(
            store.watchdog_incident(&row.id).await.unwrap().state,
            "open"
        );
        store
            .update_watchdog_setting(Some(false), None, None)
            .await
            .unwrap();
        store
            .close_watchdog_incidents(&row.fold_key, "switched_off", None)
            .await
            .unwrap();
        assert_eq!(
            store
                .watchdog_incident(&row.id)
                .await
                .unwrap()
                .close_reason
                .as_deref(),
            Some("switched_off")
        );
    }
}

#[cfg(test)]
mod delivery_release_tests {
    use super::*;

    #[tokio::test]
    async fn a_refused_delivery_cannot_release_another_attempts_claim() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path().join("owners.db")).await.unwrap();
        store
            .update_watchdog_setting(Some(true), Some("stub:model"), None)
            .await
            .unwrap();
        let row = store
            .observe_watchdog_incident(
                "log",
                &serde_json::json!({"type":"location","id":"shared"}),
                "log:shared",
                &serde_json::json!({}),
            )
            .await
            .unwrap()
            .unwrap();
        let ids = vec![row.id.clone()];
        assert!(store.claim_watchdog_delivery(&ids, "winner").await.unwrap());
        assert!(!store.claim_watchdog_delivery(&ids, "loser").await.unwrap());
        // The losing driver is cancelled while returning its claim result.
        store
            .release_watchdog_delivery(&ids, "loser")
            .await
            .unwrap();
        assert!(!store.watchdog_delivery_ready(&row.id).await.unwrap());
    }
}
