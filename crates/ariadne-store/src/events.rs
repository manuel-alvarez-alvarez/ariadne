//! Agent-event repository: what the ACP runtime reports each agent doing.
//!
//! These rows are most of a database that has run for months — 342 MB of
//! payload over 81,425 rows on the author's — so a payload is stored packed
//! and unpacked again here, and nowhere else: an [`AgentEvent`] carries the
//! JSON its reporter sent, whatever the row under it holds.

use std::io::{Read, Write};

use ariadne_core::id::new_id;
use flate2::Compression;
use flate2::read::DeflateDecoder;
use flate2::write::DeflateEncoder;
use sqlx::Row;
use sqlx::sqlite::SqliteRow;

use crate::{AgentEvent, Change, Result, Store, now};

/// Deflate, which is what a payload packs under: 4.26x over 5,000 real
/// payloads, for 46 µs on the 4.2 KB average one. A row names its codec, so a
/// later build can pack a new row under another one and still read this one.
const DEFLATE: &str = "deflate";
/// The payload as it was reported. What a payload deflate cannot shrink —
/// anything short enough that the stream's own header costs more than it
/// saves — is stored as it came, so a row is never bigger for being packed.
const PLAIN: &str = "none";

/// The payload as it is stored, and the codec that names it. Deflate where
/// deflate is smaller, the text itself where it is not.
fn pack(payload: &str) -> (Vec<u8>, &'static str) {
    let mut encoder = DeflateEncoder::new(Vec::new(), Compression::default());
    // Writing into a `Vec` cannot fail, so neither can the encoder over one.
    encoder
        .write_all(payload.as_bytes())
        .expect("deflate a Vec");
    let packed = encoder.finish().expect("finish a Vec");
    if packed.len() < payload.len() {
        (packed, DEFLATE)
    } else {
        (payload.as_bytes().to_vec(), PLAIN)
    }
}

/// The payload a row holds, read back. A codec this build does not know, a
/// stream it cannot inflate and bytes that are not UTF-8 are all one thing:
/// a row this build cannot read, reported where the column is read.
fn unpack(stored: Vec<u8>, codec: &str) -> sqlx::Result<String> {
    let bytes = match codec {
        DEFLATE => {
            let mut out = Vec::new();
            DeflateDecoder::new(&stored[..])
                .read_to_end(&mut out)
                .map_err(undecodable)?;
            out
        }
        PLAIN => stored,
        other => return Err(undecodable(format!("unknown payload codec {other:?}"))),
    };
    String::from_utf8(bytes).map_err(undecodable)
}

fn undecodable(source: impl Into<Box<dyn std::error::Error + Send + Sync>>) -> sqlx::Error {
    sqlx::Error::ColumnDecode {
        index: "payload".into(),
        source: source.into(),
    }
}

/// Every read of an event goes through here, so every read unpacks.
impl sqlx::FromRow<'_, SqliteRow> for AgentEvent {
    fn from_row(row: &SqliteRow) -> sqlx::Result<Self> {
        let stored: Vec<u8> = row.try_get("payload")?;
        let codec: String = row.try_get("payload_codec")?;
        Ok(Self {
            id: row.try_get("id")?,
            session_id: row.try_get("session_id")?,
            task_id: row.try_get("task_id")?,
            kind: row.try_get("kind")?,
            payload: unpack(stored, &codec)?,
            created_at: row.try_get("created_at")?,
        })
    }
}

#[derive(Debug, Clone)]
pub struct NewAgentEvent {
    pub session_id: Option<String>,
    pub task_id: Option<String>,
    pub kind: String,
    pub payload: serde_json::Value,
}

/// Which end of the recorded events a page is taken from.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum EventOrder {
    /// Forward from the oldest, which is what a sweep with `after` walks.
    #[default]
    Asc,
    /// Back from the newest, which is what a snapshot of the recent past
    /// wants.
    Desc,
}

