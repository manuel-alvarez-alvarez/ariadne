//! SQLite persistence layer.
//!
//! One [`Store`] owns two pools: a single-connection write pool (SQLite has a
//! single writer) and a small read pool. All status changes go through
//! [`Store::transition_task`], which validates against the core state machine
//! and records the audit row in the same transaction.

mod acp_catalogs;
mod acp_registry;
mod agents;
mod ai_gateways;
mod ai_permissions;
mod approvals;
mod attention;
mod auto_retries;
mod base_branch;
mod change;
mod dashboards;
pub mod defaults;
mod display_state;
mod entities;
mod events;
mod explanations;
mod far_tasks;
mod fleet;
mod forge;
mod goal_conversion;
mod goal_parts;
mod goals;
mod hosts;
mod installed_agents;
mod members;
mod merge_conflicts;
mod model_prices;
mod models;
mod permissions;
mod plan_documents;
mod pr_operations;
mod pull_request_comments;
mod pull_requests;
mod query;
mod remote_tasks;
mod repositories;
mod session_page;
mod sessions;
mod skills;
mod source_tasks;
mod subtasks;
mod task_agents;
mod task_cleanups;
mod task_deletes;
mod task_moves;
mod task_parts;
mod tasks;
pub mod telemetry;
mod titles;
mod usage;
mod webhooks;
mod workflows;

pub use ai_gateways::StoredAiGateway;
pub use ai_permissions::AiPermissionSettingsUpdate;
pub use approvals::{PassedCompletion, failure_target};
pub use auto_retries::{RetryNotice, ScheduledRetry};
pub use change::Change;
pub use dashboards::NewDashboard;
pub use display_state::{
    PromptCapabilities, SessionChoice, SessionCost, SessionDisplayState, SessionModes,
    SessionQueuedMessage,
};
pub use entities::*;
pub use events::{EventFilter, EventHead, EventOrder, NewAgentEvent};
pub use explanations::{ExplanationSubject, NewExplanation};
pub use far_tasks::{FarTaskState, is_final};
pub use fleet::FleetWork;
pub use forge::{ForgeWrite, SetForgeIntegration};
pub use goal_parts::GoalParts;
pub use goals::NewGoal;
pub use hosts::StoredHost;
pub use members::{TaskMember, member_entry};
pub use merge_conflicts::MergeConflict;
pub use permissions::NewLearnedPermission;
pub use plan_documents::{NewPlanRevision, NewPlanTask, PlanApproval, PlanNotice, PlanTaskWork};
pub use pr_operations::{PrOperationEnd, PrOperationOwner, StartPrOperation, TaskPullRequest};
pub use pull_request_comments::NewPullRequestComment;
pub use pull_requests::{NewPullRequest, PullRequestFilter, PullRequestTold};
pub use remote_tasks::{
    NewRemoteTask, NewStandaloneTask, RemoteMove, RemoteParent, RemoteTaskContext, RevokeOutcome,
};
pub use repositories::{NewRepository, RepositoryUpdate};
pub use session_page::{
    SessionKey, SessionPage, SessionPageFilter, SessionPageParts, SessionTitleFilter,
};
pub use sessions::{NewSession, RelayInput, RelayOutput, SessionFilter};
pub use skills::{NewSkill, skill_name_rejection};
pub use source_tasks::SourceTaskReference;
pub use subtasks::{NewSubtask, SubtaskCount, SubtaskFailure};
pub use task_agents::{NewTaskAgent, no_skill, skill_seat_refusal};
pub use task_cleanups::TaskCleanup;
pub use task_moves::{MoveHere, MoveSnapshot, RevokedTaskCopy, TaskMove};
pub use task_parts::{TaskListParts, TaskParts};
pub use tasks::branch_name;
pub use tasks::{
    NewTask, TaskFilter, TaskUpdate, agent_column, agent_parts, staffable_column, staffed_skills,
    unstaffed_columns, works_fan_out,
};
pub use titles::creation_title;
pub use usage::{AgentUsage, ModelUsage, ReportedCost, SeatUsage, UsageReport};
pub use workflows::NewWorkflow;

use std::path::Path;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use sqlx::migrate::Migrator;
use sqlx::sqlite::{
    SqliteConnectOptions, SqliteConnection, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous,
};
use sqlx::{Pool, Sqlite};
use tokio::sync::mpsc;

use ariadne_core::TransitionError;

