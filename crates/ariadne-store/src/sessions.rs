//! Agent-session repository.

use ariadne_core::id::new_id;
use ariadne_core::{AttentionReason, Seat, SessionStatus};

use crate::query::Filtered;
use crate::{AgentPin, AgentSession, Change, Result, Store, StoreError, not_found, now};

/// [`SessionStatus::is_live`] in SQL, in the one place SQL has to know it.
pub(crate) const LIVE_STATUSES: &str = " AND status IN ('starting', 'running', 'idle')";

/// The clause naming the reasons a retired session can no longer be waiting
/// on ([`AttentionReason::is_prompt`]).
const PROMPTS_ONLY: &str = " AND attention_reason IN (?, ?)";

/// The clause naming the reasons an agent's own idle disproves — the silence
/// and the failed turn of [`Store::clear_attention_after_idle`].
const SILENCE_AND_ERROR: &str = " AND attention_reason IN (?, ?)";

/// The clause that leaves what a human is owed where it is: a raise an agent's
/// own detectors made does not land on a row carrying
/// [`AttentionReason::is_for_the_user`].
const NOT_OVER_THE_USER: &str = " AND (attention_reason IS NULL OR attention_reason <> ?)";

/// The most relay frames one write of
/// [`Store::delete_ended_relay_outputs`] takes, so that a large backlog never
/// holds the write connection for long.
const RELAY_CLEANUP_BATCH: i64 = 200;

#[derive(Debug, Clone)]
pub struct NewSession {
    pub goal_id: Option<String>,
    pub task_id: Option<String>,
    pub seat: Option<Seat>,
    /// The staffed agent this session runs; None for an orchestrator.
    pub task_agent_id: Option<String>,
    /// Model to launch with, `<agent>:<model>`.
    pub model: String,
    /// Effort to run that model at; None = whatever the agent runs it at.
    pub effort: Option<String>,
    pub worktree_path: Option<String>,
    /// The pull request a pull request session watches (pull-requests); None
    /// for every other session.
    pub pull_request_id: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct SessionFilter {
    pub goal_id: Option<String>,
    pub task_id: Option<String>,
    /// The sessions of this task and of each subtask below it.
    pub tree_id: Option<String>,
    pub pull_request_id: Option<String>,
    pub status: Option<SessionStatus>,
    /// Only sessions in a live status (starting/running/idle).
    pub live_only: bool,
    /// Only sessions currently flagged as needing attention.
    pub attention_only: bool,
}

impl SessionFilter {
    /// The session rows that the filter keeps. `table` is `agent_sessions`,
    /// with the index to read it by where the caller names one.
    pub(crate) fn rows_of(self, table: &str) -> Filtered {
        Filtered::new(table)
            .maybe(" AND goal_id = ?", self.goal_id)
            .maybe(" AND task_id = ?", self.task_id)
            .maybe(crate::subtasks::IN_TREE, self.tree_id)
            .maybe(" AND pull_request_id = ?", self.pull_request_id)
            .maybe(" AND status = ?", self.status.map(|s| s.as_str()))
            .flag(LIVE_STATUSES, self.live_only)
            .flag(" AND attention_reason IS NOT NULL", self.attention_only)
    }
}

/// A relay output and the daemon's processing checkpoint.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct RelayOutput {
    pub seq: i64,
    pub frame: String,
    pub processed: bool,
}

/// A daemon input retained until the relay accepts its sequence number.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct RelayInput {
    pub seq: i64,
    pub data: String,
}

impl Store {
    /// Read retained relay output in wire order for runtime reconstruction.
    pub async fn relay_outputs(&self, session: &str, launch: &str) -> Result<Vec<RelayOutput>> {
        Ok(sqlx::query_as("SELECT seq, frame, processed FROM relay_outputs WHERE session_id = ? AND launch_id = ? ORDER BY seq")
            .bind(session).bind(launch).fetch_all(self.r()).await?)
    }

