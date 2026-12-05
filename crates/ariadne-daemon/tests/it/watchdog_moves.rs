//! A task that waits on a held host is a `task_held_wait` incident (042
//! rule 91), and the setting's `held_wait_secs` sets its limit.

use std::time::{Duration, Instant};

use crate::common::{Harness, TIMEOUT, eventually, harness, put_json};
use crate::host_load::{
    FULL, held, limits, push_limits, reason, stepped, timeouts, waits_on_memory,
};
use ariadne_daemon::scheduler::SchedEvent;
use ariadne_store::WatchdogIncident;
use axum::http::StatusCode;
use serde_json::{Value, json};

/// One full pass of the scheduler, `secs` from now.
pub(crate) async fn sweep_after(h: &Harness, secs: u64) {
    h.sched
        .as_ref()
        .expect("this harness has a scheduler")
        .send(SchedEvent::FullReconcileAt(
            Instant::now() + Duration::from_secs(secs),
        ))
        .unwrap();
    h.flush_scheduler().await;
}

/// Every `task_held_wait` incident of `h`, closed ones too.
pub(crate) async fn held_waits(h: &Harness) -> Vec<WatchdogIncident> {
    h.store
        .watchdog_incidents(Some("all"), Some("task_held_wait"), 100)
        .await
        .unwrap()
}

/// A held task is an incident only after the limit of the setting. It is one
/// row however long the wait, and it closes when the hold lifts and the task
/// starts.
#[tokio::test]
async fn a_task_held_past_the_limit_is_one_incident_until_it_starts() {
    let h = harness()
        .scheduler()
        .timeouts(timeouts())
        .host_load(FULL)
        .await;
    held(&h, true).await;
    let _: Value = h
        .json(
            put_json("/v1/watchdog", json!({"held_wait_secs": 120})),
            StatusCode::OK,
        )
        .await;
    h.store
        .update_watchdog_setting(Some(true), Some("stub:test-model"), None)
        .await
        .unwrap();
    let task = stepped(&h).await;
    eventually(TIMEOUT, "the task waits on the held host", || async {
        reason(&h, &task).await.is_some_and(|r| waits_on_memory(&r))
    })
    .await;

    // An earlier pass may start the wait before this test reads it, so the
    // check below the limit keeps a wide margin.
    sweep_after(&h, 0).await;
    sweep_after(&h, 60).await;
    assert!(held_waits(&h).await.is_empty());

    sweep_after(&h, 121).await;
    sweep_after(&h, 300).await;
    let rows = held_waits(&h).await;
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0].subject["type"], "task");
    assert_eq!(rows[0].subject["id"], task.id.as_str());
    assert_eq!(rows[0].evidence["host"], "local");
    assert!(
        waits_on_memory(rows[0].evidence["reason"].as_str().unwrap()),
        "{}",
        rows[0].evidence
    );
    assert_ne!(rows[0].state, "closed");

    push_limits(&h, limits(None)).await;
    held(&h, false).await;
    eventually(TIMEOUT, "the task starts", || async {
        reason(&h, &task).await.is_none()
    })
    .await;
    sweep_after(&h, 0).await;
    let rows = held_waits(&h).await;
    assert_eq!(rows[0].state, "closed");
    assert_eq!(rows[0].close_reason.as_deref(), Some("cause_ended"));
}

/// While the switch is off, a held task records nothing.
#[tokio::test]
async fn a_held_task_records_nothing_while_the_switch_is_off() {
    let h = harness()
        .scheduler()
        .timeouts(timeouts())
        .host_load(FULL)
        .await;
    held(&h, true).await;
    let task = stepped(&h).await;
    eventually(TIMEOUT, "the task waits on the held host", || async {
        reason(&h, &task).await.is_some_and(|r| waits_on_memory(&r))
    })
    .await;
    sweep_after(&h, 0).await;
    sweep_after(&h, 3600).await;
    assert!(held_waits(&h).await.is_empty());
}
