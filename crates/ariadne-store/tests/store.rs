//! Store integration tests against a temp-file SQLite database.

use ariadne_core::{
    Actor, AttentionReason, GoalStatus, PermissionMode, Seat, SessionStatus, TaskStatus, TokenUsage,
};
use ariadne_store::defaults::{DEFAULT_WORKFLOW, PULL_REQUEST_WORKFLOW};
use ariadne_store::*;

use std::path::{Path, PathBuf};
use std::time::Duration;

const TIMEOUT: Duration = Duration::from_secs(30);

async fn test_store() -> (Store, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join("test.db");
    if let Some(template) = try_template_db(dir.path()).await {
        if std::fs::copy(&template, &db_path).is_ok() {
            return (Store::open_prepared(&db_path).await.unwrap(), dir);
        }
        let _ = std::fs::remove_file(&db_path);
    }
    let store = Store::open(&db_path).await.unwrap();
    (store, dir)
}

/// Private cache directory for the migrated template database.
///
/// On Unix, keyed by the effective UID derived from `owner_probe` (the test's
/// freshly created `0700` temp directory) and created with mode `0700` so two
/// users sharing `/tmp` never collide; rejects symlinks or foreign ownership.
fn template_cache_dir(owner_probe: &Path) -> Option<PathBuf> {
    template_cache_dir_in(&std::env::temp_dir(), owner_probe)
}

fn template_cache_dir_in(base: &Path, owner_probe: &Path) -> Option<PathBuf> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::{DirBuilderExt, MetadataExt};

        let uid = std::fs::metadata(owner_probe).ok()?.uid();
        let dir = base.join(format!("ariadne-store-test-template-{uid}"));
        std::fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&dir)
            .ok()?;
        let meta = std::fs::symlink_metadata(&dir).ok()?;
        if !meta.is_dir() || meta.uid() != uid {
            return None;
        }
        Some(dir)
    }
    #[cfg(not(unix))]
    {
        let _ = owner_probe;
        let dir = base.join("ariadne-store-test-template");
        std::fs::create_dir_all(&dir).ok()?;
        Some(dir)
    }
}

/// A store at the current migrations with built-in skills, workflows, and
/// dashboards already seeded: copied per test instead of running all
/// migrations from scratch in every case. Returns `None` when the cache
/// directory is unavailable so callers fall back to a fresh database.
async fn try_template_db(owner_probe: &Path) -> Option<PathBuf> {
    let dir = template_cache_dir(owner_probe)?;
    try_template_db_in(&dir).await
}

async fn try_template_db_in(dir: &Path) -> Option<PathBuf> {
    use std::hash::{Hash, Hasher};

    let exe = std::env::current_exe().ok()?;
    let exe_meta = std::fs::metadata(&exe).ok()?;
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    exe.hash(&mut hasher);
    exe_meta.len().hash(&mut hasher);
    exe_meta.modified().ok()?.hash(&mut hasher);
    let key = format!("{:016x}", hasher.finish());
    let path = dir.join(format!("{key}.db"));
    if path.exists() {
        return Some(path);
    }
    let lock_path = dir.join(format!("{key}.lock"));
    let lock_file = match wait_for_template_lock(path.clone(), lock_path).await {
        TemplateLock::Acquired(file) => file,
        TemplateLock::TemplateReady => return Some(path),
        TemplateLock::Unavailable => return None,
    };
    if !path.exists() {
        let partial = dir.join(format!("{key}.{}.db", std::process::id()));
        let built = async {
            let store = Store::open(&partial).await.ok()?;
            store.checkpoint().await.ok()?;
            Some(())
        }
        .await;
        if built.is_none() || std::fs::rename(&partial, &path).is_err() {
            let _ = std::fs::remove_file(&partial);
            let _ = std::fs::remove_file(partial.with_extension("db-wal"));
            let _ = std::fs::remove_file(partial.with_extension("db-shm"));
            return None;
        }
        let _ = std::fs::remove_file(partial.with_extension("db-wal"));
        let _ = std::fs::remove_file(partial.with_extension("db-shm"));
    }
    drop(lock_file);
    Some(path)
}

/// Try the process-wide template lock once, without parking a runtime thread.
///
/// The outer poll owns the wait. A completed template has priority over a lock
/// another process still holds, since the caller only needs its path.
fn template_lock_attempt(lock_path: &Path, path: &Path) -> Option<TemplateLock> {
    let Ok(lock_file) = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(lock_path)
    else {
        return Some(TemplateLock::Unavailable);
    };
    match lock_file.try_lock() {
        Ok(()) => Some(TemplateLock::Acquired(lock_file)),
        Err(std::fs::TryLockError::WouldBlock) => {
            path.exists().then_some(TemplateLock::TemplateReady)
        }
        Err(_) => Some(TemplateLock::Unavailable),
    }
}

/// Poll for the process-wide template lock without parking a runtime thread.
async fn wait_for_template_lock(path: PathBuf, lock_path: PathBuf) -> TemplateLock {
    eventually_some(
        TIMEOUT,
        "another process's template store build",
        move || std::future::ready(template_lock_attempt(&lock_path, &path)),
    )
    .await
}