/// The migrations this release ships.
static MIGRATIONS: Migrator = sqlx::migrate!("./migrations");

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("dashboard {0} is one Ariadne ships; reset it instead")]
    DashboardBuiltin(String),
    #[error("workflow {0} is still in use")]
    WorkflowInUse(String),
    #[error("{entity} not found: {id}")]
    NotFound { entity: &'static str, id: String },
    #[error("conflict: {0}")]
    Conflict(String),
    #[error(transparent)]
    Transition(#[from] TransitionError),
    #[error("invalid input: {0}")]
    Invalid(String),
    #[error("database error: {0}")]
    Db(#[from] sqlx::Error),
}

pub type Result<T> = std::result::Result<T, StoreError>;

/// Current time in the canonical stored format (ISO-8601 UTC, second precision
/// is not enough for ordering — we rely on ULID ids for that).
pub(crate) fn now() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

pub(crate) fn not_found(entity: &'static str, id: &str) -> StoreError {
    StoreError::NotFound {
        entity,
        id: id.to_string(),
    }
}

/// Whether the database at `path` predates the squash of the migrations into
/// one, which is the only thing that stops this release opening a
/// database it otherwise understands. `Some` is the sentence to show; a file
/// that is not one of ours and a path with nothing on it are both `None` — a
/// report never calls anything old on a guess.
///
/// For `ariadne doctor`, which is asked why the daemon will not start and is
/// the only thing still running to answer it.
pub async fn pre_squash_database(path: impl AsRef<Path>) -> Option<String> {
    let path = path.as_ref();
    if !path.is_file() {
        return None;
    }
    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(
            SqliteConnectOptions::new()
                .filename(path)
                .create_if_missing(false)
                .read_only(true),
        )
        .await
        .ok()?;
    let old = applied_elsewhere(&pool).await.ok()?;
    pool.close().await;
    old.then(|| pre_squash_message(path))
}

/// The version of the newest migration this release ships. A database whose
/// references have passed the check records this version.
fn latest_version() -> i64 {
    MIGRATIONS.iter().map(|m| m.version).max().unwrap_or(0)
}

/// The version recorded by the last passing foreign key check, kept in
/// `PRAGMA user_version`. A new database reads 0.
async fn checked_version(connection: &mut SqliteConnection) -> Result<i64> {
    let version: i64 = sqlx::query_scalar("PRAGMA user_version")
        .fetch_one(connection)
        .await?;
    Ok(version)
}

/// Records `version` as checked. The caller passes a number this binary
/// computed, never input, so the statement can format it in.
async fn record_checked_version(connection: &mut SqliteConnection, version: i64) -> Result<()> {
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "PRAGMA user_version = {version}"
    )))
    .execute(connection)
    .await?;
    Ok(())
}

/// Fails when `PRAGMA foreign_key_check` finds a reference with no row.
async fn check_foreign_keys(connection: &mut SqliteConnection) -> Result<()> {
    #[cfg(test)]
    let _ = FOREIGN_KEY_CHECKS.try_with(|checks| checks.set(checks.get() + 1));
    let violations = sqlx::query("PRAGMA foreign_key_check")
        .fetch_all(connection)
        .await?;
    if !violations.is_empty() {
        return Err(StoreError::Invalid(
            "migration left invalid references".into(),
        ));
    }
    Ok(())
}

#[cfg(test)]
tokio::task_local! {
    /// Checks run by the `Store::open` that the current task awaits. A test
    /// scopes its own counter, so parallel tests never share one.
    static FOREIGN_KEY_CHECKS: std::cell::Cell<usize>;
}

/// Whether `_sqlx_migrations` records a migration this release does not ship —
/// a later version of the squashed-away chain, or a version 1 whose checksum
/// is the old `0001_init.sql`. Either way sqlx refuses to run over it. A
/// database with no `_sqlx_migrations` table at all is a fresh one.
async fn applied_elsewhere(pool: &Pool<Sqlite>) -> Result<bool> {
    let recorded: Option<String> = sqlx::query_scalar(
        "SELECT name FROM sqlite_master WHERE type = 'table' AND name = '_sqlx_migrations'",
    )
    .fetch_optional(pool)
    .await?;
    if recorded.is_none() {
        return Ok(false);
    }
    let applied: Vec<(i64, Vec<u8>)> =
        sqlx::query_as("SELECT version, checksum FROM _sqlx_migrations")
            .fetch_all(pool)
            .await?;
    Ok(applied.iter().any(|(version, checksum)| {
        !MIGRATIONS
            .iter()
            .any(|m| m.version == *version && *m.checksum == checksum[..])
    }))
}

/// What a user holding one is told: the fix is one file to delete, named in
/// full since it is wherever `db_path` puts it.
fn pre_squash_message(path: &Path) -> String {
    let path = path.display();
    format!(
        "{path} predates the squashed schema: it was written by a release whose \
         migrations this one no longer ships, and there is no upgrade from it. \
         Delete {path} (and its -wal and -shm files, if any) and start again — \
         Shipped migrations never change, so a database is recreated rather than edited."
    )
}