#[derive(Debug, Clone, Default)]
pub struct EventFilter {
    pub session_id: Option<String>,
    pub task_id: Option<String>,
    /// The events of this task and of each subtask below it.
    pub tree_id: Option<String>,
    /// The goal an event belongs to, through its session or through its task.
    pub goal_id: Option<String>,
    /// Only events with an id above this one.
    pub after: Option<String>,
    /// Only events with an id below this one, which is how a descending page
    /// walks further back.
    pub before: Option<String>,
    pub order: EventOrder,
    pub limit: i64,
}

/// An event without its payload: what a trajectory read walks a whole turn
/// by (trajectory), reading no payload.
#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct EventHead {
    pub id: String,
    pub kind: String,
    /// The subagent the event is about, or none for the session's own lane.
    pub lane: Option<String>,
    /// The facts as JSON (`ariadne_core::event_facts::EventFacts`).
    pub facts: String,
    pub created_at: String,
}

/// The lane and the facts columns of an event.
fn facts_columns(kind: &str, payload: &serde_json::Value) -> (Option<String>, String) {
    let facts = ariadne_core::event_facts::facts_of(kind, payload);
    (
        ariadne_core::event_facts::lane_of(kind, payload),
        serde_json::to_string(&facts).expect("facts serialize"),
    )
}

/// How many rows one batch of [`Store::fill_event_facts`] reads: one
/// transaction of about five megabytes of payload, short enough that a fill
/// stopped halfway loses no more than one batch.
const FILL_BATCH: i64 = 500;

/// The name of the facts fill in `store_fills`.
const FACTS_FILL: &str = "agent_event_facts";

/// What `create_event` runs, whole: one statement, which is what keeps the
/// lock over it short.
const CREATE_EVENT: &str =
    "INSERT INTO agent_events (id, session_id, task_id, kind, payload, payload_codec, created_at, relay_key, lane, facts, effects_applied)
     VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
     ON CONFLICT(relay_key) DO NOTHING
     RETURNING *";

impl Store {
    pub async fn create_event(&self, new: NewAgentEvent) -> Result<AgentEvent> {
        Ok(self.insert_event(new, None).await?.0)
    }

    /// Replaying one relay effect returns its original event without publishing it twice.
    /// The flag is `true` only where this call stored the event.
    pub async fn create_event_once(
        &self,
        new: NewAgentEvent,
        relay_key: &str,
    ) -> Result<(AgentEvent, bool)> {
        self.insert_event(new, Some(relay_key)).await
    }

    async fn insert_event(
        &self,
        new: NewAgentEvent,
        relay_key: Option<&str>,
    ) -> Result<(AgentEvent, bool)> {
        // Packed before the lock: `event_order` also holds up every live
        // console chunk of every session, so it covers the one statement and
        // nothing else.
        let (payload, codec) = pack(&new.payload.to_string());
        let (lane, facts) = facts_columns(&new.kind, &new.payload);
        let created_at = now();
        // The id is taken and the event published under one lock, so two
        // writers racing on the write pool cannot publish a higher id before
        // a lower one: the order on the change channel is the order of ids.
        let _order = self.event_order().lock().await;
        let id = new_id();
        // One statement: the row is written and read back by the same
        // `RETURNING`, so the write pool is asked once and the read pool not
        // at all.
        let event = sqlx::query_as::<_, AgentEvent>(CREATE_EVENT)
            .bind(&id)
            .bind(&new.session_id)
            .bind(&new.task_id)
            .bind(&new.kind)
            .bind(payload)
            .bind(codec)
            .bind(created_at)
            .bind(relay_key)
            .bind(lane)
            .bind(facts)
            .bind(relay_key.is_none())
            .fetch_optional(self.w())
            .await?;
        if let Some(event) = event {
            self.publish(Change::AgentEventCreated(event.clone()));
            return Ok((event, true));
        }
        Ok((
            sqlx::query_as("SELECT * FROM agent_events WHERE relay_key = ?")
                .bind(relay_key)
                .fetch_one(self.r())
                .await?,
            false,
        ))
    }

    /// Whether the session updates an event moves were all written. A relay
    /// event is stored first and applied after, so one the daemon stopped
    /// over reads `false` until `mark_event_applied`.
    pub async fn event_effects_applied(&self, id: &str) -> Result<bool> {
        Ok(
            sqlx::query_scalar("SELECT effects_applied FROM agent_events WHERE id = ?")
                .bind(id)
                .fetch_one(self.w())
                .await?,
        )
    }