    /// Keep a relay frame before acknowledging it on the socket.
    pub async fn save_relay_output(
        &self,
        session: &str,
        launch: &str,
        seq: i64,
        frame: &str,
    ) -> Result<bool> {
        sqlx::query("INSERT INTO relay_outputs (session_id, launch_id, seq, frame) VALUES (?, ?, ?, ?) ON CONFLICT DO NOTHING")
            .bind(session).bind(launch).bind(seq).bind(frame).execute(self.w()).await?;
        // No row: the frame was processed, and the end of its session took it.
        let processed = sqlx::query_scalar::<_, bool>("SELECT processed FROM relay_outputs WHERE session_id = ? AND launch_id = ? AND seq = ?")
            .bind(session).bind(launch).bind(seq).fetch_optional(self.r()).await?;
        Ok(processed == Some(false))
    }
    /// Restore output that the previous daemon stored but did not process.
    pub async fn pending_relay_outputs(&self, session: &str, launch: &str) -> Result<Vec<String>> {
        Ok(sqlx::query_scalar("SELECT frame FROM relay_outputs WHERE session_id = ? AND launch_id = ? AND processed = 0 ORDER BY seq")
            .bind(session).bind(launch).fetch_all(self.r()).await?)
    }
    /// Mark a frame processed only after its runtime effects are stored. The
    /// session can have ended meanwhile, its agent's last frames still being
    /// handled: no reconnect reads those, so the frame is deleted.
    pub async fn mark_relay_output_processed(
        &self,
        session: &str,
        launch: &str,
        seq: i64,
    ) -> Result<()> {
        let ended: Option<bool> = sqlx::query_scalar("UPDATE relay_outputs SET processed = 1 WHERE session_id = ? AND launch_id = ? AND seq = ? RETURNING (SELECT status IN ('exited', 'failed') FROM agent_sessions WHERE id = ?)")
            .bind(session).bind(launch).bind(seq).bind(session).fetch_optional(self.w()).await?;
        if ended == Some(true) {
            sqlx::query(
                "DELETE FROM relay_outputs WHERE session_id = ? AND launch_id = ? AND seq = ?",
            )
            .bind(session)
            .bind(launch)
            .bind(seq)
            .execute(self.w())
            .await?;
        }
        Ok(())
    }