/// Poll a condition until it yields a value, bounding the wait by `patience`.
async fn eventually_some<T, F, Fut>(patience: Duration, what: &str, mut check: F) -> T
where
    F: FnMut() -> Fut,
    Fut: std::future::Future<Output = Option<T>>,
{
    tokio::time::timeout(patience, async {
        loop {
            if let Some(value) = check().await {
                return value;
            }
            // The poll interval: the check, not the clock, ends the wait.
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap_or_else(|_| panic!("timed out waiting for {what}"))
}

/// The outcomes that end the template-lock poll.
enum TemplateLock {
    /// This process owns the lock and must build the database if it is absent.
    Acquired(std::fs::File),
    /// Another process published the complete database before this one locked.
    TemplateReady,
    /// The cache directory is not writable or lockable; fall back to a fresh DB.
    Unavailable,
}

mod template_db_tests {
    use super::{TemplateLock, template_lock_attempt, try_template_db_in};

    #[test]
    fn a_published_template_ends_a_contended_lock_wait() {
        let dir = tempfile::tempdir().unwrap();
        let lock_path = dir.path().join("template.lock");
        let template_path = dir.path().join("template.db");
        let holder = std::fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(&lock_path)
            .unwrap();
        holder.try_lock().unwrap();

        assert!(template_lock_attempt(&lock_path, &template_path).is_none());
        std::fs::write(&template_path, "complete").unwrap();
        assert!(matches!(
            template_lock_attempt(&lock_path, &template_path),
            Some(TemplateLock::TemplateReady)
        ));
    }

    #[tokio::test]
    async fn unavailable_cache_dir_falls_back_without_panicking() {
        let dir = tempfile::tempdir().unwrap();
        let not_a_dir = dir.path().join("file-not-dir");
        std::fs::write(&not_a_dir, "occupied").unwrap();
        assert!(try_template_db_in(&not_a_dir).await.is_none());

        #[cfg(unix)]
        {
            use std::os::unix::fs::{MetadataExt, PermissionsExt};

            if std::fs::metadata(dir.path()).unwrap().uid() != 0 {
                let readonly = dir.path().join("readonly-cache");
                std::fs::create_dir(&readonly).unwrap();
                std::fs::set_permissions(&readonly, std::fs::Permissions::from_mode(0o555))
                    .unwrap();

                let result = try_template_db_in(&readonly).await;
                std::fs::set_permissions(&readonly, std::fs::Permissions::from_mode(0o755))
                    .unwrap();

                assert!(result.is_none());
            }
        }
    }

    #[cfg(unix)]
    #[test]
    fn template_cache_dir_is_private_and_rejects_symlinks() {
        use std::os::unix::fs::{MetadataExt, symlink};

        let base = tempfile::tempdir().unwrap();
        let probe = tempfile::tempdir().unwrap();
        let uid = std::fs::metadata(probe.path()).unwrap().uid();

        let cache = super::template_cache_dir_in(base.path(), probe.path()).unwrap();
        let meta = std::fs::symlink_metadata(&cache).unwrap();
        assert!(meta.is_dir());
        assert_eq!(meta.uid(), uid);
        assert_eq!(meta.mode() & 0o077, 0);

        let symlink_base = tempfile::tempdir().unwrap();
        let target = symlink_base.path().join("target");
        std::fs::create_dir(&target).unwrap();
        symlink(
            &target,
            symlink_base
                .path()
                .join(format!("ariadne-store-test-template-{uid}")),
        )
        .unwrap();
        assert!(super::template_cache_dir_in(symlink_base.path(), probe.path()).is_none());
    }
}

fn bash_choice(repository_id: &str, call_id: &str, selected: &str) -> NewLearnedPermission {
    NewLearnedPermission {
        repository_id: repository_id.into(),
        tool_name: "Bash".into(),
        key: r#"{"command":"git show <HASH>"}"#.into(),
        level: "command".into(),
        family: "git show".into(),
        risk_tags: vec![],
        scope: "repository".into(),
        tool_call: serde_json::json!({
            "toolCallId": call_id, "title": "git show", "kind": "execute",
            "rawInput": {"description": "Show", "command": "git show 94f07c0b"},
        }),
        options: serde_json::json!([
            {"optionId": "yes", "kind": "allow_once"},
            {"optionId": "no", "kind": "reject_once"},
        ]),
        selected_option: selected.into(),
        target: "learn".into(),
        output: None,
    }
}

/// Two choices with one repository, tool name, level and key keep one row:
/// the second replaces the first, scope included, and keeps its id and
/// `created_at`; the row carries the key, the level, the family, the tags
/// and the scope.
/// The raw input is kept whole, its keys sorted.
#[tokio::test]
async fn learned_permissions_keep_one_row_per_repository_tool_level_and_key() {
    let (store, _dir) = test_store().await;
    let repo = store
        .create_repository(NewRepository {
            auto_merge: None,
            landing: None,
            specification: None,
            default_workflow: None,
            path: "/tmp/learned-repo".into(),
            base_branch: "main".into(),
            description: None,
            permission_mode: Some(PermissionMode::Learn),
        })
        .await
        .unwrap();
    let mut changes = store.watch_changes().expect("the only watcher");
    let mut widened = bash_choice(&repo.id, "call-1", "yes");
    widened.scope = "all".into();
    let first = store.record_learned_permission(widened).await.unwrap();
    assert_eq!(first.scope, "all");
    assert!(matches!(
        changes.recv().await.unwrap(),
        Change::LearnedPermissionCreated(_)
    ));
    let mut again = bash_choice(&repo.id, "call-2", "no");
    again.tool_call["rawInput"] =
        serde_json::json!({"command": "git show ff3c04a5 2>&1", "description": "Show it"});
    again.risk_tags = vec!["remote".into(), "force".into()];
    again.target = "ai".into();
    again.output = Some(serde_json::json!({"label": "deny", "danger": 0.9}));
    let first_updated_at = chrono::DateTime::parse_from_rfc3339(&first.updated_at)
        .unwrap()
        .with_timezone(&chrono::Utc);
    let next_millisecond = first_updated_at + chrono::Duration::milliseconds(20);
    while chrono::Utc::now() < next_millisecond {
        tokio::task::yield_now().await;
    }
    let second = store.record_learned_permission(again).await.unwrap();
    assert!(matches!(
        changes.recv().await.unwrap(),
        Change::LearnedPermissionUpdated(_)
    ));

    assert_eq!(second.id, first.id);
    assert_eq!(second.created_at, first.created_at);
    assert!(second.updated_at > first.updated_at);
    assert_eq!(second.key, r#"{"command":"git show <HASH>"}"#);
    assert_eq!(second.level, "command");
    assert_eq!(second.family, "git show");
    assert_eq!(second.risk_tags, r#"["remote","force"]"#);
    assert_eq!(second.scope, "repository", "a later choice sets the scope");
    assert_eq!(second.selected_option, "no");
    assert_eq!(second.target, "ai");
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(second.output.as_deref().unwrap()).unwrap(),
        serde_json::json!({"label": "deny", "danger": 0.9})
    );
    let tool_call: serde_json::Value = serde_json::from_str(&second.tool_call).unwrap();
    assert_eq!(tool_call["toolCallId"], "call-2");
    assert!(
        second
            .tool_call
            .contains(r#""rawInput":{"command":"git show ff3c04a5 2>&1","description":"Show it"}"#),
        "rawInput is stored whole with sorted keys: {}",
        second.tool_call
    );
    assert_eq!(
        store
            .list_learned_permissions(Some(&repo.id))
            .await
            .unwrap(),
        vec![second.clone()]
    );

    let find = |level: &'static str, key: &'static str| {
        let store = store.clone();
        let repo_id = repo.id.clone();
        async move {
            store
                .find_learned_permission(&repo_id, "Bash", level, key)
                .await
                .unwrap()
        }
    };
    assert_eq!(
        find("command", r#"{"command":"git log"}"#).await,
        None,
        "another key is another row"
    );
    assert_eq!(
        find("family", r#"{"command":"git show <HASH>"}"#).await,
        None,
        "another level is another row"
    );
    assert_eq!(
        find("command", r#"{"command":"git show <HASH>"}"#).await,
        Some(second.clone())
    );

    let deleted = store.delete_learned_permission(&first.id).await.unwrap();
    assert_eq!(deleted.id, first.id);
    assert!(
        store
            .list_learned_permissions(None)
            .await
            .unwrap()
            .is_empty()
    );
}

/// A fresh database holds the learned permissions table with exactly its
/// fifteen columns.
#[tokio::test]
async fn a_fresh_database_holds_the_fifteen_learned_permission_columns() {
    use sqlx::Connection;
    let expected = [
        "id",
        "repository_id",
        "tool_name",
        "key",
        "level",
        "family",
        "risk_tags",
        "scope",
        "tool_call",
        "options",
        "selected_option",
        "target",
        "output",
        "created_at",
        "updated_at",
    ];
    let (store, dir) = test_store().await;
    drop(store);
    let mut fresh = sqlx::SqliteConnection::connect(&format!(
        "sqlite://{}",
        dir.path().join("test.db").display()
    ))
    .await
    .unwrap();
    let columns: Vec<String> =
        sqlx::query_scalar("SELECT name FROM pragma_table_info('learned_permissions')")
            .fetch_all(&mut fresh)
            .await
            .unwrap();
    assert_eq!(columns, expected);
}

/// A repository's own row for a key wins over an `all` row of another
/// repository with the same tool name, level and key; an `all` row answers
/// for a repository that holds none of its own.
#[tokio::test]
async fn a_repository_row_wins_over_an_all_row_of_another_repository() {
    let (store, _dir) = test_store().await;
    let repo_a = store
        .create_repository(NewRepository {
            auto_merge: None,
            landing: None,
            specification: None,
            default_workflow: None,
            path: "/tmp/learned-repo-a".into(),
            base_branch: "main".into(),
            description: None,
            permission_mode: Some(PermissionMode::Learn),
        })
        .await
        .unwrap();
    let repo_b = store
        .create_repository(NewRepository {
            auto_merge: None,
            landing: None,
            specification: None,
            default_workflow: None,
            path: "/tmp/learned-repo-b".into(),
            base_branch: "main".into(),
            description: None,
            permission_mode: Some(PermissionMode::Learn),
        })
        .await
        .unwrap();
    let repo_c = store
        .create_repository(NewRepository {
            auto_merge: None,
            landing: None,
            specification: None,
            default_workflow: None,
            path: "/tmp/learned-repo-c".into(),
            base_branch: "main".into(),
            description: None,
            permission_mode: Some(PermissionMode::Learn),
        })
        .await
        .unwrap();

    assert_eq!(
        store
            .find_learned_permission(
                &repo_b.id,
                "Bash",
                "command",
                r#"{"command":"git show <HASH>"}"#
            )
            .await
            .unwrap(),
        None,
        "no row anywhere yet"
    );

    let mut widened = bash_choice(&repo_a.id, "call-1", "yes");
    widened.scope = "all".into();
    let all_row = store.record_learned_permission(widened).await.unwrap();

    assert_eq!(
        store
            .find_learned_permission(
                &repo_b.id,
                "Bash",
                "command",
                r#"{"command":"git show <HASH>"}"#
            )
            .await
            .unwrap(),
        Some(all_row.clone()),
        "the all-scoped row answers a repository that holds none of its own"
    );

    let own = store
        .record_learned_permission(bash_choice(&repo_b.id, "call-2", "no"))
        .await
        .unwrap();
    assert_eq!(own.scope, "repository");

    assert_eq!(
        store
            .find_learned_permission(
                &repo_b.id,
                "Bash",
                "command",
                r#"{"command":"git show <HASH>"}"#
            )
            .await
            .unwrap(),
        Some(own),
        "the repository's own row wins over another repository's all-scoped row"
    );
    assert_eq!(
        store
            .find_learned_permission(
                &repo_c.id,
                "Bash",
                "command",
                r#"{"command":"git show <HASH>"}"#
            )
            .await
            .unwrap(),
        Some(all_row),
        "a third repository with no row of its own still gets the all-scoped row"
    );
}

#[tokio::test]
async fn a_loose_session_round_trips_without_a_goal_task_or_seat() {
    let (store, dir) = test_store().await;
    let session = store
        .create_session(NewSession {
            goal_id: None,
            task_id: None,
            seat: None,
            task_agent_id: None,
            model: "stub:test-model".into(),
            effort: None,
            worktree_path: Some("/work/outside".into()),
            pull_request_id: None,
        })
        .await
        .unwrap();
    store
        .set_session_internal_id(&session.id, "outside-1")
        .await
        .unwrap();
    store.close().await;
    let store = Store::open(dir.path().join("test.db")).await.unwrap();
    let session = store.get_session(&session.id).await.unwrap();
    assert_eq!(session.model, "stub:test-model");
    assert_eq!(session.goal_id, None);
    assert_eq!(session.task_id, None);
    assert_eq!(session.seat(), None);
    assert_eq!(session.internal_session_id.as_deref(), Some("outside-1"));
    assert_eq!(session.worktree_path.as_deref(), Some("/work/outside"));
}

#[tokio::test]
async fn model_ranks_survive_reopen_and_clear_independently_of_enabled() {
    use ariadne_core::models::ModelRank;

    let (store, dir) = test_store().await;
    let id = "stub:provider/model:1";
    assert!(store.model_ranks().await.unwrap().is_empty());
    store
        .set_model_rank(id, Some(ModelRank::Frontier))
        .await
        .unwrap();
    store
        .set_model_rank(id, Some(ModelRank::Fast))
        .await
        .unwrap();
    store.set_model_enabled(id, false).await.unwrap();
    store.close().await;
    let store = Store::open(dir.path().join("test.db")).await.unwrap();
    let ranks = store.model_ranks().await.unwrap();
    assert_eq!(ranks.len(), 1);
    assert_eq!(ranks.get(id), Some(&ModelRank::Fast));
    assert!(store.disabled_models().await.unwrap().contains(id));
    store.set_model_rank(id, None).await.unwrap();
    store.set_model_rank(id, None).await.unwrap();
    store.close().await;
    let store = Store::open(dir.path().join("test.db")).await.unwrap();
    assert!(store.model_ranks().await.unwrap().is_empty());
    assert!(store.disabled_models().await.unwrap().contains(id));
}

#[tokio::test]
async fn one_acp_index_survives_reopen_and_each_download_replaces_it() {
    let (store, dir) = test_store().await;
    assert!(store.acp_registry_index().await.unwrap().is_none());
    store
        .put_acp_registry_index("https://first.example/index", r#"{"agents":[]}"#)
        .await
        .unwrap();
    let first = store.acp_registry_index().await.unwrap().unwrap();
    store.close().await;
    let store = Store::open(dir.path().join("test.db")).await.unwrap();
    assert_eq!(store.acp_registry_index().await.unwrap().unwrap(), first);
    let document = r#"{"agents":[{"id":"new"}]}"#;
    store
        .put_acp_registry_index("https://second.example/index", document)
        .await
        .unwrap();
    let second = store.acp_registry_index().await.unwrap().unwrap();
    assert_eq!(second.url, "https://second.example/index");
    assert_eq!(second.document, document);
    assert!(chrono::DateTime::parse_from_rfc3339(&second.fetched_at).is_ok());
}

/// The schema names an agent only by the registry id at the head of a pin:
/// no table keeps an agent kind beside it, and a session is its row, its
/// agent, conversation and optional session location.
#[tokio::test]
async fn the_schema_names_agents_by_registry_id_alone() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test.db");
    let _store = Store::open(&path).await.unwrap();
    let pool = sqlx::SqlitePool::connect(&format!("sqlite://{}", path.display()))
        .await
        .unwrap();
    let schemas: Vec<(String, String)> =
        sqlx::query_as("SELECT name, sql FROM sqlite_master WHERE type = 'table'")
            .fetch_all(&pool)
            .await
            .unwrap();
    for (table, schema) in schemas {
        assert!(!schema.contains("agent_kind"), "{table}: {schema}");
    }
    let columns: Vec<String> = sqlx::query_scalar("SELECT name FROM pragma_table_info(?)")
        .bind("agent_sessions")
        .fetch_all(&pool)
        .await
        .unwrap();
    assert_eq!(
        columns,
        [
            "id",
            "goal_id",
            "task_id",
            "seat",
            "task_agent_id",
            "internal_session_id",
            "worktree_path",
            "status",
            "last_activity_at",
            "created_at",
            "ended_at",
            "attention_reason",
            "attention_since",
            "model",
            "effort",
            "context_used",
            "context_size",
            "launched_at",
            "launch_id",
            "switched_from",
            "pull_request_id",
            "place",
            "display_launch_id",
            "display_state",
            "agent_version",
        ]
    );
    let config: Vec<String> = sqlx::query_scalar("SELECT name FROM pragma_table_info(?)")
        .bind("agent_configs")
        .fetch_all(&pool)
        .await
        .unwrap();
    assert_eq!(config, ["agent_id", "extra_flags", "updated_at"]);
}

/// The record of an installed agent and the version of a session are what a
/// daemon starts from after a restart (agent-install).
#[tokio::test]
async fn agent_install_records_survive_reopening() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test.db");
    let store = Store::open(&path).await.unwrap();
    let record = |version: &str| InstalledAgent {
        id: "goose".into(),
        version: version.into(),
        kind: "binary".into(),
        entry: r#"{"id":"goose"}"#.into(),
        program: "dist/goose".into(),
        args: r#"["acp"]"#.into(),
        env: r#"{"KEY":"value"}"#.into(),
        installed_at: String::new(),
    };
    store.put_installed_agent(&record("1.0.0")).await.unwrap();
    store.put_installed_agent(&record("2.0.0")).await.unwrap();
    let other = InstalledAgent {
        id: "amp".into(),
        ..record("1.0.0")
    };
    store.put_installed_agent(&other).await.unwrap();
    store
        .put_acp_catalog("amp", &["amp".into()], "1.0.0", "{}")
        .await
        .unwrap();
    assert_eq!(store.synced_agent_set().await.unwrap(), None);
    for set in ["[]", r#"[{"id":"goose"}]"#] {
        store.put_synced_agent_set(set).await.unwrap();
    }
    let new_session = || NewSession {
        goal_id: None,
        task_id: None,
        seat: None,
        task_agent_id: None,
        model: "goose:test-model".into(),
        effort: None,
        worktree_path: None,
        pull_request_id: None,
    };
    let installed = store.create_session(new_session()).await.unwrap();
    let custom = store.create_session(new_session()).await.unwrap();
    for (id, version) in [
        (&installed.id, Some("2.0.0")),
        (&custom.id, Some("1.0.0")),
        (&custom.id, None),
    ] {
        store.set_session_agent_version(id, version).await.unwrap();
    }
    store.close().await;

    let store = Store::open(&path).await.unwrap();
    let set = store.synced_agent_set().await.unwrap();
    assert_eq!(set.as_deref(), Some(r#"[{"id":"goose"}]"#), "the last set");
    store.delete_synced_agent_set().await.unwrap();
    assert_eq!(store.synced_agent_set().await.unwrap(), None);
    let kept = store.installed_agents().await.unwrap();
    assert_eq!(kept.len(), 2, "one record for each agent");
    let goose = store.installed_agent("goose").await.unwrap().unwrap();
    assert_eq!(goose.version, "2.0.0");
    assert_eq!(goose.kind, "binary");
    assert_eq!(goose.entry, r#"{"id":"goose"}"#);
    assert_eq!(goose.program, "dist/goose");
    assert_eq!(goose.args(), ["acp"]);
    assert_eq!(goose.env()["KEY"], "value");
    assert!(!goose.installed_at.is_empty());
    let session = store.get_session(&installed.id).await.unwrap();
    assert_eq!(session.agent_version.as_deref(), Some("2.0.0"));
    let session = store.get_session(&custom.id).await.unwrap();
    assert_eq!(session.agent_version, None, "a custom agent has no version");

    // The catalog goes only where the caller says that it is the agent's.
    store.delete_installed_agent("amp", false).await.unwrap();
    assert_eq!(store.installed_agent("amp").await.unwrap(), None);
    assert_eq!(store.list_acp_catalogs().await.unwrap().len(), 1);
    store.delete_installed_agent("amp", true).await.unwrap();
    assert!(store.list_acp_catalogs().await.unwrap().is_empty());
}

/// The pin every seeded agent runs on: a model is required everywhere, so the
/// fixtures name one and the tests that care name their own.
fn pin(model: &str) -> AgentPin {
    AgentPin {
        model: model.into(),
        effort: None,
    }
}

/// The pin the fixtures default to.
fn default_pin() -> AgentPin {
    pin("stub:test-model")
}

/// A registered repository, on a path of its own so goals can be seeded side
/// by side (one registration per path and base branch).
async fn seed_repository(store: &Store) -> Repository {
    store
        .create_repository(NewRepository {
            auto_merge: None,
            landing: None,
            specification: None,
            default_workflow: None,
            path: format!("/tmp/repo-{}", ariadne_core::id::new_id()),
            base_branch: "main".into(),
            description: None,
            permission_mode: None,
        })
        .await
        .unwrap()
}

async fn seed_goal(store: &Store) -> (Goal, Repository) {
    let repo = seed_repository(store).await;
    let goal = store
        .create_goal(NewGoal {
            base_branch: None,
            workflow: None,
            issue_url: None,
            title: "Test goal".into(),
            description: "desc".into(),
            repository_id: repo.id.clone(),
            pin: default_pin(),
        })
        .await
        .unwrap();
    (goal, repo)
}

/// The ramp almost every test starts on: a fresh database holding one goal,
/// the repository that goal works in, and one task on it.
struct World {
    store: Store,
    goal: Goal,
    repo: Repository,
    task: Task,
    /// Kept for its Drop: the database lives in it.
    _dir: tempfile::TempDir,
}

impl World {
    async fn new() -> Self {
        let (store, dir) = test_store().await;
        let (goal, repo) = seed_goal(&store).await;
        let task = seed_task(&store, &goal, &repo, vec![]).await;
        Self {
            store,
            goal,
            repo,
            task,
            _dir: dir,
        }
    }

    /// A session in this world's goal, on its task unless `task_id` says
    /// otherwise — an orchestrator's has none.
    async fn session(
        &self,
        seat: Seat,
        agent_id: Option<&str>,
        task_id: Option<&str>,
    ) -> AgentSession {
        self.store
            .create_session(NewSession {
                goal_id: Some(self.goal.id.clone()),
                task_id: task_id.map(str::to_string),
                seat: Some(seat),
                task_agent_id: agent_id.map(str::to_string),
                model: "stub:test-model".into(),
                effort: None,
                worktree_path: Some("/tmp/wt".into()),
                pull_request_id: None,
            })
            .await
            .unwrap()
    }

    /// A session of the agent of this world's task's `develop` column: the
    /// one that works first, and the one most tests mean by "the agent".
    async fn agent_session(&self) -> AgentSession {
        let agent = agent_of(&self.store, &self.task, "develop").await;
        self.session(Seat::Agent, Some(&agent.id), Some(&self.task.id))
            .await
    }

    /// A session of the agent of this world's task's `review` column.
    async fn review_session(&self) -> AgentSession {
        let agent = agent_of(&self.store, &self.task, "review").await;
        self.session(Seat::Agent, Some(&agent.id), Some(&self.task.id))
            .await
    }

    /// This world's task as it now stands.
    async fn task(&self) -> Task {
        self.store.get_task(&self.task.id).await.unwrap()
    }
}

/// The commit every task walked to `finished` by [`walk_to`] lands as.
const LANDED_AS: &str = "abc123";

/// Walk a task up the happy path from wherever it is to `upto`: the daemon
/// readies and starts it at its first column, and from there the agent of
/// each column moves it to the next one and the last column's agent ends it
/// as finished, landed as [`LANDED_AS`].
///
/// `upto` is one of `ready`, `in_progress` and `finished`; a task already at
/// or past it is left where it is.
async fn walk_to(store: &Store, task_id: &str, upto: TaskStatus) -> Task {
    let mut task = store.get_task(task_id).await.unwrap();
    if task.status() == TaskStatus::Pending {
        task = store
            .transition_task(task_id, TaskStatus::Ready, Actor::Daemon, None, None)
            .await
            .unwrap();
    }
    if upto == TaskStatus::Ready {
        return task;
    }
    if task.status() == TaskStatus::Ready {
        task = store.start_first_step(task_id).await.unwrap();
    }
    if upto == TaskStatus::InProgress {
        return task;
    }
    let steps = store
        .goal_steps(task.goal_id.as_deref().unwrap())
        .await
        .unwrap();
    let at = steps
        .iter()
        .position(|step| Some(&step.id) == task.step.as_ref())
        .expect("a task in progress is in one of its goal's columns");
    for next in &steps[at + 1..] {
        store
            .move_step(task_id, &next.id, Actor::Agent, "done here", None)
            .await
            .unwrap();
    }
    let last = &steps[steps.len() - 1].id;
    store
        .end_step(
            task_id,
            Some(last),
            TaskStatus::Finished,
            "landed",
            Some(LANDED_AS),
        )
        .await
        .unwrap()
}

/// The agent of one column of a task.
async fn agent_of(store: &Store, task: &Task, step: &str) -> TaskAgent {
    store
        .list_task_agents(&task.id)
        .await
        .unwrap()
        .into_iter()
        .find(|agent| agent.step == step)
        .unwrap_or_else(|| panic!("task {} has no agent on {step}", task.id))
}

/// One agent per column of `goal`'s workflow, each on its column's own
/// skills and on the default pin.
async fn column_agents(store: &Store, goal: &Goal) -> Vec<NewTaskAgent> {
    store
        .goal_steps(&goal.id)
        .await
        .unwrap()
        .into_iter()
        .filter(|step| step.session.is_none())
        .map(|step| NewTaskAgent::new(step.id, Vec::<String>::new(), default_pin()))
        .collect()
}

async fn seed_task(store: &Store, goal: &Goal, repo: &Repository, deps: Vec<String>) -> Task {
    store
        .create_task(NewTask {
            goal_id: goal.id.clone(),
            repo_id: repo.id.clone(),
            title: "task".into(),
            description: "do things".into(),
            agents: column_agents(store, goal).await,
            depends_on: deps,
        })
        .await
        .unwrap()
}

/// A fresh database holds no flags: an agent nobody configured is launched
/// with its registry command alone.
#[tokio::test]
async fn an_agent_nobody_configured_has_no_flags() {
    let (store, _dir) = test_store().await;
    assert!(store.list_agent_configs().await.unwrap().is_empty());
    assert!(store.agent_flags("codex-acp").await.unwrap().is_empty());
}

/// The flags are the user's to replace, emptying them included, and one
/// agent's flags are its own.
#[tokio::test]
async fn agent_config_flags_are_replaced_whole() {
    let (store, _dir) = test_store().await;
    let updated = store
        .update_agent_config("claude-agent-acp", vec!["--verbose".into()])
        .await
        .unwrap();
    assert_eq!(updated.agent_id, "claude-agent-acp");
    assert_eq!(updated.extra_flags(), vec!["--verbose".to_string()]);
    store
        .update_agent_config("codex-acp", vec!["--quiet".into()])
        .await
        .unwrap();
    let emptied = store
        .update_agent_config("codex-acp", vec![])
        .await
        .unwrap();
    assert!(emptied.extra_flags().is_empty());
    // The edit is read back from the database, and one agent's flags are its
    // own: emptying codex left claude alone.
    assert_eq!(
        store.agent_flags("claude-agent-acp").await.unwrap(),
        vec!["--verbose".to_string()]
    );
    assert!(store.agent_flags("codex-acp").await.unwrap().is_empty());
}

/// One catalog per agent: a newer read replaces the older one whole, and one
/// agent's catalog is its own.
#[tokio::test]
async fn an_acp_catalog_is_kept_per_agent_and_replaced_by_a_newer_read() {
    let (store, _dir) = test_store().await;
    assert!(store.list_acp_catalogs().await.unwrap().is_empty());
    let command = vec!["codex-acp".to_string()];
    store
        .put_acp_catalog("codex-acp", &command, "1.0", r#"{"models":[]}"#)
        .await
        .unwrap();
    store
        .put_acp_catalog(
            "opencode-acp",
            &["opencode".into(), "acp".into()],
            "1.18",
            "{}",
        )
        .await
        .unwrap();
    let replaced = store
        .put_acp_catalog("codex-acp", &command, "1.1", r#"{"models":["m"]}"#)
        .await
        .unwrap();
    assert_eq!(replaced.version, "1.1");
    assert_eq!(replaced.command(), command);

    let kept = store.list_acp_catalogs().await.unwrap();
    assert_eq!(
        kept.iter()
            .map(|row| (
                row.agent_id.as_str(),
                row.version.as_str(),
                row.catalog.as_str()
            ))
            .collect::<Vec<_>>(),
        [
            ("codex-acp", "1.1", r#"{"models":["m"]}"#),
            ("opencode-acp", "1.18", "{}"),
        ]
    );
}

#[tokio::test]
async fn repository_crud_and_unique_path_branch() {
    let (store, _dir) = test_store().await;
    let repo = store
        .create_repository(NewRepository {
            auto_merge: None,
            landing: None,
            specification: None,
            default_workflow: None,
            path: "/tmp/repo".into(),
            base_branch: "main".into(),
            description: Some("the one repo".into()),
            permission_mode: None,
        })
        .await
        .unwrap();
    assert_eq!(repo.path, "/tmp/repo");
    assert_eq!(repo.description.as_deref(), Some("the one repo"));
    // A repository registered without a mode approves on its own, and one
    // registered without a workflow lands its goals on the base branch.
    assert_eq!(repo.permission_mode(), PermissionMode::Auto);
    assert_eq!(repo.default_workflow, DEFAULT_WORKFLOW);

    // The same checkout on another branch is a different repository.
    let other = store
        .create_repository(NewRepository {
            auto_merge: None,
            landing: None,
            specification: None,
            default_workflow: Some(PULL_REQUEST_WORKFLOW.into()),
            path: "/tmp/repo".into(),
            base_branch: "next".into(),
            description: None,
            permission_mode: Some(PermissionMode::Learn),
        })
        .await
        .unwrap();
    assert!(other.description.is_none());
    assert_eq!(other.permission_mode(), PermissionMode::Learn);
    assert_eq!(other.default_workflow, PULL_REQUEST_WORKFLOW);
    assert_eq!(store.list_repositories().await.unwrap().len(), 2);

    // A default workflow is a reference into the catalog, so a name nothing
    // answers to is refused, at registration and at an edit alike.
    assert!(matches!(
        store
            .create_repository(NewRepository {
                auto_merge: None,
                landing: None,
                specification: None,
                default_workflow: Some("no-such-workflow".into()),
                path: "/tmp/elsewhere".into(),
                base_branch: "main".into(),
                description: None,
                permission_mode: None,
            })
            .await,
        Err(StoreError::NotFound {
            entity: "workflow",
            ..
        })
    ));
    assert!(matches!(
        store
            .update_repository(
                &repo.id,
                RepositoryUpdate {
                    auto_merge: None,
                    landing: None,
                    specification: None,
                    default_workflow: Some("no-such-workflow".into()),
                    ..Default::default()
                },
            )
            .await,
        Err(StoreError::NotFound {
            entity: "workflow",
            ..
        })
    ));

    // (path, base_branch) is unique.
    let dup = store
        .create_repository(NewRepository {
            auto_merge: None,
            landing: None,
            specification: None,
            default_workflow: None,
            path: "/tmp/repo".into(),
            base_branch: "main".into(),
            description: None,
            permission_mode: None,
        })
        .await;
    assert!(matches!(dup, Err(StoreError::Conflict(_))));

    // Partial update: the branch moves, the description is cleared, the
    // mode and the workflow change, the path stays exactly as it was.
    let edited = store
        .update_repository(
            &repo.id,
            RepositoryUpdate {
                base_branch: Some("trunk".into()),
                description: Some(None),
                permission_mode: Some(PermissionMode::Ask),
                default_workflow: Some(PULL_REQUEST_WORKFLOW.into()),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(edited.path, "/tmp/repo");
    assert_eq!(edited.base_branch, "trunk");
    assert!(edited.description.is_none());
    assert_eq!(edited.permission_mode(), PermissionMode::Ask);
    assert_eq!(edited.default_workflow, PULL_REQUEST_WORKFLOW);

    // An update that names neither the mode, the flag, nor the workflow
    // keeps them.
    let renamed = store
        .update_repository(
            &repo.id,
            RepositoryUpdate {
                description: Some(Some("renamed".into())),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(renamed.permission_mode(), PermissionMode::Ask);
    assert_eq!(renamed.default_workflow, PULL_REQUEST_WORKFLOW);

    // An update onto a taken (path, base_branch) conflicts like a create.
    assert!(matches!(
        store
            .update_repository(
                &edited.id,
                RepositoryUpdate {
                    base_branch: Some("next".into()),
                    ..Default::default()
                },
            )
            .await,
        Err(StoreError::Conflict(_))
    ));

    // Nothing holds this one, so it goes.
    store.delete_repository(&edited.id).await.unwrap();
    assert!(matches!(
        store.get_repository(&edited.id).await,
        Err(StoreError::NotFound { .. })
    ));
    assert!(matches!(
        store.delete_repository(&edited.id).await,
        Err(StoreError::NotFound { .. })
    ));
}

/// How a goal's tasks run is its workflow, chosen once for the whole goal
/// and snapshotted into its columns. A goal created with no workflow takes
/// the default workflow of its repository. A goal can name a different one.
#[tokio::test]
async fn a_goal_created_with_no_workflow_takes_its_repositorys_default() {
    async fn register(store: &Store, path: String, default_workflow: Option<&str>) -> Repository {
        store
            .create_repository(NewRepository {
                auto_merge: None,
                landing: None,
                specification: None,
                default_workflow: default_workflow.map(str::to_string),
                path,
                base_branch: "main".into(),
                description: None,
                permission_mode: None,
            })
            .await
            .unwrap()
    }
    let (store, _dir) = test_store().await;
    let suffix = ariadne_core::id::new_id();
    let by_request = register(
        &store,
        format!("/tmp/a-{suffix}"),
        Some(PULL_REQUEST_WORKFLOW),
    )
    .await;
    let by_merge = register(&store, format!("/tmp/b-{suffix}"), None).await;
    let goal_on = |workflow: Option<&str>, repository_id: String| NewGoal {
        base_branch: None,
        workflow: workflow.map(str::to_string),
        issue_url: None,
        title: "Ship it".into(),
        description: String::new(),
        repository_id,
        pin: default_pin(),
    };
    let column_ids = |steps: Vec<GoalStep>| steps.into_iter().map(|s| s.id).collect::<Vec<_>>();

    // Nothing said, one repository: the goal runs on that repository's
    // default, and its columns are that workflow's.
    let goal = store
        .create_goal(goal_on(None, by_merge.id.clone()))
        .await
        .unwrap();
    assert_eq!(goal.workflow, DEFAULT_WORKFLOW);
    assert_eq!(
        column_ids(store.goal_steps(&goal.id).await.unwrap()),
        ["develop", "review", "merge"]
    );

    let goal = store
        .create_goal(goal_on(None, by_request.id.clone()))
        .await
        .unwrap();
    assert_eq!(goal.workflow, PULL_REQUEST_WORKFLOW);
    assert_eq!(
        column_ids(store.goal_steps(&goal.id).await.unwrap()),
        ["develop", "review", "pr"]
    );

    // The named workflow overrides the repository's default.
    let goal = store
        .create_goal(goal_on(Some(DEFAULT_WORKFLOW), by_request.id))
        .await
        .unwrap();
    assert_eq!(goal.workflow, DEFAULT_WORKFLOW);
    assert_eq!(
        column_ids(store.goal_steps(&goal.id).await.unwrap()).last(),
        Some(&"merge".to_string())
    );

    // And a name nothing answers to refuses the whole creation.
    assert!(matches!(
        store
            .create_goal(goal_on(Some("no-such-workflow"), by_merge.id))
            .await,
        Err(StoreError::NotFound {
            entity: "workflow",
            ..
        })
    ));
    assert_eq!(store.list_goals(&[]).await.unwrap().len(), 3);
}

#[tokio::test]
async fn a_goal_reads_its_repository_live() {
    let (store, _dir) = test_store().await;
    let api = seed_repository(&store).await;

    let goal = store
        .create_goal(NewGoal {
            base_branch: None,
            workflow: None,
            issue_url: None,
            title: "Goal".into(),
            description: "desc".into(),
            repository_id: api.id.clone(),
            pin: default_pin(),
        })
        .await
        .unwrap();
    assert_eq!(goal.repository_id, api.id);
    let task = seed_task(&store, &goal, &api, vec![]).await;

    // Editing the repository moves the goal and the task with it.
    store
        .update_repository(
            &api.id,
            RepositoryUpdate {
                base_branch: Some("trunk".into()),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    let repository = store.get_goal_repository(&goal.id).await.unwrap();
    assert_eq!(repository.id, api.id);
    assert_eq!(repository.base_branch, "trunk");
    let listed = store.list_goals(&[]).await.unwrap();
    assert_eq!(listed[0].repository_id, api.id);
    let of_task = store.get_repository(&task.repo_id).await.unwrap();
    assert_eq!(of_task.base_branch, "trunk");
}

#[tokio::test]
async fn a_goal_needs_a_repository_that_exists() {
    let (store, _dir) = test_store().await;
    let repo = seed_repository(&store).await;
    let new_goal = |repository_id: String| NewGoal {
        base_branch: None,
        workflow: None,
        issue_url: None,
        title: "Goal".into(),
        description: "desc".into(),
        repository_id,
        pin: default_pin(),
    };

    assert!(matches!(
        store.create_goal(new_goal("nosuchrepo".into())).await,
        Err(StoreError::NotFound {
            entity: "repository",
            ..
        })
    ));
    // The unknown id refused the whole creation: no half-written goal.
    assert!(store.list_goals(&[]).await.unwrap().is_empty());

    // A new task uses the repository of its goal.
    let goal = store.create_goal(new_goal(repo.id)).await.unwrap();
    let unrelated = seed_repository(&store).await;
    assert!(matches!(
        store
            .create_task(NewTask {
                goal_id: goal.id.clone(),
                repo_id: unrelated.id,
                title: "task".into(),
                description: "do things".into(),
                agents: column_agents(&store, &goal).await,
                depends_on: vec![],
            })
            .await,
        Err(StoreError::Invalid(_))
    ));
}

/// Deleting a repository out from under a goal would leave it pointing at
/// nothing, so the refusal names who is holding it.
#[tokio::test]
async fn a_repository_a_goal_holds_cannot_be_deleted() {
    let w = World::new().await;

    let err = w.store.delete_repository(&w.repo.id).await.unwrap_err();
    let StoreError::Conflict(message) = err else {
        panic!("expected a conflict, got {err:?}");
    };
    assert!(message.contains("1 goal"), "{message}");
    assert!(message.contains("1 task"), "{message}");

    // Nothing holds it once the goal (and with it the task) is gone.
    w.store.delete_goal(&w.goal.id).await.unwrap();
    w.store.delete_repository(&w.repo.id).await.unwrap();
}

/// A task branch reads like a contributor's: the title, slugged and clipped to
/// a word boundary, with the tail of the id to tell two of them apart. Nothing
/// in it says Ariadne — this name is what shows on a published request.
#[tokio::test]
async fn task_branch_is_named_after_the_title() {
    let w = World::new().await;
    let task = w
        .store
        .create_task(NewTask {
            goal_id: w.goal.id.clone(),
            repo_id: w.repo.id.clone(),
            title: "Fix the merging briefing: real fetch/rebase".into(),
            description: "d".into(),
            agents: column_agents(&w.store, &w.goal).await,
            depends_on: vec![],
        })
        .await
        .unwrap();

    let tail = &task.id[task.id.len() - 6..];
    assert_eq!(
        task.branch,
        format!("fix-the-merging-briefing-real-fetch-{tail}")
    );
    assert!(!task.branch.contains("ariadne"), "{}", task.branch);
}

/// A start records the branches in conflict for the column that it enters,
/// and the next start replaces them: a retry that merged cleanly has none.
#[tokio::test]
async fn a_start_replaces_the_merge_conflicts_of_the_start_before() {
    let w = World::new().await;
    let store = &w.store;
    let to = async |status: TaskStatus| {
        store
            .transition_task(&w.task.id, status, Actor::Daemon, None, None)
            .await
            .unwrap()
    };
    let conflict = |branch: &str, files: &[&str]| MergeConflict {
        branch: branch.into(),
        commit: format!("tip-of-{branch}"),
        files: files.iter().map(|file| file.to_string()).collect(),
    };
    let first = [
        conflict("engine", &["a, b.rs", "c.rs"]),
        conflict("aft", &[]),
    ];

    to(TaskStatus::Ready).await;
    store
        .start_first_step_in_conflict(&w.task.id, &first)
        .await
        .unwrap();
    let of = async |step: &str| store.merge_conflicts(&w.task.id, step).await.unwrap();
    assert_eq!(of("develop").await, first);
    assert_eq!(of("review").await, []);

    to(TaskStatus::Failed).await;
    to(TaskStatus::Ready).await;
    store.start_first_step(&w.task.id).await.unwrap();
    assert_eq!(of("develop").await, []);
}

/// The happy path of a stepped task, one move at a time: the daemon readies
/// it and starts it at its first column, the agent of each column moves it
/// to the next one, and the last column's agent ends it as finished with the
/// commit it landed as. The status is `in_progress` from the first column to
/// the last; only the column moves, and every move is audited with the
/// column it left and the one it entered.
#[tokio::test]
async fn task_happy_path_to_finished() {
    let w = World::new().await;
    let store = &w.store;
    assert_eq!(w.task.status(), TaskStatus::Pending);
    assert_eq!(w.task.step, None, "no column before the first one");

    let ready = store
        .transition_task(&w.task.id, TaskStatus::Ready, Actor::Daemon, None, None)
        .await
        .unwrap();
    assert_eq!(ready.status(), TaskStatus::Ready);
    assert_eq!(ready.step, None);

    let started = store.start_first_step(&w.task.id).await.unwrap();
    assert_eq!(started.status(), TaskStatus::InProgress);
    assert_eq!(started.step.as_deref(), Some("develop"));

    let reviewing = store
        .move_step(&w.task.id, "review", Actor::Agent, "committed", None)
        .await
        .unwrap();
    assert_eq!(reviewing.status(), TaskStatus::InProgress);
    assert_eq!(reviewing.step.as_deref(), Some("review"));

    let merging = store
        .move_step(&w.task.id, "merge", Actor::Agent, "passed", None)
        .await
        .unwrap();
    assert_eq!(merging.status(), TaskStatus::InProgress);
    assert_eq!(merging.step.as_deref(), Some("merge"));
    assert_eq!(merging.merge_commit, None, "nothing has landed yet");

    let t = store
        .end_step(
            &w.task.id,
            Some("merge"),
            TaskStatus::Finished,
            "fast-forwarded",
            Some("abc123"),
        )
        .await
        .unwrap();
    assert_eq!(t.status(), TaskStatus::Finished);
    assert_eq!(t.merge_commit.as_deref(), Some("abc123"));

    let audit = store.list_task_transitions(&t.id).await.unwrap();
    assert_eq!(
        audit
            .iter()
            .map(|t| {
                (
                    t.from_status.as_str(),
                    t.to_status.as_str(),
                    t.from_step.as_deref(),
                    t.to_step.as_deref(),
                    t.actor.as_str(),
                )
            })
            .collect::<Vec<_>>(),
        [
            ("pending", "ready", None, None, "daemon"),
            ("ready", "in_progress", None, Some("develop"), "daemon"),
            (
                "in_progress",
                "in_progress",
                Some("develop"),
                Some("review"),
                "agent"
            ),
            (
                "in_progress",
                "in_progress",
                Some("review"),
                Some("merge"),
                "agent"
            ),
            (
                "in_progress",
                "finished",
                Some("merge"),
                Some("merge"),
                "agent"
            ),
        ]
    );
    assert_eq!(audit[4].reason.as_deref(), Some("fast-forwarded"));
}

/// A refused move writes nothing: not the status, not the column, and no
/// audit row. The status table is the six statuses and who moves between
/// them; the columns move one at a time, forward or back, by the agent of
/// the column the task is in or by the daemon.
#[tokio::test]
async fn illegal_transitions_are_rejected_and_unaudited() {
    let w = World::new().await;
    let (store, task) = (&w.store, &w.task);
    let refused = |result: Result<Task>, what: &str| {
        let err = result
            .err()
            .unwrap_or_else(|| panic!("{what} was accepted"));
        assert!(
            matches!(err, StoreError::Transition(_)),
            "{what}: expected a transition error, got {err:?}"
        );
    };

    // Illegal edges: a pending task has no last column to finish from, and
    // only a failed task is retried.
    refused(
        store
            .transition_task(
                &task.id,
                TaskStatus::Finished,
                Actor::Agent,
                None,
                Some("x"),
            )
            .await,
        "pending -> finished",
    );
    refused(
        store
            .transition_task(&task.id, TaskStatus::InProgress, Actor::Daemon, None, None)
            .await,
        "pending -> in_progress",
    );
    // Legal edges, wrong actor: the daemon readies a task, and the daemon
    // alone starts it.
    refused(
        store
            .transition_task(&task.id, TaskStatus::Ready, Actor::Agent, None, None)
            .await,
        "pending -> ready by the agent",
    );
    let audit = store.list_task_transitions(&task.id).await.unwrap();
    assert!(audit.is_empty(), "nothing was written: {audit:?}");

    // In progress at its first column: a status cannot go back to ready, an
    // agent cannot finish it from anywhere but the last column, and a column
    // move skips none and needs a reason.
    walk_to(store, &task.id, TaskStatus::InProgress).await;
    refused(
        store
            .transition_task(&task.id, TaskStatus::Ready, Actor::User, None, None)
            .await,
        "in_progress -> ready",
    );
    refused(
        store
            .transition_task(&task.id, TaskStatus::Finished, Actor::User, None, Some("x"))
            .await,
        "in_progress -> finished by the user",
    );
    assert!(matches!(
        store
            .end_step(
                &task.id,
                Some("merge"),
                TaskStatus::Finished,
                "done",
                Some("x")
            )
            .await,
        Err(StoreError::Conflict(_))
    ));
    assert!(matches!(
        store
            .move_step(&task.id, "merge", Actor::Agent, "skip the review", None)
            .await,
        Err(StoreError::Conflict(_))
    ));
    assert!(matches!(
        store
            .move_step(&task.id, "review", Actor::Agent, "   ", None)
            .await,
        Err(StoreError::Conflict(_))
    ));
    assert!(matches!(
        store
            .move_step(&task.id, "review", Actor::User, "I say so", None)
            .await,
        Err(StoreError::Conflict(_))
    ));
    assert!(matches!(
        store
            .move_step(&task.id, "nowhere", Actor::Agent, "lost", None)
            .await,
        Err(StoreError::Invalid(_))
    ));
    let still = store.get_task(&task.id).await.unwrap();
    assert_eq!(still.status(), TaskStatus::InProgress);
    assert_eq!(still.step.as_deref(), Some("develop"));

    // Failed: only the user, the orchestrator or the daemon's own automatic
    // retry retries it, and it cannot be failed again.
    store
        .transition_task(&task.id, TaskStatus::Failed, Actor::Agent, Some("no"), None)
        .await
        .unwrap();
    refused(
        store
            .transition_task(&task.id, TaskStatus::Failed, Actor::Daemon, None, None)
            .await,
        "failed -> failed",
    );
    // Terminal: a finished or cancelled task moves nowhere.
    store
        .transition_task(&task.id, TaskStatus::Cancelled, Actor::User, None, None)
        .await
        .unwrap();
    for (to, actor) in [
        (TaskStatus::Ready, Actor::User),
        (TaskStatus::Failed, Actor::Daemon),
        (TaskStatus::Cancelled, Actor::User),
    ] {
        refused(
            store.transition_task(&task.id, to, actor, None, None).await,
            &format!("cancelled -> {}", to.as_str()),
        );
    }

    let audit = store.list_task_transitions(&task.id).await.unwrap();
    assert_eq!(
        audit
            .iter()
            .map(|t| t.to_status.as_str())
            .collect::<Vec<_>>(),
        ["ready", "in_progress", "failed", "cancelled"],
        "refused transitions leave no audit rows"
    );
}

/// Nothing caps how many tasks a goal takes. How a goal breaks down is what
/// the orchestrator settles with the user before it writes any of them, so a
/// number enforced here could only refuse a plan they had already agreed.
#[tokio::test]
async fn a_goal_takes_as_many_tasks_as_its_plan_calls_for() {
    let (store, _dir) = test_store().await;
    let (goal, repo) = seed_goal(&store).await;
    for _ in 0..12 {
        seed_task(&store, &goal, &repo, vec![]).await;
    }
    assert_eq!(
        store
            .list_tasks(TaskFilter {
                goal_id: Some(goal.id.clone()),
                ..Default::default()
            })
            .await
            .unwrap()
            .len(),
        12
    );
}

#[tokio::test]
async fn dependencies_gate_and_reject_cycles() {
    let w = World::new().await;
    let (store, a) = (&w.store, &w.task);
    let b = seed_task(store, &w.goal, &w.repo, vec![a.id.clone()]).await;

    assert!(store.task_dependencies_merged(&a.id).await.unwrap());
    assert!(!store.task_dependencies_merged(&b.id).await.unwrap());

    // a -> b would close the cycle a <- b.
    assert!(matches!(
        store
            .set_task_dependencies(&a.id, std::slice::from_ref(&b.id))
            .await,
        Err(StoreError::Invalid(_))
    ));
    // Self-dependency.
    assert!(matches!(
        store
            .set_task_dependencies(&a.id, std::slice::from_ref(&a.id))
            .await,
        Err(StoreError::Invalid(_))
    ));

    // Merge a; b's deps become satisfied.
    walk_to(store, &a.id, TaskStatus::Finished).await;
    assert!(store.task_dependencies_merged(&b.id).await.unwrap());
}

/// A dependency that ended without merging is one nothing behind it can go on
/// waiting for; every other status is still on its way there.
#[tokio::test]
async fn a_dependency_that_ended_unmerged_is_reported_as_blocking() {
    let w = World::new().await;
    let (store, dep) = (&w.store, &w.task);
    let task = seed_task(store, &w.goal, &w.repo, vec![dep.id.clone()]).await;
    let blocked = async || {
        store
            .task_dependencies_blocked(&task.id)
            .await
            .unwrap()
            .map(|t| t.id)
    };

    assert_eq!(blocked().await, None, "a pending dependency is on its way");
    walk_to(store, &dep.id, TaskStatus::InProgress).await;
    assert_eq!(blocked().await, None, "and so is one in progress");

    store
        .transition_task(&dep.id, TaskStatus::Failed, Actor::Daemon, None, None)
        .await
        .unwrap();
    assert_eq!(blocked().await, Some(dep.id.clone()), "a failed one is not");

    // Retried, it is on its way again — and finished, it is where the task
    // waiting on it wanted it.
    store
        .transition_task(&dep.id, TaskStatus::Ready, Actor::User, None, None)
        .await
        .unwrap();
    assert_eq!(blocked().await, None, "a retried dependency blocks nothing");
    walk_to(store, &dep.id, TaskStatus::Finished).await;
    assert_eq!(blocked().await, None);

    // And a cancelled dependency is as final as a failed one.
    let cancelled = seed_task(store, &w.goal, &w.repo, vec![]).await;
    let waiting = seed_task(store, &w.goal, &w.repo, vec![cancelled.id.clone()]).await;
    store
        .transition_task(
            &cancelled.id,
            TaskStatus::Cancelled,
            Actor::User,
            None,
            None,
        )
        .await
        .unwrap();
    assert_eq!(
        store
            .task_dependencies_blocked(&waiting.id)
            .await
            .unwrap()
            .map(|t| t.id),
        Some(cancelled.id)
    );
}

/// The clock of the automatic-retry tests: a fixed instant, so a due time is
/// compared with a value written down here and never with the wall clock.
fn retry_clock() -> chrono::DateTime<chrono::Utc> {
    "2030-01-01T00:00:00Z".parse().unwrap()
}

fn retry_delays() -> [std::time::Duration; 3] {
    [15, 30, 60].map(|m| std::time::Duration::from_secs(m * 60))
}

/// A failed task that waits for its automatic retry is on its way, so what
/// depends on it waits; once the retries are spent it is as final as a failure.
/// An ended goal keeps no automatic retry (scheduler-attention-and-watchdogs,
/// "Retry of an ended goal").
#[tokio::test]
async fn a_cancelled_goal_keeps_no_automatic_retry() {
    let w = World::new().await;
    let store = &w.store;
    walk_to(store, &w.task.id, TaskStatus::InProgress).await;
    store
        .fail_task_for_retry(&w.task.id, "quiet", &retry_delays(), retry_clock())
        .await
        .unwrap();
    store
        .end_goal(&w.goal.id, ariadne_core::GoalStatus::Cancelled)
        .await
        .unwrap();
    let later = retry_clock() + std::time::Duration::from_secs(3600);
    assert_eq!(store.auto_retry_due_at(&w.task.id).await.unwrap(), None);
    assert!(store.due_auto_retries(later).await.unwrap().is_empty());
    assert!(
        store
            .run_auto_retry(&w.task.id, &retry_delays(), later)
            .await
            .unwrap()
            .is_none()
    );
    assert_eq!(
        store.get_task(&w.task.id).await.unwrap().status(),
        TaskStatus::Failed
    );
}

#[tokio::test]
async fn a_dependency_that_waits_for_an_automatic_retry_blocks_nothing() {
    let w = World::new().await;
    let (store, dep) = (&w.store, &w.task);
    let task = seed_task(store, &w.goal, &w.repo, vec![dep.id.clone()]).await;
    let blocked = async || {
        store
            .task_dependencies_blocked(&task.id)
            .await
            .unwrap()
            .map(|t| t.id)
    };
    walk_to(store, &dep.id, TaskStatus::InProgress).await;

    let (failed, retry) = store
        .fail_task_for_retry(&dep.id, "quiet", &retry_delays(), retry_clock())
        .await
        .unwrap();
    assert_eq!(failed.status(), TaskStatus::Failed);
    assert_eq!(retry.unwrap().due_at, "2030-01-01T00:15:00.000Z");
    assert_eq!(blocked().await, None, "a dependent waits for the retry");
    assert!(
        store
            .due_auto_retries(retry_clock())
            .await
            .unwrap()
            .is_empty()
    );

    store.clear_auto_retry(&dep.id).await.unwrap();
    assert_eq!(blocked().await, Some(dep.id.clone()), "no retry, no wait");
}

/// The retries come after 15, 30 and 60 minutes, at most three, and only the
/// failure after the last one is final. The claim and the move of the task are
/// one write: a due retry is either still waiting or the task is `ready`.
#[tokio::test]
async fn an_automatic_retry_runs_three_times_and_then_stays_failed() {
    let w = World::new().await;
    let (store, task) = (&w.store, &w.task);
    let delays = retry_delays();
    let mut now = retry_clock();
    walk_to(store, &task.id, TaskStatus::InProgress).await;

    let dues = [
        "2030-01-01T00:15:00.000Z",
        "2030-01-01T00:45:00.000Z",
        "2030-01-01T01:45:00.000Z",
    ];
    for (n, due) in dues.iter().enumerate() {
        let attempt = n as u32 + 1;
        let (_, retry) = store
            .fail_task_for_retry(&task.id, "quiet", &delays, now)
            .await
            .unwrap();
        let retry = retry.unwrap();
        assert_eq!(
            (retry.attempt, retry.of, retry.due_at.as_str()),
            (attempt, 3, *due)
        );
        // Before the time, nothing is due and nothing runs.
        assert!(store.due_auto_retries(now).await.unwrap().is_empty());
        assert!(
            store
                .run_auto_retry(&task.id, &delays, now)
                .await
                .unwrap()
                .is_none()
        );
        assert_eq!(
            store.get_task(&task.id).await.unwrap().status(),
            TaskStatus::Failed
        );

        now = retry.due_at.parse().unwrap();
        assert_eq!(
            store.due_auto_retries(now).await.unwrap(),
            vec![task.id.clone()]
        );
        let (retried, number) = store
            .run_auto_retry(&task.id, &delays, now)
            .await
            .unwrap()
            .unwrap();
        assert_eq!((retried.status(), number), (TaskStatus::Ready, attempt));
        assert_eq!(store.auto_retry_due_at(&task.id).await.unwrap(), None);
        assert!(
            store
                .run_auto_retry(&task.id, &delays, now)
                .await
                .unwrap()
                .is_none()
        );
        walk_to(store, &task.id, TaskStatus::InProgress).await;
    }
    let (failed, retry) = store
        .fail_task_for_retry(&task.id, "quiet", &delays, now)
        .await
        .unwrap();
    assert!(retry.is_none(), "a fourth retry is never scheduled");
    assert_eq!(failed.status(), TaskStatus::Failed);
    assert_eq!(store.auto_retry_due_at(&task.id).await.unwrap(), None);
}

/// Each retry leaves a notice that stays until the orchestrator is told, so a
/// restart in between loses none. The one for a started retry names the
/// earliest time of the next.
#[tokio::test]
async fn a_retry_notice_stays_until_it_is_told() {
    let w = World::new().await;
    let (store, task) = (&w.store, &w.task);
    let delays = retry_delays();
    walk_to(store, &task.id, TaskStatus::InProgress).await;
    store
        .fail_task_for_retry(&task.id, "quiet", &delays, retry_clock())
        .await
        .unwrap();
    let notices = store.pending_retry_notices().await.unwrap();
    assert_eq!(notices.len(), 1);
    assert_eq!(
        (
            notices[0].kind.as_str(),
            notices[0].due_at.as_deref(),
            notices[0].reason.as_str()
        ),
        ("scheduled", Some("2030-01-01T00:15:00.000Z"), "quiet")
    );

    let due: chrono::DateTime<chrono::Utc> = "2030-01-01T00:15:00Z".parse().unwrap();
    store
        .run_auto_retry(&task.id, &delays, due)
        .await
        .unwrap()
        .unwrap();
    // A notice goes out once: a second claim is refused, a claim given back
    // is made again, and a told one is gone.
    let first = notices[0].id.clone();
    assert!(store.claim_retry_notice(&first).await.unwrap());
    assert!(!store.claim_retry_notice(&first).await.unwrap());
    assert_eq!(store.pending_retry_notices().await.unwrap().len(), 1);
    store.release_retry_notice(&first).await.unwrap();
    assert!(store.claim_retry_notice(&first).await.unwrap());
    store.retry_notice_told(&first).await.unwrap();
    let notices = store.pending_retry_notices().await.unwrap();
    assert_eq!(notices.len(), 1);
    assert_eq!(
        (
            notices[0].kind.as_str(),
            notices[0].due_at.as_deref(),
            notices[0].reason.as_str()
        ),
        ("started", Some("2030-01-01T00:45:00.000Z"), "quiet")
    );
    assert_ne!(notices[0].id, first);
    store.retry_notice_told(&notices[0].id).await.unwrap();
    assert!(store.pending_retry_notices().await.unwrap().is_empty());
}

/// A retry after a manual retry starts its count again, and its notice is a
/// new one: the old notice, told late, cannot take the new one with it.
#[tokio::test]
async fn a_notice_of_the_same_attempt_after_a_manual_retry_is_a_new_notice() {
    let w = World::new().await;
    let (store, task) = (&w.store, &w.task);
    let delays = retry_delays();
    walk_to(store, &task.id, TaskStatus::InProgress).await;
    store
        .fail_task_for_retry(&task.id, "quiet", &delays, retry_clock())
        .await
        .unwrap();
    store
        .transition_task(&task.id, TaskStatus::Ready, Actor::User, None, None)
        .await
        .unwrap();
    walk_to(store, &task.id, TaskStatus::InProgress).await;
    store
        .fail_task_for_retry(&task.id, "quiet again", &delays, retry_clock())
        .await
        .unwrap();
    let notices = store.pending_retry_notices().await.unwrap();
    assert_eq!(notices.len(), 2);
    assert_eq!((notices[0].attempt, notices[1].attempt), (1, 1));
    store.retry_notice_told(&notices[0].id).await.unwrap();
    let left = store.pending_retry_notices().await.unwrap();
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].reason, "quiet again");
}

/// Where a retry waits, a person's retry, cancel or edit of the task takes it
/// away, and the count with it. A notice not yet told is kept.
#[tokio::test]
async fn a_manual_retry_a_cancel_or_an_edit_removes_the_automatic_retry() {
    let delays = retry_delays();
    for action in ["retry", "cancel", "edit"] {
        let w = World::new().await;
        let (store, task) = (&w.store, &w.task);
        walk_to(store, &task.id, TaskStatus::InProgress).await;
        store
            .fail_task_for_retry(&task.id, "quiet", &delays, retry_clock())
            .await
            .unwrap();
        assert!(store.auto_retry_due_at(&task.id).await.unwrap().is_some());
        match action {
            "retry" => {
                store
                    .transition_task(&task.id, TaskStatus::Ready, Actor::User, None, None)
                    .await
                    .unwrap();
            }
            "cancel" => {
                store
                    .transition_task(&task.id, TaskStatus::Cancelled, Actor::User, None, None)
                    .await
                    .unwrap();
            }
            _ => {
                store
                    .update_task(
                        &task.id,
                        TaskUpdate {
                            title: Some("renamed".into()),
                            ..Default::default()
                        },
                    )
                    .await
                    .unwrap();
            }
        }
        assert_eq!(
            store.auto_retry_due_at(&task.id).await.unwrap(),
            None,
            "{action}"
        );
        // What the orchestrator was not told yet stays owed.
        assert_eq!(
            store.pending_retry_notices().await.unwrap().len(),
            1,
            "{action}"
        );
        let far: chrono::DateTime<chrono::Utc> = "2031-01-01T00:00:00Z".parse().unwrap();
        assert!(
            store.due_auto_retries(far).await.unwrap().is_empty(),
            "{action}"
        );
    }
}

#[tokio::test]
async fn setting_the_dependencies_of_a_ready_task_downgrades_it_with_audit() {
    let w = World::new().await;
    let (store, dep) = (&w.store, &w.task);
    let task = seed_task(store, &w.goal, &w.repo, vec![]).await;

    store
        .transition_task(&task.id, TaskStatus::Ready, Actor::Daemon, None, None)
        .await
        .unwrap();

    // Adding a dependency to a ready task sends it back to pending...
    store
        .set_task_dependencies(&task.id, std::slice::from_ref(&dep.id))
        .await
        .unwrap();
    let task = store.get_task(&task.id).await.unwrap();
    assert_eq!(task.status(), TaskStatus::Pending);
    assert_eq!(
        store.list_task_dependencies(&task.id).await.unwrap(),
        vec![dep.id.clone()]
    );

    // ...and the downgrade is audited like any other transition.
    let audit = store.list_task_transitions(&task.id).await.unwrap();
    assert_eq!(audit.len(), 2);
    assert_eq!(audit[1].from_status, "ready");
    assert_eq!(audit[1].to_status, "pending");
    assert_eq!(audit[1].actor, "orchestrator");

    // Clearing the dependencies of a pending task leaves the status alone.
    store.set_task_dependencies(&task.id, &[]).await.unwrap();
    assert_eq!(
        store.get_task(&task.id).await.unwrap().status(),
        TaskStatus::Pending
    );
    assert_eq!(
        store.list_task_transitions(&task.id).await.unwrap().len(),
        2
    );
}

/// The pull or merge request a published task was recorded as: the URL, which
/// is what the user is pointed at, and nothing else.
#[tokio::test]
async fn a_task_remembers_the_request_it_was_published_as() {
    let w = World::new().await;
    let (store, task) = (&w.store, &w.task);
    assert_eq!(store.get_task(&task.id).await.unwrap().pr_url, None);

    let url = "https://github.com/ariadne/ariadne/pull/12";
    store.set_task_pull_request(&task.id, url).await.unwrap();
    assert_eq!(
        store.get_task(&task.id).await.unwrap().pr_url.as_deref(),
        Some(url)
    );

    // Re-reporting the same request writes the same row; a different one
    // replaces it.
    store.set_task_pull_request(&task.id, url).await.unwrap();
    let other = "https://github.com/ariadne/ariadne/pull/13";
    store.set_task_pull_request(&task.id, other).await.unwrap();
    assert_eq!(
        store.get_task(&task.id).await.unwrap().pr_url.as_deref(),
        Some(other)
    );

    // A task that is retried starts over, and the request it was published as
    // does not come with it: nobody is going to merge that one now.
    store.clear_task_pull_request(&task.id).await.unwrap();
    assert_eq!(store.get_task(&task.id).await.unwrap().pr_url, None);
    // And a task that was never published is left exactly as it was.
    store.clear_task_pull_request(&task.id).await.unwrap();
    assert_eq!(store.get_task(&task.id).await.unwrap().pr_url, None);
}

#[tokio::test]
async fn sessions_and_events_round_trip() {
    let w = World::new().await;
    let (store, task) = (&w.store, &w.task);

    let session = w.agent_session().await;
    store
        .set_session_internal_id(&session.id, "uuid-1234")
        .await
        .unwrap();
    let session = store.get_session(&session.id).await.unwrap();
    assert_eq!(session.internal_session_id.as_deref(), Some("uuid-1234"));

    let live = store
        .list_sessions(SessionFilter {
            task_id: Some(task.id.clone()),
            live_only: true,
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(live.len(), 1);

    store
        .create_event(NewAgentEvent {
            session_id: Some(session.id.clone()),
            task_id: Some(task.id.clone()),
            kind: "post_tool_use".into(),
            payload: serde_json::json!({"tool_name": "Bash"}),
        })
        .await
        .unwrap();
    let events = store
        .list_events(EventFilter {
            session_id: Some(session.id.clone()),
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].kind, "post_tool_use");
}

/// Record `count` events on `session`, and answer their ids in the order they
/// were recorded — which, ids being monotonic, is the order of the ids
/// themselves.
async fn record_events(w: &World, session: &AgentSession, count: usize) -> Vec<String> {
    let mut ids = Vec::with_capacity(count);
    for _ in 0..count {
        let event = w
            .store
            .create_event(NewAgentEvent {
                session_id: Some(session.id.clone()),
                task_id: Some(w.task.id.clone()),
                kind: "stop".into(),
                payload: serde_json::json!({}),
            })
            .await
            .unwrap();
        ids.push(event.id);
    }
    ids
}

/// A descending page answers the events recorded last, newest first. It is
/// what a reader of a long-running database wants: the ascending page it
/// would otherwise get holds the oldest rows ever recorded, and never moves.
#[tokio::test]
async fn a_descending_page_answers_the_newest_events_newest_first() {
    let w = World::new().await;
    let session = w.agent_session().await;
    let recorded = record_events(&w, &session, 201).await;

    let newest = w
        .store
        .list_events(EventFilter {
            order: EventOrder::Desc,
            limit: 200,
            ..Default::default()
        })
        .await
        .unwrap();

    let expected: Vec<String> = recorded.iter().rev().take(200).cloned().collect();
    assert_eq!(
        newest.iter().map(|e| e.id.clone()).collect::<Vec<_>>(),
        expected
    );
    assert_eq!(
        newest.last().map(|e| e.id.as_str()),
        Some(recorded[1].as_str()),
        "the 201st event back is the oldest one a page of 200 reaches"
    );
}

/// `before` is where a descending page goes on from: the id under the last
/// row it answered takes the reader one page further back.
#[tokio::test]
async fn a_before_cursor_pages_back_past_the_newest_page() {
    let w = World::new().await;
    let session = w.agent_session().await;
    let recorded = record_events(&w, &session, 201).await;

    let newest = w
        .store
        .list_events(EventFilter {
            order: EventOrder::Desc,
            limit: 200,
            ..Default::default()
        })
        .await
        .unwrap();
    let older = w
        .store
        .list_events(EventFilter {
            before: Some(newest.last().unwrap().id.clone()),
            order: EventOrder::Desc,
            limit: 200,
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(
        older.iter().map(|e| e.id.clone()).collect::<Vec<_>>(),
        [recorded[0].clone()],
        "one event was recorded before the page of 200"
    );
}

/// What a launch is dated for: the one clock a watchdog reads when a session
/// has reported nothing at all. A relaunch moves the date, which is what makes
/// the silence it measures this run's rather than the row's.
#[tokio::test]
async fn every_launch_of_a_session_is_dated() {
    let w = World::new().await;
    let store = &w.store;

    let session = w.agent_session().await;
    assert_eq!(
        session.launched_at, None,
        "a row that was created but never launched is dated by nothing"
    );

    store.mark_session_launched(&session.id).await.unwrap();
    let first = store
        .get_session(&session.id)
        .await
        .unwrap()
        .launched_at
        .expect("the launch is dated");

    // Launched again — a resume. The date has a resolution, so a launch inside
    // the same tick of it is launched once more rather than waited out.
    let mut second = first.clone();
    for _ in 0..1000 {
        store.mark_session_launched(&session.id).await.unwrap();
        second = store
            .get_session(&session.id)
            .await
            .unwrap()
            .launched_at
            .expect("the relaunch is dated too");
        if second > first {
            break;
        }
    }
    assert!(second > first, "every launch moves the date");
}

/// The catalog is code, so what the database holds is the exception: the
/// models the user turned off. Turning one off twice is not an error, nor is
/// turning on one nothing ever turned off — both answer "nothing changed",
/// which is what a caller checks to know whether to say anything.
#[tokio::test]
async fn a_model_is_available_until_it_is_turned_off() {
    let w = World::new().await;
    let store = &w.store;
    let id = "opencode:anthropic/claude-sonnet-4";

    assert!(
        store.disabled_models().await.unwrap().is_empty(),
        "a fresh store subtracts nothing from the catalog"
    );
    assert!(
        !store.set_model_enabled(id, true).await.unwrap(),
        "turning on what was never off changes nothing"
    );

    assert!(store.set_model_enabled(id, false).await.unwrap());
    assert!(store.disabled_models().await.unwrap().contains(id));
    assert!(
        !store.set_model_enabled(id, false).await.unwrap(),
        "and off twice is off once"
    );

    // An id with a `/` in it round-trips whole: that is how opencode names
    // the models it discovers, and it is the id a pin is refused by.
    assert_eq!(
        store
            .disabled_models()
            .await
            .unwrap()
            .into_iter()
            .collect::<Vec<_>>(),
        vec![id.to_string()]
    );

    assert!(store.set_model_enabled(id, true).await.unwrap());
    assert!(store.disabled_models().await.unwrap().is_empty());
}

/// A resumed agent conversation keeps its one session row: restarting puts
/// the row back where a spawn leaves it, so nothing downstream can tell the
/// relaunch from a first launch.
#[tokio::test]
async fn restarting_a_session_reopens_the_same_row() {
    let w = World::new().await;
    let (store, task) = (&w.store, &w.task);

    let session = w.agent_session().await;
    store
        .set_session_internal_id(&session.id, "uuid-1234")
        .await
        .unwrap();
    store
        .set_session_status(&session.id, SessionStatus::Exited)
        .await
        .unwrap();
    store
        .set_session_attention(&session.id, AttentionReason::Disconnected)
        .await
        .unwrap();
    assert!(
        store
            .get_session(&session.id)
            .await
            .unwrap()
            .ended_at
            .is_some()
    );

    let restarted = store
        .restart_session(&session.id, Some("/tmp/wt2"))
        .await
        .unwrap();
    assert_eq!(
        restarted.attention_reason(),
        None,
        "a relaunch is the recovery: what it needed the user for goes with it"
    );
    assert_eq!(restarted.attention_since, None);
    assert_eq!(restarted.id, session.id, "the same row is reused");
    assert_eq!(restarted.status(), SessionStatus::Starting);
    assert_eq!(restarted.ended_at, None, "it has not ended after all");
    assert!(restarted.last_activity_at.is_some());
    assert_eq!(restarted.worktree_path.as_deref(), Some("/tmp/wt2"));
    assert_eq!(
        restarted.internal_session_id.as_deref(),
        Some("uuid-1234"),
        "the agent conversation carries over"
    );
    // One session, not two: the task's list is unchanged in length.
    assert_eq!(
        store
            .list_sessions(SessionFilter {
                task_id: Some(task.id.clone()),
                ..Default::default()
            })
            .await
            .unwrap()
            .len(),
        1
    );
    // Omitted values leave the stored ones alone.
    let again = store.restart_session(&session.id, None).await.unwrap();
    assert_eq!(again.worktree_path.as_deref(), Some("/tmp/wt2"));

    assert!(
        store
            .restart_session("01ARZ3NDEKTSV4RRFFQ69G5FAV", None)
            .await
            .is_err()
    );
}

/// Attention is orthogonal to the lifecycle status: it is raised and cleared
/// on its own, and re-raising the same reason keeps the clock running rather
/// than restarting it.
#[tokio::test]
async fn session_attention_is_raised_kept_and_cleared() {
    let w = World::new().await;
    let store = &w.store;

    let session = w.agent_session().await;
    let fresh = store.get_session(&session.id).await.unwrap();
    assert_eq!(fresh.attention_reason(), None);
    assert_eq!(fresh.attention_since, None);

    store
        .set_session_attention(&session.id, AttentionReason::WaitingPermission)
        .await
        .unwrap();
    let flagged = store.get_session(&session.id).await.unwrap();
    assert_eq!(
        flagged.attention_reason(),
        Some(AttentionReason::WaitingPermission)
    );
    let since = flagged
        .attention_since
        .clone()
        .expect("raising attention stamps when it started");
    assert_eq!(
        flagged.status(),
        SessionStatus::Starting,
        "attention leaves the lifecycle status alone"
    );

    // The same reason again: the clock keeps running from the first sighting.
    store
        .set_session_attention(&session.id, AttentionReason::WaitingPermission)
        .await
        .unwrap();
    assert_eq!(
        store
            .get_session(&session.id)
            .await
            .unwrap()
            .attention_since,
        Some(since.clone())
    );

    // A different reason replaces it, clock included.
    store
        .set_session_attention(&session.id, AttentionReason::AgentError)
        .await
        .unwrap();
    let changed = store.get_session(&session.id).await.unwrap();
    assert_eq!(
        changed.attention_reason(),
        Some(AttentionReason::AgentError)
    );
    assert!(changed.attention_since.is_some());

    // Only flagged sessions come back under the filter...
    let flagged = store
        .list_sessions(SessionFilter {
            attention_only: true,
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(flagged.len(), 1);
    assert_eq!(flagged[0].id, session.id);

    store.clear_session_attention(&session.id).await.unwrap();
    let cleared = store.get_session(&session.id).await.unwrap();
    assert_eq!(cleared.attention_reason(), None);
    assert_eq!(cleared.attention_since, None);
    assert!(
        store
            .list_sessions(SessionFilter {
                attention_only: true,
                ..Default::default()
            })
            .await
            .unwrap()
            .is_empty()
    );

    // Clearing an unflagged session is a no-op, not an error.
    store.clear_session_attention(&session.id).await.unwrap();
    // An id that names no session still reports it.
    assert!(
        store
            .set_session_attention("01ARZ3NDEKTSV4RRFFQ69G5FAV", AttentionReason::Stalled)
            .await
            .is_err()
    );
    assert!(
        store
            .clear_session_attention("01ARZ3NDEKTSV4RRFFQ69G5FAV")
            .await
            .is_err()
    );
}

/// What an agent's own event may take down, and what it may not.
///
/// Every reason an agent raises for itself goes when it is working again —
/// and `waiting_user` is not one of those: nobody raised it on the agent's
/// behalf, so the agent getting on with something else is not the user having
/// dealt with it. Only the clear the sweep makes drops that one.
#[tokio::test]
async fn an_agents_own_event_does_not_clear_the_attention_raised_for_the_user() {
    let w = World::new().await;
    let store = &w.store;
    let session = w.agent_session().await;

    // What the agent raised for itself, the agent takes back down.
    store
        .set_session_attention(&session.id, AttentionReason::WaitingPermission)
        .await
        .unwrap();
    store.clear_agent_attention(&session.id).await.unwrap();
    assert_eq!(
        store
            .get_session(&session.id)
            .await
            .unwrap()
            .attention_reason(),
        None
    );

    // What was raised for the user stays up through every event it works
    // through...
    store
        .set_session_attention(&session.id, AttentionReason::WaitingUser)
        .await
        .unwrap();
    for _ in 0..3 {
        store.clear_agent_attention(&session.id).await.unwrap();
    }
    assert_eq!(
        store
            .get_session(&session.id)
            .await
            .unwrap()
            .attention_reason(),
        Some(AttentionReason::WaitingUser)
    );

    // ...until the user, or the sweep that decides nobody is owed it any
    // more, takes it down.
    store.clear_session_attention(&session.id).await.unwrap();
    assert_eq!(
        store
            .get_session(&session.id)
            .await
            .unwrap()
            .attention_reason(),
        None
    );
}

/// What a session reporting itself idle may take down: the silence it just
/// broke and the failed turn it recovered from, and nothing else.
///
/// Going idle is exactly when a permission dialog or a question is up, so the
/// prompts survive it — and `waiting_user` is no more the agent's here than it
/// is anywhere else.
#[tokio::test]
async fn an_idle_report_clears_only_the_silence_and_the_error() {
    let w = World::new().await;
    let store = &w.store;
    let session = w.agent_session().await;
    let reason = async || {
        store
            .get_session(&session.id)
            .await
            .unwrap()
            .attention_reason()
    };
    for raised in [AttentionReason::Stalled, AttentionReason::AgentError] {
        store
            .set_session_attention(&session.id, raised)
            .await
            .unwrap();
        store.clear_attention_after_idle(&session.id).await.unwrap();
        assert_eq!(reason().await, None, "{raised:?}");
    }

    for kept in [
        AttentionReason::WaitingPermission,
        AttentionReason::WaitingInput,
        AttentionReason::WaitingUser,
    ] {
        store
            .set_session_attention(&session.id, kept)
            .await
            .unwrap();
        store.clear_attention_after_idle(&session.id).await.unwrap();
        assert_eq!(reason().await, Some(kept), "{kept:?}");
    }

    // A session with nothing up is a no-op; an id that names none still says
    // so.
    store.clear_session_attention(&session.id).await.unwrap();
    store.clear_attention_after_idle(&session.id).await.unwrap();
    assert!(
        store
            .clear_attention_after_idle("01ARZ3NDEKTSV4RRFFQ69G5FAV")
            .await
            .is_err()
    );
}

/// What an agent's own detectors may raise over, and what they may not.
///
/// `waiting_user` is the one flag no agent put up: it says a person owes this
/// task something — a request that is theirs to merge — and a prompt, a
/// disconnect or a stall neither settles that nor is
/// more use to whoever is reading the strip. So a raise from any of them is
/// withheld, clock included, and the write says nothing to the watchers
/// either: nothing about the session changed.
#[tokio::test]
async fn an_agents_own_reason_does_not_replace_the_attention_raised_for_the_user() {
    let w = World::new().await;
    let store = &w.store;
    let session = w.agent_session().await;
    // Installed after the seeding, so what it holds is this test's writes.
    let mut changes = store.watch_changes().expect("the only watcher");

    store
        .set_session_attention(&session.id, AttentionReason::WaitingUser)
        .await
        .unwrap();
    let owed = store.get_session(&session.id).await.unwrap();
    let since = owed.attention_since.clone().expect("a clock on the flag");
    changes.recv().await.expect("the raise is announced");

    // Every reason an agent raises for itself, over the one it did not.
    for raised in [
        AttentionReason::Disconnected,
        AttentionReason::Stalled,
        AttentionReason::WaitingPermission,
        AttentionReason::WaitingInput,
        AttentionReason::AgentError,
    ] {
        store
            .set_session_attention(&session.id, raised)
            .await
            .expect("a withheld raise is not an error");
        let still = store.get_session(&session.id).await.unwrap();
        assert_eq!(
            still.attention_reason(),
            Some(AttentionReason::WaitingUser),
            "{raised:?} does not replace what the user is owed"
        );
        assert_eq!(
            still.attention_since, owed.attention_since,
            "{raised:?} does not restart the clock on it either"
        );
    }
    assert!(
        changes.try_recv().is_err(),
        "a withheld raise changed nothing, so it announces nothing"
    );

    // The other way round it does replace: what the user is owed is news
    // whatever the agent had up.
    store.clear_session_attention(&session.id).await.unwrap();
    store
        .set_session_attention(&session.id, AttentionReason::AgentError)
        .await
        .unwrap();
    store
        .set_session_attention(&session.id, AttentionReason::WaitingUser)
        .await
        .unwrap();
    let replaced = store.get_session(&session.id).await.unwrap();
    assert_eq!(
        replaced.attention_reason(),
        Some(AttentionReason::WaitingUser)
    );
    assert_ne!(
        replaced.attention_since,
        Some(since),
        "and it is a raise of its own, with a clock of its own"
    );

    // And the sweep's clear takes it down like any other.
    store.clear_session_attention(&session.id).await.unwrap();
    assert_eq!(
        store
            .get_session(&session.id)
            .await
            .unwrap()
            .attention_reason(),
        None
    );
}

/// Why an ended task ended, read off the transition that ended it: the
/// agent's own `fail_task` reason, or whatever cancelled it.
///
/// Only an ending has one. A task still being worked on carries nothing,
/// however much has been said in its transitions — the reason a column was
/// completed with is that move's, not the task's — and a retry that puts it
/// back to work takes the answer away with it.
#[tokio::test]
async fn an_ended_task_carries_the_reason_the_transition_that_ended_it_gave() {
    let w = World::new().await;
    let (store, task) = (&w.store, &w.task);
    let reason = async || {
        let task = store.get_task(&task.id).await.unwrap();
        store.ended_reason(&task).await.unwrap()
    };
    assert_eq!(reason().await, None, "a pending task has not ended");

    walk_to(store, &task.id, TaskStatus::InProgress).await;
    store
        .move_step(
            &task.id,
            "review",
            Actor::Agent,
            "the first pass, with a test per lane",
            None,
        )
        .await
        .unwrap();
    assert_eq!(
        reason().await,
        None,
        "a column move's reason is not why the task ended"
    );

    store
        .transition_task(
            &task.id,
            TaskStatus::Failed,
            Actor::Agent,
            Some("the crate it names was deleted upstream"),
            None,
        )
        .await
        .unwrap();
    assert_eq!(
        reason().await.as_deref(),
        Some("the crate it names was deleted upstream")
    );

    // Retried: the task is being worked on again, so there is no ending to
    // explain.
    store
        .transition_task(&task.id, TaskStatus::Ready, Actor::User, None, None)
        .await
        .unwrap();
    assert_eq!(reason().await, None);

    // And an ending nobody gave a reason for says nothing rather than
    // answering with the one before it.
    store
        .transition_task(&task.id, TaskStatus::Cancelled, Actor::User, None, None)
        .await
        .unwrap();
    assert_eq!(reason().await, None);
}

/// A stalled task is a task with a stalled agent on it: the flag on the
/// session is where that is decided, and the task's own column is the
/// projection of it, written by the attention change and by nothing else.
#[tokio::test]
async fn a_task_is_stalled_while_one_of_its_agents_is() {
    let w = World::new().await;
    let (store, task) = (&w.store, &w.task);
    let author = w.agent_session().await;
    let reviewer = w.review_session().await;
    assert!(!w.task().await.is_stalled());

    store
        .set_session_attention(&author.id, AttentionReason::Stalled)
        .await
        .unwrap();
    assert!(
        store.get_task(&task.id).await.unwrap().is_stalled(),
        "the task says what its agent's flag says"
    );

    // A status change is not news about the agent, so it does not take the
    // stall down behind its back.
    store
        .transition_task(&task.id, TaskStatus::Ready, Actor::Daemon, None, None)
        .await
        .unwrap();
    assert!(store.get_task(&task.id).await.unwrap().is_stalled());

    // A second agent stalling and unstalling changes nothing while the first
    // one is still stuck.
    store
        .set_session_attention(&reviewer.id, AttentionReason::Stalled)
        .await
        .unwrap();
    store.clear_session_attention(&reviewer.id).await.unwrap();
    assert!(store.get_task(&task.id).await.unwrap().is_stalled());

    // The clear an agent's own event makes ends it, since an agent that is
    // reporting again is not one that stopped working.
    store.clear_agent_attention(&author.id).await.unwrap();
    assert!(
        !store.get_task(&task.id).await.unwrap().is_stalled(),
        "an agent that is working again leaves no stall behind"
    );

    // And so does the relaunch that puts a stuck one back on its feet.
    store
        .set_session_attention(&author.id, AttentionReason::Stalled)
        .await
        .unwrap();
    assert!(store.get_task(&task.id).await.unwrap().is_stalled());
    store.restart_session(&author.id, None).await.unwrap();
    assert!(!store.get_task(&task.id).await.unwrap().is_stalled());

    // An orchestrator has no task to project onto, and says so on its own row.
    // An orchestrator is staffed on no task, so its session carries no agent.
    let alone = w.session(Seat::Orchestrator, None, None).await;
    store
        .set_session_attention(&alone.id, AttentionReason::Stalled)
        .await
        .unwrap();
    assert_eq!(
        store
            .get_session(&alone.id)
            .await
            .unwrap()
            .attention_reason(),
        Some(AttentionReason::Stalled)
    );
    assert!(!store.get_task(&task.id).await.unwrap().is_stalled());
}

/// A prompt is a question the live agent waits on, so it cannot outlive the
/// session it was raised on: retiring one takes `waiting_permission` /
/// `waiting_input` down with it, and leaves every reason a session ends
/// *carrying* exactly where it is.
#[tokio::test]
async fn retiring_a_session_drops_the_prompt_it_can_no_longer_answer() {
    let w = World::new().await;
    let store = &w.store;

    let session = w.agent_session().await;
    store
        .set_session_attention(&session.id, AttentionReason::WaitingPermission)
        .await
        .unwrap();

    // A status the session is still live in leaves the dialog alone: going
    // idle is exactly what an agent waiting on an answer looks like.
    store
        .set_session_status(&session.id, SessionStatus::Idle)
        .await
        .unwrap();
    assert_eq!(
        store
            .get_session(&session.id)
            .await
            .unwrap()
            .attention_reason(),
        Some(AttentionReason::WaitingPermission)
    );

    store
        .set_session_status(&session.id, SessionStatus::Exited)
        .await
        .unwrap();
    let ended = store.get_session(&session.id).await.unwrap();
    assert_eq!(ended.attention_reason(), None);
    assert_eq!(ended.attention_since, None);
    assert!(
        ended.ended_at.is_some(),
        "and it is retired as it always was"
    );

    // What a session ended reporting is not a dialog: it stays up, and stays
    // up through a further status write.
    let failed = w.agent_session().await;
    store
        .set_session_attention(&failed.id, AttentionReason::AgentError)
        .await
        .unwrap();
    let raised_at = store.get_session(&failed.id).await.unwrap().attention_since;
    store
        .set_session_status(&failed.id, SessionStatus::Failed)
        .await
        .unwrap();
    let ended = store.get_session(&failed.id).await.unwrap();
    assert_eq!(ended.attention_reason(), Some(AttentionReason::AgentError));
    assert_eq!(ended.attention_since, raised_at);
}

/// Raising a prompt and retiring the session are two writes that can arrive
/// in either order: the daemon reads a session, decides an approval dialog is
/// up, and by the time it says so the agent may have gone. What keeps the
/// dead row clean is the raise itself refusing — the liveness test rides in
/// the `UPDATE`, not in whatever its caller last read.
#[tokio::test]
async fn a_prompt_is_only_ever_raised_on_a_session_that_is_still_live() {
    let w = World::new().await;
    let store = &w.store;

    // The interleaving spelled out: a caller holding a session it read while
    // it was live, and the retirement landing before it gets to the raise.
    let session = w.agent_session().await;
    let as_read = store.get_session(&session.id).await.unwrap();
    assert!(as_read.status().is_live());
    store
        .set_session_status(&session.id, SessionStatus::Exited)
        .await
        .unwrap();
    store
        .set_session_attention(&as_read.id, AttentionReason::WaitingPermission)
        .await
        .unwrap();
    let row = store.get_session(&session.id).await.unwrap();
    assert_eq!(
        row.attention_reason(),
        None,
        "a session that has ended is not sitting on a dialog"
    );
    assert_eq!(row.attention_since, None);

    // Withholding it is not an error, but an id that names no session still
    // is — whichever reason it was raising.
    assert!(
        store
            .set_session_attention("01ARZ3NDEKTSV4RRFFQ69G5FAV", AttentionReason::WaitingInput)
            .await
            .is_err()
    );

    // What a dead agent can be flagged with is unchanged: `disconnected` is
    // for exactly this session.
    store
        .set_session_attention(&session.id, AttentionReason::Disconnected)
        .await
        .unwrap();
    assert_eq!(
        store
            .get_session(&session.id)
            .await
            .unwrap()
            .attention_reason(),
        Some(AttentionReason::Disconnected)
    );

    // And with the two writes actually racing, either order is fine: the
    // raise loses, or it wins and the retirement takes it down after it.
    for _ in 0..5 {
        let racing = w.agent_session().await;
        let (retired, raised) = tokio::join!(
            store.set_session_status(&racing.id, SessionStatus::Exited),
            store.set_session_attention(&racing.id, AttentionReason::WaitingInput),
        );
        retired.unwrap();
        raised.unwrap();
        assert_eq!(
            store
                .get_session(&racing.id)
                .await
                .unwrap()
                .attention_reason(),
            None,
            "an ended session never comes out of the race waiting on a dialog"
        );
    }
}

/// An ingested event's status can land after the session it names has been
/// killed: the daemon reads the row, decides `running` or `idle` from it,
/// and the agent may be retired before it gets to write that down. What
/// keeps the dead row clean is the write itself refusing — the liveness
/// test, and the "already there" test, ride in the `UPDATE`, not in
/// whatever the caller last read.
#[tokio::test]
async fn a_status_is_only_ever_written_while_the_session_is_still_live() {
    let w = World::new().await;
    let store = &w.store;

    // The interleaving spelled out: a caller holding a session it read
    // while it was live, and the retirement landing before it gets to write
    // the status its read decided.
    let session = w.agent_session().await;
    let as_read = store.get_session(&session.id).await.unwrap();
    assert!(as_read.status().is_live());
    store
        .set_session_status(&session.id, SessionStatus::Exited)
        .await
        .unwrap();
    store
        .set_session_status_if_live(&as_read.id, SessionStatus::Idle, None)
        .await
        .unwrap();
    let row = store.get_session(&session.id).await.unwrap();
    assert_eq!(
        row.status(),
        SessionStatus::Exited,
        "a session that has ended does not come back for a status decided before it did"
    );

    // Withholding it is not an error, but an id that names no session still
    // is.
    assert!(
        store
            .set_session_status_if_live("01ARZ3NDEKTSV4RRFFQ69G5FAV", SessionStatus::Idle, None)
            .await
            .is_err()
    );

    // And with the two writes actually racing, either order is fine: the
    // status write loses, or it wins and the retirement takes it down after
    // it.
    for _ in 0..5 {
        let racing = w.agent_session().await;
        let (retired, written) = tokio::join!(
            store.set_session_status(&racing.id, SessionStatus::Exited),
            store.set_session_status_if_live(&racing.id, SessionStatus::Idle, None),
        );
        retired.unwrap();
        written.unwrap();
        assert_eq!(
            store.get_session(&racing.id).await.unwrap().status(),
            SessionStatus::Exited,
            "an ended session never comes out of the race running again"
        );
    }
}

/// A status decided from one launch can land after the session has moved
/// past it: an event believes the launch it read, and by the time it writes
/// the status that belief decided, a relaunch may have moved the row on to
/// the next one. What keeps the new launch's `starting` row clean is the
/// write itself refusing — the launch it was decided for rides in the
/// `UPDATE` too, on the same terms as liveness.
#[tokio::test]
async fn a_status_is_only_written_for_the_launch_it_was_decided_for() {
    let w = World::new().await;
    let store = &w.store;

    let session = w.agent_session().await;
    store
        .set_session_launch(&session.id, "01launchonexxxxxxxxxxxxxxx")
        .await
        .unwrap();

    // The interleaving spelled out: an event's superseded check passed
    // against the launch it read, and the relaunch that moves the row past
    // it lands before the event gets to write the status that check decided.
    store.restart_session(&session.id, None).await.unwrap();
    store
        .set_session_status_if_live(
            &session.id,
            SessionStatus::Idle,
            Some("01launchonexxxxxxxxxxxxxxx"),
        )
        .await
        .unwrap();
    let restarted = store.get_session(&session.id).await.unwrap();
    assert_eq!(
        restarted.status(),
        SessionStatus::Starting,
        "the new launch's starting row is not moved by the one it replaced"
    );

    // The launch that follows believes the row, since it is now its own.
    let current = restarted.launch_id.clone();
    store
        .set_session_status_if_live(&session.id, SessionStatus::Running, current.as_deref())
        .await
        .unwrap();
    assert_eq!(
        store.get_session(&session.id).await.unwrap().status(),
        SessionStatus::Running
    );

    // An event that names no launch, or a row never launched, have neither
    // to compare, and both are believed — matching `ingest_event`'s own
    // superseded check.
    let never_launched = w.agent_session().await;
    store
        .set_session_status_if_live(
            &never_launched.id,
            SessionStatus::Running,
            Some("01somelaunchxxxxxxxxxxxxxx"),
        )
        .await
        .unwrap();
    assert_eq!(
        store
            .get_session(&never_launched.id)
            .await
            .unwrap()
            .status(),
        SessionStatus::Running,
        "a row never launched has no launch to compare against"
    );
    store
        .set_session_status_if_live(&never_launched.id, SessionStatus::Idle, None)
        .await
        .unwrap();
    assert_eq!(
        store
            .get_session(&never_launched.id)
            .await
            .unwrap()
            .status(),
        SessionStatus::Idle,
        "an event that names no launch is believed regardless"
    );
}

/// Every status a goal can be in survives the round trip through SQLite,
/// whose `CHECK` on the column is a second copy of the enum: a status the
/// constraint has not been told about is not a wrong answer but a write that
/// fails.
#[tokio::test]
async fn every_goal_status_round_trips_through_the_database() {
    let (store, _dir) = test_store().await;
    let (goal, _) = seed_goal(&store).await;

    for status in GoalStatus::ALL {
        assert_eq!(
            store
                .set_goal_status(&goal.id, status)
                .await
                .unwrap()
                .status(),
            status,
            "{}",
            status.as_str()
        );
    }
}

#[tokio::test]
async fn list_goals_filters_by_any_of_the_given_statuses() {
    let (store, _dir) = test_store().await;
    let (planning, _) = seed_goal(&store).await;
    let (active, _) = seed_goal(&store).await;
    let (cancelled, _) = seed_goal(&store).await;
    store
        .set_goal_status(&active.id, GoalStatus::Active)
        .await
        .unwrap();
    store
        .set_goal_status(&cancelled.id, GoalStatus::Cancelled)
        .await
        .unwrap();

    let ids = |goals: Vec<Goal>| goals.into_iter().map(|g| g.id).collect::<Vec<_>>();

    // No statuses is no filter at all.
    assert_eq!(ids(store.list_goals(&[]).await.unwrap()).len(), 3);
    assert_eq!(
        ids(store.list_goals(&[GoalStatus::Active]).await.unwrap()),
        vec![active.id.clone()]
    );
    // Several statuses match a goal in any of them, still ordered by id.
    let mut expected = vec![active.id.clone(), cancelled.id.clone()];
    expected.sort();
    assert_eq!(
        ids(store
            .list_goals(&[GoalStatus::Active, GoalStatus::Cancelled])
            .await
            .unwrap()),
        expected
    );
    assert_eq!(
        ids(store.list_goals(&[GoalStatus::Completed]).await.unwrap()),
        Vec::<String>::new()
    );
    assert_eq!(
        ids(store.list_goals(&[GoalStatus::Planning]).await.unwrap()),
        vec![planning.id]
    );
}

#[tokio::test]
async fn goal_cascade_delete_cleans_children() {
    let w = World::new().await;

    w.store.delete_goal(&w.goal.id).await.unwrap();
    assert!(matches!(
        w.store.get_task(&w.task.id).await,
        Err(StoreError::NotFound { .. })
    ));
}

/// Seeding is by name and overwrites no document the database holds: an
/// edited document is not seeded back over on a reopen, and a deleted skill
/// of the user's own stays deleted — nothing ships under its name to bring
/// it back.
#[tokio::test]
async fn a_reopen_reseeds_no_row_the_database_already_holds() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test.db");

    let store = Store::open(&path).await.unwrap();
    store
        .set_skill_document("coding", "---\nname: coding\ndescription: mine\n---\n")
        .await
        .unwrap();
    store
        .create_skill(NewSkill {
            name: "api-design".into(),
            scope: None,
            document: "---\nname: api-design\ndescription: mine too\n---\n".into(),
        })
        .await
        .unwrap();
    store.delete_skill("api-design").await.unwrap();
    drop(store);

    let store = Store::open(&path).await.unwrap();
    let coding = store.get_skill("coding").await.unwrap();
    assert_eq!(coding.summary(), "mine", "the edit survived the reopen");
    assert!(
        !coding.document_is_default(),
        "and was not seeded back over"
    );
    assert!(
        matches!(
            store.get_skill("api-design").await,
            Err(StoreError::NotFound { .. })
        ),
        "a deleted skill of the user's own stays deleted"
    );
}

/// A release that ships a new skill reaches a database seeded before it:
/// seeding runs by name on every open, so the one row the database lacks is
/// added on the shipped text, and every row it holds stays as it was. A
/// database that kept its sixteen-skill catalog would otherwise refuse every
/// orchestrator launch, whose skill the launcher reads by name.
#[tokio::test]
async fn a_new_shipped_skill_reaches_an_existing_database_on_reopen() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test.db");

    let store = Store::open(&path).await.unwrap();
    store
        .set_skill_document("coding", "---\nname: coding\ndescription: mine\n---\n")
        .await
        .unwrap();
    drop(store);

    // The sixteen-skill era, reproduced: the row this release ships is taken
    // back out, the way a database written before it never had it.
    let pool = sqlx::SqlitePool::connect(&format!("sqlite://{}", path.display()))
        .await
        .unwrap();
    sqlx::query("DELETE FROM skills WHERE name = 'orchestration'")
        .execute(&pool)
        .await
        .unwrap();
    pool.close().await;

    let store = Store::open(&path).await.unwrap();
    let orchestration = store.get_skill("orchestration").await.unwrap();
    assert!(
        orchestration.is_builtin() && orchestration.document_is_default(),
        "the missing skill arrived on the shipped text"
    );
    assert_eq!(
        store.list_skills().await.unwrap().len(),
        ariadne_store::defaults::BUILTIN_SKILLS.len()
    );
    let coding = store.get_skill("coding").await.unwrap();
    assert_eq!(
        coding.summary(),
        "mine",
        "and nothing the database held was touched"
    );
}

/// A release that drops a skill reaches a database seeded before it the way
/// one that adds a skill does: the catalog is the whole of what an agent can
/// be, so a name it no longer holds is offered to nobody.
///
/// What goes is only what holds nothing of anybody's. A document written over
/// a dropped built-in is the user's text, so the row stays and becomes theirs
/// — theirs to delete, and no longer resettable to a default that is gone. A
/// row a staffed agent still loads stays a built-in, because the foreign key
/// that keeps an old task readable holds it there.
#[tokio::test]
async fn a_dropped_shipped_skill_leaves_an_existing_database_on_reopen() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test.db");

    let store = Store::open(&path).await.unwrap();
    let (goal, repo) = seed_goal(&store).await;
    let task = seed_task(&store, &goal, &repo, vec![]).await;
    drop(store);

    // The era of a larger catalog, reproduced: three built-ins this release
    // no longer ships, one of them written over and one of them still loaded
    // by the agent of the task's first column.
    let pool = sqlx::SqlitePool::connect(&format!("sqlite://{}", path.display()))
        .await
        .unwrap();
    for (name, document) in [
        ("release", None),
        (
            "triage",
            Some("---\nname: triage\ndescription: mine\n---\n"),
        ),
        ("dependency-upgrade", None),
    ] {
        sqlx::query(
            "INSERT INTO skills (name, document, builtin, created_at, updated_at)
             VALUES (?, ?, 1, '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z')",
        )
        .bind(name)
        .bind(document)
        .execute(&pool)
        .await
        .unwrap();
    }
    sqlx::query(
        "INSERT INTO task_agent_skills (agent_id, skill_name, ordinal)
         SELECT id, 'dependency-upgrade', 1 FROM task_agents
          WHERE task_id = ? AND step = 'develop'",
    )
    .bind(&task.id)
    .execute(&pool)
    .await
    .unwrap();
    pool.close().await;

    let store = Store::open(&path).await.unwrap();
    assert!(
        matches!(
            store.get_skill("release").await,
            Err(StoreError::NotFound { .. })
        ),
        "a dropped built-in on the shipped text is taken out"
    );

    let theirs = store.get_skill("triage").await.unwrap();
    assert!(
        !theirs.is_builtin(),
        "a dropped built-in somebody wrote over becomes a skill of their own"
    );
    assert_eq!(theirs.summary(), "mine", "on the text they wrote");
    assert!(matches!(
        store.reset_skill("triage").await,
        Err(StoreError::Conflict(_))
    ));
    store.delete_skill("triage").await.unwrap();

    let loaded = store.get_skill("dependency-upgrade").await.unwrap();
    assert!(
        loaded.is_builtin(),
        "a dropped built-in an agent still loads stays, so the task still reads"
    );
    let author = agent_of(&store, &task, "develop").await;
    let names: Vec<String> = store
        .agent_skills(&author.id)
        .await
        .unwrap()
        .into_iter()
        .map(|s| s.name)
        .collect();
    assert_eq!(
        names,
        ["coding", "dependency-upgrade", "merge"],
        "and the task still names it"
    );
    assert_eq!(
        store.list_skills().await.unwrap().len(),
        ariadne_store::defaults::BUILTIN_SKILLS.len() + 1,
        "the catalog, plus the one row the task holds in place"
    );
}

/// `pull-request` left the catalog once opening a request became the
/// daemon's own tool rather than an agent's skill. An old staffing on it is
/// the kept-row case any dropped skill proves: the row stays a built-in,
/// because the task that staffed it still names it, and it reads as an empty
/// skill since nothing ships under its name any more.
#[tokio::test]
async fn an_old_staffing_on_pull_request_keeps_its_row_and_reads_as_empty() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test.db");

    let store = Store::open(&path).await.unwrap();
    let (goal, repo) = seed_goal(&store).await;
    let task = seed_task(&store, &goal, &repo, vec![]).await;
    drop(store);

    // The era that shipped `pull-request`, reproduced: a row this release no
    // longer ships, staffed on the agent of the task's first column.
    let pool = sqlx::SqlitePool::connect(&format!("sqlite://{}", path.display()))
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO skills (name, document, builtin, created_at, updated_at)
         VALUES ('pull-request', NULL, 1, '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z')",
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO task_agent_skills (agent_id, skill_name, ordinal)
         SELECT id, 'pull-request', 1 FROM task_agents
          WHERE task_id = ? AND step = 'develop'",
    )
    .bind(&task.id)
    .execute(&pool)
    .await
    .unwrap();
    pool.close().await;

    let store = Store::open(&path).await.unwrap();
    let loaded = store.get_skill("pull-request").await.unwrap();
    assert!(
        loaded.is_builtin(),
        "an old staffing on pull-request keeps its row"
    );
    assert_eq!(
        loaded.document_text(),
        "",
        "the dropped skill reads as empty"
    );

    let author = agent_of(&store, &task, "develop").await;
    let names: Vec<String> = store
        .agent_skills(&author.id)
        .await
        .unwrap()
        .into_iter()
        .map(|s| s.name)
        .collect();
    assert!(
        names.contains(&"pull-request".to_string()),
        "the task still names it: {names:?}"
    );
}

/// Once the goal of the last task naming a dropped skill has ended, nothing
/// staffs off it again, so the next open drops that staffing and the row with
/// it, rather than keep an empty skill for good. The task's other skills stay.
#[tokio::test]
async fn a_dropped_skill_only_an_ended_goal_names_leaves_on_reopen() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test.db");

    let store = Store::open(&path).await.unwrap();
    let (goal, repo) = seed_goal(&store).await;
    let task = seed_task(&store, &goal, &repo, vec![]).await;
    drop(store);

    let pool = sqlx::SqlitePool::connect(&format!("sqlite://{}", path.display()))
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO skills (name, document, builtin, created_at, updated_at)
         VALUES ('pull-request', NULL, 1, '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z')",
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO task_agent_skills (agent_id, skill_name, ordinal)
         SELECT id, 'pull-request', 1 FROM task_agents
          WHERE task_id = ? AND step = 'develop'",
    )
    .bind(&task.id)
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query("UPDATE goals SET status = 'completed' WHERE id = ?")
        .bind(&goal.id)
        .execute(&pool)
        .await
        .unwrap();
    pool.close().await;

    let store = Store::open(&path).await.unwrap();
    assert!(
        matches!(
            store.get_skill("pull-request").await,
            Err(StoreError::NotFound { .. })
        ),
        "a dropped skill only an ended goal names is taken out"
    );
    let author = agent_of(&store, &task, "develop").await;
    let names: Vec<String> = store
        .agent_skills(&author.id)
        .await
        .unwrap()
        .into_iter()
        .map(|s| s.name)
        .collect();
    assert_eq!(
        names,
        ["coding", "merge"],
        "the task keeps its other skills"
    );
}

/// A skill that merged into another takes its staffings with it: the rows
/// that named it name the skill that does its work now, so a task staffed
/// before the merge still reads as the work it did. An agent staffed on both
/// keeps one row, not two.
#[tokio::test]
async fn a_merged_skill_hands_its_staffings_to_the_skill_that_absorbed_it() {
    for (old, absorbing) in [
        ("testing", "coding"),
        ("refactoring", "coding"),
        ("spec-review", "code-review"),
        ("performance-review", "code-review"),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.db");

        let store = Store::open(&path).await.unwrap();
        let (goal, repo) = seed_goal(&store).await;
        let both = seed_task(&store, &goal, &repo, vec![]).await;
        let alone = seed_task(&store, &goal, &repo, vec![]).await;
        drop(store);

        // Reproduce both a duplicate staffing and a staffing of the old skill alone.
        let pool = sqlx::SqlitePool::connect(&format!("sqlite://{}", path.display()))
            .await
            .unwrap();
        sqlx::query(
            "INSERT INTO skills (name, document, builtin, created_at, updated_at)
         VALUES (?, NULL, 1, '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z')",
        )
        .bind(old)
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO task_agent_skills (agent_id, skill_name, ordinal)
         SELECT id, ?, 1 FROM task_agents WHERE task_id = ? AND step = 'develop'",
        )
        .bind(old)
        .bind(&both.id)
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query(
            "UPDATE task_agent_skills SET skill_name = ?
          WHERE skill_name = 'coding'
            AND agent_id IN (SELECT id FROM task_agents WHERE task_id = ?)",
        )
        .bind(old)
        .bind(&alone.id)
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query("UPDATE task_agent_skills SET skill_name = ? WHERE skill_name = 'coding'")
            .bind(absorbing)
            .execute(&pool)
            .await
            .unwrap();
        pool.close().await;

        let store = Store::open(&path).await.unwrap();
        for task in [&both, &alone] {
            let author = agent_of(&store, task, "develop").await;
            let names: Vec<String> = store
                .agent_skills(&author.id)
                .await
                .unwrap()
                .into_iter()
                .map(|s| s.name)
                .collect();
            assert_eq!(
                names,
                [absorbing, "merge"],
                "the staffing reads as the merged skill"
            );
        }
        assert!(
            matches!(store.get_skill(old).await, Err(StoreError::NotFound { .. })),
            "and nothing holds the merged skill's row in place any more"
        );
    }
}

/// A workflow the user wrote and an active goal on it can both name a skill
/// that merged into another. Reopening the database rewrites both to the
/// absorbing skill before the merged one is pruned: the workflow still reads
/// and saves, and the goal's columns still staff.
#[tokio::test]
async fn a_merged_skill_is_renamed_in_workflow_documents_and_goal_columns_on_open() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test.db");

    let store = Store::open(&path).await.unwrap();
    let repo = seed_repository(&store).await;
    drop(store);

    let store = Store::open(&path).await.unwrap();
    store
        .create_workflow(NewWorkflow {
            name: "custom-wf".into(),
            document: "name: custom-wf\nsteps:\n  - id: build\n    title: Build\n    description: Do the work.\n    skills: [coding, code-review]\n".into(),
        })
        .await
        .unwrap();
    let goal = store
        .create_goal(NewGoal {
            base_branch: None,
            workflow: Some("custom-wf".into()),
            issue_url: None,
            title: "Test goal".into(),
            description: "desc".into(),
            repository_id: repo.id.clone(),
            pin: default_pin(),
        })
        .await
        .unwrap();
    drop(store);

    // The database as a release before the merge left it: the workflow and
    // the active goal's column still name the skills that merged. Opening
    // the store prunes a skill nothing staffs, so the old rows are not
    // seeded; the names alone are what the open must rewrite.
    let pool = sqlx::SqlitePool::connect(&format!("sqlite://{}", path.display()))
        .await
        .unwrap();
    sqlx::query("UPDATE workflows SET document = ? WHERE name = 'custom-wf'")
        .bind("name: custom-wf\nsteps:\n  - id: build\n    title: Build\n    description: Do the work.\n    skills: [refactoring, coding, spec-review]\n")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("UPDATE goal_steps SET skills = ? WHERE goal_id = ?")
        .bind(r#"["refactoring","coding","spec-review"]"#)
        .bind(&goal.id)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("UPDATE goals SET status = 'active' WHERE id = ?")
        .bind(&goal.id)
        .execute(&pool)
        .await
        .unwrap();
    pool.close().await;

    let store = Store::open(&path).await.unwrap();
    let workflow = store.get_workflow("custom-wf").await.unwrap();
    let document = workflow
        .document
        .expect("the workflow keeps its own document");
    assert_eq!(
        document,
        "name: custom-wf\nsteps:\n  - id: build\n    title: Build\n    description: Do the work.\n    skills: [coding, code-review]\n",
        "the merged names are rewritten once, in the order they were listed"
    );
    store
        .set_workflow_document("custom-wf", &document)
        .await
        .expect("the rewritten workflow saves again");

    let steps = store.goal_steps(&goal.id).await.unwrap();
    assert_eq!(steps.len(), 1);
    assert_eq!(
        steps[0].skills, r#"["coding","code-review"]"#,
        "the active goal's column names the absorbing skills"
    );
    assert!(
        matches!(
            store.get_skill("refactoring").await,
            Err(StoreError::NotFound { .. })
        ),
        "and the merged skill's row is pruned, with nothing naming it"
    );
}

/// A database from before a release can hold a skill of the user's own under
/// the name that release ships. The seed adopts it: the row becomes a
/// built-in, its text stays on it as the override — so the orchestrator runs
/// on the user's text the way it runs on an edited built-in — and a reset
/// goes to the shipped document instead of being refused.
#[tokio::test]
async fn a_user_skill_under_a_shipped_name_becomes_a_built_in_on_its_own_text() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test.db");
    drop(Store::open(&path).await.unwrap());

    // The old era, reproduced: no shipped `orchestration`, and a skill of the
    // user's own under that name — which `create_skill` can no longer write,
    // since the seeded row now takes it.
    let pool = sqlx::SqlitePool::connect(&format!("sqlite://{}", path.display()))
        .await
        .unwrap();
    sqlx::query("DELETE FROM skills WHERE name = 'orchestration'")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO skills (name, document, builtin, created_at, updated_at)
         VALUES ('orchestration', '---\nname: orchestration\ndescription: mine\n---\n', 0,
                 '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z')",
    )
    .execute(&pool)
    .await
    .unwrap();
    pool.close().await;

    let store = Store::open(&path).await.unwrap();
    let adopted = store.get_skill("orchestration").await.unwrap();
    assert!(adopted.is_builtin(), "the row was adopted into the catalog");
    assert_eq!(adopted.summary(), "mine", "on the user's text, kept whole");
    assert!(
        !adopted.document_is_default(),
        "the text stands as an override, not as the shipped document"
    );

    // Which is what buys the reset: the override drops, the shipped text is
    // what is left.
    let reset = store.reset_skill("orchestration").await.unwrap();
    assert!(reset.document_is_default());
    assert_eq!(
        reset.document_text(),
        ariadne_store::defaults::default_skill_document("orchestration").unwrap()
    );
}

/// A skill of the user's own called `explainer` keeps its text and its work
/// when a release ships that name: it moves to a free name, and each agent,
/// column, workflow and request that named it names it there. The shipped
/// skill takes the name, on the shipped text.
#[tokio::test]
async fn a_user_skill_called_explainer_moves_to_a_free_name_with_its_work() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test.db");
    let store = Store::open(&path).await.unwrap();
    let (goal, repo) = seed_goal(&store).await;
    let task = seed_task(&store, &goal, &repo, vec![]).await;
    store
        .create_workflow(NewWorkflow {
            name: "custom-wf".into(),
            document: "name: custom-wf\nsteps:\n  - id: build\n    title: Build\n    description: Do the work.\n    skills: [coding]\n"
                .into(),
        })
        .await
        .unwrap();
    let (request, _) = store
        .upsert_pull_request(NewPullRequest {
            repository_id: repo.id.clone(),
            number: 7,
            url: "https://github.com/acme/widgets/pull/7".into(),
            role: "author".into(),
            origin_task_id: None,
        })
        .await
        .unwrap();
    // The free name nearest to the old one is taken too.
    store
        .create_skill(NewSkill {
            name: "explainer-custom".into(),
            scope: None,
            document: "---\nname: explainer-custom\ndescription: another\n---\n".into(),
        })
        .await
        .unwrap();
    drop(store);

    // The database as a release before the shipped `explainer` left it.
    let pool = sqlx::SqlitePool::connect(&format!("sqlite://{}", path.display()))
        .await
        .unwrap();
    for sql in [
        "UPDATE skills SET builtin = 0,
                document = '---\nname: explainer\ndescription: mine\n---\nname: explainer stays\n'
          WHERE name = 'explainer'",
        "UPDATE task_agent_skills SET skill_name = 'explainer' WHERE skill_name = 'coding'",
        "UPDATE goal_steps SET skills = '[\"explainer\",\"merge\"]' WHERE ordinal = 0",
        "UPDATE workflows SET document = replace(document, 'coding', 'explainer, coding')
          WHERE name = 'custom-wf'",
        "UPDATE pull_requests SET review_skills = '[\"coding\",\"explainer\"]',
                babysit_skills = '[\"explainer\"]'",
    ] {
        sqlx::query(sql).execute(&pool).await.unwrap();
    }
    pool.close().await;

    // The second open finds nothing left to move.
    for _ in 0..2 {
        let store = Store::open(&path).await.unwrap();
        let shipped = store.get_skill("explainer").await.unwrap();
        assert!(shipped.is_builtin());
        assert!(shipped.document_is_default());
        let own = store.get_skill("explainer-custom-2").await.unwrap();
        assert!(!own.is_builtin());
        assert_eq!(
            own.document_text(),
            "---\nname: explainer-custom-2\ndescription: mine\n---\nname: explainer stays\n"
        );
        let other = store.get_skill("explainer-custom").await.unwrap();
        assert_eq!(other.summary(), "another");

        let author = agent_of(&store, &task, "develop").await;
        let loaded = store.agent_skills(&author.id).await.unwrap();
        assert_eq!(loaded[0].name, "explainer-custom-2");
        assert_eq!(loaded[0].summary(), "mine");
        let steps = store.goal_steps(&goal.id).await.unwrap();
        assert_eq!(steps[0].skills, r#"["explainer-custom-2","merge"]"#);
        let workflow = store.get_workflow("custom-wf").await.unwrap();
        let document = workflow.document.unwrap();
        assert!(
            document.contains("skills: [explainer-custom-2, coding]\n"),
            "{document}"
        );
    }
    let pool = sqlx::SqlitePool::connect(&format!("sqlite://{}", path.display()))
        .await
        .unwrap();
    let picked: (String, String) =
        sqlx::query_as("SELECT review_skills, babysit_skills FROM pull_requests WHERE id = ?")
            .bind(&request.id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(picked.0, r#"["coding","explainer-custom-2"]"#);
    assert_eq!(picked.1, r#"["explainer-custom-2"]"#);
    pool.close().await;
}

/// A pin is written exactly as it was given, whole: the agent CLI, the model,
/// and the effort where one was chosen.
///
/// There is nothing behind a pin to inherit from and no auto to fall back to:
/// what the orchestrator sized an agent at, or what the user chose instead,
/// is the whole of the answer, and every agent names its registry agent and
/// its model.
#[tokio::test]
async fn an_agent_is_written_on_the_pin_it_was_given_whole() {
    let (store, _dir) = test_store().await;
    let (goal, repo) = seed_goal(&store).await;

    let pinned = AgentPin {
        model: "codex-acp:gpt-5.6-luna".into(),
        effort: Some("max".into()),
    };
    let task = store
        .create_task(NewTask {
            goal_id: goal.id.clone(),
            repo_id: repo.id.clone(),
            title: "Staffed".into(),
            description: "do things".into(),
            agents: vec![
                NewTaskAgent {
                    pin: pinned.clone(),
                    ..NewTaskAgent::new("develop", ["coding"], default_pin())
                },
                NewTaskAgent::new("review", ["code-review"], default_pin()),
            ],
            depends_on: vec![],
        })
        .await
        .unwrap();

    let author = agent_of(&store, &task, "develop").await;
    assert_eq!(author.model, "codex-acp:gpt-5.6-luna");
    assert_eq!(author.effort.as_deref(), Some("max"));

    let reviewer = agent_of(&store, &task, "review").await;
    assert_eq!(reviewer.model, "stub:test-model");
    assert_eq!(reviewer.effort, None);

    // And the user's later choice replaces it whole, with no half left behind.
    let moved = store
        .set_agent_pin(
            &author.id,
            &AgentPin {
                model: "claude-agent-acp:claude-opus-5".into(),
                effort: None,
            },
        )
        .await
        .unwrap();
    assert_eq!(moved.model, "claude-agent-acp:claude-opus-5");
    assert_eq!(
        moved.effort, None,
        "the effort belonged to the model that was left behind"
    );
}

/// A database written by a release from before the schema was squashed into
/// one migration: it holds migrations this release does not ship, sqlx refuses
/// to run over it, and there is no upgrade from it — so what the user is owed
/// is the file to delete, by name.
///
/// The row is planted rather than the old chain replayed: what the check reads
/// is `_sqlx_migrations`, and a version this release has no migration for is
/// exactly what every database of that era has.
#[tokio::test]
async fn a_database_from_before_the_squash_says_which_file_to_delete() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("legacy.db");
    // A current database first, so that the only thing wrong with it is the
    // migration history.
    drop(Store::open(&path).await.unwrap());

    let pool = sqlx::SqlitePool::connect(&format!("sqlite://{}", path.display()))
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO _sqlx_migrations (version, description, installed_on, success,
                                       checksum, execution_time)
         VALUES (9999, 'repositories', '2025-01-01 00:00:00', 1, x'00', 0)",
    )
    .execute(&pool)
    .await
    .unwrap();
    pool.close().await;

    let message = match Store::open(&path).await {
        Err(StoreError::Invalid(message)) => message,
        Err(e) => panic!("opened with the wrong error: {e}"),
        Ok(_) => panic!("a database from before the squash opened"),
    };
    assert!(
        message.contains(&path.display().to_string()) && message.contains("Delete"),
        "the message names the file to delete: {message}"
    );
    assert!(
        message.contains("predates the squashed schema"),
        "and says why: {message}"
    );

    // And `ariadne doctor` answers the same, which is what the user asks when
    // the daemon it belongs to will not start.
    assert_eq!(
        ariadne_store::pre_squash_database(&path).await.as_deref(),
        Some(message.as_str())
    );
    // A database this release wrote is not called old.
    let fresh = dir.path().join("fresh.db");
    drop(Store::open(&fresh).await.unwrap());
    assert_eq!(ariadne_store::pre_squash_database(&fresh).await, None);
    // Neither is a path with nothing on it.
    assert_eq!(
        ariadne_store::pre_squash_database(dir.path().join("nothing.db")).await,
        None
    );
}

/// A database on the old chain of 23 migrations has a `0001_init.sql`
/// recorded at version 1, the same version this release's one migration
/// ships — but the squash rewrote the file whole, so the checksum is not
/// this release's. `Store::open` refuses it the same way it refuses an
/// unknown version, with the pre-squash message.
///
/// The row is planted rather than the old chain replayed, for the same
/// reason as the test above: a version 1 whose checksum is not this
/// release's is exactly what every database of the old chain has.
#[tokio::test]
async fn a_database_on_the_old_chain_is_refused_with_the_pre_squash_message() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("old.db");
    drop(Store::open(&path).await.unwrap());

    let pool = sqlx::SqlitePool::connect(&format!("sqlite://{}", path.display()))
        .await
        .unwrap();
    sqlx::query("UPDATE _sqlx_migrations SET checksum = x'eb80dd4b92895da6a2418d5adcc835b75db7fe5afb39eaf3f9aeff5fe3fe67f0229491c225abecafb1a469ec763f780c' WHERE version = 1")
        .execute(&pool)
        .await
        .unwrap();
    pool.close().await;

    let message = match Store::open(&path).await {
        Err(StoreError::Invalid(message)) => message,
        Err(e) => panic!("opened with the wrong error: {e}"),
        Ok(_) => panic!("a database on the old chain opened"),
    };
    assert!(
        message.contains(&path.display().to_string()) && message.contains("Delete"),
        "the message names the file to delete: {message}"
    );
    assert!(
        message.contains("predates the squashed schema"),
        "and says why: {message}"
    );
}

/// `0001_init.sql`'s own `CHECK (kind IN ('github'))` on `forge_integrations`
/// is what a fresh database's schema actually enforces, not merely what the
/// typed `SetForgeIntegration::kind: ForgeKind` the ordinary write path
/// takes can construct — `ForgeKind` has one variant today, so nothing
/// through that path could ever name an unsupported kind to prove the
/// column refuses it. A raw insert does: `github` is accepted, and another
/// forge name, the kind of value an earlier release's wider `CHECK` once
/// also allowed (forge-integration, "Forge kind allowed by the database"), is
/// refused by the database itself.
///
/// Connected by path, after the migrating `Store` is dropped, the same way
/// the checksum test above reaches `_sqlx_migrations` directly: this is a
/// probe of the schema itself, not of anything `Store`'s own API exposes.
#[tokio::test]
async fn the_forge_integrations_kind_check_accepts_github_and_rejects_other_kinds() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("forge-kind.db");
    drop(Store::open(&path).await.unwrap());

    let pool = sqlx::SqlitePool::connect(&format!("sqlite://{}", path.display()))
        .await
        .unwrap();

    // A real `repositories` row for each, distinct from one another: the
    // `kind` CHECK is what this test means to probe, not the unrelated
    // foreign key `forge_integrations.repository_id` also carries.
    sqlx::query(
        "INSERT INTO repositories (id, path, base_branch, created_at, updated_at)
         VALUES ('r1', '/repo-1', 'main', '', ''), ('r2', '/repo-2', 'main', '', '')",
    )
    .execute(&pool)
    .await
    .unwrap();

    sqlx::query(
        "INSERT INTO forge_integrations
            (repository_id, kind, host, owner, name, remote, detected_at, updated_at)
         VALUES ('r1', 'github', 'github.com', 'acme', 'widgets', 'origin', '', '')",
    )
    .execute(&pool)
    .await
    .expect("github is an accepted kind");

    let rejected = sqlx::query(
        "INSERT INTO forge_integrations
            (repository_id, kind, host, owner, name, remote, detected_at, updated_at)
         VALUES ('r2', 'bitbucket', 'bitbucket.org', 'acme', 'widgets', 'origin', '', '')",
    )
    .execute(&pool)
    .await
    .expect_err("bitbucket is not an accepted kind");
    assert!(
        rejected.to_string().contains("CHECK constraint failed"),
        "refused for the kind CHECK, not some other reason: {rejected}"
    );

    pool.close().await;
}

/// A forge row written without the webhook columns keeps its webhook on and
/// its interval empty, and the interval column refuses a value outside 1 to
/// 60 (webhooks-and-tunnel, "Switch and interval fields", "Bounds of the
/// interval"). Reached by raw SQL: the typed write always names both columns.
#[tokio::test]
async fn a_forge_row_defaults_to_webhook_on_with_no_interval_and_bounds_the_interval() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("forge-switch.db");
    drop(Store::open(&path).await.unwrap());
    let pool = sqlx::SqlitePool::connect(&format!("sqlite://{}", path.display()))
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO repositories (id, path, base_branch, created_at, updated_at)
         VALUES ('r1', '/repo-1', 'main', '', '')",
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO forge_integrations
            (repository_id, kind, host, owner, name, remote, detected_at, updated_at)
         VALUES ('r1', 'github', 'github.com', 'acme', 'widgets', 'origin', '', '')",
    )
    .execute(&pool)
    .await
    .unwrap();
    pool.close().await;

    let store = Store::open(&path).await.unwrap();
    let row = store.forge_integration("r1").await.unwrap().unwrap();
    assert!(row.webhook_enabled);
    assert_eq!(row.poll_interval_minutes, None);

    for minutes in [0, 61] {
        let refused = store
            .set_forge_integration(SetForgeIntegration {
                poll_interval_minutes: Some(minutes),
                ..widgets("r1")
            })
            .await;
        assert!(refused.is_err(), "{minutes} minutes is refused");
    }
    store
        .set_forge_integration(SetForgeIntegration {
            webhook_enabled: false,
            poll_interval_minutes: Some(60),
            ..widgets("r1")
        })
        .await
        .unwrap();
    let row = store.forge_integration("r1").await.unwrap().unwrap();
    assert!(!row.webhook_enabled);
    assert_eq!(row.poll_interval_minutes, Some(60));
}

/// A fresh database already carries every column the old incremental chain
/// used to add after the first squash — pull-request readiness and
/// the `keeper` seat — all folded into the one shipped migration now, so a
/// fresh store needs no later migration to reach any of them.
#[tokio::test]
async fn a_fresh_database_already_has_every_column_the_old_chain_added() {
    let (store, _dir, pr) = store_with_my_pull_request().await;
    assert!(!pr.babysit_asked);
    assert_eq!(pr.asks_revision, 0);

    let session = store
        .create_session(NewSession {
            goal_id: None,
            task_id: None,
            seat: Some(Seat::Keeper),
            task_agent_id: None,
            model: "stub:m".into(),
            effort: None,
            worktree_path: None,
            pull_request_id: Some(pr.id.clone()),
        })
        .await
        .unwrap();
    assert_eq!(session.seat.as_deref(), Some("keeper"));
}

// -- token usage ------------------------------------------------------------

fn usage(input_tokens: u64, cached_input_tokens: u64, output_tokens: u64) -> TokenUsage {
    TokenUsage {
        input_tokens,
        cached_input_tokens,
        output_tokens,
        ..TokenUsage::default()
    }
}

/// The rows `session_usage` is actually holding, read from the file itself:
/// what the store answers about a session that is gone is a zero either way,
/// so only the table can say whether anything was left behind.
async fn usage_rows(dir: &tempfile::TempDir) -> i64 {
    usage_rows_at(&dir.path().join("test.db")).await
}

async fn usage_rows_at(path: &std::path::Path) -> i64 {
    let pool = sqlx::SqlitePool::connect(&format!("sqlite://{}", path.display()))
        .await
        .unwrap();
    let rows = sqlx::query_scalar("SELECT COUNT(*) FROM session_usage")
        .fetch_one(&pool)
        .await
        .unwrap();
    pool.close().await;
    rows
}

#[tokio::test]
async fn fresh_usage_survives_deletion_of_the_latest_event() {
    let w = World::new().await;
    let doomed = w.agent_session().await;
    let survivor = loose_session(&w.store).await;
    w.store
        .create_event(NewAgentEvent {
            session_id: Some(doomed.id),
            task_id: Some(w.task.id.clone()),
            kind: "stop".into(),
            payload: serde_json::json!({}),
        })
        .await
        .unwrap();
    w.store
        .upsert_session_usage(&survivor.id, "source", usage(12, 0, 0))
        .await
        .unwrap();
    w.store.delete_goal(&w.goal.id).await.unwrap();
    let event = w
        .store
        .create_event(NewAgentEvent {
            session_id: Some(survivor.id.clone()),
            task_id: None,
            kind: "stop".into(),
            payload: serde_json::json!({}),
        })
        .await
        .unwrap();
    w.store
        .upsert_session_usage_of_event(&survivor.id, "source", usage(24, 0, 0), &event.id)
        .await
        .unwrap();
    assert_eq!(
        w.store.session_usage(&survivor.id).await.unwrap(),
        usage(24, 0, 0)
    );
}

/// A report is the whole of one transcript, not an increment: reporting the
/// same source again leaves the session at the new figures rather than at the
/// sum of both, and only a second source adds to it.
#[tokio::test]
async fn a_source_replaces_its_own_totals_and_sources_add_up() {
    let w = World::new().await;
    let session = w.agent_session().await;
    // Nothing reported is a zero, not an absence.
    assert_eq!(
        w.store.session_usage(&session.id).await.unwrap(),
        TokenUsage::default()
    );

    assert_eq!(
        w.store
            .upsert_session_usage(&session.id, "/x.jsonl", usage(100, 80, 10))
            .await
            .unwrap(),
        Some(usage(100, 80, 10))
    );
    // Agents re-report their totals on every event: the same figures again
    // are no change, and say so.
    assert_eq!(
        w.store
            .upsert_session_usage(&session.id, "/x.jsonl", usage(100, 80, 10))
            .await
            .unwrap(),
        None
    );
    assert_eq!(
        w.store
            .upsert_session_usage(&session.id, "/x.jsonl", usage(150, 120, 30))
            .await
            .unwrap(),
        Some(usage(50, 40, 20)),
        "a report answers how far it moved each counter"
    );
    assert_eq!(
        w.store.session_usage(&session.id).await.unwrap(),
        usage(150, 120, 30),
        "the second report replaces the first, it does not add to it"
    );

    // A resumed agent writes a transcript of its own, and that one does add.
    w.store
        .upsert_session_usage(&session.id, "/y.jsonl", usage(10, 0, 5))
        .await
        .unwrap();
    assert_eq!(
        w.store.session_usage(&session.id).await.unwrap(),
        usage(160, 120, 35)
    );
    assert_eq!(usage_rows(&w._dir).await, 2, "one row per source");
}

/// What a task spent, by the agent that spent it: one entry per column agent
/// that has a session on the task, with every session of it summed into one
/// — an agent returned to its column runs a session per return, and nobody
/// reads them return by return. The entries come in agent id order, so a
/// reader sees the same order twice running.
#[tokio::test]
async fn a_tasks_usage_groups_every_session_of_an_agent_together() {
    let w = World::new().await;
    let developer = w.agent_session().await;
    let first_return = w.review_session().await;
    let second_return = w.review_session().await;

    for (session, spent) in [
        (&developer, usage(100, 80, 10)),
        (&first_return, usage(20, 10, 4)),
        (&second_return, usage(5, 1, 2)),
    ] {
        w.store
            .upsert_session_usage(&session.id, "/x.jsonl", spent)
            .await
            .unwrap();
    }

    let grouped = w.store.task_usage(&w.task.id).await.unwrap();
    let mut expected = vec![
        AgentUsage {
            agent_id: agent_of(&w.store, &w.task, "develop").await.id,
            usage: usage(100, 80, 10),
        },
        AgentUsage {
            agent_id: agent_of(&w.store, &w.task, "review").await.id,
            usage: usage(25, 11, 6),
        },
    ];
    expected.sort_by(|a, b| a.agent_id.cmp(&b.agent_id));
    assert_eq!(grouped, expected);
}

/// A session that has reported nothing is still one of the task's: it reads
/// as zeros rather than dropping out, so the agent nobody has spent anything
/// on is still listed — and an agent with no session at all is not.
#[tokio::test]
async fn a_session_that_has_reported_nothing_reads_as_zeros() {
    let w = World::new().await;
    let _developer = w.agent_session().await;
    let grouped = w.store.task_usage(&w.task.id).await.unwrap();
    assert_eq!(
        grouped,
        vec![AgentUsage {
            agent_id: agent_of(&w.store, &w.task, "develop").await.id,
            usage: TokenUsage::default(),
        }]
    );
}

/// A goal's usage is grouped by seat rather than by agent — its orchestrator,
/// and the agents of every column of every task in one entry — and its
/// orchestrator counts: an orchestrator session belongs to no task, so
/// nothing under a task would ever have found it.
#[tokio::test]
async fn a_goals_usage_is_grouped_by_seat_and_counts_its_orchestrator() {
    let w = World::new().await;
    let orchestrator = w.session(Seat::Orchestrator, None, None).await;
    let developer = w.agent_session().await;
    let reviewer = w.review_session().await;

    for (session, spent) in [
        (&orchestrator, usage(40, 30, 8)),
        (&developer, usage(100, 80, 10)),
        (&reviewer, usage(20, 10, 4)),
    ] {
        w.store
            .upsert_session_usage(&session.id, "/x.jsonl", spent)
            .await
            .unwrap();
    }

    let mut parts = w
        .store
        .goal_parts(std::slice::from_ref(&w.goal.id))
        .await
        .unwrap();
    let grouped = parts.seats.remove(&w.goal.id).unwrap();
    assert_eq!(
        grouped,
        vec![
            SeatUsage {
                seat: Seat::Agent,
                usage: usage(120, 90, 14),
            },
            SeatUsage {
                seat: Seat::Orchestrator,
                usage: usage(40, 30, 8),
            },
        ]
    );
    assert_eq!(
        grouped.iter().map(|r| r.usage).sum::<TokenUsage>(),
        usage(160, 120, 22),
        "the goal's total is every session under it, the orchestrator included"
    );
}

/// Many goals are read in one go, and what each one gets is what reading it
/// alone gets: its columns and each task's agents with
/// their skills and what they spent. Nothing of one goal leaks into another,
/// and a goal with no task reads as one with none.
#[tokio::test]
async fn the_parts_of_many_goals_are_what_each_goal_reads_alone() {
    let w = World::new().await;
    let (other, other_repo) = seed_goal(&w.store).await;
    let other_task = seed_task(&w.store, &other, &other_repo, vec![]).await;
    let (empty, _) = seed_goal(&w.store).await;
    let developer = w.agent_session().await;
    w.store
        .upsert_session_usage(&developer.id, "/x.jsonl", usage(100, 80, 10))
        .await
        .unwrap();
    let reviewer = agent_of(&w.store, &other_task, "review").await;
    let other_session = w
        .store
        .create_session(NewSession {
            goal_id: Some(other.id.clone()),
            task_id: Some(other_task.id.clone()),
            seat: Some(Seat::Agent),
            task_agent_id: Some(reviewer.id.clone()),
            model: "stub:test-model".into(),
            effort: None,
            worktree_path: Some("/tmp/wt".into()),
            pull_request_id: None,
        })
        .await
        .unwrap();
    w.store
        .upsert_session_usage(&other_session.id, "/x.jsonl", usage(7, 0, 3))
        .await
        .unwrap();

    let column_ids = |steps: Vec<GoalStep>| steps.into_iter().map(|s| s.id).collect::<Vec<_>>();
    let ids = [w.goal.id.clone(), other.id.clone(), empty.id.clone()];
    let mut parts = w.store.goal_parts(&ids).await.unwrap();
    for goal_id in &ids {
        let steps = column_ids(w.store.goal_steps(goal_id).await.unwrap());
        assert_eq!(column_ids(parts.steps.remove(goal_id).unwrap()), steps);

        let tasks = w
            .store
            .list_tasks(TaskFilter {
                goal_id: Some(goal_id.clone()),
                ..Default::default()
            })
            .await
            .unwrap();
        let read = parts.tasks.remove(goal_id).unwrap_or_default();
        assert_eq!(
            read.iter().map(|t| t.task_id.clone()).collect::<Vec<_>>(),
            tasks.iter().map(|t| t.id.clone()).collect::<Vec<_>>()
        );
        for (task, read) in tasks.iter().zip(read) {
            let mut agents = Vec::new();
            for agent in w.store.list_task_agents(&task.id).await.unwrap() {
                let skills: Vec<String> = w
                    .store
                    .agent_skills(&agent.id)
                    .await
                    .unwrap()
                    .into_iter()
                    .map(|s| s.name)
                    .collect();
                agents.push((agent.id, skills));
            }
            let read_agents: Vec<(String, Vec<String>)> = read
                .agents
                .into_iter()
                .map(|(agent, skills)| (agent.id, skills))
                .collect();
            assert_eq!(read_agents, agents);
            assert_eq!(read.usage, w.store.task_usage(&task.id).await.unwrap());
            assert!(read.unstaffed_skills.is_empty());
        }
    }
    assert!(
        parts.seats.remove(&empty.id).is_none(),
        "a goal with no session spent nothing"
    );
    assert_eq!(
        parts.seats.remove(&other.id).unwrap(),
        vec![SeatUsage {
            seat: Seat::Agent,
            usage: usage(7, 0, 3),
        }]
    );
}

/// Usage belongs to the session that spent it: deleting the goal takes the
/// sessions with it, and the rows keyed on them go too rather than outliving
/// the id that names them.
#[tokio::test]
async fn usage_goes_when_the_session_it_belonged_to_does() {
    let w = World::new().await;
    let session = w.agent_session().await;
    w.store
        .upsert_session_usage(&session.id, "/x.jsonl", usage(100, 80, 10))
        .await
        .unwrap();
    assert_eq!(usage_rows(&w._dir).await, 1);

    w.store.delete_goal(&w.goal.id).await.unwrap();
    assert_eq!(usage_rows(&w._dir).await, 0);
}

/// A skill is created, read, written over and deleted by name; what Ariadne
/// ships is refused deletion, and what the user wrote is refused a reset.
#[tokio::test]
async fn skill_crud_and_the_two_refusals_that_tell_them_apart() {
    let (store, _dir) = test_store().await;

    let shipped = store.get_skill("coding").await.unwrap();
    assert!(shipped.is_builtin());
    assert!(shipped.document_is_default());
    assert_eq!(
        shipped.document_text(),
        ariadne_store::defaults::default_skill_document("coding").unwrap()
    );

    let mine = store
        .create_skill(NewSkill {
            name: "api-design".into(),
            scope: None,
            document: "---\nname: api-design\ndescription: shape an API\n---\n".into(),
        })
        .await
        .unwrap();
    assert!(!mine.is_builtin());
    assert_eq!(mine.summary(), "shape an API");

    // A name already taken is a conflict, whoever holds it.
    assert!(matches!(
        store
            .create_skill(NewSkill {
                name: "coding".into(),
                scope: None,
                document: "---\nname: coding\n---\n".into(),
            })
            .await,
        Err(StoreError::Conflict(_))
    ));

    // A built-in is reset, never deleted; one of the user's own is deleted,
    // never reset — there is nothing behind it to go back to.
    assert!(matches!(
        store.delete_skill("coding").await,
        Err(StoreError::Conflict(_))
    ));
    assert!(matches!(
        store.reset_skill("api-design").await,
        Err(StoreError::Conflict(_))
    ));
    store.delete_skill("api-design").await.unwrap();
    assert!(matches!(
        store.get_skill("api-design").await,
        Err(StoreError::NotFound { .. })
    ));
}

/// The name's shape: ASCII letters in either case, digits, hyphens and
/// underscores, 1 to 64 characters, not leading with a hyphen or a dot. The
/// store checks the same rule as the route, since nothing names a skill
/// without going through one or the other.
#[tokio::test]
async fn a_skill_name_must_be_shaped_right_and_stay_under_the_skills_directory() {
    let (store, _dir) = test_store().await;

    store
        .create_skill(NewSkill {
            name: "My_Skill2".into(),
            scope: None,
            document: "---\nname: x\n---\n".into(),
        })
        .await
        .unwrap();

    for name in ["-leading", ".hidden", "a/b", "a\\b", "", "api design"] {
        assert!(
            matches!(
                store
                    .create_skill(NewSkill {
                        name: name.into(),
                        scope: None,
                        document: "---\nname: x\n---\n".into(),
                    })
                    .await,
                Err(StoreError::Invalid(_))
            ),
            "{name:?} should be refused"
        );
    }
}

/// A case-insensitive volume maps `Demo` and `demo` to one directory: the
/// store refuses the second name outright, before `sync_skills` could ever
/// write both and have one overwrite the other. Checked against a shipped
/// name too, not only another of the user's own.
#[tokio::test]
async fn a_skill_name_differing_only_in_case_from_an_existing_one_is_refused() {
    let (store, _dir) = test_store().await;

    store
        .create_skill(NewSkill {
            name: "Demo".into(),
            scope: None,
            document: "---\nname: x\n---\n".into(),
        })
        .await
        .unwrap();

    assert!(matches!(
        store
            .create_skill(NewSkill {
                name: "demo".into(),
                scope: None,
                document: "---\nname: x\n---\n".into(),
            })
            .await,
        Err(StoreError::Conflict(_))
    ));
    assert!(matches!(
        store
            .create_skill(NewSkill {
                name: "Coding".into(),
                scope: None,
                document: "---\nname: x\n---\n".into(),
            })
            .await,
        Err(StoreError::Conflict(_))
    ));
}

/// The case check and the insert are not two separate reads and writes a
/// second call could land between: run concurrently, `Demo` and `demo`
/// still leave exactly one of the two created, never both.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn concurrent_creates_differing_only_in_case_do_not_both_succeed() {
    use std::sync::Arc;
    use tokio::sync::Barrier;

    let (store, _dir) = test_store().await;
    let store = Arc::new(store);

    // Real OS threads, released at the same instant by the barrier, so the
    // two calls' checks can genuinely land before either call's insert —
    // `tokio::join!` on one task alone never forces that interleaving.
    for i in 0..50 {
        let upper = format!("Demo{i}");
        let lower = format!("demo{i}");
        let barrier = Arc::new(Barrier::new(2));

        let a = {
            let store = Arc::clone(&store);
            let barrier = Arc::clone(&barrier);
            tokio::spawn(async move {
                barrier.wait().await;
                store
                    .create_skill(NewSkill {
                        name: upper,
                        scope: None,
                        document: "---\nname: x\n---\n".into(),
                    })
                    .await
            })
        };
        let b = {
            let store = Arc::clone(&store);
            let barrier = Arc::clone(&barrier);
            tokio::spawn(async move {
                barrier.wait().await;
                store
                    .create_skill(NewSkill {
                        name: lower,
                        scope: None,
                        document: "---\nname: x\n---\n".into(),
                    })
                    .await
            })
        };

        let (first, second) = tokio::join!(a, b);
        let (first, second) = (first.unwrap(), second.unwrap());

        let successes = [&first, &second].into_iter().filter(|r| r.is_ok()).count();
        assert_eq!(
            successes, 1,
            "exactly one of two names differing only in case must be created: {first:?} {second:?}"
        );
        let refused = if first.is_err() { first } else { second };
        assert!(
            matches!(refused, Err(StoreError::Conflict(_))),
            "{refused:?}"
        );
    }
}

/// Every shipped skill is seeded into a fresh database on the text Ariadne
/// ships, storing none of it — so a reworded default reaches a database
/// nobody has touched, and a reset drops what was written rather than copying
/// a default in.
#[tokio::test]
async fn a_fresh_database_is_seeded_with_every_shipped_skill_on_its_own_text() {
    let (store, _dir) = test_store().await;

    let skills = store.list_skills().await.unwrap();
    assert_eq!(skills.len(), ariadne_store::defaults::BUILTIN_SKILLS.len());
    assert!(
        skills
            .iter()
            .all(|s| s.is_builtin() && s.document_is_default()),
        "every seeded skill runs on the shipped text"
    );

    let edited = store
        .set_skill_document("coding", "---\nname: coding\ndescription: ours\n---\n")
        .await
        .unwrap();
    assert!(!edited.document_is_default());
    assert_eq!(edited.summary(), "ours");

    let reset = store.reset_skill("coding").await.unwrap();
    assert!(
        reset.document_is_default(),
        "the reset dropped the text rather than copying the default in"
    );
    assert_eq!(
        reset.document_text(),
        ariadne_store::defaults::default_skill_document("coding").unwrap()
    );
}

/// A skill nothing loads is deleted; one an agent still carries is refused,
/// so a task cannot be left naming a skill that is gone.
#[tokio::test]
async fn a_skill_an_agent_still_loads_cannot_be_deleted() {
    let (store, _dir) = test_store().await;
    let (goal, repo) = seed_goal(&store).await;
    store
        .create_skill(NewSkill {
            name: "api-design".into(),
            scope: None,
            document: "---\nname: api-design\ndescription: shape an API\n---\n".into(),
        })
        .await
        .unwrap();
    store
        .create_task(NewTask {
            goal_id: goal.id.clone(),
            repo_id: repo.id.clone(),
            title: "Shape it".into(),
            description: "do things".into(),
            agents: vec![NewTaskAgent::new("develop", ["api-design"], default_pin())],
            depends_on: vec![],
        })
        .await
        .unwrap();

    let refused = store.delete_skill("api-design").await;
    assert!(
        matches!(refused, Err(StoreError::Conflict(_))),
        "{refused:?}"
    );
}

/// A skill a workflow's own column still names cannot be deleted, even where
/// no goal and no agent has ever loaded it: a goal created on that workflow
/// later would snapshot the column onto a skill already gone.
#[tokio::test]
async fn a_skill_a_workflow_column_still_names_cannot_be_deleted() {
    let (store, _dir) = test_store().await;
    store
        .create_skill(NewSkill {
            name: "custom-check".into(),
            scope: None,
            document: "---\nname: custom-check\ndescription: check it\n---\n".into(),
        })
        .await
        .unwrap();
    store
        .create_workflow(NewWorkflow {
            name: "custom-wf".into(),
            document:
                "name: custom-wf\nsteps:\n  - id: build\n    title: Build\n    description: Do the work.\n    skills: [custom-check]\n"
                    .into(),
        })
        .await
        .unwrap();

    let refused = store.delete_skill("custom-check").await;
    assert!(
        matches!(refused, Err(StoreError::Conflict(_))),
        "{refused:?}"
    );
}

/// A skill no workflow names any more, but a goal already snapshotted onto
/// its columns, still cannot be deleted: staffing a task on that goal reads
/// the snapshot, not the catalog, and would fail naming a skill nobody can
/// explain the loss of.
#[tokio::test]
async fn a_skill_a_goals_snapshot_still_names_cannot_be_deleted() {
    let (store, _dir) = test_store().await;
    let repo = seed_repository(&store).await;
    store
        .create_skill(NewSkill {
            name: "custom-check".into(),
            scope: None,
            document: "---\nname: custom-check\ndescription: check it\n---\n".into(),
        })
        .await
        .unwrap();
    store
        .create_workflow(NewWorkflow {
            name: "custom-wf".into(),
            document:
                "name: custom-wf\nsteps:\n  - id: build\n    title: Build\n    description: Do the work.\n    skills: [custom-check]\n"
                    .into(),
        })
        .await
        .unwrap();
    store
        .create_goal(NewGoal {
            base_branch: None,
            workflow: Some("custom-wf".into()),
            issue_url: None,
            title: "Test goal".into(),
            description: "desc".into(),
            repository_id: repo.id.clone(),
            pin: default_pin(),
        })
        .await
        .unwrap();

    // The workflow no longer names it, but the goal's own snapshot still
    // does, and no task has staffed it yet.
    store
        .set_workflow_document(
            "custom-wf",
            "name: custom-wf\nsteps:\n  - id: build\n    title: Build\n    description: Do the work.\n",
        )
        .await
        .unwrap();

    let refused = store.delete_skill("custom-check").await;
    assert!(
        matches!(refused, Err(StoreError::Conflict(_))),
        "{refused:?}"
    );
}

/// A skill a goal's snapshot names, and an agent of that goal still loads,
/// is freed the moment the goal ends: nothing more will ever staff from a
/// terminal goal's snapshot, so the references that blocked the delete while
/// it was running stop counting once it is `completed` or `cancelled`.
#[tokio::test]
async fn a_skill_named_only_by_a_terminal_goals_snapshot_and_agent_can_be_deleted() {
    let (store, _dir) = test_store().await;
    let (goal, repo) = seed_goal(&store).await;
    store
        .create_skill(NewSkill {
            name: "api-design".into(),
            scope: None,
            document: "---\nname: api-design\ndescription: shape an API\n---\n".into(),
        })
        .await
        .unwrap();
    store
        .create_task(NewTask {
            goal_id: goal.id.clone(),
            repo_id: repo.id.clone(),
            title: "Shape it".into(),
            description: "do things".into(),
            agents: vec![NewTaskAgent::new("develop", ["api-design"], default_pin())],
            depends_on: vec![],
        })
        .await
        .unwrap();

    let refused = store.delete_skill("api-design").await;
    assert!(
        matches!(refused, Err(StoreError::Conflict(_))),
        "a nonterminal goal's agent still blocks the delete: {refused:?}"
    );

    store
        .end_goal(&goal.id, GoalStatus::Completed)
        .await
        .unwrap();

    store
        .delete_skill("api-design")
        .await
        .expect("a skill named only by a terminal goal's snapshot and agent is free to delete");
    assert!(matches!(
        store.get_skill("api-design").await,
        Err(StoreError::NotFound { .. })
    ));
}

/// A workflow save checks a skill it names, and a skill deletion checks the
/// same thing about every workflow, on the store's one writer: concurrent
/// calls serialize through that one connection rather than each reading the
/// other's "before" on a separate read pool, so the two can never both
/// succeed and leave a workflow naming a skill a deletion already removed.
///
/// A held write lock on a connection of its own forces the race a person
/// racing the two by hand would see: both calls reach their check before
/// either reaches its write, which is the window the old, separately read
/// checks let two true writers cross in.
#[tokio::test]
async fn concurrent_workflow_creation_and_skill_deletion_never_both_succeed() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("race.db");
    let store = Store::open(&path).await.unwrap();
    store
        .create_skill(NewSkill {
            name: "custom-check".into(),
            scope: None,
            document: "---\nname: custom-check\ndescription: check it\n---\n".into(),
        })
        .await
        .unwrap();

    let lock = raw_pool(&path).await;
    let mut held = lock.begin().await.unwrap();
    sqlx::query("UPDATE skills SET updated_at = updated_at WHERE name = 'custom-check'")
        .execute(&mut *held)
        .await
        .unwrap();

    let create = store.create_workflow(NewWorkflow {
        name: "custom-flow".into(),
        document:
            "name: custom-flow\nsteps:\n  - id: build\n    title: Build\n    description: Do the work.\n    skills: [custom-check]\n"
                .into(),
    });
    let delete = store.delete_skill("custom-check");
    let calls = async { tokio::join!(create, delete) };
    tokio::pin!(calls);
    // A QUIET listen: the calls wait on the lock, and nothing says when both
    // have reached their check, so the listen is bounded. It ends at once if
    // they finish, which a held lock should not allow.
    let early = tokio::time::timeout(std::time::Duration::from_millis(100), &mut calls)
        .await
        .ok();
    held.rollback().await.unwrap();
    let (created, deleted) = match early {
        Some(done) => done,
        None => calls.await,
    };
    lock.close().await;

    assert!(
        !(created.is_ok() && deleted.is_ok()),
        "never both: created {created:?}, deleted {deleted:?}"
    );
    if created.is_ok() {
        assert!(
            store.get_skill("custom-check").await.is_ok(),
            "the skill the created workflow names must survive"
        );
    } else {
        assert!(
            matches!(
                store.get_workflow("custom-flow").await,
                Err(StoreError::NotFound { .. })
            ),
            "no workflow was left naming the deleted skill"
        );
    }
}

/// Creating a goal reads the workflow it starts on, the same reference a
/// workflow save or a skill deletion checks: racing all three never leaves
/// a goal's own snapshot naming a skill that does not exist.
#[tokio::test]
async fn concurrent_goal_creation_never_outruns_a_workflow_edit_or_skill_deletion() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("race.db");
    let store = Store::open(&path).await.unwrap();
    let repo = seed_repository(&store).await;
    store
        .create_skill(NewSkill {
            name: "custom-check".into(),
            scope: None,
            document: "---\nname: custom-check\ndescription: check it\n---\n".into(),
        })
        .await
        .unwrap();
    store
        .create_workflow(NewWorkflow {
            name: "custom-flow".into(),
            document:
                "name: custom-flow\nsteps:\n  - id: build\n    title: Build\n    description: Do the work.\n    skills: [custom-check]\n"
                    .into(),
        })
        .await
        .unwrap();

    let lock = raw_pool(&path).await;
    let mut held = lock.begin().await.unwrap();
    sqlx::query("UPDATE skills SET updated_at = updated_at WHERE name = 'custom-check'")
        .execute(&mut *held)
        .await
        .unwrap();

    let edit = store.set_workflow_document(
        "custom-flow",
        "name: custom-flow\nsteps:\n  - id: build\n    title: Build\n    description: Do the work.\n",
    );
    let delete = store.delete_skill("custom-check");
    let create = store.create_goal(NewGoal {
        base_branch: None,
        workflow: Some("custom-flow".into()),
        issue_url: None,
        title: "Test goal".into(),
        description: "desc".into(),
        repository_id: repo.id.clone(),
        pin: default_pin(),
    });
    let calls = async { tokio::join!(edit, delete, create) };
    tokio::pin!(calls);
    // A QUIET listen, as above: the calls wait on the lock, and nothing says
    // when all have reached their check, so the listen is bounded.
    let early = tokio::time::timeout(std::time::Duration::from_millis(100), &mut calls)
        .await
        .ok();
    held.rollback().await.unwrap();
    let (_edited, deleted, created) = match early {
        Some(done) => done,
        None => calls.await,
    };
    lock.close().await;

    if deleted.is_ok() {
        if let Ok(goal) = created {
            let steps = store.goal_steps(&goal.id).await.unwrap();
            assert!(
                !steps.iter().any(|s| s.skills.contains("custom-check")),
                "the skill was deleted, so the new goal must not snapshot it"
            );
        }
    } else if let Ok(goal) = created {
        let steps = store.goal_steps(&goal.id).await.unwrap();
        if steps.iter().any(|s| s.skills.contains("custom-check")) {
            assert!(
                store.get_skill("custom-check").await.is_ok(),
                "a goal that snapshotted the skill means the deletion must have been refused"
            );
        }
    }
}

/// An agent can only be staffed on a skill that exists: the name is a
/// reference, and the refusal says which name it was.
#[tokio::test]
async fn an_agent_cannot_be_staffed_on_a_skill_nothing_answers_to() {
    let (store, _dir) = test_store().await;
    let (goal, repo) = seed_goal(&store).await;

    let refused = store
        .create_task(NewTask {
            goal_id: goal.id.clone(),
            repo_id: repo.id.clone(),
            title: "Guess".into(),
            description: "do things".into(),
            agents: vec![NewTaskAgent::new("develop", ["telepathy"], default_pin())],
            depends_on: vec![],
        })
        .await;
    let message = format!("{:?}", refused.expect_err("no such skill"));
    assert!(message.contains("telepathy"), "{message}");
}

/// The `orchestration` skill is the orchestrator's own playbook, marked by
/// name and nothing stored: a task agent staffed on it — at creation, or by a
/// later edit of its skills — is refused, and the refusal says whose the
/// skill is.
#[tokio::test]
async fn a_task_agent_cannot_be_staffed_on_the_orchestrators_skill() {
    let (store, _dir) = test_store().await;
    let (goal, repo) = seed_goal(&store).await;

    let refused = store
        .create_task(NewTask {
            goal_id: goal.id.clone(),
            repo_id: repo.id.clone(),
            title: "Plan it".into(),
            description: "do things".into(),
            agents: vec![NewTaskAgent::new(
                "develop",
                ["orchestration"],
                default_pin(),
            )],
            depends_on: vec![],
        })
        .await;
    let message = format!("{:?}", refused.expect_err("the orchestrator's skill"));
    assert!(message.contains("orchestration"), "{message}");
    assert!(message.contains("orchestrator"), "{message}");

    // The same door is closed on a re-staff: a column's agent cannot be
    // moved onto it either.
    let task = seed_task(&store, &goal, &repo, vec![]).await;
    let reviewer = agent_of(&store, &task, "review").await;
    let refused = store
        .set_agent_skills(&reviewer.id, &["orchestration".to_string()])
        .await;
    assert!(
        matches!(refused, Err(StoreError::Conflict(_))),
        "{refused:?}"
    );
}

/// `pr-reviewer` is the daemon's own, loaded onto the session that reviews a
/// request the user was asked to review (reviewing-a-request): no staffing
/// names it, at creation or by a later edit. `pr-babysit` is a task agent's:
/// the `pr` column of the shipped request workflow stages it (workflows), so an
/// agent may be staffed on it.
#[tokio::test]
async fn a_task_agent_cannot_be_staffed_on_the_reviewer_sessions_skill() {
    let (store, _dir) = test_store().await;
    let (goal, repo) = seed_goal(&store).await;
    let refused = store
        .create_task(NewTask {
            goal_id: goal.id.clone(),
            repo_id: repo.id.clone(),
            title: "Watch it".into(),
            description: "do things".into(),
            agents: vec![NewTaskAgent::new("develop", ["pr-reviewer"], default_pin())],
            depends_on: vec![],
        })
        .await;
    let message = format!("{:?}", refused.expect_err("the reviewer session's skill"));
    assert!(message.contains("loaded by Ariadne itself"), "{message}");
    let task = seed_task(&store, &goal, &repo, vec![]).await;
    let author = agent_of(&store, &task, "develop").await;
    assert!(matches!(
        store
            .set_agent_skills(&author.id, &["pr-reviewer".to_string()])
            .await,
        Err(StoreError::Conflict(_))
    ));

    store
        .set_agent_skills(&author.id, &["pr-babysit".to_string()])
        .await
        .expect("pr-babysit is a task agent's skill");
    assert_eq!(
        store.agent_skills(&author.id).await.unwrap()[0].name,
        "pr-babysit"
    );
}

/// `explainer` is the daemon's own too, loaded onto the session that
/// explains a change (explanations): no staffing names it, at creation or
/// later.
#[tokio::test]
async fn a_task_agent_cannot_be_staffed_on_the_explainer_sessions_skill() {
    let (store, _dir) = test_store().await;
    let (goal, repo) = seed_goal(&store).await;
    let refused = store
        .create_task(NewTask {
            goal_id: goal.id.clone(),
            repo_id: repo.id.clone(),
            title: "Explain it".into(),
            description: "do things".into(),
            agents: vec![NewTaskAgent::new("develop", ["explainer"], default_pin())],
            depends_on: vec![],
        })
        .await;
    let message = format!("{:?}", refused.expect_err("the explainer session's skill"));
    assert!(message.contains("loaded by Ariadne itself"), "{message}");
    let task = seed_task(&store, &goal, &repo, vec![]).await;
    let author = agent_of(&store, &task, "develop").await;
    assert!(matches!(
        store
            .set_agent_skills(&author.id, &["explainer".to_string()])
            .await,
        Err(StoreError::Conflict(_))
    ));
}

/// An edit replaces the column staffing whole: every column is staffed
/// with the skills and the pin the edit gave it. An agent already on its
/// column keeps its row, and with it the sessions that name
/// it; a column staffed for the first time gets a new row, and a column the
/// edit leaves out loses its agent. A task is edited while it is not running
/// — pending, ready, or failed and waiting for a retry, which is when the
/// orchestrator staffs a column the task lacked an agent on — and never while
/// it is in progress, where a live session would be replaced under its agent.
#[tokio::test]
async fn an_edit_replaces_the_whole_column_staffing() {
    let w = World::new().await;
    let store = &w.store;
    let before = store.list_task_agents(&w.task.id).await.unwrap();
    assert_eq!(before.len(), 2);
    // A session of the develop agent: what a re-staffing has to keep.
    let develop_session = w.agent_session().await;
    let restaffed = || {
        vec![
            NewTaskAgent::new(
                "develop",
                ["coding", "research"],
                pin("codex-acp:gpt-5.6-terra"),
            ),
            NewTaskAgent::new("review", Vec::<String>::new(), default_pin()),
        ]
    };
    let staffing = async |task_id: &str| {
        let mut rows = Vec::new();
        for agent in store.list_task_agents(task_id).await.unwrap() {
            let skills: Vec<String> = store
                .agent_skills(&agent.id)
                .await
                .unwrap()
                .into_iter()
                .map(|s| s.name)
                .collect();
            rows.push((agent.step, agent.model, skills));
        }
        rows
    };

    // Pending: replaced whole.
    store
        .update_task(
            &w.task.id,
            TaskUpdate {
                agents: Some(restaffed()),
                title: Some("Edited".into()),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    let after = store.list_task_agents(&w.task.id).await.unwrap();
    assert_eq!(
        after.iter().map(|a| a.id.as_str()).collect::<Vec<_>>(),
        before.iter().map(|a| a.id.as_str()).collect::<Vec<_>>(),
        "an agent already on its column keeps its row"
    );
    assert_eq!(
        store
            .get_session(&develop_session.id)
            .await
            .unwrap()
            .task_agent_id
            .as_deref(),
        Some(before[0].id.as_str()),
        "and the session that names it stays"
    );
    assert_eq!(
        staffing(&w.task.id).await,
        [
            (
                "develop".to_string(),
                "codex-acp:gpt-5.6-terra".to_string(),
                vec![
                    "coding".to_string(),
                    "research".to_string(),
                    "merge".to_string()
                ]
            ),
            (
                "review".to_string(),
                "stub:test-model".to_string(),
                vec!["code-review".to_string()]
            ),
        ]
    );
    assert_eq!(w.task().await.title, "Edited");

    // An edit that names no agents leaves the staffing alone.
    store
        .update_task(
            &w.task.id,
            TaskUpdate {
                description: Some("still the same agents".into()),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(
        store
            .list_task_agents(&w.task.id)
            .await
            .unwrap()
            .iter()
            .map(|a| a.id.as_str())
            .collect::<Vec<_>>(),
        after.iter().map(|a| a.id.as_str()).collect::<Vec<_>>()
    );

    // Ready: still editable. In progress: refused, and the staffing untouched.
    walk_to(store, &w.task.id, TaskStatus::Ready).await;
    store
        .update_task(
            &w.task.id,
            TaskUpdate {
                agents: Some(column_agents(store, &w.goal).await),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    let ready_staffing = store.list_task_agents(&w.task.id).await.unwrap();
    assert_eq!(ready_staffing[0].model, "stub:test-model");
    walk_to(store, &w.task.id, TaskStatus::InProgress).await;
    let refused = store
        .update_task(
            &w.task.id,
            TaskUpdate {
                agents: Some(restaffed()),
                ..Default::default()
            },
        )
        .await;
    assert!(
        matches!(refused, Err(StoreError::Conflict(_))),
        "{refused:?}"
    );
    assert_eq!(
        store
            .list_task_agents(&w.task.id)
            .await
            .unwrap()
            .iter()
            .map(|a| a.id.as_str())
            .collect::<Vec<_>>(),
        ready_staffing
            .iter()
            .map(|a| a.id.as_str())
            .collect::<Vec<_>>()
    );

    // Failed: editable again, which is how a column a failed task lacks an
    // agent on is staffed before the retry.
    store
        .transition_task(&w.task.id, TaskStatus::Failed, Actor::Daemon, None, None)
        .await
        .unwrap();
    store
        .update_task(
            &w.task.id,
            TaskUpdate {
                agents: Some(vec![NewTaskAgent::new(
                    "develop",
                    Vec::<String>::new(),
                    default_pin(),
                )]),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    let failed = w.task().await;
    assert_eq!(store.unstaffed_columns(&failed).await.unwrap(), ["review"]);
    // The develop agent kept its row through the edit that dropped the other
    // column.
    assert_eq!(
        store.list_task_agents(&w.task.id).await.unwrap()[0].id,
        before[0].id
    );
    store
        .update_task(
            &w.task.id,
            TaskUpdate {
                agents: Some(restaffed()),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert!(store.unstaffed_columns(&failed).await.unwrap().is_empty());
    assert_eq!(
        agent_of(store, &failed, "develop").await.model,
        "codex-acp:gpt-5.6-terra"
    );
    // The columns staffed again are new rows: their agents had gone with the
    // edit that left them out.
    let again = store.list_task_agents(&w.task.id).await.unwrap();
    assert_eq!(again[0].id, before[0].id);
    assert!(
        again[1..]
            .iter()
            .all(|a| before.iter().all(|b| b.id != a.id))
    );

    // A column whose agent has a session behind it cannot be
    // left out: dropping the agent would drop them.
    let review_session = w
        .session(Seat::Agent, Some(&again[1].id), Some(&w.task.id))
        .await;
    let refused = store
        .update_task(
            &w.task.id,
            TaskUpdate {
                agents: Some(vec![NewTaskAgent::new(
                    "develop",
                    Vec::<String>::new(),
                    default_pin(),
                )]),
                ..Default::default()
            },
        )
        .await;
    assert!(
        matches!(&refused, Err(StoreError::Conflict(message)) if message.contains("column review")),
        "{refused:?}"
    );
    assert_eq!(store.list_task_agents(&w.task.id).await.unwrap().len(), 2);
    assert!(store.get_session(&review_session.id).await.is_ok());
}

/// An agent event takes its id and is published under one lock. A writer
/// that has to wait for the lock takes its id after the one that held it, so
/// a higher id is never taken by a writer that publishes before a lower one.
#[tokio::test]
async fn an_event_that_waits_for_the_event_lock_takes_its_id_after_the_one_that_held_it() {
    let (store, _dir) = test_store().await;
    let held = store.event_order().lock().await;
    let writer = {
        let store = store.clone();
        tokio::spawn(async move {
            store
                .create_event(NewAgentEvent {
                    session_id: None,
                    task_id: None,
                    kind: "stop".into(),
                    payload: serde_json::json!({}),
                })
                .await
                .unwrap()
        })
    };
    for _ in 0..10 {
        tokio::task::yield_now().await;
    }
    // Taken while the writer waits: the id the writer would have taken
    // already, had it not waited.
    let meanwhile = ariadne_core::id::new_id();
    drop(held);

    let written = writer.await.unwrap();

    assert!(
        written.id > meanwhile,
        "the waiting writer took its id after the lock was released: {} > {meanwhile}",
        written.id
    );
}

/// Two events written at once are published in the order of their ids,
/// whichever of them reached the write pool first.
#[tokio::test]
async fn events_written_at_once_are_published_in_id_order() {
    let (store, _dir) = test_store().await;
    let mut changes = store.watch_changes().expect("the only watcher");
    let held = store.event_order().lock().await;
    let writers: Vec<_> = ["first", "second"]
        .into_iter()
        .map(|kind| {
            let store = store.clone();
            tokio::spawn(async move {
                store
                    .create_event(NewAgentEvent {
                        session_id: None,
                        task_id: None,
                        kind: kind.into(),
                        payload: serde_json::json!({}),
                    })
                    .await
                    .unwrap()
            })
        })
        .collect();
    for _ in 0..10 {
        tokio::task::yield_now().await;
    }
    drop(held);
    for writer in writers {
        writer.await.unwrap();
    }

    let mut published = Vec::new();
    while published.len() < 2 {
        if let Change::AgentEventCreated(event) = changes.recv().await.expect("the store is open") {
            published.push(event.id);
        }
    }

    assert!(
        published[0] < published[1],
        "published in id order: {published:?}"
    );
}

/// The payload of every event row, as the row holds it: the store answers
/// the text an agent reported, so only the table itself can say what the
/// bytes under it are and which codec packed them.
async fn stored_payloads(dir: &tempfile::TempDir) -> Vec<(Vec<u8>, String)> {
    let path = dir.path().join("test.db");
    let pool = sqlx::SqlitePool::connect(&format!("sqlite://{}", path.display()))
        .await
        .unwrap();
    let rows = sqlx::query_as("SELECT payload, payload_codec FROM agent_events ORDER BY id")
        .fetch_all(&pool)
        .await
        .unwrap();
    pool.close().await;
    rows
}

/// An event of a deleted goal is readable by nobody, so none of them is
/// kept. The orchestrator's is the one this turns on: its session carries no
/// task, so a task cascade never reached it and the row outlived its goal
/// for good.
#[tokio::test]
async fn deleting_a_goal_leaves_no_event_of_its_sessions_or_its_tasks() {
    let w = World::new().await;
    let orchestrator = w.session(Seat::Orchestrator, None, None).await;
    let author = w.agent_session().await;
    for session in [&orchestrator, &author] {
        w.store
            .create_event(NewAgentEvent {
                session_id: Some(session.id.clone()),
                task_id: session.task_id.clone(),
                kind: "stop".into(),
                payload: serde_json::json!({}),
            })
            .await
            .unwrap();
    }
    // One reported against the task alone, which no session cascade reaches.
    w.store
        .create_event(NewAgentEvent {
            session_id: None,
            task_id: Some(w.task.id.clone()),
            kind: "stop".into(),
            payload: serde_json::json!({}),
        })
        .await
        .unwrap();
    assert_eq!(stored_payloads(&w._dir).await.len(), 3);

    w.store.delete_goal(&w.goal.id).await.unwrap();

    assert!(
        stored_payloads(&w._dir).await.is_empty(),
        "the goal took every event of its sessions and its tasks with it"
    );
}

/// A payload is packed on the way in and unpacked on the way out, so what an
/// agent reported is what every reader of the event gets back — a long one
/// included, which is where packing is worth anything at all.
#[tokio::test]
async fn a_hundred_kilobyte_payload_reads_back_word_for_word() {
    let w = World::new().await;
    let session = w.agent_session().await;
    let long: String = (0..2000)
        .map(|n| format!("line {n}: the agent read a file and said something about it\n"))
        .collect();
    assert!(long.len() > 100 * 1024, "{} bytes", long.len());
    let payload = serde_json::json!({"tool_name": "Read", "tool_response": long});

    let written = w
        .store
        .create_event(NewAgentEvent {
            session_id: Some(session.id.clone()),
            task_id: Some(w.task.id.clone()),
            kind: "post_tool_use".into(),
            payload: payload.clone(),
        })
        .await
        .unwrap();

    assert_eq!(written.payload, payload.to_string());
    let read_back = w
        .store
        .list_session_events(&session.id)
        .await
        .unwrap()
        .pop()
        .expect("the event that was written");
    assert_eq!(read_back.payload, payload.to_string());
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&read_back.payload).unwrap(),
        payload
    );
}

/// What the row holds is smaller than what it reads, which is the whole
/// point: an event of any size worth storing packs. A payload too short for
/// deflate to shrink is stored as it came, under the codec that says so, so
/// no row is ever bigger for being packed.
#[tokio::test]
async fn a_payload_above_a_kilobyte_is_stored_smaller_than_it_reads() {
    let w = World::new().await;
    let session = w.agent_session().await;
    let long = "cargo nextest run -p ariadne-store ".repeat(50);
    let long = serde_json::json!({"tool_name": "Bash", "tool_input": {"command": long}});
    assert!(long.to_string().len() > 1024, "a payload above a kilobyte");
    let short = serde_json::json!({});

    for payload in [&long, &short] {
        w.store
            .create_event(NewAgentEvent {
                session_id: Some(session.id.clone()),
                task_id: Some(w.task.id.clone()),
                kind: "post_tool_use".into(),
                payload: payload.clone(),
            })
            .await
            .unwrap();
    }

    let stored = stored_payloads(&w._dir).await;
    let (packed, codec) = &stored[0];
    assert_eq!(codec, "deflate");
    assert!(
        packed.len() < long.to_string().len(),
        "{} bytes stored against {} read",
        packed.len(),
        long.to_string().len()
    );
    let (plain, codec) = &stored[1];
    assert_eq!(codec, "none");
    assert_eq!(plain.len(), short.to_string().len());
}

/// The commit path no longer checkpoints — `Store::open` turns SQLite's
/// automatic one off, because it runs on the connection that committed and
/// cannot reset the log while a reader is on an older snapshot. What keeps
/// the log from growing without end is `checkpoint`, so it has to actually
/// fold it back in.
#[tokio::test]
async fn a_checkpoint_folds_the_write_ahead_log_back_in() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ariadne.db");
    let store = Store::open(&path).await.unwrap();
    let wal = path.with_extension("db-wal");

    // Enough writes to put pages in the log. Nothing has folded them in:
    // the commit path does not, and nothing has asked yet.
    for n in 0..200 {
        store
            .create_repository(ariadne_store::NewRepository {
                auto_merge: None,
                landing: None,
                specification: None,
                default_workflow: None,
                path: dir.path().join(format!("repo-{n}")).display().to_string(),
                base_branch: "main".into(),
                description: None,
                permission_mode: None,
            })
            .await
            .unwrap();
    }
    let before = std::fs::metadata(&wal).map(|f| f.len()).unwrap_or(0);
    assert!(before > 0, "the writes went to the log, not the database");

    store.checkpoint().await.unwrap();

    let after = std::fs::metadata(&wal).map(|f| f.len()).unwrap_or(0);
    assert!(
        after < before,
        "the log was folded back in: {before} bytes before, {after} after"
    );
}

/// A fresh database seeds the switch off, the benchmark's threshold pair, and
/// no gateway and no model.
#[tokio::test]
async fn a_fresh_database_seeds_the_ai_permission_defaults() {
    let (store, _dir) = test_store().await;
    let defaults = store.ai_permission_settings().await.unwrap();
    assert!(!defaults.enabled);
    assert_eq!(defaults.allow_threshold, 0.0201);
    assert_eq!(defaults.deny_threshold, 0.6321);
    assert_eq!(defaults.gateway, None);
    assert_eq!(defaults.model, None);
}

/// The AI permission settings are one row. A write moves the columns it names
/// and leaves the rest, `Some(None)` clears a selection, and the row survives
/// a reopen.
#[tokio::test]
async fn the_ai_permission_settings_are_one_row_that_takes_partial_writes() {
    let (store, dir) = test_store().await;
    let chosen = store
        .update_ai_permission_settings(AiPermissionSettingsUpdate {
            enabled: Some(true),
            allow_threshold: Some(0.2),
            gateway: Some(Some("omlx".into())),
            ..Default::default()
        })
        .await
        .unwrap();
    assert!(chosen.enabled);
    assert_eq!(chosen.allow_threshold, 0.2);
    assert_eq!(chosen.deny_threshold, 0.6321, "a field not named stays");
    assert_eq!(chosen.gateway.as_deref(), Some("omlx"));
    assert_eq!(chosen.model, None);

    let moved = store
        .update_ai_permission_settings(AiPermissionSettingsUpdate {
            deny_threshold: Some(0.8),
            gateway: Some(None),
            model: Some(Some("d3".into())),
            ..Default::default()
        })
        .await
        .unwrap();
    assert!(moved.enabled);
    assert_eq!(moved.allow_threshold, 0.2);
    assert_eq!(moved.deny_threshold, 0.8);
    assert_eq!(moved.gateway, None);
    assert_eq!(moved.model.as_deref(), Some("d3"));

    store.close().await;
    let reopened = Store::open(dir.path().join("test.db")).await.unwrap();
    assert_eq!(reopened.ai_permission_settings().await.unwrap(), moved);
}

/// The `ai` mode is one a repository can be registered and edited into: the
/// column takes all four spellings and reads back as the mode itself.
#[tokio::test]
async fn a_repository_takes_the_ai_permission_mode() {
    let (store, _dir) = test_store().await;
    let repo = store
        .create_repository(NewRepository {
            auto_merge: None,
            landing: None,
            specification: None,
            default_workflow: None,
            path: "/tmp/ai-repo".into(),
            base_branch: "main".into(),
            description: None,
            permission_mode: Some(PermissionMode::Ai),
        })
        .await
        .unwrap();
    assert_eq!(repo.permission_mode(), PermissionMode::Ai);

    let edited = store
        .update_repository(
            &repo.id,
            RepositoryUpdate {
                auto_merge: None,
                landing: None,
                specification: None,
                permission_mode: Some(PermissionMode::Learn),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(edited.permission_mode(), PermissionMode::Learn);
}

/// A `session_ended` fact about one run of an agent, on `repo_id`.
fn widgets(repository_id: &str) -> SetForgeIntegration {
    SetForgeIntegration {
        repository_id: repository_id.into(),
        kind: ariadne_core::ForgeKind::Github,
        host: "GitHub.com".into(),
        owner: "Acme".into(),
        name: "Widgets".into(),
        remote: "origin".into(),
        enabled: false,
        login: None,
        webhook_enabled: true,
        poll_interval_minutes: None,
    }
}

/// A hook refused for rights is recorded on the row (webhooks-and-tunnel, "Flag
/// of a rights refusal"), and a new forge identity clears it with the rest of
/// the hook metadata.
#[tokio::test]
async fn a_rights_refusal_is_stored_and_a_new_forge_identity_clears_it() {
    let (store, _dir) = test_store().await;
    let repo = seed_repository(&store).await;
    store
        .set_forge_integration(SetForgeIntegration {
            enabled: true,
            ..widgets(&repo.id)
        })
        .await
        .unwrap();
    let mut row = store.forge_integration(&repo.id).await.unwrap().unwrap();
    assert!(!row.webhook_rights_refused, "a new row has no refusal");
    row.webhook_rights_refused = true;
    row.webhook_error = Some("gh: Not Found (HTTP 404)".into());
    assert!(store.set_webhook(&row).await.unwrap());
    let read = store.forge_integration(&repo.id).await.unwrap().unwrap();
    assert!(read.webhook_rights_refused);
    store
        .set_forge_integration(SetForgeIntegration {
            enabled: true,
            name: "Gadgets".into(),
            ..widgets(&repo.id)
        })
        .await
        .unwrap();
    let read = store.forge_integration(&repo.id).await.unwrap().unwrap();
    assert!(
        !read.webhook_rights_refused,
        "a new identity has no refusal"
    );
}

/// How the last fetch went is written only on a change (pull-requests): a
/// failure and its error, then the fetch that works again. A fetch that works
/// on and on writes nothing, so a timer fetch every 5 minutes publishes
/// nothing. A disabled integration fetches nothing, and records nothing.
#[tokio::test]
async fn the_last_fetch_error_is_written_only_when_it_changes() {
    let (store, _dir) = test_store().await;
    let repo = seed_repository(&store).await;
    store
        .set_forge_integration(widgets(&repo.id))
        .await
        .unwrap();
    assert!(
        !store
            .set_forge_fetch_error(&repo.id, Some("gh: HTTP 502"))
            .await
            .unwrap()
    );
    store
        .set_forge_integration(SetForgeIntegration {
            enabled: true,
            login: Some("me".into()),
            ..widgets(&repo.id)
        })
        .await
        .unwrap();
    assert!(
        store
            .set_forge_fetch_error(&repo.id, Some("gh: HTTP 502"))
            .await
            .unwrap()
    );
    assert!(
        !store
            .set_forge_fetch_error(&repo.id, Some("gh: HTTP 502"))
            .await
            .unwrap()
    );
    let read = store.forge_integration(&repo.id).await.unwrap().unwrap();
    assert_eq!(read.fetch_error.as_deref(), Some("gh: HTTP 502"));
    assert!(store.set_forge_fetch_error(&repo.id, None).await.unwrap());
    assert!(!store.set_forge_fetch_error(&repo.id, None).await.unwrap());
    let read = store.forge_integration(&repo.id).await.unwrap().unwrap();
    assert_eq!(read.fetch_error, None);
}

/// A brand-new database starts the tunnel switch off (webhooks-and-tunnel):
/// 0001's own seed writes it off directly. The seed runs once, so a later open
/// of the same path leaves whichever choice it holds — on or off — exactly as
/// the caller last set it.
#[tokio::test]
async fn a_fresh_database_starts_the_tunnel_off_and_an_existing_one_keeps_its_choice() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test.db");

    let store = Store::open(&path).await.unwrap();
    assert!(!store.forge_settings().await.unwrap().tunnel_enabled);
    store.set_tunnel_enabled(true).await.unwrap();
    store.close().await;

    let reopened = Store::open(&path).await.unwrap();
    assert!(
        reopened.forge_settings().await.unwrap().tunnel_enabled,
        "reopening an existing database must not reset a stored choice"
    );
    reopened.set_tunnel_enabled(false).await.unwrap();
    reopened.close().await;

    let restarted = Store::open(&path).await.unwrap();
    assert!(
        !restarted.forge_settings().await.unwrap().tunnel_enabled,
        "an existing database keeps an off choice too"
    );
}

/// sqlx creates `_sqlx_migrations` before it applies the first migration, so
/// a run killed between that create and 0001's own commit leaves the table
/// standing with no row in it. Reopening such a database still runs 0001,
/// tunnel-off seed included, rather than mistaking the empty table for one
/// already at some version.
#[tokio::test]
async fn a_database_with_an_empty_migrations_table_still_runs_every_migration() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test.db");

    let options = sqlx::sqlite::SqliteConnectOptions::new()
        .filename(&path)
        .create_if_missing(true);
    let interrupted = sqlx::sqlite::SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(options)
        .await
        .unwrap();
    sqlx::query(
        "CREATE TABLE _sqlx_migrations (
            version BIGINT PRIMARY KEY,
            description TEXT NOT NULL,
            installed_on TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP,
            success BOOLEAN NOT NULL,
            checksum BLOB NOT NULL,
            execution_time BIGINT NOT NULL
        )",
    )
    .execute(&interrupted)
    .await
    .unwrap();
    interrupted.close().await;

    let store = Store::open(&path).await.unwrap();
    assert!(
        !store.forge_settings().await.unwrap().tunnel_enabled,
        "an empty migrations table still lets 0001, tunnel-off seed included, run"
    );
}

/// The forge row is read with its repository, lower-cased, in every list a
/// repository is read through, and goes with the repository.
#[tokio::test]
async fn a_forge_integration_is_read_with_its_repository_and_goes_with_it() {
    let (store, _dir) = test_store().await;
    let repo = seed_repository(&store).await;
    assert!(store.forge_integration(&repo.id).await.unwrap().is_none());

    let written = store
        .set_forge_integration(widgets(&repo.id))
        .await
        .unwrap();
    let forge = written.forge.expect("the write answers the row");
    assert_eq!(forge.kind(), ariadne_core::ForgeKind::Github);
    assert_eq!(
        (
            forge.host.as_str(),
            forge.owner.as_str(),
            forge.name.as_str()
        ),
        ("github.com", "acme", "widgets")
    );
    assert_eq!(
        store.get_repository(&repo.id).await.unwrap().forge,
        Some(forge.clone())
    );
    assert_eq!(
        store.list_repositories().await.unwrap()[0].forge,
        Some(forge)
    );
    assert!(store.enabled_forge_integrations().await.unwrap().is_empty());

    store.delete_repository(&repo.id).await.unwrap();
    assert!(store.forge_integration(&repo.id).await.unwrap().is_none());
}

/// One forge repository is enabled on one repository row at a time; the
/// refusal names the row that holds it.
#[tokio::test]
async fn one_forge_repository_is_enabled_on_one_row() {
    let (store, _dir) = test_store().await;
    let (first, second) = (seed_repository(&store).await, seed_repository(&store).await);
    let enabled = |id: &str| SetForgeIntegration {
        enabled: true,
        login: Some("octocat".into()),
        ..widgets(id)
    };
    store
        .set_forge_integration(enabled(&first.id))
        .await
        .unwrap();
    store
        .set_forge_integration(widgets(&second.id))
        .await
        .unwrap();

    let refused = store
        .set_forge_integration(enabled(&second.id))
        .await
        .unwrap_err();
    assert!(
        matches!(&refused, StoreError::Conflict(m) if m.contains(&first.id)),
        "{refused}"
    );
    assert!(
        store
            .forge_enabled_elsewhere(&second.id, "github.com", "acme", "widgets")
            .await
            .is_err()
    );
    assert!(
        store
            .forge_enabled_elsewhere(&first.id, "github.com", "acme", "widgets")
            .await
            .is_ok()
    );

    store
        .set_forge_integration(widgets(&first.id))
        .await
        .unwrap();
    store
        .set_forge_integration(enabled(&second.id))
        .await
        .unwrap();
    let rows = store.enabled_forge_integrations().await.unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].repository_id, second.id);
}

/// A row is Ariadne's bookkeeping of a request it works on (pull-requests): one
/// per repository and number, the first task that opened it staying its origin.
/// Starting and stopping the work says so per repository, and the sessions that
/// ran on a row outlive it, let go of it.
#[tokio::test]
async fn a_pull_request_row_keeps_its_identity_and_origin_and_its_sessions_outlive_it() {
    let (store, _dir, first) = store_with_my_pull_request().await;
    assert_eq!(first.role, "author");
    assert_eq!(first.origin_task_id, None);
    let mut changes = store.watch_changes().unwrap();
    let (second, created) = store
        .upsert_pull_request(NewPullRequest {
            repository_id: first.repository_id.clone(),
            number: 7,
            url: first.url.clone(),
            role: "author".into(),
            origin_task_id: None,
        })
        .await
        .unwrap();
    assert!(!created);
    assert_eq!(second.id, first.id);
    assert!(matches!(
        store
            .upsert_pull_request(NewPullRequest {
                repository_id: first.repository_id.clone(),
                number: 8,
                url: "https://github.com/acme/widgets/pull/8".into(),
                role: "maintainer".into(),
                origin_task_id: None,
            })
            .await,
        Err(StoreError::Invalid(_))
    ));
    assert_eq!(
        store
            .pull_request_by_number(&first.repository_id, 7)
            .await
            .unwrap()
            .map(|row| row.id),
        Some(first.id.clone())
    );
    let session = store
        .create_session(NewSession {
            goal_id: None,
            task_id: None,
            seat: Some(ariadne_core::Seat::Reviewer),
            task_agent_id: None,
            model: "stub:m".into(),
            effort: None,
            worktree_path: None,
            pull_request_id: Some(first.id.clone()),
        })
        .await
        .unwrap();
    while let Ok(change) = changes.try_recv() {
        drop(change);
    }
    let gone = store.delete_pull_request(&first.id).await.unwrap();
    assert_eq!(gone.map(|row| row.id), Some(first.id.clone()));
    loop {
        match changes.recv().await.unwrap() {
            Change::PullRequestsChanged(repository) => {
                assert_eq!(repository, first.repository_id);
                break;
            }
            _ => continue,
        }
    }
    let kept = store.get_session(&session.id).await.unwrap();
    assert_eq!(
        kept.pull_request_id, None,
        "the session is let go of the row"
    );
    assert!(
        store
            .delete_pull_request(&first.id)
            .await
            .unwrap()
            .is_none()
    );
    assert!(
        store
            .list_pull_requests(PullRequestFilter::default())
            .await
            .unwrap()
            .is_empty()
    );
}

/// A pass that stops working on a request read who asked for it a few
/// store calls earlier (pull-requests). An ask that lands in between — a
/// review, a keeper, a task adopting it — is one that read never saw, and the
/// row it would be lost with stays whole, its sessions still on it: the delete
/// is refused where an ask was written since the read, even one that leaves the
/// asks as they were read, and goes through where none was.
#[tokio::test]
async fn deleting_a_request_is_refused_where_an_ask_landed_since_the_read() {
    let (store, _dir, row) = store_with_my_pull_request().await;
    let session = store
        .create_session(NewSession {
            goal_id: None,
            task_id: None,
            seat: Some(ariadne_core::Seat::Keeper),
            task_agent_id: None,
            model: "stub:m".into(),
            effort: None,
            worktree_path: None,
            pull_request_id: Some(row.id.clone()),
        })
        .await
        .unwrap();
    let read = PullRequestAsks::from(&row);
    assert_eq!(
        read,
        PullRequestAsks {
            origin_task_id: None,
            review_asked: false,
            babysit_asked: false,
            revision: 0,
        }
    );
    let pin = AgentPin {
        model: "stub:m".into(),
        effort: None,
    };
    store
        .set_pull_request_babysit_asked(&row.id, Some((&pin, &[])))
        .await
        .unwrap();
    assert!(
        store
            .delete_pull_request_unless_asked_since(&row.id, &read)
            .await
            .unwrap()
            .is_none(),
        "a row asked for since the read stays"
    );
    let kept = store.get_pull_request(&row.id).await.unwrap();
    assert!(kept.babysit_asked, "with the ask that landed on it");
    assert_eq!(
        store
            .get_session(&session.id)
            .await
            .unwrap()
            .pull_request_id,
        Some(row.id.clone()),
        "and its sessions still on it"
    );
    // Asked again since a read that already saw an ask — taken back and
    // made again on another pin — leaves the asks as they were read: the
    // revision still tells the ask the read never saw.
    let read = PullRequestAsks::from(&kept);
    store
        .set_pull_request_babysit_asked(&row.id, None)
        .await
        .unwrap();
    let other = AgentPin {
        model: "stub:other".into(),
        effort: None,
    };
    let kept = store
        .set_pull_request_babysit_asked(&row.id, Some((&other, &[])))
        .await
        .unwrap();
    assert_eq!(
        (kept.review_asked, kept.babysit_asked),
        (read.review_asked, read.babysit_asked),
        "the asks read the same"
    );
    assert!(
        store
            .delete_pull_request_unless_asked_since(&row.id, &read)
            .await
            .unwrap()
            .is_none(),
        "a row asked for again since the read stays"
    );
    assert_eq!(
        store
            .get_pull_request(&row.id)
            .await
            .unwrap()
            .babysit_model
            .as_deref(),
        Some("stub:other"),
        "with the ask made again"
    );
    let gone = store
        .delete_pull_request_unless_asked_since(&row.id, &PullRequestAsks::from(&kept))
        .await
        .unwrap();
    assert_eq!(
        gone.map(|row| row.id),
        Some(row.id.clone()),
        "read as it is now, the row goes"
    );
    assert_eq!(
        store
            .get_session(&session.id)
            .await
            .unwrap()
            .pull_request_id,
        None,
        "and the session is let go of it"
    );
    assert!(
        store
            .delete_pull_request_unless_asked_since(&row.id, &PullRequestAsks::from(&kept))
            .await
            .unwrap()
            .is_none(),
        "a row already gone is none again"
    );
}

/// A store with one enabled GitHub repository, signed in as `me`, and one
/// open request of mine on it.
async fn store_with_my_pull_request() -> (Store, tempfile::TempDir, PullRequestRow) {
    let (store, dir) = test_store().await;
    let repo = store
        .create_repository(NewRepository {
            auto_merge: None,
            landing: None,
            specification: None,
            default_workflow: None,
            path: "/tmp/pull-request-comments".into(),
            base_branch: "main".into(),
            description: None,
            permission_mode: None,
        })
        .await
        .unwrap();
    store
        .set_forge_integration(SetForgeIntegration {
            repository_id: repo.id.clone(),
            kind: ariadne_core::ForgeKind::Github,
            host: "github.com".into(),
            owner: "acme".into(),
            name: "widgets".into(),
            remote: "origin".into(),
            enabled: true,
            login: Some("me".into()),
            webhook_enabled: true,
            poll_interval_minutes: None,
        })
        .await
        .unwrap();
    let (row, _) = store
        .upsert_pull_request(NewPullRequest {
            repository_id: repo.id.clone(),
            number: 7,
            url: "https://github.com/acme/widgets/pull/7".into(),
            role: "author".into(),
            origin_task_id: None,
        })
        .await
        .unwrap();
    (store, dir, row)
}

/// A comment is the forge's; what the store keeps of one is a mark
/// (pull-requests): told, once a claim of the news that names it held, and
/// given back by a release; posted by a review, once a review session posted it
/// (reviewing-a-request). A claim is a compare and set over the row's told mark
/// and the comments' marks, so the same news is not claimed twice.
#[tokio::test]
async fn comment_marks_are_claimed_once_released_whole_and_keep_the_review_mark() {
    let (store, _dir, row) = store_with_my_pull_request().await;
    let told = PullRequestTold {
        checks: vec!["lint".into()],
        behind_base: true,
        conflicts: true,
        review_decision: "approved".into(),
        state: "open".into(),
        check_state: "failure".into(),
        head_sha: String::new(),
    };
    let before = PullRequestTold {
        checks: Vec::new(),
        behind_base: false,
        conflicts: false,
        review_decision: "none".into(),
        state: "open".into(),
        check_state: "none".into(),
        head_sha: String::new(),
    };
    let conflict_only = PullRequestTold {
        conflicts: true,
        ..before.clone()
    };
    assert!(
        store
            .claim_pull_request_news(&row.id, &[], &before, &conflict_only)
            .await
            .unwrap()
    );
    assert!(
        !store
            .claim_pull_request_news(&row.id, &[], &before, &conflict_only)
            .await
            .unwrap()
    );
    store
        .release_pull_request_news(&row.id, &[], &before)
        .await
        .unwrap();
    assert!(
        store
            .claim_pull_request_news(&row.id, &[], &before, &conflict_only)
            .await
            .unwrap()
    );
    store
        .release_pull_request_news(&row.id, &[], &before)
        .await
        .unwrap();
    let comment = ["rc-1".to_string()];
    assert!(
        store
            .claim_pull_request_news(&row.id, &comment, &before, &told)
            .await
            .unwrap()
    );
    let claimed = store.get_pull_request(&row.id).await.unwrap();
    assert!(claimed.news_told_at.is_some());
    assert!(claimed.told_conflicts);
    assert_eq!(claimed.told_checks, r#"["lint"]"#);
    assert_eq!(claimed.told_check_state.as_deref(), Some("failure"));
    let marks = store.pull_request_comment_marks(&row.id).await.unwrap();
    assert_eq!(marks.len(), 1);
    assert!(marks[0].told_at.is_some());
    assert!(
        !store
            .claim_pull_request_news(&row.id, &comment, &told, &told)
            .await
            .unwrap(),
        "a told comment is not claimed twice"
    );
    // A claim whose prompt never went out is given back whole.
    store
        .release_pull_request_news(&row.id, &comment, &before)
        .await
        .unwrap();
    let released = store.get_pull_request(&row.id).await.unwrap();
    assert_eq!(released.told_checks, "[]");
    assert!(!released.told_behind_base);
    assert!(!released.told_conflicts);
    assert!(
        store.pull_request_comment_marks(&row.id).await.unwrap()[0]
            .told_at
            .is_none()
    );
    // A news computed from a mark that moved since is refused.
    let stale = PullRequestTold {
        review_decision: "changes_requested".into(),
        ..before.clone()
    };
    assert!(
        !store
            .claim_pull_request_news(&row.id, &[], &stale, &told)
            .await
            .unwrap()
    );
    store
        .mark_review_comments(&row.id, &["rc-1".into(), "ic-2".into()])
        .await
        .unwrap();
    let mut marks = store.pull_request_comment_marks(&row.id).await.unwrap();
    marks.sort_by(|a, b| a.forge_id.cmp(&b.forge_id));
    assert!(marks.iter().all(|m| m.from_review));
    assert!(
        store
            .claim_pull_request_news(&row.id, &comment, &before, &told)
            .await
            .unwrap(),
        "a review's mark leaves the comment untold"
    );
    assert!(
        store
            .claim_pull_request_news_for_seat(&row.id, &comment, &told, &told, true)
            .await
            .unwrap(),
        "keeper delivery does not consume reviewer delivery"
    );
    assert_eq!(
        store.reviewer_told_comments(&row.id).await.unwrap(),
        comment
    );
    assert!(
        !store
            .claim_pull_request_news_for_seat(&row.id, &comment, &told, &told, true)
            .await
            .unwrap()
    );
    store
        .release_pull_request_news_for_seat(&row.id, &comment, &told, true)
        .await
        .unwrap();
    assert!(
        store
            .reviewer_told_comments(&row.id)
            .await
            .unwrap()
            .is_empty()
    );
    assert!(
        store
            .pull_request_comment_marks(&row.id)
            .await
            .unwrap()
            .iter()
            .find(|mark| mark.forge_id == "rc-1")
            .unwrap()
            .told_at
            .is_some(),
        "releasing reviewer delivery preserves keeper delivery"
    );
    assert!(
        store
            .claim_pull_request_news_for_seat(&row.id, &comment, &told, &told, true)
            .await
            .unwrap()
    );
    store
        .release_pull_request_news(&row.id, &comment, &told)
        .await
        .unwrap();
    assert_eq!(
        store.reviewer_told_comments(&row.id).await.unwrap(),
        comment,
        "releasing keeper delivery preserves reviewer delivery"
    );
    store.delete_pull_request(&row.id).await.unwrap();
    assert!(
        store
            .pull_request_comment_marks(&row.id)
            .await
            .unwrap()
            .is_empty(),
        "the marks go with the row"
    );
}

/// Telling the reviewer of a thread's comments without a prompt marks each of
/// them, again or not, and leaves the keeper's own mark alone.
#[tokio::test]
async fn telling_the_reviewer_marks_each_comment_and_not_the_keeper() {
    let (store, _dir, row) = store_with_my_pull_request().await;
    store
        .mark_reviewer_told_comments(&row.id, &["rc-1".into()])
        .await
        .unwrap();
    store
        .mark_reviewer_told_comments(&row.id, &["rc-1".into(), "rc-2".into()])
        .await
        .unwrap();
    let mut told = store.reviewer_told_comments(&row.id).await.unwrap();
    told.sort();
    assert_eq!(told, ["rc-1", "rc-2"]);
    let marks = store.pull_request_comment_marks(&row.id).await.unwrap();
    assert!(marks.iter().all(|m| m.told_at.is_none()));
}

/// An escalation stamps the comment's mark with its time and reason, and
/// keeps what the mark already held (pull-requests). Each escalation of a
/// thread moves that thread's attention revision alone (needs-attention). The
/// marks still go with the row.
#[tokio::test]
async fn an_escalation_stamps_its_mark_moves_its_own_revision_and_goes_with_the_row() {
    let (store, _dir, row) = store_with_my_pull_request().await;
    store
        .mark_review_comments(&row.id, &["rc-1".into()])
        .await
        .unwrap();
    let first = store
        .escalate_comment(
            &row.id,
            "rc-1",
            "The reviewer wants a rename I refused.",
            "2026-10-03T00:00:00Z",
        )
        .await
        .unwrap();
    assert!(first.from_review, "the review's mark stays");
    assert!(first.escalated_at.is_some());
    assert_eq!(
        first.escalation_reason.as_deref(),
        Some("The reviewer wants a rename I refused.")
    );
    store
        .escalate_comment(
            &row.id,
            "ic-2",
            "The user must pick the base.",
            "2026-10-03T00:00:00Z",
        )
        .await
        .unwrap();
    let revision = |id: &str| {
        let key = (
            "pull_request_cause".to_string(),
            format!("pull_request:escalated:{}:{id}", row.id),
        );
        let store = store.clone();
        async move {
            store
                .attention_source_versions()
                .await
                .unwrap()
                .get(&key)
                .copied()
        }
    };
    assert_eq!(revision("rc-1").await, Some(1));
    assert_eq!(revision("ic-2").await, Some(1));
    let again = store
        .escalate_comment(&row.id, "rc-1", "Still disputed.", "2026-10-03T00:00:00Z")
        .await
        .unwrap();
    assert_eq!(again.escalation_reason.as_deref(), Some("Still disputed."));
    assert!(
        again.escalated_at > first.escalated_at,
        "a later escalation is stamped later, even in the same millisecond"
    );
    assert_eq!(revision("rc-1").await, Some(2), "a new escalation moves it");
    assert_eq!(revision("ic-2").await, Some(1), "another thread's stays");
    store.delete_pull_request(&row.id).await.unwrap();
    assert!(
        store
            .pull_request_comment_marks(&row.id)
            .await
            .unwrap()
            .is_empty(),
        "the marks go with the row"
    );
}

/// A reviewer row keeps the head its session last reviewed, and says once
/// whether that moved (reviewing-a-request).
#[tokio::test]
async fn a_reviewed_sha_moves_once() {
    let (store, _dir, row) = store_with_my_pull_request().await;
    assert_eq!(row.reviewed_sha, None);
    let (reviewed, moved) = store
        .set_pull_request_reviewed(&row.id, "abc")
        .await
        .unwrap();
    assert!(moved);
    assert_eq!(reviewed.reviewed_sha.as_deref(), Some("abc"));
    let (_, moved) = store
        .set_pull_request_reviewed(&row.id, "abc")
        .await
        .unwrap();
    assert!(!moved, "the same sha moves nothing");
    let (_, moved) = store
        .set_pull_request_reviewed(&row.id, "def")
        .await
        .unwrap();
    assert!(moved, "a later sha moves it again");
}

/// Asking to keep a request of mine by hand (babysitting-a-request-by-hand)
/// writes the pin and the skills; a second ask moves them; `None` clears every
/// one of them.
#[tokio::test]
async fn babysitting_a_request_of_mine_writes_its_pin_and_its_skills() {
    let (store, _dir, row) = store_with_my_pull_request().await;
    assert!(!row.babysit_asked);
    let pin = AgentPin {
        model: "stub:fast".into(),
        effort: Some("low".into()),
    };
    let asked = store
        .set_pull_request_babysit_asked(&row.id, Some((&pin, &["coding".to_string()])))
        .await
        .unwrap();
    assert!(asked.babysit_asked);
    assert_eq!(asked.babysit_model.as_deref(), Some("stub:fast"));
    assert_eq!(asked.babysit_effort.as_deref(), Some("low"));
    assert_eq!(asked.babysit_skills(), vec!["coding".to_string()]);

    let other_pin = AgentPin {
        model: "stub:slow".into(),
        effort: None,
    };
    let moved = store
        .set_pull_request_babysit_asked(&row.id, Some((&other_pin, &[])))
        .await
        .unwrap();
    assert_eq!(moved.babysit_model.as_deref(), Some("stub:slow"));
    assert_eq!(moved.babysit_effort, None);
    assert!(moved.babysit_skills().is_empty());

    let stopped = store
        .set_pull_request_babysit_asked(&row.id, None)
        .await
        .unwrap();
    assert!(!stopped.babysit_asked);
    assert_eq!(stopped.babysit_model, None);
    assert_eq!(stopped.babysit_effort, None);
    assert!(stopped.babysit_skills().is_empty());
}

/// The step at `index` of the list of `workflow`.
fn step_of(
    workflow: &ariadne_store::Workflow,
    index: usize,
) -> ariadne_core::workflow::WorkflowStep {
    match workflow.parsed().unwrap().steps.remove(index) {
        ariadne_core::workflow::WorkflowEntry::Step(step) => *step,
        entry => panic!("{entry:?} is no step"),
    }
}

/// Every shipped workflow is seeded into a fresh database on the text
/// Ariadne ships, storing none of it, the same way a skill is.
#[tokio::test]
async fn a_fresh_database_is_seeded_with_every_shipped_workflow_on_its_own_text() {
    let (store, _dir) = test_store().await;

    let workflows = store.list_workflows().await.unwrap();
    assert_eq!(
        workflows.len(),
        ariadne_store::defaults::BUILTIN_WORKFLOWS.len()
    );
    assert!(
        workflows
            .iter()
            .all(|w| w.is_builtin() && w.document_is_default()),
        "every seeded workflow runs on the shipped text"
    );

    let merge = store.get_workflow("develop-review-merge").await.unwrap();
    assert_eq!(merge.parsed().unwrap().steps.len(), 3);
    assert_eq!(step_of(&merge, 0).id, "develop");

    let pr = store.get_workflow("develop-review-pr").await.unwrap();
    assert_eq!(pr.parsed().unwrap().steps.len(), 3);
    assert_eq!(step_of(&pr, 2).id, "pr");
}

/// Seeding a workflow is by name and overwrites no document the database
/// holds: an edit survives a reopen, and nothing is seeded back over it.
#[tokio::test]
async fn a_reopen_reseeds_no_workflow_row_the_database_already_holds() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test.db");

    let edited = "name: develop-review-merge\nsteps:\n  - id: solo\n    title: Solo\n    description: Do it all.\n    skills: [coding]\n";
    let store = Store::open(&path).await.unwrap();
    store
        .set_workflow_document("develop-review-merge", edited)
        .await
        .unwrap();
    store
        .create_workflow(NewWorkflow {
            name: "api-design".into(),
            document: "name: api-design\nsteps:\n  - id: build\n    title: Build\n    description: Do the work.\n    skills: [coding]\n"
                .into(),
        })
        .await
        .unwrap();
    store.delete_workflow("api-design").await.unwrap();
    drop(store);

    let store = Store::open(&path).await.unwrap();
    let reopened = store.get_workflow("develop-review-merge").await.unwrap();
    assert!(
        !reopened.document_is_default(),
        "the edit survived the reopen"
    );
    assert_eq!(step_of(&reopened, 0).id, "solo");
    assert!(
        matches!(
            store.get_workflow("api-design").await,
            Err(StoreError::NotFound { .. })
        ),
        "a deleted workflow of the user's own stays deleted"
    );
}

/// A workflow is created, read, written over and deleted by name; a built-in
/// is reset rather than deleted, and a workflow of the user's own is deleted
/// rather than reset — there is nothing behind it to go back to.
#[tokio::test]
async fn workflow_crud_and_the_two_refusals_that_tell_them_apart() {
    let (store, _dir) = test_store().await;

    let shipped = store.get_workflow("develop-review-merge").await.unwrap();
    assert!(shipped.is_builtin());
    assert!(shipped.document_is_default());

    let mine = store
        .create_workflow(NewWorkflow {
            name: "api-design".into(),
            document: "name: api-design\nsteps:\n  - id: build\n    title: Build\n    description: Do the work.\n    skills: [coding]\n"
                .into(),
        })
        .await
        .unwrap();
    assert!(!mine.is_builtin());

    assert!(matches!(
        store
            .create_workflow(NewWorkflow {
                name: "develop-review-merge".into(),
                document: "name: develop-review-merge\nsteps:\n  - id: a\n    title: A\n    description: Do it.\n    skills: [coding]\n"
                    .into(),
            })
            .await,
        Err(StoreError::Conflict(_))
    ));

    assert!(matches!(
        store.delete_workflow("develop-review-merge").await,
        Err(StoreError::Conflict(_))
    ));
    assert!(matches!(
        store.reset_workflow("api-design").await,
        Err(StoreError::Conflict(_))
    ));
    store.delete_workflow("api-design").await.unwrap();
    assert!(matches!(
        store.get_workflow("api-design").await,
        Err(StoreError::NotFound { .. })
    ));

    let edited = store
        .set_workflow_document(
            "develop-review-merge",
            "name: develop-review-merge\nsteps:\n  - id: solo\n    title: Solo\n    description: Do it all.\n    skills: [coding]\n",
        )
        .await
        .unwrap();
    assert!(!edited.document_is_default());
    let reset = store.reset_workflow("develop-review-merge").await.unwrap();
    assert!(reset.document_is_default());
    assert_eq!(step_of(&reset, 0).id, "develop");
}

/// A workflow column can only name a skill that exists: the name is a
/// reference, and the refusal says which name it was.
#[tokio::test]
async fn a_workflow_save_refuses_an_unknown_skill_naming_it() {
    let (store, _dir) = test_store().await;
    let refused = store
        .create_workflow(NewWorkflow {
            name: "api-design".into(),
            document:
                "name: api-design\nsteps:\n  - id: build\n    title: Build\n    description: Do the work.\n    skills: [telepathy]\n"
                    .into(),
        })
        .await;
    let message = format!("{:?}", refused.expect_err("no such skill"));
    assert!(message.contains("telepathy"), "{message}");
}

/// A workflow column cannot staff the orchestrator's skill or the one a
/// reviewer pull request session loads; `pr-babysit` is allowed, since the
/// shipped `develop-review-pr` workflow stages it on its last column.
#[tokio::test]
async fn a_workflow_save_refuses_the_orchestrators_skill_and_the_reviewer_sessions_skill() {
    let (store, _dir) = test_store().await;

    for forbidden in ["orchestration", "pr-reviewer", "explainer"] {
        let refused = store
            .create_workflow(NewWorkflow {
                name: "api-design".into(),
                document: format!(
                    "name: api-design\nsteps:\n  - id: build\n    title: Build\n    description: Do the work.\n    skills: [{forbidden}]\n"
                ),
            })
            .await;
        let message = format!("{:?}", refused.expect_err("forbidden skill"));
        assert!(message.contains(forbidden), "{message}");
    }

    store
        .create_workflow(NewWorkflow {
            name: "api-design".into(),
            document:
                "name: api-design\nsteps:\n  - id: pr\n    title: Pull request\n    description: Keep it.\n    skills: [pr-babysit]\n"
                    .into(),
        })
        .await
        .unwrap();
}

/// A goal that names the shipped `develop-review-merge` workflow outright,
/// on a repository of its own.
async fn stepped_goal(store: &Store) -> (Goal, Repository) {
    let repo = seed_repository(store).await;
    let goal = store
        .create_goal(NewGoal {
            base_branch: None,
            workflow: Some(DEFAULT_WORKFLOW.into()),
            title: "Run columns".into(),
            description: "Build a change.".into(),
            issue_url: None,
            repository_id: repo.id.clone(),
            pin: default_pin(),
        })
        .await
        .unwrap();
    (goal, repo)
}

/// One agent per column of `develop-review-merge`, each on its column's own
/// skills.
fn step_agents() -> Vec<NewTaskAgent> {
    ["develop", "review"]
        .into_iter()
        .map(|step| NewTaskAgent::new(step, Vec::<String>::new(), default_pin()))
        .collect()
}

/// A staffing is checked against the goal's columns: an agent on a column
/// the workflow has not got is refused, naming the column and listing the
/// ones there are, and so is a column staffed twice — and a refused staffing
/// writes no task. An agent staffed with no skills of its own takes its
/// column's. While the goal is planned a column may be left unstaffed: the
/// orchestrator staffs a plan task by task, so `create_task` accepts a
/// partial staffing and `unstaffed_columns` names what is missing, in column
/// order, for the plan and the retry that refuse to start on it. Once the
/// goal runs, a task is runnable as soon as it is written or edited, so a
/// create or an edit that leaves a column unstaffed is refused by name.
#[tokio::test]
async fn a_staffing_names_the_goals_columns_once_each_and_may_leave_some_for_later() {
    let (store, _dir) = test_store().await;
    let (goal, repo) = stepped_goal(&store).await;
    let new = |agents| NewTask {
        goal_id: goal.id.clone(),
        repo_id: repo.id.clone(),
        title: "Build".into(),
        description: "Build it.".into(),
        agents,
        depends_on: vec![],
    };

    let mut unknown = step_agents();
    unknown[1].step = "publish".into();
    let refused = format!("{:?}", store.create_task(new(unknown)).await.unwrap_err());
    assert!(refused.contains("unknown column publish"), "{refused}");
    assert!(refused.contains("develop, review, merge"), "{refused}");
    let mut duplicate = step_agents();
    duplicate[1].step = "develop".into();
    let refused = format!("{:?}", store.create_task(new(duplicate)).await.unwrap_err());
    assert!(refused.contains("develop is staffed twice"), "{refused}");
    assert!(
        store
            .list_tasks(TaskFilter {
                goal_id: Some(goal.id.clone()),
                ..Default::default()
            })
            .await
            .unwrap()
            .is_empty(),
        "a refused staffing writes no task"
    );

    // Empty skills inherit the column's; named skills are the agent's own.
    let mut named = step_agents();
    named[0].skills = vec!["coding".into(), "research".into()];
    let task = store.create_task(new(named)).await.unwrap();
    let skills_of = async |step: &str| -> Vec<String> {
        let agent = agent_of(&store, &task, step).await;
        store
            .agent_skills(&agent.id)
            .await
            .unwrap()
            .into_iter()
            .map(|s| s.name)
            .collect()
    };
    assert_eq!(skills_of("develop").await, ["coding", "research", "merge"]);
    assert_eq!(skills_of("review").await, ["code-review"]);
    assert!(store.unstaffed_columns(&task).await.unwrap().is_empty());

    // A partial staffing is accepted, and what it lacks is named in column
    // order, whatever order the agents were given in.
    let partial = store
        .create_task(new(vec![NewTaskAgent::new(
            "review",
            Vec::<String>::new(),
            default_pin(),
        )]))
        .await
        .unwrap();
    assert_eq!(
        store.unstaffed_columns(&partial).await.unwrap(),
        ["develop"]
    );
    let mut reversed = step_agents();
    reversed.reverse();
    reversed.remove(0);
    let gapped = store.create_task(new(reversed)).await.unwrap();
    assert_eq!(store.unstaffed_columns(&gapped).await.unwrap(), ["review"]);
    let empty = store.create_task(new(vec![])).await.unwrap();
    assert_eq!(
        store.unstaffed_columns(&empty).await.unwrap(),
        ["develop", "review"]
    );

    // On an active goal nothing may be left for later: a task written then
    // starts as soon as its dependencies allow.
    store
        .set_goal_status(&goal.id, GoalStatus::Active)
        .await
        .unwrap();
    let refused = format!(
        "{:?}",
        store
            .create_task(new(vec![NewTaskAgent::new(
                "review",
                Vec::<String>::new(),
                default_pin(),
            )]))
            .await
            .unwrap_err()
    );
    assert!(refused.contains("none staffs develop"), "{refused}");
    assert!(refused.contains("active"), "{refused}");
    let refused = format!(
        "{:?}",
        store
            .update_task(
                &task.id,
                TaskUpdate {
                    agents: Some(vec![NewTaskAgent::new(
                        "develop",
                        Vec::<String>::new(),
                        default_pin(),
                    )]),
                    ..Default::default()
                },
            )
            .await
            .unwrap_err()
    );
    assert!(refused.contains("none staffs review"), "{refused}");
    assert!(store.unstaffed_columns(&task).await.unwrap().is_empty());
    store
        .update_task(
            &task.id,
            TaskUpdate {
                agents: Some(step_agents()),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert!(store.unstaffed_columns(&task).await.unwrap().is_empty());
}

#[tokio::test]
async fn workflow_snapshots_keep_their_columns_and_references_prevent_deletion() {
    let (store, _dir) = test_store().await;
    store
        .create_workflow(NewWorkflow {
            name: "custom".into(),
            document:
                "name: custom\nsteps:\n  - id: build\n    title: Build\n    skills: [pr-babysit]\n"
                    .into(),
        })
        .await
        .unwrap();
    let repo = seed_repository(&store).await;
    store
        .update_repository(
            &repo.id,
            RepositoryUpdate {
                auto_merge: None,
                landing: None,
                specification: None,
                default_workflow: Some("custom".into()),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert!(matches!(
        store.delete_workflow("custom").await,
        Err(StoreError::WorkflowInUse(_))
    ));
    let make = || NewGoal {
        base_branch: None,
        workflow: None,
        title: "Keep columns".into(),
        description: "Use the default.".into(),
        issue_url: None,
        repository_id: repo.id.clone(),
        pin: default_pin(),
    };
    let goal = store.create_goal(make()).await.unwrap();
    assert_eq!(goal.workflow, "custom");
    store
        .set_workflow_document(
            "custom",
            "name: custom\nsteps:\n  - id: other\n    title: Other\n",
        )
        .await
        .unwrap();
    assert_eq!(store.goal_steps(&goal.id).await.unwrap()[0].id, "build");
    let later = store.create_goal(make()).await.unwrap();
    assert_eq!(store.goal_steps(&later.id).await.unwrap()[0].id, "other");
    store
        .update_repository(
            &repo.id,
            RepositoryUpdate {
                auto_merge: None,
                landing: None,
                specification: None,
                default_workflow: Some(DEFAULT_WORKFLOW.into()),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert!(matches!(
        store.delete_workflow("custom").await,
        Err(StoreError::WorkflowInUse(_))
    ));
    let agent = NewTaskAgent::new("build", Vec::<String>::new(), default_pin());
    let task = store
        .create_task(NewTask {
            goal_id: goal.id,
            repo_id: repo.id,
            title: "Keep request".into(),
            description: "Wait for merge.".into(),
            agents: vec![agent],
            depends_on: vec![],
        })
        .await
        .unwrap();
    let agent = &store.list_task_agents(&task.id).await.unwrap()[0];
    assert_eq!(
        store.agent_skills(&agent.id).await.unwrap()[0].name,
        "pr-babysit"
    );
}

/// A workflow a goal names is freed for deletion once that goal ends: a
/// repository's default keeps blocking regardless, but a goal's reference
/// stops counting once nothing more will ever staff from it.
#[tokio::test]
async fn a_workflow_named_only_by_a_terminal_goal_can_be_deleted() {
    let (store, _dir) = test_store().await;
    store
        .create_workflow(NewWorkflow {
            name: "custom".into(),
            document:
                "name: custom\nsteps:\n  - id: build\n    title: Build\n    skills: [pr-babysit]\n"
                    .into(),
        })
        .await
        .unwrap();
    let repo = seed_repository(&store).await;
    let goal = store
        .create_goal(NewGoal {
            base_branch: None,
            workflow: Some("custom".into()),
            title: "Use it then stop".into(),
            description: "desc".into(),
            issue_url: None,
            repository_id: repo.id.clone(),
            pin: default_pin(),
        })
        .await
        .unwrap();

    let refused = store.delete_workflow("custom").await;
    assert!(
        matches!(refused, Err(StoreError::WorkflowInUse(_))),
        "a nonterminal goal still blocks the delete: {refused:?}"
    );

    store
        .end_goal(&goal.id, GoalStatus::Cancelled)
        .await
        .unwrap();

    store
        .delete_workflow("custom")
        .await
        .expect("a workflow named only by a terminal goal is free to delete");
    assert!(matches!(
        store.get_workflow("custom").await,
        Err(StoreError::NotFound { .. })
    ));
}

/// A workflow's usage check and its delete run in the one writer
/// transaction a goal creation also reads and writes on: of the two issued
/// together for the same name, whichever reaches that one connection first
/// runs its whole transaction to completion before the other is even let
/// in, so exactly one of the two wins outright and the other sees its
/// result rather than the state from before it. A goal can never be
/// created naming a workflow a concurrent deletion already removed, and a
/// deletion can never remove a workflow a concurrent, nonterminal goal
/// creation already named — the two states this match has no arm for, so
/// it fails on either rather than silently passing through them.
///
/// Neither call ever waits on a lock held by anything outside the store: both
/// read and write the one writer-pool connection (`max_connections(1)`), so
/// there is nothing to time or poll for and nothing to hold open from the
/// test — the loser is simply not let onto that connection until the
/// winner's whole transaction has committed, which `tokio::join!` alone
/// already guarantees, deterministically and without a wall clock.
#[tokio::test]
async fn concurrent_goal_creation_never_outruns_a_workflow_deletion() {
    let (store, _dir) = test_store().await;
    let repo = seed_repository(&store).await;
    store
        .create_workflow(NewWorkflow {
            name: "custom-flow".into(),
            document:
                "name: custom-flow\nsteps:\n  - id: build\n    title: Build\n    description: Do the work.\n    skills: [pr-babysit]\n"
                    .into(),
        })
        .await
        .unwrap();

    let delete = store.delete_workflow("custom-flow");
    let create = store.create_goal(NewGoal {
        base_branch: None,
        workflow: Some("custom-flow".into()),
        issue_url: None,
        title: "Test goal".into(),
        description: "desc".into(),
        repository_id: repo.id.clone(),
        pin: default_pin(),
    });
    match tokio::join!(delete, create) {
        (Ok(()), Err(_)) => {
            // The delete won: nothing is left for the goal to have named.
            assert!(store.get_workflow("custom-flow").await.is_err());
        }
        (Err(_), Ok(goal)) => {
            // The goal won: its own reference must be what refused the delete.
            assert_eq!(goal.workflow, "custom-flow");
            assert!(
                store.get_workflow("custom-flow").await.is_ok(),
                "a goal naming the workflow means the deletion must have been refused"
            );
        }
        other => panic!(
            "exactly one of the delete or the create must win outright, \
             never both succeeding or both failing: {other:?}"
        ),
    }
}

/// A second connection to the database file a store holds open, for the
/// reads of the schema itself that no store method makes.
async fn raw_pool(path: &std::path::Path) -> sqlx::SqlitePool {
    sqlx::SqlitePool::connect(&format!("sqlite://{}", path.display()))
        .await
        .unwrap()
}

#[tokio::test]
async fn invalid_stored_column_skills_refuse_staffing_without_writing_a_task() {
    use sqlx::Connection;

    let (store, dir) = test_store().await;
    let (goal, repo) = stepped_goal(&store).await;
    let mut db = sqlx::SqliteConnection::connect(&format!(
        "sqlite://{}",
        dir.path().join("test.db").display()
    ))
    .await
    .unwrap();
    sqlx::query("UPDATE goal_steps SET skills = '{}' WHERE goal_id = ? AND id = 'develop'")
        .bind(&goal.id)
        .execute(&mut db)
        .await
        .unwrap();
    let error = store
        .create_task(NewTask {
            goal_id: goal.id.clone(),
            repo_id: repo.id,
            title: "Build".into(),
            description: "Use valid skills.".into(),
            agents: step_agents(),
            depends_on: vec![],
        })
        .await
        .unwrap_err();
    assert!(matches!(error, StoreError::Invalid(_)));
    assert!(error.to_string().contains("develop"));
    assert!(
        store
            .list_tasks(TaskFilter {
                goal_id: Some(goal.id),
                ..Default::default()
            })
            .await
            .unwrap()
            .is_empty()
    );
}

fn review_start(repository_id: &str, model: &str, skills: &[&str]) -> StartPrOperation {
    StartPrOperation {
        operation: ariadne_core::workflow::PrOperation::Review,
        repository_id: repository_id.into(),
        number: 7,
        url: "https://github.com/acme/widgets/pull/7".into(),
        title: "Add widgets".into(),
        pin: pin(model),
        skills: skills.iter().map(|s| s.to_string()).collect(),
    }
}

/// A review start makes no goal: one goal-less task already in the fixed
/// `review` column, linked to its request, with one agent that loads
/// `pr-reviewer` and the picked skills.
#[tokio::test]
async fn a_review_start_makes_one_goal_less_task_in_its_column() {
    use ariadne_core::workflow::PrOperation;
    let (store, _dir) = test_store().await;
    let repo = seed_repository(&store).await;
    let (owner, created) = store
        .start_pr_operation(review_start(&repo.id, "stub:one", &["research"]))
        .await
        .unwrap();
    assert!(created);
    assert_eq!(owner.task.goal_id, None);
    assert!(store.list_goals(&[]).await.unwrap().is_empty());
    assert_eq!(owner.task.title, "Review PR #7: Add widgets");
    assert_eq!(owner.task.status(), TaskStatus::InProgress);
    assert_eq!(owner.task.step.as_deref(), Some("review"));
    assert_eq!(owner.agent.step, "review");
    let link = store
        .task_pull_request(&owner.task.id)
        .await
        .unwrap()
        .expect("the request link");
    assert_eq!(link.operation(), Some(PrOperation::Review));
    assert_eq!(
        (link.repository_id.as_str(), link.number),
        (repo.id.as_str(), 7)
    );
    assert_eq!(link.url, "https://github.com/acme/widgets/pull/7");
    assert!(link.open);
    assert_eq!(
        store
            .task_workflow(&owner.task.id)
            .await
            .unwrap()
            .as_deref(),
        Some("pr-review")
    );
    let skills: Vec<String> = store
        .agent_skills(&owner.agent.id)
        .await
        .unwrap()
        .into_iter()
        .map(|s| s.name)
        .collect();
    assert_eq!(skills, ["pr-reviewer", "research"]);
    let steps = store.task_steps(&owner.task).await.unwrap();
    assert_eq!(steps.len(), 1);
    assert_eq!(steps[0].ranks, r#"["balanced","frontier","flagship"]"#);
}

/// Starting again keeps the open task and moves the pin and skills onto the
/// same agent; two starts at once make one task between them.
#[tokio::test]
async fn a_repeated_review_start_keeps_the_open_task_and_moves_its_pin() {
    use ariadne_core::workflow::PrOperation;
    let (store, _dir) = test_store().await;
    let repo = seed_repository(&store).await;
    let (first, _) = store
        .start_pr_operation(review_start(&repo.id, "stub:one", &[]))
        .await
        .unwrap();
    let (second, created) = store
        .start_pr_operation(review_start(&repo.id, "stub:two", &["research"]))
        .await
        .unwrap();
    assert!(!created);
    assert_eq!(second.task.id, first.task.id);
    assert_eq!(second.agent.id, first.agent.id);
    assert_eq!(second.agent.model, "stub:two");
    let skills: Vec<String> = store
        .agent_skills(&second.agent.id)
        .await
        .unwrap()
        .into_iter()
        .map(|s| s.name)
        .collect();
    assert_eq!(skills, ["pr-reviewer", "research"]);

    let other = review_start(&repo.id, "stub:one", &[]);
    let other = StartPrOperation { number: 8, ..other };
    let (a, b) = tokio::join!(
        store.start_pr_operation(other.clone()),
        store.start_pr_operation(other)
    );
    let (a, b) = (a.unwrap().0, b.unwrap().0);
    assert_eq!(a.task.id, b.task.id);
    assert_eq!(
        store.list_tasks(TaskFilter::default()).await.unwrap().len(),
        2
    );
    assert_eq!(
        store
            .active_pr_task(&repo.id, 7, PrOperation::Review)
            .await
            .unwrap()
            .map(|task| task.id),
        Some(first.task.id)
    );
}

/// An end finishes or cancels the task and lets go of the request, is safe
/// to repeat, and leaves the next start a new task while the old one stays
/// as history.
#[tokio::test]
async fn ending_a_review_closes_its_task_and_the_next_start_is_new() {
    use ariadne_core::workflow::PrOperation;
    let (store, _dir) = test_store().await;
    let repo = seed_repository(&store).await;
    let (first, _) = store
        .start_pr_operation(review_start(&repo.id, "stub:one", &[]))
        .await
        .unwrap();
    let ended = store
        .end_pr_operation(
            &repo.id,
            7,
            PrOperation::Review,
            PrOperationEnd::Completed,
            "merged",
        )
        .await
        .unwrap()
        .expect("the open task");
    assert_eq!(ended.id, first.task.id);
    assert_eq!(ended.status(), TaskStatus::Finished);
    assert!(
        !store
            .task_pull_request(&first.task.id)
            .await
            .unwrap()
            .unwrap()
            .open
    );
    assert!(
        store
            .end_pr_operation(
                &repo.id,
                7,
                PrOperation::Review,
                PrOperationEnd::Cancelled,
                "again"
            )
            .await
            .unwrap()
            .is_none()
    );

    let (second, created) = store
        .start_pr_operation(review_start(&repo.id, "stub:one", &[]))
        .await
        .unwrap();
    assert!(created);
    assert_ne!(second.task.id, first.task.id);
    store
        .end_pr_operation(
            &repo.id,
            7,
            PrOperation::Review,
            PrOperationEnd::Cancelled,
            "stop",
        )
        .await
        .unwrap();
    assert_eq!(
        store.get_task(&second.task.id).await.unwrap().status(),
        TaskStatus::Cancelled
    );
    assert_eq!(
        store.get_task(&first.task.id).await.unwrap().status(),
        TaskStatus::Finished
    );
}

/// A close fails the task and it stays the request's open one; the next
/// start lets it go and makes a new task.
#[tokio::test]
async fn a_closed_request_leaves_its_failed_task_open_until_the_next_start() {
    use ariadne_core::workflow::PrOperation;
    let (store, _dir) = test_store().await;
    let repo = seed_repository(&store).await;
    let (first, _) = store
        .start_pr_operation(review_start(&repo.id, "stub:one", &[]))
        .await
        .unwrap();
    let failed = store
        .end_pr_operation(
            &repo.id,
            7,
            PrOperation::Review,
            PrOperationEnd::Failed,
            "the request closed",
        )
        .await
        .unwrap()
        .expect("the open task");
    assert_eq!(failed.status(), TaskStatus::Failed);
    assert_eq!(
        store
            .active_pr_task(&repo.id, 7, PrOperation::Review)
            .await
            .unwrap()
            .map(|task| task.id),
        Some(first.task.id.clone())
    );
    let (next, created) = store
        .start_pr_operation(review_start(&repo.id, "stub:one", &[]))
        .await
        .unwrap();
    assert!(created);
    assert_ne!(next.task.id, first.task.id);
    assert!(
        !store
            .task_pull_request(&first.task.id)
            .await
            .unwrap()
            .unwrap()
            .open
    );
}

/// A pull request operation runs on no workflow of the catalog
/// (reviewing-a-request, babysitting-a-request-by-hand): the catalog lists
/// neither name, no goal or repository default names either, a workflow of the
/// user's own cannot take either name, and each operation's task snapshots its
/// one fixed column.
#[tokio::test]
async fn pull_request_operations_run_on_no_workflow_of_the_catalog() {
    let (store, _dir) = test_store().await;
    let repo = seed_repository(&store).await;
    let names: Vec<String> = store
        .list_workflows()
        .await
        .unwrap()
        .into_iter()
        .map(|w| w.name)
        .collect();
    assert_eq!(names, ["develop-review-merge", "develop-review-pr"]);
    for (name, column) in [("pr-review", "review"), ("pr-babysit", "babysit")] {
        let goal = store
            .create_goal(NewGoal {
                base_branch: None,
                workflow: Some(name.into()),
                title: "A goal".into(),
                description: "d".into(),
                issue_url: None,
                repository_id: repo.id.clone(),
                pin: default_pin(),
            })
            .await;
        assert!(matches!(goal, Err(StoreError::NotFound { .. })), "{goal:?}");
        let default = store
            .update_repository(
                &repo.id,
                RepositoryUpdate {
                    auto_merge: None,
                    landing: None,
                    specification: None,
                    default_workflow: Some(name.into()),
                    ..Default::default()
                },
            )
            .await;
        assert!(
            matches!(default, Err(StoreError::NotFound { .. })),
            "{default:?}"
        );
        let taken = store
            .create_workflow(NewWorkflow {
                name: name.into(),
                document: format!("name: {name}\nsteps:\n  - id: {column}\n    title: Column\n    skills: [coding]\n"),
            })
            .await;
        let message = format!("{:?}", taken.expect_err("a reserved name"));
        assert!(message.contains("reserved"), "{message}");
    }

    let (review, _) = store
        .start_pr_operation(review_start(&repo.id, "stub:one", &[]))
        .await
        .unwrap();
    let (babysit, _) = store
        .start_pr_operation(babysit_start(&repo.id, "stub:one", &[]))
        .await
        .unwrap();
    for (owner, id, title, skill) in [
        (&review, "review", "Review", "pr-reviewer"),
        (&babysit, "babysit", "Babysit", "pr-babysit"),
    ] {
        let steps = store.task_steps(&owner.task).await.unwrap();
        assert_eq!(steps.len(), 1);
        assert_eq!(steps[0].id, id);
        assert_eq!(steps[0].title, title);
        assert_eq!(steps[0].skills, format!(r#"["{skill}"]"#));
        assert_eq!(steps[0].ranks, r#"["balanced","frontier","flagship"]"#);
        assert_eq!(steps[0].gate.as_deref(), Some("request_merged"));
    }
}

/// The upgrade drops both operation workflows, edited or not, and keeps
/// every other workflow as it was.
#[tokio::test]
async fn the_upgrade_drops_both_pull_request_operation_workflows() {
    let pool = sqlx::SqlitePool::connect("sqlite::memory:").await.unwrap();
    sqlx::raw_sql("CREATE TABLE workflows(name TEXT, document TEXT); INSERT INTO workflows VALUES ('pr-review', 'workflow pr-review\n  review[Custom]\n    skills: pr-reviewer\n'), ('pr-babysit', NULL), ('other', 'unchanged');")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::raw_sql(include_str!(
        "../migrations/0028_drop_pr_operation_workflows.sql"
    ))
    .execute(&pool)
    .await
    .unwrap();
    let rows: Vec<(String, Option<String>)> =
        sqlx::query_as("SELECT name, document FROM workflows ORDER BY name")
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(rows, [("other".to_string(), Some("unchanged".to_string()))]);
}

fn babysit_start(repository_id: &str, model: &str, skills: &[&str]) -> StartPrOperation {
    StartPrOperation {
        operation: ariadne_core::workflow::PrOperation::Babysit,
        ..review_start(repository_id, model, skills)
    }
}

/// A babysit start makes one goal-less task in the `babysit` column with one
/// agent that loads `pr-babysit` and the picked skills. A review of the same
/// request is a task of its own.
#[tokio::test]
async fn a_babysit_start_makes_one_goal_less_task_in_its_column() {
    use ariadne_core::workflow::PrOperation;
    let (store, _dir) = test_store().await;
    let repo = seed_repository(&store).await;
    let (owner, created) = store
        .start_pr_operation(babysit_start(&repo.id, "stub:one", &["research"]))
        .await
        .unwrap();
    assert!(created);
    assert_eq!(owner.task.goal_id, None);
    assert!(store.list_goals(&[]).await.unwrap().is_empty());
    assert_eq!(owner.task.title, "Keep PR #7: Add widgets");
    assert_eq!(
        store
            .task_pull_request(&owner.task.id)
            .await
            .unwrap()
            .and_then(|link| link.operation()),
        Some(PrOperation::Babysit)
    );
    assert_eq!(
        store
            .task_workflow(&owner.task.id)
            .await
            .unwrap()
            .as_deref(),
        Some("pr-babysit")
    );
    assert_eq!(owner.task.status(), TaskStatus::InProgress);
    assert_eq!(owner.task.step.as_deref(), Some("babysit"));
    assert_eq!(owner.agent.step, "babysit");
    let skills: Vec<String> = store
        .agent_skills(&owner.agent.id)
        .await
        .unwrap()
        .into_iter()
        .map(|s| s.name)
        .collect();
    assert_eq!(skills, ["pr-babysit", "research"]);

    let (review, _) = store
        .start_pr_operation(review_start(&repo.id, "stub:one", &[]))
        .await
        .unwrap();
    assert_ne!(review.task.id, owner.task.id);
}

/// A repeated babysit start keeps the task and agent and moves the pin and
/// skills; an end finishes or cancels the task and the next start is new.
#[tokio::test]
async fn a_repeated_babysit_start_keeps_its_task_and_an_end_leaves_the_next_start_new() {
    use ariadne_core::workflow::PrOperation;
    let (store, _dir) = test_store().await;
    let repo = seed_repository(&store).await;
    let (first, _) = store
        .start_pr_operation(babysit_start(&repo.id, "stub:one", &[]))
        .await
        .unwrap();
    let (second, created) = store
        .start_pr_operation(babysit_start(&repo.id, "stub:two", &["research"]))
        .await
        .unwrap();
    assert!(!created);
    assert_eq!(second.task.id, first.task.id);
    assert_eq!(second.agent.id, first.agent.id);
    assert_eq!(second.agent.model, "stub:two");

    let ended = store
        .end_pr_operation(
            &repo.id,
            7,
            PrOperation::Babysit,
            PrOperationEnd::Completed,
            "merged",
        )
        .await
        .unwrap()
        .expect("the open task");
    assert_eq!(ended.status(), TaskStatus::Finished);
    let (next, created) = store
        .start_pr_operation(babysit_start(&repo.id, "stub:one", &[]))
        .await
        .unwrap();
    assert!(created);
    assert_ne!(next.task.id, first.task.id);
    store
        .stop_pr_operation(&repo.id, 7, PrOperation::Babysit, "stop")
        .await
        .unwrap();
    assert_eq!(
        store.get_task(&next.task.id).await.unwrap().status(),
        TaskStatus::Cancelled
    );
}

#[tokio::test]
async fn repositories_and_comment_marks_have_no_post_supervision_columns() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("schema.db");
    drop(Store::open(&path).await.unwrap());
    let pool = sqlx::SqlitePool::connect(&format!("sqlite://{}", path.display()))
        .await
        .unwrap();
    for (table, column) in [
        ("repositories", "supervise_posts"),
        ("pull_request_comment_marks", "pending_reply"),
    ] {
        let count: i64 =
            sqlx::query_scalar("SELECT count(*) FROM pragma_table_info(?) WHERE name = ?")
                .bind(table)
                .bind(column)
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(count, 0, "{table}.{column} must be absent");
    }
}

#[tokio::test]
async fn operation_gate_upgrade_preserves_custom_settings_and_history() {
    let pool = sqlx::SqlitePool::connect("sqlite::memory:").await.unwrap();
    sqlx::raw_sql("CREATE TABLE workflows(name TEXT, document TEXT); CREATE TABLE goals(id TEXT, pr_operation TEXT, status TEXT); CREATE TABLE goal_steps(goal_id TEXT, gate TEXT, title TEXT);")
        .execute(&pool).await.unwrap();
    sqlx::raw_sql("INSERT INTO workflows VALUES ('pr-review', 'workflow pr-review\n  review[Custom]\n    skills: pr-reviewer\n    ranks: balanced\n'), ('pr-babysit', NULL), ('other', 'unchanged'); INSERT INTO goals VALUES ('active', 'review', 'active'), ('done', 'review', 'completed'), ('other', NULL, 'active'); INSERT INTO goal_steps VALUES ('active', NULL, 'Custom'), ('done', NULL, 'History'), ('other', NULL, 'Other');")
        .execute(&pool).await.unwrap();
    sqlx::raw_sql(include_str!("../migrations/0006_pr_operation_gates.sql"))
        .execute(&pool)
        .await
        .unwrap();
    let document: String =
        sqlx::query_scalar("SELECT document FROM workflows WHERE name = 'pr-review'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(
        document,
        "workflow pr-review\n  review[Custom]\n    skills: pr-reviewer\n    ranks: balanced\n\n    gate: request-merged\n"
    );
    let rows: Vec<(String, Option<String>, String)> =
        sqlx::query_as("SELECT goal_id, gate, title FROM goal_steps ORDER BY goal_id")
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(
        rows,
        vec![
            (
                "active".into(),
                Some("request-merged".into()),
                "Custom".into()
            ),
            ("done".into(), None, "History".into()),
            ("other".into(), None, "Other".into())
        ]
    );
}

/// Ariadne holds no approval of a request of its own (reviewing-a-request, "No
/// Ariadne approval"): migration 0009 drops the table 0005 made, so a migrated
/// database has no `pull_request_approvals` table.
#[tokio::test]
async fn a_migrated_database_has_no_pull_request_approvals_table() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test.db");
    let _store = Store::open(&path).await.unwrap();
    let pool = sqlx::SqlitePool::connect(&format!("sqlite://{}", path.display()))
        .await
        .unwrap();
    let tables: Vec<String> =
        sqlx::query_scalar("SELECT name FROM sqlite_master WHERE type = 'table'")
            .fetch_all(&pool)
            .await
            .unwrap();
    assert!(
        !tables.iter().any(|t| t == "pull_request_approvals"),
        "{tables:?}"
    );
}

#[tokio::test]
async fn attention_dismissals_survive_reopening_the_database() {
    let (store, dir) = test_store().await;
    store.dismiss_attention("one", "occurrence").await.unwrap();
    drop(store);
    let reopened = Store::open(dir.path().join("test.db")).await.unwrap();
    assert_eq!(
        reopened
            .attention_dismissals()
            .await
            .unwrap()
            .get("one")
            .map(String::as_str),
        Some("occurrence")
    );
}

/// The additive migration preserves existing work and can be removed from a copy.
#[tokio::test]
async fn attention_migration_preserves_existing_work_in_both_directions() {
    let (store, dir) = test_store().await;
    let (goal, repo) = seed_goal(&store).await;
    let task = seed_task(&store, &goal, &repo, vec![]).await;
    let before_goal = format!("{:?}", store.get_goal(&goal.id).await.unwrap());
    let before_task = format!("{:?}", store.get_task(&task.id).await.unwrap());
    let pool = sqlx::SqlitePool::connect_with(
        sqlx::sqlite::SqliteConnectOptions::new().filename(dir.path().join("test.db")),
    )
    .await
    .unwrap();
    let reverse = "DROP TRIGGER attention_session_changed;
        DROP TRIGGER attention_task_changed;
        DROP TRIGGER attention_goal_changed;
        DROP TRIGGER attention_repository_changed;
        DROP TRIGGER attention_pull_request_changed;
        DROP TABLE attention_dismissals;
        DROP TABLE attention_source_versions;
        DROP TABLE attention_observations;";
    sqlx::raw_sql(reverse).execute(&pool).await.unwrap();
    sqlx::raw_sql(include_str!("../migrations/0007_attention_dismissals.sql"))
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(
        format!("{:?}", store.get_goal(&goal.id).await.unwrap()),
        before_goal
    );
    assert_eq!(
        format!("{:?}", store.get_task(&task.id).await.unwrap()),
        before_task
    );
    store.dismiss_attention("test", "occurrence").await.unwrap();
    sqlx::raw_sql(reverse).execute(&pool).await.unwrap();
    assert_eq!(
        format!("{:?}", store.get_goal(&goal.id).await.unwrap()),
        before_goal
    );
    assert_eq!(
        format!("{:?}", store.get_task(&task.id).await.unwrap()),
        before_task
    );
    pool.close().await;
}

// Migration 0008 is additive. Older callers still use the shared revisions.
const REVERSE_PULL_REQUEST_ATTENTION_CAUSES: &str = "
    DROP TRIGGER attention_reviewer_recovery_changed;
    DROP TRIGGER attention_keeper_recovery_changed;
    DROP TRIGGER attention_review_start_changed;
    DROP TRIGGER attention_readiness_changed;
    DELETE FROM attention_source_versions WHERE kind = 'pull_request_cause';";

#[tokio::test]
async fn splitting_pull_request_causes_preserves_existing_occurrences_and_work() {
    let (store, dir, pull) = store_with_my_pull_request().await;
    let pool = sqlx::SqlitePool::connect_with(
        sqlx::sqlite::SqliteConnectOptions::new().filename(dir.path().join("test.db")),
    )
    .await
    .unwrap();
    sqlx::raw_sql(REVERSE_PULL_REQUEST_ATTENTION_CAUSES)
        .execute(&pool)
        .await
        .unwrap();
    store
        .set_pull_request_reviewer_given_up(&pull.id, false)
        .await
        .unwrap();
    store
        .set_pull_request_keeper_given_up(&pull.id, false)
        .await
        .unwrap();
    let prefixes = [
        "recovery:unknown:pull_request:",
        "recovery:unknown:pull_request:keeper:",
        "pull_request:review_start:",
        "pull_request:ready:",
    ];
    let versions = store.attention_source_versions().await.unwrap();
    let revision = versions[&("pull_request".into(), pull.id.clone())];
    for prefix in prefixes {
        let id = format!("{prefix}{}", pull.id);
        let occurrence =
            serde_json::json!(["", [["repository", pull.repository_id, revision]]]).to_string();
        store.dismiss_attention(&id, &occurrence).await.unwrap();
    }
    let dismissed = store.attention_dismissals().await.unwrap();
    let before = format!("{:?}", store.get_pull_request(&pull.id).await.unwrap());
    // Apply and reverse the migration on a copy of the populated database.
    let copy = dir.path().join("migration-copy.db");
    sqlx::query("VACUUM INTO ?")
        .bind(copy.to_str().unwrap())
        .execute(&pool)
        .await
        .unwrap();
    let copied_pool =
        sqlx::SqlitePool::connect_with(sqlx::sqlite::SqliteConnectOptions::new().filename(&copy))
            .await
            .unwrap();
    sqlx::raw_sql(include_str!(
        "../migrations/0008_attention_pull_request_causes.sql"
    ))
    .execute(&copied_pool)
    .await
    .unwrap();
    let migrated = Store::open(&copy).await.unwrap();
    assert_eq!(
        format!("{:?}", migrated.get_pull_request(&pull.id).await.unwrap()),
        before
    );
    assert_eq!(migrated.attention_dismissals().await.unwrap(), dismissed);
    let mut expected = versions.clone();
    for prefix in prefixes {
        expected.insert(
            ("pull_request_cause".into(), format!("{prefix}{}", pull.id)),
            revision,
        );
    }
    assert_eq!(
        migrated.attention_source_versions().await.unwrap(),
        expected
    );
    sqlx::raw_sql(REVERSE_PULL_REQUEST_ATTENTION_CAUSES)
        .execute(&copied_pool)
        .await
        .unwrap();
    assert_eq!(
        format!("{:?}", migrated.get_pull_request(&pull.id).await.unwrap()),
        before
    );
    assert_eq!(migrated.attention_dismissals().await.unwrap(), dismissed);
    assert_eq!(
        migrated.attention_source_versions().await.unwrap(),
        versions
    );
    assert_eq!(store.attention_source_versions().await.unwrap(), versions);
    copied_pool.close().await;
    pool.close().await;
}

#[tokio::test]
async fn host_rows_survive_reopening_and_keep_local_color() {
    let (store, dir) = test_store().await;
    store
        .save_host(
            "box",
            Some("ssh://box"),
            Some("/tmp/worker.sock"),
            Some("teal"),
            Some("server"),
        )
        .await
        .unwrap();
    store
        .save_host("local", None, None, Some("pink"), Some("laptop"))
        .await
        .unwrap();
    drop(store);
    let reopened = Store::open(dir.path().join("test.db")).await.unwrap();
    let rows = reopened.list_hosts().await.unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].endpoint.as_deref(), Some("ssh://box"));
    assert_eq!(rows[0].remote.as_deref(), Some("/tmp/worker.sock"));
    assert_eq!(rows[0].color.as_deref(), Some("teal"));
    assert_eq!(rows[1].color.as_deref(), Some("pink"));
    assert_eq!(rows[0].icon.as_deref(), Some("server"));
    assert_eq!(rows[1].icon.as_deref(), Some("laptop"));
    reopened.delete_host("box").await.unwrap();
    assert_eq!(reopened.list_hosts().await.unwrap().len(), 1);
}

/// A key is kept by `None` and cleared by an empty one, a taken name is a
/// conflict, and an absent name is not found (ai-gateways).
#[tokio::test]
async fn ai_gateway_rows_survive_reopening_and_keep_or_clear_their_key() {
    let (store, dir) = test_store().await;
    store
        .create_ai_gateway("omlx", "http://a/v1", Some("k"))
        .await
        .unwrap();
    assert!(matches!(
        store.create_ai_gateway("omlx", "http://b/v1", None).await,
        Err(StoreError::Conflict(_))
    ));
    store
        .update_ai_gateway("added", "http://c/v1", None)
        .await
        .unwrap();
    drop(store);
    let store = Store::open(dir.path().join("test.db")).await.unwrap();
    let names: Vec<String> = store
        .list_ai_gateways()
        .await
        .unwrap()
        .into_iter()
        .map(|row| row.name)
        .collect();
    assert_eq!(names, ["added", "omlx"]);
    let kept = store
        .update_ai_gateway("omlx", "http://b/v1", None)
        .await
        .unwrap();
    assert_eq!(kept.base_url, "http://b/v1");
    assert_eq!(kept.api_key.as_deref(), Some("k"));
    let cleared = store
        .update_ai_gateway("omlx", "http://b/v1", Some(""))
        .await
        .unwrap();
    assert_eq!(cleared.api_key, None);
    assert_eq!(cleared.created_at, kept.created_at);
    store.delete_ai_gateway("omlx").await.unwrap();
    for gone in [
        store.get_ai_gateway("omlx").await,
        store.delete_ai_gateway("omlx").await,
    ] {
        assert!(matches!(gone, Err(StoreError::NotFound { .. })));
    }
}

/// The coding models of a gateway start empty, keep their order through a
/// reopen, and survive an update of the address and the key (ai-gateways).
#[tokio::test]
async fn the_coding_models_of_a_gateway_are_an_ordered_list_an_update_keeps() {
    let (store, dir) = test_store().await;
    let created = store
        .create_ai_gateway("omlx", "http://a/v1", None)
        .await
        .unwrap();
    assert!(created.coding_models.is_empty());
    let chosen = ["b/two".to_string(), "a".to_string()];
    store
        .set_ai_gateway_coding_models("omlx", &chosen)
        .await
        .unwrap();
    drop(store);
    let store = Store::open(dir.path().join("test.db")).await.unwrap();
    let updated = store
        .update_ai_gateway("omlx", "http://b/v1", Some("k"))
        .await
        .unwrap();
    assert_eq!(updated.coding_models, chosen);
    assert!(matches!(
        store.set_ai_gateway_coding_models("gone", &chosen).await,
        Err(StoreError::NotFound { .. })
    ));
}

/// The display state an agent reported is read back after the store is
/// reopened, as a daemon restart reopens it (acp-runtime, "Display state across
/// a restart").
#[tokio::test]
async fn a_sessions_display_state_survives_a_reopened_store() {
    let (store, dir) = test_store().await;
    let session = loose_session(&store).await;
    store
        .set_session_launch(&session.id, "launch-1")
        .await
        .unwrap();
    store
        .update_session_display_state(&session.id, "launch-1", |state| {
            state.title = Some("Fix the parser".into());
            state.mode = Some(SessionModes {
                current_id: Some("code".into()),
                available: vec![serde_json::json!({"id": "code", "name": "Code"})],
            });
            state.cost = Some(SessionCost {
                amount: 0.25,
                currency: "USD".into(),
            });
        })
        .await
        .unwrap();
    store.close().await;

    let store = Store::open(dir.path().join("test.db")).await.unwrap();
    let state = store.session_display_state(&session.id).await.unwrap();
    assert_eq!(state.title.as_deref(), Some("Fix the parser"));
    assert_eq!(
        state.mode.unwrap().current_id.as_deref(),
        Some("code"),
        "the mode is kept"
    );
    assert_eq!(
        state.cost,
        Some(SessionCost {
            amount: 0.25,
            currency: "USD".into()
        })
    );
}

/// A new launch hides the earlier launch's state at once, its first report
/// starts from an empty state, and a report from the replaced launch changes
/// nothing (acp-runtime, "Write from a replaced launch").
#[tokio::test]
async fn a_new_launch_replaces_the_display_state_of_the_earlier_launch() {
    let (store, _dir) = test_store().await;
    let session = loose_session(&store).await;
    store
        .set_session_launch(&session.id, "launch-1")
        .await
        .unwrap();
    store
        .update_session_display_state(&session.id, "launch-1", |state| {
            state.title = Some("Old title".into());
            state.commands = vec![serde_json::json!({"name": "old"})];
        })
        .await
        .unwrap();

    store
        .set_session_launch(&session.id, "launch-2")
        .await
        .unwrap();
    let stale = store
        .update_session_display_state(&session.id, "launch-1", |state| {
            state.title = Some("Stale title".into());
        })
        .await
        .unwrap();
    assert_eq!(stale, None, "the replaced launch writes nothing");
    assert_eq!(
        store.session_display_state(&session.id).await.unwrap(),
        SessionDisplayState::default(),
        "the earlier launch's state is hidden before the new launch reports"
    );

    store
        .update_session_display_state(&session.id, "launch-2", |state| {
            state.config_options = vec![serde_json::json!({"id": "model"})];
        })
        .await
        .unwrap();
    let state = store.session_display_state(&session.id).await.unwrap();
    assert_eq!(state.title, None, "no value of the earlier launch is kept");
    assert!(state.commands.is_empty());
    assert_eq!(state.config_options, [serde_json::json!({"id": "model"})]);
}

/// A launch that has reported no display state reads as none, and a launch
/// that reported empty commands reads as that report (trajectory, "Reported
/// empty command list").
#[tokio::test]
async fn a_reported_empty_state_is_told_from_no_report() {
    let (store, _dir) = test_store().await;
    let session = loose_session(&store).await;
    store
        .set_session_launch(&session.id, "launch-1")
        .await
        .unwrap();
    assert_eq!(
        store.reported_display_state(&session.id).await.unwrap(),
        None,
        "the launch reported nothing yet"
    );
    store
        .update_session_display_state(&session.id, "launch-1", |state| {
            state.commands = Vec::new();
        })
        .await
        .unwrap();
    assert_eq!(
        store.reported_display_state(&session.id).await.unwrap(),
        Some(SessionDisplayState::default()),
        "an empty report is a report"
    );
}

async fn loose_session(store: &Store) -> AgentSession {
    store
        .create_session(NewSession {
            goal_id: None,
            task_id: None,
            seat: None,
            task_agent_id: None,
            model: "stub:test-model".into(),
            effort: None,
            worktree_path: None,
            pull_request_id: None,
        })
        .await
        .unwrap()
}

#[tokio::test]
async fn a_review_result_is_explicit_and_bound_to_its_commit() {
    let (store, _dir, row) = store_with_my_pull_request().await;
    assert_eq!(
        store
            .pull_request_review_result(&row.id, "abc")
            .await
            .unwrap(),
        None
    );
    store
        .set_pull_request_review_result(&row.id, "abc", "no_changes_required")
        .await
        .unwrap();
    assert_eq!(
        store
            .pull_request_review_result(&row.id, "abc")
            .await
            .unwrap()
            .as_deref(),
        Some("no_changes_required")
    );
    assert_eq!(
        store
            .pull_request_review_result(&row.id, "def")
            .await
            .unwrap(),
        None
    );
    store
        .clear_pull_request_review_result(&row.id)
        .await
        .unwrap();
    assert_eq!(
        store
            .pull_request_review_result(&row.id, "abc")
            .await
            .unwrap(),
        None
    );
}
#[tokio::test]
async fn repository_auto_merge_defaults_off_and_round_trips() {
    let (store, dir) = test_store().await;
    let repo = store
        .create_repository(NewRepository {
            auto_merge: None,
            landing: None,
            specification: None,
            default_workflow: None,
            path: "/widgets".into(),
            base_branch: "main".into(),
            description: None,
            permission_mode: None,
        })
        .await
        .unwrap();
    assert!(!repo.auto_merge);
    let repo = store
        .update_repository(
            &repo.id,
            RepositoryUpdate {
                auto_merge: Some(true),
                landing: None,
                specification: None,
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert!(repo.auto_merge);
    drop(store);
    let store = Store::open(dir.path().join("test.db")).await.unwrap();
    assert!(store.get_repository(&repo.id).await.unwrap().auto_merge);
    assert!(
        !store
            .update_repository(
                &repo.id,
                RepositoryUpdate {
                    auto_merge: Some(false),
                    landing: None,
                    specification: None,
                    ..Default::default()
                }
            )
            .await
            .unwrap()
            .auto_merge
    );
}

#[tokio::test]
async fn auto_merge_attempts_survive_reopen_and_end_with_the_request() {
    let (store, dir) = test_store().await;
    let repo = store
        .create_repository(NewRepository {
            auto_merge: None,
            landing: None,
            specification: None,
            default_workflow: None,
            path: "/widgets".into(),
            base_branch: "main".into(),
            description: None,
            permission_mode: None,
        })
        .await
        .unwrap();
    let new = NewPullRequest {
        repository_id: repo.id,
        number: 1,
        url: "https://github.com/acme/widgets/pull/1".into(),
        role: "author".into(),
        origin_task_id: None,
    };
    let (pull, _) = store.upsert_pull_request(new.clone()).await.unwrap();
    assert!(store.claim_auto_merge(&pull.id).await.unwrap());
    drop(store);
    let store = Store::open(dir.path().join("test.db")).await.unwrap();
    assert!(!store.claim_auto_merge(&pull.id).await.unwrap());
    store.delete_pull_request(&pull.id).await.unwrap();
    let (pull, _) = store.upsert_pull_request(new).await.unwrap();
    assert!(store.claim_auto_merge(&pull.id).await.unwrap());
}

/// The source reference of task `id` on the worker `worker` of `host`, as
/// the worker acknowledged it.
fn reference(
    id: &str,
    goal: &Goal,
    repo: &Repository,
    host: &str,
    worker: &str,
) -> SourceTaskReference {
    let cache = serde_json::json!({
        "id": id, "goal_id": goal.id, "status": "pending", "title": "Moved",
        "updated_at": "2026-01-01T00:00:00Z",
        "execution_context": {"execution_owner": worker, "revision": 1},
    });
    SourceTaskReference {
        id: id.into(),
        goal_id: goal.id.clone(),
        repo_id: repo.id.clone(),
        base_branch: None,
        host: host.into(),
        worker_id: worker.into(),
        request: None,
        cache: cache.to_string(),
        stale: 0,
        cancel_requested: 0,
        retry_requested: 0,
        dependency_failure: None,
        failure_operation_id: None,
        failure_revision: None,
        authorization_revision: None,
        progress_id: None,
        progress_at: None,
        created_at: "2026-01-01T00:00:00Z".into(),
        updated_at: "2026-01-01T00:00:00Z".into(),
        move_id: String::new(),
        start_step: None,
        moving: None,
        move_plan: None,
        move_waits: 0,
    }
}

/// A move records the copy on the old worker as revoked, and that copy
/// never gets authorization: not while the move runs, and not after it.
/// Only the worker the reference names gets it (hosts).
#[tokio::test]
async fn a_revoked_copy_of_a_moved_task_never_gets_authorization() {
    let (store, _dir) = test_store().await;
    let (goal, repo) = seed_goal(&store).await;
    store
        .set_goal_status(&goal.id, GoalStatus::Active)
        .await
        .unwrap();
    let id = "movedtask";
    let old = reference(id, &goal, &repo, "old", "w-old");
    store.reserve_source_task(old.clone(), &[]).await.unwrap();

    store
        .begin_source_move(id, "old", "w-old", &old.cache, "m1", "{}")
        .await
        .unwrap();
    // While the move runs, the old worker gets no authorization, and its
    // answer is not cached.
    assert!(
        !store
            .source_authorization(id, "old", "w-old", 1)
            .await
            .unwrap()
    );
    let mut started: serde_json::Value = serde_json::from_str(&old.cache).unwrap();
    started["status"] = "in_progress".into();
    started["updated_at"] = "2026-01-02T00:00:00Z".into();
    store
        .cache_source_task(id, "w-old", &started, true)
        .await
        .unwrap();
    assert_eq!(
        store.get_task(id).await.unwrap().status(),
        TaskStatus::Pending
    );
    let to = SourceTaskReference {
        move_id: "m1".into(),
        ..reference(id, &goal, &repo, "new", "w-new")
    };
    store
        .move_source_task(id, "old", "w-old", &to, false)
        .await
        .unwrap();

    let revoked = store.revoked_task_copies("old").await.unwrap();
    assert_eq!(revoked.len(), 1);
    assert_eq!(
        (revoked[0].task_id.as_str(), revoked[0].worker_id.as_str()),
        (id, "w-old")
    );
    assert!(
        !store
            .source_authorization(id, "old", "w-old", 1)
            .await
            .unwrap()
    );
    assert!(
        store
            .source_authorization(id, "new", "w-new", 1)
            .await
            .unwrap()
    );
    assert_eq!(
        store.get_task(id).await.unwrap().host.as_deref(),
        Some("new")
    );
}

/// The draft of a move is not cancelled while the move runs. After a daemon
/// stop, a move of a source reference keeps its mark, its plan and its
/// draft, and waits for the follower of its old host. The draft of a local
/// move, which no mark holds, is due for cancel (hosts).
#[tokio::test]
async fn a_move_that_a_stop_ended_waits_for_its_host_or_gives_up_its_draft() {
    let (store, _dir) = test_store().await;
    let (goal, repo) = seed_goal(&store).await;
    let id = "stoppedmove";
    let old = reference(id, &goal, &repo, "old", "w-old");
    store.reserve_source_task(old.clone(), &[]).await.unwrap();
    let draft = RevokedTaskCopy::new(id, "new", "w-new", "m1");
    store.record_move_draft(&draft).await.unwrap();
    store
        .begin_source_move(id, "old", "w-old", &old.cache, "m1", "{}")
        .await
        .unwrap();
    let local_draft = RevokedTaskCopy::new("localtask", "new", "w-new", "m2");
    store.record_move_draft(&local_draft).await.unwrap();
    assert!(store.revoked_task_copies("new").await.unwrap().is_empty());
    assert!(store.waiting_source_moves("old").await.unwrap().is_empty());

    store.end_unfinished_moves().await.unwrap();

    let due = store.revoked_task_copies("new").await.unwrap();
    assert_eq!(due.len(), 1);
    assert_eq!(due[0].move_id, "m2");
    let waiting = store.waiting_source_moves("old").await.unwrap();
    assert_eq!(waiting.len(), 1);
    assert_eq!(waiting[0].moving.as_deref(), Some("m1"));
    assert_eq!(waiting[0].move_plan.as_deref(), Some("{}"));
}

/// What an explanation of `subject` starts with.
fn an_explanation(subject: ExplanationSubject) -> NewExplanation {
    NewExplanation {
        subject,
        base_sha: "base".into(),
        head_sha: "head".into(),
        pin: default_pin(),
        worktree_path: "/tmp/wt".into(),
    }
}

/// One explanation runs for a task at a time: the refused start leaves no
/// session behind, and an ended one ends once and makes room for the next
/// (explanations).
#[tokio::test]
async fn one_explanation_runs_for_a_subject_and_ends_once() {
    let world = World::new().await;
    let subject = ExplanationSubject::Task(world.task.id.clone());
    assert!(
        world
            .store
            .latest_explanation(&subject)
            .await
            .unwrap()
            .is_none()
    );
    let (first, session) = world
        .store
        .start_explanation(an_explanation(subject.clone()))
        .await
        .unwrap();
    assert!(first.is_running());
    assert_eq!(session.seat(), Some(Seat::Explainer));
    assert_eq!(first.session_id, session.id);

    assert!(matches!(
        world
            .store
            .start_explanation(an_explanation(subject.clone()))
            .await,
        Err(StoreError::Conflict(_))
    ));
    assert_eq!(
        world.store.unsettled_explainers().await.unwrap().len(),
        1,
        "the refused start left no session"
    );

    let steps = serde_json::json!([{ "title": "t", "body": "b", "anchors": [] }]);
    let done = world
        .store
        .finish_explanation(&first.id, &steps)
        .await
        .unwrap();
    assert_eq!(
        (done.status.as_str(), done.steps.as_str()),
        ("done", steps.to_string().as_str())
    );
    assert!(done.ended_at.is_some());
    assert!(matches!(
        world.store.finish_explanation(&first.id, &steps).await,
        Err(StoreError::Conflict(_))
    ));
    assert!(
        world
            .store
            .fail_explanation(&first.id, "late")
            .await
            .unwrap()
            .is_none(),
        "what it ended with stands"
    );

    let (second, _) = world
        .store
        .start_explanation(an_explanation(subject.clone()))
        .await
        .unwrap();
    let failed = world
        .store
        .fail_explanation(&second.id, "the session died")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(failed.error.as_deref(), Some("the session died"));
    assert_eq!(
        world
            .store
            .latest_explanation(&subject)
            .await
            .unwrap()
            .unwrap()
            .id,
        second.id
    );
}

/// The key of a kept explanation is the subject, the model, the effort and
/// the two commits (explanations): each part of it on its own misses, a failed
/// one is no entry, and a hit is the one asked for last.
#[tokio::test]
async fn a_kept_explanation_is_found_by_its_whole_key() {
    let world = World::new().await;
    let store = &world.store;
    let subject = ExplanationSubject::Task(world.task.id.clone());
    let pin = |model: &str, effort: Option<&str>| AgentPin {
        model: model.into(),
        effort: effort.map(str::to_string),
    };
    let plain = pin("stub:one", None);
    let start = |pin: &AgentPin| NewExplanation {
        pin: pin.clone(),
        ..an_explanation(subject.clone())
    };
    let (failed, _) = store.start_explanation(start(&plain)).await.unwrap();
    assert!(matches!(
        store
            .ask_kept_explanation(&subject, &plain, "base", "head")
            .await,
        Err(StoreError::Conflict(_))
    ));
    store.fail_explanation(&failed.id, "it died").await.unwrap();
    let ask = async |pin: &AgentPin, base: &str, head: &str| {
        store
            .ask_kept_explanation(&subject, pin, base, head)
            .await
            .unwrap()
            .map(|kept| kept.id)
    };
    assert_eq!(ask(&plain, "base", "head").await, None, "a failed one");

    let steps = serde_json::json!([{ "title": "t", "body": "b", "anchors": [] }]);
    let high = pin("stub:one", Some("high"));
    let mut done = Vec::new();
    for pin in [&plain, &high] {
        let (explanation, _) = store.start_explanation(start(pin)).await.unwrap();
        store
            .finish_explanation(&explanation.id, &steps)
            .await
            .unwrap();
        done.push(explanation.id);
    }
    for (pin, base, head) in [
        (pin("stub:two", None), "base", "head"),
        (pin("stub:one", Some("low")), "base", "head"),
        (plain.clone(), "other", "head"),
        (plain.clone(), "base", "other"),
    ] {
        assert_eq!(ask(&pin, base, head).await, None, "{pin:?} {base} {head}");
    }
    let latest = async || {
        store
            .latest_explanation(&subject)
            .await
            .unwrap()
            .unwrap()
            .id
    };
    assert_eq!(latest().await, done[1]);
    assert_eq!(ask(&plain, "base", "head").await, Some(done[0].clone()));
    assert_eq!(latest().await, done[0]);
    assert_eq!(ask(&high, "base", "head").await, Some(done[1].clone()));
    assert_eq!(latest().await, done[1]);
}

/// An explanation of a request goes with the row, and its session stays
/// for the record (explanations).
#[tokio::test]
async fn an_explanation_goes_with_its_pull_request_row() {
    let (store, _dir, row) = store_with_my_pull_request().await;
    let (explanation, session) = store
        .start_explanation(an_explanation(ExplanationSubject::PullRequest(
            row.id.clone(),
        )))
        .await
        .unwrap();
    let asks = PullRequestAsks::from(&row);
    store
        .delete_pull_request_unless_asked_since(&row.id, &asks)
        .await
        .unwrap()
        .expect("the row is deleted");
    assert!(matches!(
        store.get_explanation(&explanation.id).await,
        Err(StoreError::NotFound { .. })
    ));
    assert!(store.get_session(&session.id).await.is_ok());
}

#[tokio::test]
async fn the_default_decision_model_is_one_persistent_pair() {
    let (store, dir) = test_store().await;
    assert_eq!(store.default_decision_model().await.unwrap(), None);
    store
        .set_default_decision_model(Some(("office", "one")))
        .await
        .unwrap();
    store
        .set_default_decision_model(Some(("lab", "two")))
        .await
        .unwrap();
    drop(store);
    let store = Store::open(&dir.path().join("test.db")).await.unwrap();
    assert_eq!(
        store.default_decision_model().await.unwrap(),
        Some(("lab".into(), "two".into()))
    );
    store.set_default_decision_model(None).await.unwrap();
    assert_eq!(store.default_decision_model().await.unwrap(), None);
}