#[derive(Clone)]
pub struct Store {
    /// Single-connection pool: every write serializes here.
    write: Pool<Sqlite>,
    /// Read-only pool for queries.
    read: Pool<Sqlite>,
    /// Change sink installed by [`Store::watch_changes`]. Shared by every
    /// clone, so a write through any handle is announced.
    changes: Arc<OnceLock<mpsc::UnboundedSender<Change>>>,
    /// Held from the moment an agent event takes its id to the moment it is
    /// published, so the ids go out in the order they were taken. Shared by
    /// every clone, and lent to whoever else gives events ids from the same
    /// generator — the live events of the console — so they keep that order
    /// too.
    event_order: Arc<tokio::sync::Mutex<()>>,
    attention_order: Arc<tokio::sync::Mutex<()>>,
    /// One lock per request (`repository#number`): what starts, stops and
    /// reconciles the operation goals of a request holds, so a pass never
    /// reads the half of a start the route has not finished
    /// (reviewing-a-request). Shared by every clone.
    pr_locks: Arc<std::sync::Mutex<std::collections::HashMap<String, Arc<pr_operations::PrLock>>>>,
    /// Why each task the scheduler holds back waits, by task id: in memory,
    /// since the scheduler sets it again on its first pass after a restart.
    /// Shared by every clone.
    task_waits: Arc<std::sync::Mutex<std::collections::HashMap<String, String>>>,
    /// Held by each write of a legacy far task's host snapshot, so its wait
    /// goes in after its commit, in commit order (daemon-link, "Older snapshot
    /// after the batched read"). Shared by every clone.
    far_mirrors: Arc<tokio::sync::Mutex<()>>,
}

impl Store {
    /// Open (creating if needed) the database at `path` and run migrations.
    pub async fn open(path: impl AsRef<Path>) -> Result<Self> {
        let options = SqliteConnectOptions::new()
            .filename(path.as_ref())
            .create_if_missing(true)
            .journal_mode(SqliteJournalMode::Wal)
            .synchronous(SqliteSynchronous::Normal)
            .busy_timeout(Duration::from_secs(5))
            .foreign_keys(true)
            // No checkpoint on the commit path. SQLite's default runs one
            // every 1000 pages of WAL, on the connection that committed —
            // and a checkpoint cannot reset the WAL while any reader is on
            // an older snapshot. Something always is: the scheduler reads
            // every five seconds, and a console or the desktop app reads
            // constantly. So the WAL sits above the threshold, every commit
            // pays for a checkpoint that can never finish, and the one write
            // connection is the whole daemon's. `checkpoint` below does it
            // off the commit path instead.
            .pragma("wal_autocheckpoint", "0")
            // 64 MB rather than SQLite's 2 MB, against a database that is
            // hundreds of megabytes: the pages a read walks are mostly ones
            // another read just walked.
            .pragma("cache_size", format!("-{}", 64 * 1024));

        let write = SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(options.clone())
            .await?;

        // Before sqlx gets to refuse it with a checksum, in a sentence naming
        // what to do about it.
        if applied_elsewhere(&write).await? {
            return Err(StoreError::Invalid(pre_squash_message(path.as_ref())));
        }
        // Rebuilds preserve child rows only with foreign keys off outside
        // the migration transaction. Restore enforcement before any writer runs.
        let mut connection = write.acquire().await?;
        sqlx::query("PRAGMA foreign_keys = OFF")
            .execute(&mut *connection)
            .await?;
        let migrated = MIGRATIONS.run_direct(None, &mut *connection, false).await;
        sqlx::query("PRAGMA foreign_keys = ON")
            .execute(&mut *connection)
            .await?;
        migrated.map_err(|e| StoreError::Invalid(format!("migration failed: {e}")))?;
        // The check runs until a pass records the newest shipped version. A
        // new migration leaves an older version recorded, so its start checks.
        // A check that failed leaves the version unrecorded, so the next start
        // checks again rather than opening the broken database.
        let latest = latest_version();
        if checked_version(&mut connection).await? < latest {
            check_foreign_keys(&mut connection).await?;
            record_checked_version(&mut connection, latest).await?;
        }
        drop(connection);

        // Opened after the migrations, not before: a connection that read the
        // schema first keeps the old column set, so every `SELECT *` on a
        // table a migration widened would read short by one until the process
        // restarts. Read-only is safe here — the write pool above connected
        // with `create_if_missing`, so the file exists.
        let read = SqlitePoolOptions::new()
            .max_connections(4)
            .connect_with(options.read_only(true))
            .await?;

        let store = Self {
            write,
            read,
            changes: Arc::default(),
            event_order: Arc::default(),
            attention_order: Arc::default(),
            pr_locks: Arc::default(),
            task_waits: Arc::default(),
            far_mirrors: Arc::default(),
        };
        // The facts migration 0031 added are filled for the rows before it
        // once, here, before any read leans on them (trajectory).
        store.fill_event_facts().await?;
        store.convert_workflows().await?;
        store.seed_builtin_skills().await?;
        store.seed_builtin_workflows().await?;
        store.replace_planned_goals().await?;
        store.seed_builtin_dashboards().await?;
        Ok(store)
    }