    /// Delete the processed relay frames of every ended session, for the rows
    /// an earlier daemon left when it kept them. Each write takes a bounded
    /// batch, and asks again whether the session is still ended: one resumed
    /// meanwhile keeps the frames of its new launch.
    pub async fn delete_ended_relay_outputs(&self) -> Result<()> {
        let ended: Vec<String> = sqlx::query_scalar(
            "SELECT id FROM agent_sessions WHERE status IN ('exited', 'failed')
                AND EXISTS (SELECT 1 FROM relay_outputs WHERE session_id = agent_sessions.id AND processed = 1)",
        )
        .fetch_all(self.r())
        .await?;
        for session in ended {
            loop {
                let deleted = sqlx::query(
                    "DELETE FROM relay_outputs WHERE rowid IN (
                         SELECT o.rowid FROM relay_outputs o
                           JOIN agent_sessions s ON s.id = o.session_id
                          WHERE o.session_id = ? AND o.processed = 1
                                AND s.status IN ('exited', 'failed')
                          LIMIT ?)",
                )
                .bind(&session)
                .bind(RELAY_CLEANUP_BATCH)
                .execute(self.w())
                .await?
                .rows_affected();
                if deleted < RELAY_CLEANUP_BATCH as u64 {
                    break;
                }
            }
        }
        Ok(())
    }

    /// The delete a session's end makes, in the write that ends it, so that no
    /// reader sees an ended session with processed frames. A frame not yet
    /// processed goes when it is ([`Store::mark_relay_output_processed`]).
    async fn delete_processed_relay_outputs_in_tx(
        tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
        session: &str,
    ) -> Result<()> {
        sqlx::query("DELETE FROM relay_outputs WHERE session_id = ? AND processed = 1")
            .bind(session)
            .execute(&mut **tx)
            .await?;
        Ok(())
    }

    /// Persist input before attempting socket delivery.
    pub async fn enqueue_relay_input(
        &self,
        session: &str,
        launch: &str,
        data: &str,
    ) -> Result<i64> {
        Ok(sqlx::query_scalar("INSERT INTO relay_inputs (session_id, launch_id, seq, data) SELECT ?, ?, COALESCE(MAX(seq), 0) + 1, ? FROM relay_inputs WHERE session_id = ? AND launch_id = ? RETURNING seq")
            .bind(session).bind(launch).bind(data).bind(session).bind(launch).fetch_one(self.w()).await?)
    }
    /// Read inputs above the relay's durable acceptance number.
    pub async fn relay_inputs_after(
        &self,
        session: &str,
        launch: &str,
        seq: i64,
    ) -> Result<Vec<RelayInput>> {
        Ok(sqlx::query_as("SELECT seq, data FROM relay_inputs WHERE session_id = ? AND launch_id = ? AND seq > ? ORDER BY seq")
            .bind(session).bind(launch).bind(seq).fetch_all(self.r()).await?)
    }

    /// Record the location before a session process starts.
    pub async fn set_session_place(&self, id: &str, place: &str) -> Result<()> {
        self.write_session(
            id,
            sqlx::query("UPDATE agent_sessions SET place = ? WHERE id = ?")
                .bind(place)
                .bind(id),
        )
        .await
    }

    /// Move an existing conversation onto a new pin.
    pub async fn set_session_pin(&self, id: &str, pin: &AgentPin) -> Result<AgentSession> {
        self.write_session(
            id,
            sqlx::query("UPDATE agent_sessions SET model = ?, effort = ? WHERE id = ?")
                .bind(&pin.model)
                .bind(&pin.effort)
                .bind(id),
        )
        .await?;
        self.publish_session_update(id).await?;
        self.get_session(id).await
    }

    /// Create a session row before spawning; its id becomes ARIADNE_SESSION_ID.
    pub async fn create_session(&self, new: NewSession) -> Result<AgentSession> {
        self.insert_session(new, None).await
    }

    /// Create the session a switch starts in place of `switched_from`: a new
    /// row on the same seat, which names the row it replaced.
    pub async fn create_switched_session(
        &self,
        new: NewSession,
        switched_from: &str,
    ) -> Result<AgentSession> {
        self.insert_session(new, Some(switched_from))
            .await
            .map_err(|e| match e {
                StoreError::Db(sqlx::Error::Database(ref db)) if db.is_unique_violation() => {
                    StoreError::Conflict(format!("session {switched_from} is already switched"))
                }
                other => other,
            })
    }

    /// The session a switch started in place of `id`, if one did.
    pub async fn switched_successor(&self, id: &str) -> Result<Option<AgentSession>> {
        Ok(
            sqlx::query_as("SELECT * FROM agent_sessions WHERE switched_from = ?")
                .bind(id)
                .fetch_optional(self.r())
                .await?,
        )
    }

    async fn insert_session(
        &self,
        new: NewSession,
        switched_from: Option<&str>,
    ) -> Result<AgentSession> {
        let mut tx = self.w().begin().await?;
        let session = Self::insert_session_in_tx(&mut tx, new, switched_from).await?;
        tx.commit().await?;
        self.publish(Change::SessionCreated(session.clone()));
        Ok(session)
    }

    /// Insert a session row. The caller announces it once it is committed.
    pub(crate) async fn insert_session_in_tx(
        tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
        new: NewSession,
        switched_from: Option<&str>,
    ) -> Result<AgentSession> {
        let id = new_id();
        sqlx::query(
            "INSERT INTO agent_sessions (id, goal_id, task_id, seat, task_agent_id, model,
                                         effort, worktree_path, status, created_at,
                                         switched_from, pull_request_id)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, 'starting', ?, ?, ?)",
        )
        .bind(&id)
        .bind(&new.goal_id)
        .bind(&new.task_id)
        .bind(new.seat.map(|seat| seat.as_str()))
        .bind(&new.task_agent_id)
        .bind(&new.model)
        .bind(&new.effort)
        .bind(&new.worktree_path)
        .bind(now())
        .bind(switched_from)
        .bind(&new.pull_request_id)
        .execute(&mut **tx)
        .await?;
        Self::fetch_by_in_tx(tx, "session", "agent_sessions", &id).await
    }

    pub async fn get_session(&self, id: &str) -> Result<AgentSession> {
        self.fetch_by("session", "agent_sessions", "id", id).await
    }

    pub async fn list_sessions(&self, filter: SessionFilter) -> Result<Vec<AgentSession>> {
        let rows = filter.rows_of("agent_sessions");
        rows.fetch(self, " ORDER BY id", &[]).await
    }

    /// Move a session to `status`, but only while it is still live, only
    /// while it is not already there, and only while `launch` — the one the
    /// caller decided `status` from — is still the row's own. All three read
    /// off the row this write touches, not off whatever the caller read
    /// earlier.
    ///
    /// An event can still be ingesting — its own status decided from the row
    /// it started on — after the session it names has been killed, or
    /// relaunched out from under it: a superseded check made at the top of
    /// that ingestion is itself a moment old by the time this write runs, so
    /// it rides in the `UPDATE` too, the way [`Store::set_session_attention`]'s
    /// guards do. `launch: None` believes the row regardless, matching
    /// `ingest_event`'s own superseded check: an event that names no launch,
    /// or a row never launched, have neither to compare. A write the guard
    /// withholds is not an error — the session exists, the status just does
    /// not move.
    pub async fn set_session_status_if_live(
        &self,
        id: &str,
        status: SessionStatus,
        launch: Option<&str>,
    ) -> Result<()> {
        let ended_at = match status {
            SessionStatus::Exited | SessionStatus::Failed => Some(now()),
            _ => None,
        };
        let mut tx = self.w().begin().await?;
        let n = sqlx::query(sqlx::AssertSqlSafe(format!(
            "UPDATE agent_sessions SET status = ?, ended_at = COALESCE(?, ended_at)
              WHERE id = ? AND status <> ?{LIVE_STATUSES}
                    AND (? IS NULL OR launch_id IS NULL OR launch_id = ?)"
        )))
        .bind(status.as_str())
        .bind(ended_at)
        .bind(id)
        .bind(status.as_str())
        .bind(launch)
        .bind(launch)
        .execute(&mut *tx)
        .await?
        .rows_affected();
        if n > 0 && !status.is_live() {
            Self::delete_processed_relay_outputs_in_tx(&mut tx, id).await?;
        }
        tx.commit().await?;
        if n == 0 {
            // Withheld, or no such session: only the second is an error.
            return self.get_session(id).await.map(|_| ());
        }
        if !status.is_live() {
            let prompts = [
                AttentionReason::WaitingPermission.as_str(),
                AttentionReason::WaitingInput.as_str(),
            ];
            let cleared = self.clear_attention(id, PROMPTS_ONLY, &prompts).await?;
            self.announce_clear(id, cleared).await?;
        }
        self.publish_session_update(id).await
    }

    /// Move a session to a new lifecycle status, unconditionally: the caller
    /// is deciding the session's fate outright (killing it, restarting it),
    /// not reacting to a report that could have arrived after the row moved
    /// on. [`Store::set_session_status_if_live`] is for the latter.
    ///
    /// Retiring one takes any prompt-style attention down with it: a session
    /// that has ended has no agent left to answer, and a flag left
    /// behind that way asks the user to go and reply to nobody. The reasons a
    /// session ends *carrying* — an error, a disconnect, a stall — are meant
    /// to outlive it and are left alone.
    ///
    /// Answers the row as this write left it, read in the same transaction:
    /// a write that lands right after it — a resume that starts the session
    /// again — cannot change what the caller is told it ended (metrics).
    pub async fn set_session_status(
        &self,
        id: &str,
        status: SessionStatus,
    ) -> Result<AgentSession> {
        let ended_at = match status {
            SessionStatus::Exited | SessionStatus::Failed => Some(now()),
            _ => None,
        };
        let mut tx = self.w().begin().await?;
        let _before: AgentSession =
            Self::fetch_by_in_tx(&mut tx, "session", "agent_sessions", id).await?;
        let n = sqlx::query(
            "UPDATE agent_sessions SET status = ?, ended_at = COALESCE(?, ended_at) WHERE id = ?",
        )
        .bind(status.as_str())
        .bind(ended_at)
        .bind(id)
        .execute(&mut *tx)
        .await?
        .rows_affected();
        if n == 0 {
            return Err(not_found("session", id));
        }
        if !status.is_live() {
            // Its own statement before the announcement, so what watchers are
            // handed is the session with the flag already gone.
            sqlx::query(sqlx::AssertSqlSafe(format!(
                "UPDATE agent_sessions
                    SET attention_reason = NULL, attention_since = NULL
                  WHERE id = ? AND attention_reason IS NOT NULL{PROMPTS_ONLY}"
            )))
            .bind(id)
            .bind(AttentionReason::WaitingPermission.as_str())
            .bind(AttentionReason::WaitingInput.as_str())
            .execute(&mut *tx)
            .await?;
            Self::delete_processed_relay_outputs_in_tx(&mut tx, id).await?;
        }
        let session: AgentSession =
            Self::fetch_by_in_tx(&mut tx, "session", "agent_sessions", id).await?;
        tx.commit().await?;
        self.publish(Change::SessionUpdated(session.clone()));
        Ok(session)
    }

    /// Flag a session as needing the user's attention.
    ///
    /// Re-raising the reason already stored is a no-op, `attention_since`
    /// included: a detector that keeps seeing the same permission prompt must
    /// not keep resetting how long the agent has been stuck on it.
    ///
    /// A prompt-style reason additionally only lands on a session that is
    /// still live, and a reason an agent raised for itself does not land on a
    /// row already flagged for the user: `waiting_user` says a person owes
    /// this task something — a request that is theirs to merge — and a
    /// permission dialog, a disconnect or a stall
    /// neither settles that nor is more use to whoever reads the strip. The
    /// agent's flag comes back on its own the moment the user's is taken
    /// down, since every detector behind it runs again.
    ///
    /// Both guards ride in the `UPDATE` rather than being asked first: the
    /// caller's view of the row is always a moment old, and a permission
    /// event ingested as the session is retired must not write the dialog
    /// back onto the row the retirement just cleaned. A withheld raise is not
    /// an error — the session exists, the flag just means nothing there.
    pub async fn set_session_attention(&self, id: &str, reason: AttentionReason) -> Result<()> {
        let while_live = match reason.is_prompt() {
            true => LIVE_STATUSES,
            false => "",
        };
        let over_the_user = match reason.is_for_the_user() {
            true => "",
            false => NOT_OVER_THE_USER,
        };
        let mut q = sqlx::query(sqlx::AssertSqlSafe(format!(
            "UPDATE agent_sessions
                SET attention_reason = ?, attention_since = ?
              WHERE id = ? AND (attention_reason IS NULL OR attention_reason <> ?)
                    {over_the_user}{while_live}"
        )))
        .bind(reason.as_str())
        .bind(now())
        .bind(id)
        .bind(reason.as_str());
        if !over_the_user.is_empty() {
            q = q.bind(AttentionReason::WaitingUser.as_str());
        }
        let n = q.execute(self.w()).await?.rows_affected();
        // A write that changed nothing: the session is gone, it already
        // carries this reason, it is flagged for the user instead, or it has
        // ended and cannot be waiting on a dialog. Only the first of those is
        // an error.
        self.announce_attention(id, n).await
    }

    /// The clear an agent's own event makes: every reason but the one raised
    /// for the user.
    ///
    /// An agent that is working again says so by working — but `waiting_user`
    /// was never its flag, and the agent getting on with something else is
    /// not the user having merged the request. It stays up until the user
    /// acts, or until the sweep's
    /// [`Store::clear_session_attention`] drops it like any other.
    pub async fn clear_agent_attention(&self, id: &str) -> Result<()> {
        let cleared = self
            .clear_attention(
                id,
                " AND attention_reason <> ?",
                &[AttentionReason::WaitingUser.as_str()],
            )
            .await?;
        self.announce_clear(id, cleared).await
    }

    /// The clear a session reporting itself idle makes: the two reasons its
    /// own report has just disproved, and no others.
    ///
    /// `stalled` says the agent stopped reporting, and an agent that reported
    /// anything at all is not silent. `agent_error` says a turn failed, and a
    /// turn that ends on idle rather than on another error has recovered — the
    /// session is back at its prompt, which is where the next instruction is
    /// taken.
    ///
    /// Everything else stands. Going idle is exactly when a permission prompt
    /// is up, so the prompt reasons survive it, and
    /// `waiting_user` was never the agent's to take down — see
    /// [`Store::clear_agent_attention`], which is the clear a session going
    /// back to *work* makes instead.
    pub async fn clear_attention_after_idle(&self, id: &str) -> Result<()> {
        let reasons = [
            AttentionReason::Stalled.as_str(),
            AttentionReason::AgentError.as_str(),
        ];
        let cleared = self
            .clear_attention(id, SILENCE_AND_ERROR, &reasons)
            .await?;
        self.announce_clear(id, cleared).await
    }

    /// Drop any attention flag from a session (the agent moved on).
    pub async fn clear_session_attention(&self, id: &str) -> Result<()> {
        let cleared = self.clear_attention(id, "", &[]).await?;
        self.announce_clear(id, cleared).await
    }

    /// Take the attention flag down, narrowed by `and`: the caller's clause
    /// says which reasons its clear is allowed to take with it. Answers the
    /// row it took the flag from, or none for a session with nothing up.
    async fn clear_attention(
        &self,
        id: &str,
        and: &str,
        reasons: &[&str],
    ) -> Result<Option<AgentSession>> {
        let mut tx = self.w().begin().await?;
        let before = sqlx::query_as("SELECT * FROM agent_sessions WHERE id = ?")
            .bind(id)
            .fetch_optional(&mut *tx)
            .await?;
        let mut q = sqlx::query(sqlx::AssertSqlSafe(format!(
            "UPDATE agent_sessions
                SET attention_reason = NULL, attention_since = NULL
              WHERE id = ? AND attention_reason IS NOT NULL{and}"
        )))
        .bind(id);
        for reason in reasons {
            q = q.bind(*reason);
        }
        let changed = q.execute(&mut *tx).await?.rows_affected();
        tx.commit().await?;
        Ok((changed == 1).then_some(before).flatten())
    }

    /// Record and announce a clear that changed a row. A no-op still asks the
    /// old announcer to distinguish an unknown session from an unflagged one.
    async fn announce_clear(&self, id: &str, cleared: Option<AgentSession>) -> Result<()> {
        let Some(cleared) = cleared else {
            return self.announce_attention(id, 0).await;
        };
        if cleared.attention_reason.is_none() || cleared.attention_since.is_none() {
            return Ok(());
        }
        self.sync_task_stall(id).await?;
        self.publish_session_update(id).await?;
        Ok(())
    }

    /// Put a finished session back into its pre-spawn state so it can be
    /// relaunched under its own id: resuming a conversation in a fresh agent
    /// process keeps the one row — same id, same console log — instead of leaving a
    /// sibling behind for every review it sat through. `worktree_path`
    /// overwrites the stored one when given, since the relaunch is what
    /// decides it.
    ///
    /// Whatever the session needed the user for is dropped too: a relaunch is
    /// the recovery, so an agent put back on its feet does not carry the
    /// reason its previous run ended into a run that has not gone wrong.
    ///
    /// The row moves past the launch it had, in this same write. The agent of
    /// that launch can still report — one still up under the row until the
    /// relaunch takes it down, or one killed a moment ago and going through
    /// its exit — and from here on its reports name a launch the row has
    /// already moved past, so none of them moves a row that is starting again
    /// (`ingest_event`'s superseded check). The launch that follows overwrites
    /// this one with its own, real id; until it does, the id written here
    /// belongs to no process and matches none of theirs.
    pub async fn restart_session(
        &self,
        id: &str,
        worktree_path: Option<&str>,
    ) -> Result<AgentSession> {
        let mut tx = self.w().begin().await?;
        let _before: AgentSession =
            Self::fetch_by_in_tx(&mut tx, "session", "agent_sessions", id).await?;
        sqlx::query(
            "UPDATE agent_sessions
                SET status = 'starting', ended_at = NULL, last_activity_at = ?,
                    attention_reason = NULL, attention_since = NULL,
                    worktree_path = COALESCE(?, worktree_path), launch_id = ?
              WHERE id = ?",
        )
        .bind(now())
        .bind(worktree_path)
        .bind(new_id())
        .bind(id)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        self.sync_task_stall(id).await?;
        let session = self.get_session(id).await?;
        self.publish(Change::SessionUpdated(session.clone()));
        Ok(session)
    }

    /// Record the agent-internal id (claude session uuid / codex thread id /
    /// opencode session id) once known.
    pub async fn set_session_internal_id(&self, id: &str, internal: &str) -> Result<()> {
        self.write_session(
            id,
            sqlx::query("UPDATE agent_sessions SET internal_session_id = ? WHERE id = ?")
                .bind(internal)
                .bind(id),
        )
        .await?;
        self.publish_session_update(id).await
    }

    /// Name the launch this session is about to make, before the process
    /// exists to report anything.
    ///
    /// Written on the way into every launch rather than on the way out,
    /// because what it settles is which of two processes the row belongs to:
    /// a relaunch kills one agent and starts another under the same session
    /// id, and between the kill and the new process the old one can still
    /// report its end. From this write on, that report names a launch the
    /// row has moved past — see [`Store::mark_session_launched`] for the
    /// stamp that follows once the process is up.
    pub async fn set_session_launch(&self, id: &str, launch_id: &str) -> Result<()> {
        // The place of the launch among the session's: its usage can come after
        // that of the launch that follows it (http-api-event-stream-and-usage).
        sqlx::query(
            "INSERT OR IGNORE INTO session_launches (session_id, launch_id)
             SELECT id, ? FROM agent_sessions WHERE id = ?",
        )
        .bind(launch_id)
        .bind(id)
        .execute(self.w())
        .await?;
        self.write_session(
            id,
            sqlx::query("UPDATE agent_sessions SET launch_id = ? WHERE id = ?")
                .bind(launch_id)
                .bind(id),
        )
        .await?;
        self.publish_session_update(id).await
    }

    /// Stamp the moment this session's agent process was started. Every
    /// launch overwrites it, resumes included: what a watcher asks of the
    /// column is whether *this* run has got going.
    pub async fn mark_session_launched(&self, id: &str) -> Result<()> {
        self.write_session(
            id,
            sqlx::query("UPDATE agent_sessions SET launched_at = ? WHERE id = ?")
                .bind(now())
                .bind(id),
        )
        .await?;
        self.publish_session_update(id).await
    }

    pub async fn touch_session(&self, id: &str) -> Result<()> {
        let n = sqlx::query("UPDATE agent_sessions SET last_activity_at = ? WHERE id = ?")
            .bind(now())
            .bind(id)
            .execute(self.w())
            .await?
            .rows_affected();
        if n == 0 {
            return Ok(());
        }
        self.publish_session_update(id).await
    }

    /// Keep the latest context window position an ACP agent reports. A report
    /// from a launch that the session has replaced cannot overwrite its newer
    /// agent's position.
    pub async fn set_session_context_window(
        &self,
        id: &str,
        launch_id: &str,
        used: i64,
        size: i64,
    ) -> Result<()> {
        let n = sqlx::query(
            "UPDATE agent_sessions SET context_used = ?, context_size = ?
              WHERE id = ? AND launch_id = ?",
        )
        .bind(used)
        .bind(size)
        .bind(id)
        .bind(launch_id)
        .execute(self.w())
        .await?
        .rows_affected();
        if n == 0 {
            return self.get_session(id).await.map(|_| ());
        }
        self.publish_session_update(id).await
    }

    /// One write against a session row, refusing an id that names none.
    async fn write_session<'q>(
        &self,
        id: &str,
        query: sqlx::query::Query<'q, sqlx::Sqlite, sqlx::sqlite::SqliteArguments>,
    ) -> Result<()> {
        match query.execute(self.w()).await?.rows_affected() {
            0 => Err(not_found("session", id)),
            _ => Ok(()),
        }
    }

    /// Announce an attention write and the task stall it may have moved with
    /// it. A write that matched no row still has to answer for the session:
    /// it may simply not exist.
    async fn announce_attention(&self, id: &str, changed: u64) -> Result<()> {
        if changed == 0 {
            self.get_session(id).await?;
            return Ok(());
        }
        self.sync_task_stall(id).await?;
        self.publish_session_update(id).await
    }

    pub(crate) async fn publish_session_update(&self, id: &str) -> Result<()> {
        let session = self.get_session(id).await?;
        self.publish(Change::SessionUpdated(session));
        Ok(())
    }
}