    /// Record that every update an event moves was written.
    pub async fn mark_event_applied(&self, id: &str) -> Result<()> {
        sqlx::query("UPDATE agent_events SET effects_applied = 1 WHERE id = ?")
            .bind(id)
            .execute(self.w())
            .await?;
        Ok(())
    }

    /// Every event a session has produced, in order: the whole transcript an
    /// console replays from, where `list_events`'s page cap would
    /// truncate a long conversation.
    pub async fn list_session_events(&self, session_id: &str) -> Result<Vec<AgentEvent>> {
        Ok(sqlx::query_as::<_, AgentEvent>(
            "SELECT * FROM agent_events WHERE session_id = ? ORDER BY id",
        )
        .bind(session_id)
        .fetch_all(self.r())
        .await?)
    }

    /// How many events of `kind` a session has produced, payloads unread.
    pub async fn count_session_events(&self, session_id: &str, kind: &str) -> Result<u64> {
        let n: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM agent_events WHERE session_id = ? AND kind = ?",
        )
        .bind(session_id)
        .bind(kind)
        .fetch_one(self.r())
        .await?;
        Ok(n.max(0) as u64)
    }

    /// Fill the facts of the events stored before migration 0031, from
    /// their payloads, once. Each batch commits on its own, so a fill that
    /// stops keeps what it did and goes on from there at the next open. A
    /// finished fill leaves its row in `store_fills` and never runs again.
    /// A row whose payload this build cannot read gets empty facts. Answers
    /// how many rows it filled.
    pub async fn fill_event_facts(&self) -> Result<u64> {
        let done: Option<String> =
            sqlx::query_scalar("SELECT done_at FROM store_fills WHERE name = ?")
                .bind(FACTS_FILL)
                .fetch_optional(self.w())
                .await?;
        if done.is_some() {
            return Ok(0);
        }
        let mut filled = 0;
        loop {
            let batch = self.fill_event_facts_batch().await?;
            if batch == 0 {
                break;
            }
            filled += batch;
        }
        sqlx::query("INSERT OR IGNORE INTO store_fills (name, done_at) VALUES (?, ?)")
            .bind(FACTS_FILL)
            .bind(now())
            .execute(self.w())
            .await?;
        Ok(filled)
    }

    /// One batch of the fill, in one transaction: at most [`FILL_BATCH`]
    /// rows, each read once.
    async fn fill_event_facts_batch(&self) -> Result<u64> {
        let rows: Vec<(String, String, Vec<u8>, String)> = sqlx::query_as(
            "SELECT id, kind, payload, payload_codec FROM agent_events
               INDEXED BY idx_events_unfilled WHERE facts IS NULL ORDER BY id LIMIT ?",
        )
        .bind(FILL_BATCH)
        .fetch_all(self.w())
        .await?;
        let mut tx = self.w().begin().await?;
        let count = rows.len() as u64;
        for (id, kind, stored, codec) in rows {
            let payload = unpack(stored, &codec)
                .ok()
                .and_then(|text| serde_json::from_str(&text).ok())
                .unwrap_or(serde_json::Value::Null);
            let (lane, facts) = facts_columns(&kind, &payload);
            sqlx::query("UPDATE agent_events SET lane = ?, facts = ? WHERE id = ?")
                .bind(lane)
                .bind(facts)
                .bind(id)
                .execute(&mut *tx)
                .await?;
        }
        tx.commit().await?;
        Ok(count)
    }

    /// The newest event id of a session, payload unread: the one boundary
    /// every query of a read stops at.
    pub async fn newest_session_event_id(
        &self,
        session_id: &str,
        before: Option<&str>,
    ) -> Result<Option<String>> {
        Ok(sqlx::query_scalar(
            "SELECT MAX(id) FROM agent_events WHERE session_id = ? AND (? IS NULL OR id < ?)",
        )
        .bind(session_id)
        .bind(before)
        .bind(before)
        .fetch_one(self.r())
        .await?)
    }

    /// The heads of a session's events from `from` on and up to `upto`, in
    /// order, payloads unread. With `kinds`, of those kinds alone. An unset
    /// bound is open.
    pub async fn session_event_heads(
        &self,
        session_id: &str,
        from: Option<&str>,
        upto: Option<&str>,
        kinds: &[&str],
    ) -> Result<Vec<EventHead>> {
        let mut sql = String::from(
            "SELECT id, kind, lane, COALESCE(facts, '{}') AS facts, created_at FROM agent_events
               WHERE session_id = ? AND (? IS NULL OR id >= ?) AND (? IS NULL OR id <= ?)",
        );
        if !kinds.is_empty() {
            sql.push_str(" AND kind IN (");
            sql.push_str(&vec!["?"; kinds.len()].join(", "));
            sql.push(')');
        }
        sql.push_str(" ORDER BY id");
        let mut q = sqlx::query_as::<_, EventHead>(sqlx::AssertSqlSafe(sql))
            .bind(session_id)
            .bind(from)
            .bind(from)
            .bind(upto)
            .bind(upto);
        for kind in kinds {
            q = q.bind(*kind);
        }
        Ok(q.fetch_all(self.r()).await?)
    }

    /// The first event of a session of one of `kinds`, or of a subagent's
    /// lane (the first event of a lane opens its turn), below `before` when
    /// it is set and up to `upto`, payload unread.
    pub async fn first_session_event_head(
        &self,
        session_id: &str,
        before: Option<&str>,
        upto: &str,
        kinds: &[&str],
    ) -> Result<Option<EventHead>> {
        let mut sql = String::from(
            "SELECT id, kind, lane, COALESCE(facts, '{}') AS facts, created_at FROM agent_events
               WHERE session_id = ? AND (? IS NULL OR id < ?) AND id <= ?
                 AND (lane IS NOT NULL AND kind <> 'available_commands_update'",
        );
        if !kinds.is_empty() {
            sql.push_str(" OR kind IN (");
            sql.push_str(&vec!["?"; kinds.len()].join(", "));
            sql.push(')');
        }
        sql.push_str(") ORDER BY id LIMIT 1");
        let mut q = sqlx::query_as::<_, EventHead>(sqlx::AssertSqlSafe(sql))
            .bind(session_id)
            .bind(before)
            .bind(before)
            .bind(upto);
        for kind in kinds {
            q = q.bind(*kind);
        }
        Ok(q.fetch_optional(self.r()).await?)
    }

    /// The first event of each subagent of a session up to `upto`, as the
    /// subagent's id and the event's id, by subagent id: the first event in
    /// its lane, or the first `subagent_update` about it, whichever is first.
    pub async fn first_subagent_events(
        &self,
        session_id: &str,
        upto: &str,
    ) -> Result<Vec<(String, String)>> {
        Ok(sqlx::query_as(
            "SELECT subagent, MIN(id) FROM (
                 SELECT lane AS subagent, id FROM agent_events
                   WHERE session_id = ? AND id <= ? AND lane IS NOT NULL
                 UNION ALL
                 SELECT json_extract(facts, '$.subagent') AS subagent, id FROM agent_events
                   WHERE session_id = ? AND id <= ? AND kind = 'subagent_update'
               )
               WHERE subagent IS NOT NULL GROUP BY subagent ORDER BY subagent",
        )
        .bind(session_id)
        .bind(upto)
        .bind(session_id)
        .bind(upto)
        .fetch_all(self.r())
        .await?)
    }

    /// The ids of a session's events in the lane `lane` up to `upto`,
    /// payloads unread.
    pub async fn session_lane_ids(
        &self,
        session_id: &str,
        lane: &str,
        upto: &str,
    ) -> Result<Vec<String>> {
        Ok(sqlx::query_scalar(
            "SELECT id FROM agent_events WHERE session_id = ? AND lane = ? AND id <= ? ORDER BY id",
        )
        .bind(session_id)
        .bind(lane)
        .bind(upto)
        .fetch_all(self.r())
        .await?)
    }

    /// The events with these ids, in id order, payloads read.
    pub async fn events_by_ids(&self, ids: &[String]) -> Result<Vec<AgentEvent>> {
        let mut events = Vec::with_capacity(ids.len());
        for chunk in ids.chunks(500) {
            let sql = format!(
                "SELECT * FROM agent_events WHERE id IN ({}) ORDER BY id",
                vec!["?"; chunk.len()].join(", ")
            );
            let mut q = sqlx::query_as::<_, AgentEvent>(sqlx::AssertSqlSafe(sql));
            for id in chunk {
                q = q.bind(id);
            }
            events.extend(q.fetch_all(self.r()).await?);
        }
        events.sort_by(|a, b| a.id.cmp(&b.id));
        Ok(events)
    }

    /// A page of recorded events, narrowed by whichever filters were set.
    ///
    /// The query is assembled here rather than by `Filtered`, which builds one
    /// `SELECT * FROM <table>` and binds each clause once: the goal reaches an
    /// event through two other tables and binds its id twice. Every fragment
    /// below is a literal and every value is bound, which is what makes the
    /// assembled string safe to assert.
    pub async fn list_events(&self, filter: EventFilter) -> Result<Vec<AgentEvent>> {
        let limit = match filter.limit {
            n if n <= 0 => 50,
            n => n.min(200),
        };
        let mut sql = String::from("SELECT * FROM agent_events WHERE 1=1");
        let mut binds: Vec<String> = Vec::new();
        // A cursor is bound only where it is set: `id < ''` matches no row,
        // so an unset `before` written as an empty string would answer
        // nothing at all.
        if let Some(after) = filter.after {
            sql.push_str(" AND id > ?");
            binds.push(after);
        }
        if let Some(before) = filter.before {
            sql.push_str(" AND id < ?");
            binds.push(before);
        }
        if let Some(session_id) = filter.session_id {
            sql.push_str(" AND session_id = ?");
            binds.push(session_id);
        }
        if let Some(task_id) = filter.task_id {
            sql.push_str(" AND task_id = ?");
            binds.push(task_id);
        }
        if let Some(tree_id) = filter.tree_id {
            sql.push_str(crate::subtasks::IN_TREE);
            binds.push(tree_id);
        }
        // `agent_events` holds no goal of its own: an event belongs to the
        // goal of the session that reported it, or of the task it was on.
        // Both are read, because an event can carry a task and no session.
        if let Some(goal_id) = filter.goal_id {
            sql.push_str(
                " AND (session_id IN (SELECT id FROM agent_sessions WHERE goal_id = ?)
                    OR task_id IN (SELECT id FROM tasks WHERE goal_id = ?))",
            );
            binds.push(goal_id.clone());
            binds.push(goal_id);
        }
        sql.push_str(match filter.order {
            EventOrder::Asc => " ORDER BY id LIMIT ?",
            EventOrder::Desc => " ORDER BY id DESC LIMIT ?",
        });
        let mut q = sqlx::query_as::<_, AgentEvent>(sqlx::AssertSqlSafe(sql));
        for bind in binds {
            q = q.bind(bind);
        }
        Ok(q.bind(limit).fetch_all(self.r()).await?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One statement, on the write pool alone: the text is a single
    /// `INSERT … RETURNING`, and with the read pool closed the write still
    /// answers with the row it wrote. A second round trip, to either pool,
    /// would be a second wait under `event_order`, which every live console
    /// chunk of every session waits behind.
    #[tokio::test]
    async fn an_event_is_written_and_read_back_by_one_statement() {
        assert_eq!(CREATE_EVENT.matches("INSERT").count(), 1);
        assert!(CREATE_EVENT.contains("RETURNING"));
        assert!(!CREATE_EVENT.contains("SELECT"));
        assert!(!CREATE_EVENT.contains(';'), "one statement, not two");

        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path().join("test.db")).await.unwrap();
        store.read.close().await;

        let event = store
            .create_event(NewAgentEvent {
                session_id: None,
                task_id: None,
                kind: "stop".into(),
                payload: serde_json::json!({"stop_reason": "end_turn"}),
            })
            .await
            .expect("the write pool answers it alone");

        assert_eq!(event.kind, "stop");
        assert_eq!(event.payload, r#"{"stop_reason":"end_turn"}"#);
    }

    /// The store keeps an event's facts and lane beside its payload, and
    /// fills them for a row stored before it kept them.
    #[tokio::test]
    async fn the_facts_of_an_event_are_kept_and_filled_for_older_rows() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path().join("test.db")).await.unwrap();
        let event = store
            .create_event(NewAgentEvent {
                session_id: None,
                task_id: None,
                kind: "post_tool_use".into(),
                payload: serde_json::json!({"subagent": {"id": "child"},
                                            "acp": {"toolCallId": "c-1", "status": "failed"}}),
            })
            .await
            .unwrap();
        let columns = |store: Store, id: String| async move {
            sqlx::query_as::<_, (Option<String>, Option<String>)>(
                "SELECT lane, facts FROM agent_events WHERE id = ?",
            )
            .bind(id)
            .fetch_one(store.r())
            .await
            .unwrap()
        };
        let stored = columns(store.clone(), event.id.clone()).await;
        assert_eq!(stored.0.as_deref(), Some("child"));
        assert_eq!(
            stored.1.as_deref(),
            Some(r#"{"call":"c-1","status":"failed"}"#)
        );

        // A fill that has run once does not run again, whatever a row holds.
        sqlx::query("UPDATE agent_events SET lane = NULL, facts = NULL WHERE id = ?")
            .bind(&event.id)
            .execute(store.w())
            .await
            .unwrap();
        assert_eq!(
            store.fill_event_facts().await.unwrap(),
            0,
            "the fill ran once"
        );

        // A row from before the migration, in a store that never filled.
        sqlx::query("DELETE FROM store_fills")
            .execute(store.w())
            .await
            .unwrap();
        assert_eq!(store.fill_event_facts().await.unwrap(), 1);
        assert_eq!(
            columns(store.clone(), event.id.clone()).await,
            stored,
            "filled from the payload"
        );
    }

    /// The fill reads each old row once, a batch per transaction, so a fill
    /// stopped after a batch goes on from the next row and ends once.
    #[tokio::test]
    async fn a_fill_stopped_after_a_batch_goes_on_where_it_stopped() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path().join("test.db")).await.unwrap();
        let rows = FILL_BATCH as usize + 200;
        for n in 0..rows {
            store
                .create_event(NewAgentEvent {
                    session_id: None,
                    task_id: None,
                    kind: "pre_tool_use".into(),
                    payload: serde_json::json!({"acp": {"toolCallId": format!("c-{n}")}}),
                })
                .await
                .unwrap();
        }
        sqlx::query("UPDATE agent_events SET lane = NULL, facts = NULL")
            .execute(store.w())
            .await
            .unwrap();
        sqlx::query("DELETE FROM store_fills")
            .execute(store.w())
            .await
            .unwrap();

        // The first batch, and then a stop.
        assert_eq!(
            store.fill_event_facts_batch().await.unwrap(),
            FILL_BATCH as u64
        );
        let left: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM agent_events WHERE facts IS NULL")
            .fetch_one(store.w())
            .await
            .unwrap();
        assert_eq!(left, 200, "the batch is kept");

        // The next open goes on, and fills each row once.
        drop(store);
        let store = Store::open(dir.path().join("test.db")).await.unwrap();
        let left: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM agent_events WHERE facts IS NULL")
            .fetch_one(store.r())
            .await
            .unwrap();
        assert_eq!(left, 0);
        let done: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM store_fills")
            .fetch_one(store.r())
            .await
            .unwrap();
        assert_eq!(done, 1, "and is done");
        assert_eq!(store.fill_event_facts().await.unwrap(), 0);
    }

    /// A row this build cannot read is reported, not guessed at: a codec a
    /// later build wrote reaches this one as a decode error on the column.
    #[test]
    fn a_codec_this_build_does_not_know_is_a_decode_error() {
        let error = unpack(b"whatever".to_vec(), "brotli").unwrap_err();
        assert!(
            matches!(&error, sqlx::Error::ColumnDecode { index, .. } if index == "payload"),
            "{error}"
        );
    }
}