    /// Open a copied pre-migrated, pre-seeded template database for tests.
    ///
    /// Production callers must use [`Self::open`]. Skipping migration
    /// verification, built-in seeding, and synchronous fsyncs is safe only on a
    /// private copy of a template produced by [`Self::open`] + [`Self::checkpoint`]
    /// from the same binary.
    #[doc(hidden)]
    pub async fn open_prepared(path: impl AsRef<Path>) -> Result<Self> {
        let options = SqliteConnectOptions::new()
            .filename(path.as_ref())
            .create_if_missing(false)
            .journal_mode(SqliteJournalMode::Wal)
            .synchronous(SqliteSynchronous::Off)
            .busy_timeout(Duration::from_secs(5))
            .foreign_keys(true)
            .pragma("wal_autocheckpoint", "0")
            .pragma("cache_size", format!("-{}", 8 * 1024));

        let write = SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(options.clone())
            .await?;
        let read = SqlitePoolOptions::new()
            .max_connections(2)
            .connect_with(options.read_only(true))
            .await?;

        let store = Self {
            write,
            read,
            changes: Arc::default(),
            event_order: Arc::default(),
            attention_order: Arc::default(),
            pr_locks: Arc::default(),
            task_waits: Arc::default(),
            far_mirrors: Arc::default(),
        };
        Ok(store)
    }

    /// Open the database at `path` for reading alone: no migration, no seed,
    /// and every connection read-only, so a write through it fails. For a
    /// reader on a runtime of its own — the metric collector (metrics) — whose
    /// connections must not be the daemon's: a pool returns a connection on
    /// the runtime that dropped it.
    pub async fn open_read_only(path: impl AsRef<Path>) -> Result<Self> {
        let options = SqliteConnectOptions::new()
            .filename(path.as_ref())
            .create_if_missing(false)
            .read_only(true)
            .busy_timeout(Duration::from_secs(5));
        let read = SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(options)
            .await?;
        Ok(Self {
            write: read.clone(),
            read,
            changes: Arc::default(),
            event_order: Arc::default(),
            attention_order: Arc::default(),
            pr_locks: Arc::default(),
            task_waits: Arc::default(),
            far_mirrors: Arc::default(),
        })
    }

    /// Subscribe to committed writes (see [`Change`]).
    ///
    /// `None` when a watcher is already installed: there is exactly one
    /// consumer, the daemon's event bus. Changes written before it is
    /// installed are dropped, since clients bootstrap over REST anyway.
    pub fn watch_changes(&self) -> Option<mpsc::UnboundedReceiver<Change>> {
        let (tx, rx) = mpsc::unbounded_channel();
        self.changes.set(tx).ok()?;
        Some(rx)
    }

    /// Announce a committed write. Non-blocking; a no-op without a watcher.
    /// The lock an agent event holds from its id to its publication. A
    /// caller that gives an event an id from the same generator and sends it
    /// another way — the console's live events — holds it too, so that no
    /// event is published before one with a lower id.
    pub fn event_order(&self) -> &tokio::sync::Mutex<()> {
        &self.event_order
    }

    /// Fold the write-ahead log back into the database and start it again.
    ///
    /// The commit path no longer does this (`wal_autocheckpoint` is off), so
    /// this is what keeps the WAL from growing without end. `TRUNCATE` waits
    /// for the readers on older snapshots to finish and gives up after
    /// `busy_timeout` where they do not, which is a checkpoint missed and
    /// not a failure: the next one folds in what this one could not.
    ///
    /// Answers the error where SQLite refused, so a caller can say so once
    /// rather than every time.
    pub async fn checkpoint(&self) -> Result<()> {
        sqlx::query("PRAGMA wal_checkpoint(TRUNCATE)")
            .execute(self.w())
            .await?;
        Ok(())
    }

    /// Close the store: every query after this fails, on every clone. What a
    /// test needs to stand in for a store that cannot be read.
    pub async fn close(&self) {
        self.read.close().await;
        self.write.close().await;
    }

    pub(crate) fn publish(&self, change: Change) {
        if let Some(tx) = self.changes.get() {
            let _ = tx.send(change);
        }
    }

    pub(crate) fn w(&self) -> &Pool<Sqlite> {
        &self.write
    }

    pub(crate) fn r(&self) -> &Pool<Sqlite> {
        &self.read
    }
}

#[cfg(test)]
mod open_tests;
#[cfg(test)]
mod skill_tests;
