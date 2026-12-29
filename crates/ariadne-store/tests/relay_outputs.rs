//! What the database keeps of a session's relay output, before and after the
//! session ends.
use ariadne_core::SessionStatus;
use ariadne_store::{NewSession, Store};

async fn session(store: &Store) -> String {
    store
        .create_session(NewSession {
            goal_id: None,
            task_id: None,
            seat: None,
            task_agent_id: None,
            model: "stub:model".into(),
            effort: None,
            worktree_path: None,
            pull_request_id: None,
        })
        .await
        .unwrap()
        .id
}

async fn save(store: &Store, session: &str, seq: i64) {
    store
        .save_relay_output(session, "launch", seq, "{}")
        .await
        .unwrap();
}

async fn process(store: &Store, session: &str, seq: i64) {
    store
        .mark_relay_output_processed(session, "launch", seq)
        .await
        .unwrap();
}

/// The frames the database still holds, as `(seq, processed)`.
async fn kept(store: &Store, session: &str) -> Vec<(i64, bool)> {
    store
        .relay_outputs(session, "launch")
        .await
        .unwrap()
        .into_iter()
        .map(|output| (output.seq, output.processed))
        .collect()
}

/// A session with a processed frame 1 and an unprocessed frame 2.
async fn session_with_output(store: &Store) -> String {
    let id = session(store).await;
    save(store, &id, 1).await;
    save(store, &id, 2).await;
    process(store, &id, 1).await;
    id
}

#[tokio::test]
async fn the_end_of_a_session_deletes_its_processed_frames_and_no_other() {
    let home = tempfile::tempdir().unwrap();
    let store = Store::open(home.path().join("store.db")).await.unwrap();
    let exited = session_with_output(&store).await;
    let failed = session_with_output(&store).await;
    let live = session_with_output(&store).await;

    store
        .set_session_status(&exited, SessionStatus::Exited)
        .await
        .unwrap();
    store
        .set_session_status_if_live(&failed, SessionStatus::Failed, None)
        .await
        .unwrap();

    assert_eq!(kept(&store, &exited).await, [(2, false)]);
    assert_eq!(kept(&store, &failed).await, [(2, false)]);
    assert_eq!(kept(&store, &live).await, [(1, true), (2, false)]);
}

#[tokio::test]
async fn a_session_that_stays_live_keeps_its_processed_frames() {
    let home = tempfile::tempdir().unwrap();
    let store = Store::open(home.path().join("store.db")).await.unwrap();
    let id = session_with_output(&store).await;

    store
        .set_session_status(&id, SessionStatus::Running)
        .await
        .unwrap();
    store
        .set_session_status_if_live(&id, SessionStatus::Idle, None)
        .await
        .unwrap();
    process(&store, &id, 2).await;

    assert_eq!(kept(&store, &id).await, [(1, true), (2, true)]);
}

/// The driver of a killed agent can still be handling its last frames, and a
/// relay can still hand one over: an ended session's frame goes when it is
/// processed, not before.
#[tokio::test]
async fn an_unprocessed_frame_of_an_ended_session_stays_until_it_is_processed() {
    let home = tempfile::tempdir().unwrap();
    let store = Store::open(home.path().join("store.db")).await.unwrap();
    let id = session_with_output(&store).await;
    store
        .set_session_status(&id, SessionStatus::Exited)
        .await
        .unwrap();
    save(&store, &id, 3).await;
    assert_eq!(kept(&store, &id).await, [(2, false), (3, false)]);

    process(&store, &id, 2).await;
    assert_eq!(kept(&store, &id).await, [(3, false)]);
    process(&store, &id, 3).await;
    assert_eq!(kept(&store, &id).await, []);
}

/// Sessions that ended before the daemon deleted frames at their end: the
/// rows are written past the store, as the earlier daemon left them.
#[tokio::test]
async fn the_cleanup_deletes_the_processed_frames_of_sessions_that_ended_before() {
    let home = tempfile::tempdir().unwrap();
    let path = home.path().join("store.db");
    let store = Store::open(&path).await.unwrap();
    let exited = session(&store).await;
    let failed = session(&store).await;
    let live = session_with_output(&store).await;
    let raw = sqlx::SqlitePool::connect(&format!("sqlite://{}", path.display()))
        .await
        .unwrap();
    for (id, status) in [(&exited, "exited"), (&failed, "failed")] {
        // More frames than one batch takes, and one the daemon never handled.
        sqlx::query(
            "WITH RECURSIVE n(seq) AS (SELECT 1 UNION ALL SELECT seq + 1 FROM n WHERE seq < 450)
             INSERT INTO relay_outputs (session_id, launch_id, seq, frame, processed)
             SELECT ?, 'launch', seq, '{}', seq <> 450 FROM n",
        )
        .bind(id)
        .execute(&raw)
        .await
        .unwrap();
        sqlx::query("UPDATE agent_sessions SET status = ? WHERE id = ?")
            .bind(status)
            .bind(id)
            .execute(&raw)
            .await
            .unwrap();
    }
    raw.close().await;

    store.delete_ended_relay_outputs().await.unwrap();

    assert_eq!(kept(&store, &exited).await, [(450, false)]);
    assert_eq!(kept(&store, &failed).await, [(450, false)]);
    assert_eq!(kept(&store, &live).await, [(1, true), (2, false)]);
}

/// An ended session keeps its unprocessed frames for good. Another connection
/// holds the write lock here, so a cleanup that writes for such a session
/// fails.
#[tokio::test]
async fn the_cleanup_writes_nothing_where_ended_sessions_keep_only_unprocessed_frames() {
    let home = tempfile::tempdir().unwrap();
    let path = home.path().join("store.db");
    let store = Store::open(&path).await.unwrap();
    let id = session(&store).await;
    save(&store, &id, 1).await;
    store
        .set_session_status(&id, SessionStatus::Exited)
        .await
        .unwrap();
    let raw = sqlx::SqlitePool::connect(&format!("sqlite://{}", path.display()))
        .await
        .unwrap();
    let writer = raw.begin_with("BEGIN IMMEDIATE").await.unwrap();

    store.delete_ended_relay_outputs().await.unwrap();

    writer.rollback().await.unwrap();
    assert_eq!(kept(&store, &id).await, [(1, false)]);
}
