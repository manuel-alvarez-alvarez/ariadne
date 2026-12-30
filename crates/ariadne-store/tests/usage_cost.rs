//! The cost of a session's usage (012): how it grows with each write, what a
//! reported cost does to it, and the one cost that usage from before the
//! costs gets after an upgrade.

use ariadne_core::{Price, TokenUsage};
use ariadne_store::{
    AgentSession, ModelUsage, NewAgentEvent, NewSession, ReportedCost, Store, UsageReport,
};

/// A dollar for a million of any token, times `scale`.
fn flat(scale: f64) -> Option<Price> {
    Some(Price {
        input: scale,
        cache_read: scale,
        cache_write: scale,
        output: scale,
    })
}

/// `millions` of fresh input tokens of `model`.
fn spent(model: &str, millions: u64, price: Option<Price>) -> ModelUsage {
    ModelUsage {
        model: model.into(),
        tokens: TokenUsage {
            input_tokens: millions * 1_000_000,
            ..TokenUsage::default()
        },
        price,
    }
}

fn computed(models: Vec<ModelUsage>) -> UsageReport {
    UsageReport {
        models,
        reported: None,
    }
}

/// The same usage with the agent's own cost, over `tokens` millions.
fn reported(models: Vec<ModelUsage>, usd: f64, tokens: Option<u64>) -> UsageReport {
    UsageReport {
        models,
        reported: Some(ReportedCost {
            usd,
            tokens: tokens.map(|millions| millions * 1_000_000),
        }),
    }
}

struct World {
    store: Store,
    session: AgentSession,
    _dir: tempfile::TempDir,
}

impl World {
    async fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path().join("test.db")).await.unwrap();
        let session = store
            .create_session(NewSession {
                goal_id: None,
                task_id: None,
                seat: None,
                task_agent_id: None,
                model: "claude-acp:sonnet".into(),
                effort: None,
                worktree_path: None,
                pull_request_id: None,
            })
            .await
            .unwrap();
        Self {
            store,
            session,
            _dir: dir,
        }
    }

    /// Write `report` for `launch`, and answer the cost the write added.
    async fn write(&self, launch: &str, report: UsageReport) -> Option<f64> {
        self.store
            .upsert_session_usage(&self.session.id, launch, report)
            .await
            .unwrap()
            .and_then(|moved| moved.cost_usd)
    }

    /// A `stop` that takes its place in the order of the writes now.
    async fn event(&self) -> String {
        self.store
            .create_event(NewAgentEvent {
                session_id: Some(self.session.id.clone()),
                task_id: None,
                kind: "stop".into(),
                payload: serde_json::json!({}),
            })
            .await
            .unwrap()
            .id
    }

    async fn cost(&self) -> Option<f64> {
        self.usage().await.cost_usd
    }

    async fn usage(&self) -> TokenUsage {
        self.store.session_usage(&self.session.id).await.unwrap()
    }
}

#[tokio::test]
async fn a_write_prices_what_it_adds_and_a_later_price_changes_no_stored_cost() {
    let w = World::new().await;
    let at = |millions, price| computed(vec![spent("m", millions, flat(price))]);
    assert_eq!(w.write("launch", at(2, 1.0)).await, Some(2.0));
    // The price rose: what is stored stays, and only the new million takes it.
    assert_eq!(w.write("launch", at(2, 10.0)).await, None);
    assert_eq!(w.cost().await, Some(2.0));
    assert_eq!(w.write("launch", at(3, 10.0)).await, Some(10.0));
    assert_eq!(w.cost().await, Some(12.0));
    assert!(!w.usage().await.cost_estimated);
}

#[tokio::test]
async fn each_model_of_a_launch_takes_its_own_price() {
    let w = World::new().await;
    let report = |main, helper| {
        computed(vec![
            spent("main", main, flat(5.0)),
            spent("helper", helper, flat(1.0)),
        ])
    };
    w.write("launch", report(1, 1)).await;
    assert_eq!(w.cost().await, Some(6.0));
    assert_eq!(w.write("launch", report(1, 4)).await, Some(3.0));
    assert_eq!(w.usage().await.input_tokens, 5_000_000);
}

#[tokio::test]
async fn a_model_with_no_price_gets_no_cost_and_a_total_adds_the_rest() {
    let w = World::new().await;
    w.write("one", computed(vec![spent("unknown", 1, None)]))
        .await;
    assert_eq!(w.cost().await, None, "empty, not zero");
    w.write("two", computed(vec![spent("m", 2, flat(1.0))]))
        .await;
    assert_eq!(w.cost().await, Some(2.0));
    assert_eq!(w.usage().await.input_tokens, 3_000_000);
}

#[tokio::test]
async fn a_reported_cost_replaces_the_computed_cost_of_its_launch() {
    let w = World::new().await;
    let models = |millions| vec![spent("m", millions, flat(1.0))];
    w.write("launch", computed(models(2))).await;
    assert_eq!(
        w.write("launch", reported(models(3), 2.5, None)).await,
        Some(0.5),
        "the write answers what it added to the stored cost"
    );
    assert_eq!(w.cost().await, Some(2.5));
    // The next turn runs, and its tokens are priced until its own report.
    w.write("launch", computed(models(5))).await;
    assert_eq!(w.cost().await, Some(4.5));
    assert_eq!(
        w.write("launch", reported(models(5), 4.0, None)).await,
        Some(-0.5)
    );
    assert_eq!(w.cost().await, Some(4.0));
}

#[tokio::test]
async fn a_cost_reported_without_counters_leaves_the_counters() {
    let w = World::new().await;
    w.write("launch", computed(vec![spent("m", 2, flat(1.0))]))
        .await;
    w.write("launch", reported(Vec::new(), 7.0, None)).await;
    assert_eq!(w.cost().await, Some(7.0));
    assert_eq!(w.usage().await.input_tokens, 2_000_000);
}

/// A resumed Claude Code carries the total of the conversation on: measured
/// on claude-agent-acp 0.120.1, 0.00064 before a resume and 0.00106 after it.
#[tokio::test]
async fn a_total_that_carries_on_after_a_resume_counts_once() {
    for tokens in [Some(5), None] {
        let w = World::new().await;
        let models = |millions| vec![spent("m", millions, flat(1.0))];
        w.write("first", reported(models(3), 3.0, tokens.map(|_| 3)))
            .await;
        w.write("second", reported(models(2), 5.0, tokens)).await;
        assert_eq!(w.cost().await, Some(5.0), "{tokens:?}");
        // The part of the first launch is settled: the next report of the
        // second one leaves it out too.
        w.write("second", reported(models(4), 7.0, tokens.map(|_| 7)))
            .await;
        assert_eq!(w.cost().await, Some(7.0), "{tokens:?}");
    }
}

/// The same agent starts the total again after a hard kill, or after another
/// session in the same directory. A report above the earlier one is then
/// still this launch's alone.
#[tokio::test]
async fn a_total_that_starts_again_after_a_resume_adds_up() {
    for tokens in [Some(5), None] {
        let w = World::new().await;
        let models = |millions| vec![spent("m", millions, flat(1.0))];
        w.write("first", reported(models(3), 3.0, tokens.map(|_| 3)))
            .await;
        w.write("second", reported(models(5), 5.0, tokens)).await;
        assert_eq!(w.cost().await, Some(8.0), "{tokens:?}");
    }
}

/// The first launch reports 3 dollars, spends 2 more and ends before it can
/// report them. The total of the next launch holds them.
#[tokio::test]
async fn a_total_that_carries_on_holds_what_was_spent_after_the_last_report() {
    for tokens in [Some(6), None] {
        let w = World::new().await;
        let models = |millions| vec![spent("m", millions, flat(1.0))];
        w.write("first", reported(models(3), 3.0, tokens.map(|_| 3)))
            .await;
        w.write("first", computed(models(5))).await;
        assert_eq!(w.cost().await, Some(5.0), "{tokens:?}");
        w.write("second", reported(models(1), 6.0, tokens)).await;
        assert_eq!(w.cost().await, Some(6.0), "{tokens:?}");
    }
}

#[tokio::test]
async fn a_total_that_carries_on_holds_a_launch_that_reported_nothing() {
    let w = World::new().await;
    let models = |millions| vec![spent("m", millions, flat(1.0))];
    w.write("first", reported(models(3), 3.0, Some(3))).await;
    w.write("second", computed(models(2))).await;
    w.write("third", reported(models(1), 6.0, Some(6))).await;
    assert_eq!(w.cost().await, Some(6.0));
}

/// A report can come before any usage of its launch. It is then taken to carry
/// on, until the usage says that it started again.
#[tokio::test]
async fn a_total_reported_before_its_usage_is_judged_when_the_usage_arrives() {
    let models = |millions| vec![spent("m", millions, flat(1.0))];
    for usage in [
        reported(models(5), 5.0, Some(5)),
        // The counters alone are the tokens that the report is for.
        computed(models(5)),
    ] {
        let w = World::new().await;
        w.write("first", reported(models(3), 3.0, Some(3))).await;
        w.write("second", reported(Vec::new(), 5.0, Some(5))).await;
        assert_eq!(w.cost().await, Some(5.0));
        assert_eq!(w.write("second", usage.clone()).await, Some(3.0));
        assert_eq!(w.cost().await, Some(8.0), "{usage:?}");
    }
}

/// A turn that ended with a report and its usage settles what the earlier
/// launches spent of the total.
#[tokio::test]
async fn the_end_of_a_turn_settles_what_earlier_launches_spent() {
    let w = World::new().await;
    let models = |millions| vec![spent("m", millions, flat(1.0))];
    w.write("first", reported(models(3), 3.0, Some(3))).await;
    let stop = w.event().await;
    w.store
        .upsert_session_usage_of_event(
            &w.session.id,
            "second",
            reported(models(2), 5.0, Some(5)),
            &stop,
        )
        .await
        .unwrap();
    // More was read than the report counts, as it can be in the middle of a
    // turn. That alone would read as a total that started again.
    w.write("second", reported(models(6), 5.5, Some(5))).await;
    assert_eq!(w.cost().await, Some(5.5));
}

#[tokio::test]
async fn a_report_seen_again_after_a_newer_one_changes_no_cost() {
    let w = World::new().await;
    let event = w.event().await;
    let models = |millions| computed(vec![spent("m", millions, flat(1.0))]);
    w.write("launch", models(3)).await;
    w.store
        .upsert_session_usage_of_event(&w.session.id, "launch", models(1), &event)
        .await
        .unwrap();
    assert_eq!(w.cost().await, Some(3.0));
    w.write("launch", models(4)).await;
    assert_eq!(w.cost().await, Some(4.0));
}

/// A database of the release before the costs: a claude session whose second
/// launch still runs and reported a cost, a codex session, a session whose
/// model has no price, and one that spent nothing.
async fn before_the_costs(dir: &std::path::Path) -> std::path::PathBuf {
    let path = dir.join("store.db");
    let pool = sqlx::sqlite::SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(
            sqlx::sqlite::SqliteConnectOptions::new()
                .filename(&path)
                .create_if_missing(true),
        )
        .await
        .unwrap();
    let all = sqlx::migrate::Migrator::new(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("migrations"),
    )
    .await
    .unwrap();
    let through_0064 = sqlx::migrate::Migrator {
        migrations: std::borrow::Cow::Owned(
            all.migrations
                .iter()
                .filter(|migration| migration.version <= 64)
                .cloned()
                .collect(),
        ),
        ..sqlx::migrate::Migrator::DEFAULT
    };
    through_0064.run(&pool).await.unwrap();
    for statement in [
        r#"INSERT INTO agent_sessions (id, seat, model, created_at, launch_id, display_launch_id, display_state)
           VALUES ('claude', 'agent', 'claude-acp:sonnet', '2026-01-01', 'l2', 'l2',
                   '{"cost":{"amount":4.0,"currency":"USD"}}'),
                  ('codex', 'agent', 'codex-acp:gpt', '2026-01-01', 'l1', NULL, NULL),
                  ('local', 'agent', 'opencode:llama', '2026-01-01', 'l1', NULL, NULL),
                  ('silent', 'agent', 'codex-acp:gpt', '2026-01-01', 'l1', NULL, NULL)"#,
        "INSERT INTO session_usage (session_id, source, input_tokens, cached_input_tokens, output_tokens, updated_at)
         VALUES ('claude', 'l1', 3000000, 1000000, 500000, '2026-01-01'),
                ('claude', 'l2', 1000000, 0, 0, '2026-01-02'),
                ('codex', 'l1', 2000000, 0, 0, '2026-01-01'),
                ('local', 'l1', 1000000, 0, 0, '2026-01-01'),
                ('silent', 'l1', 0, 0, 0, '2026-01-01')",
    ] {
        sqlx::query(statement).execute(&pool).await.unwrap();
    }
    pool.close().await;
    path
}

const COUNTERS: &str = "SELECT session_id, source, input_tokens, cached_input_tokens,
                               output_tokens, updated_at
                          FROM session_usage ORDER BY session_id, source";

/// The counters of every row, read from the file itself.
async fn counters(path: &std::path::Path) -> Vec<(String, String, i64, i64, i64, String)> {
    let pool = sqlx::SqlitePool::connect(&format!("sqlite://{}", path.display()))
        .await
        .unwrap();
    let rows = sqlx::query_as(COUNTERS).fetch_all(&pool).await.unwrap();
    pool.close().await;
    rows
}

/// Input at 2, cache reads at 1, cache writes at 100 and output at 4.
fn past() -> Option<Price> {
    Some(Price {
        input: 2.0,
        cache_read: 1.0,
        cache_write: 100.0,
        output: 4.0,
    })
}

fn models(claude: Option<Price>) -> Vec<(String, Option<Price>)> {
    vec![
        ("claude-acp:sonnet".into(), claude),
        ("codex-acp:gpt".into(), flat(1.0)),
        ("opencode:llama".into(), None),
    ]
}

#[tokio::test]
async fn an_upgrade_gives_past_usage_one_estimated_cost_and_changes_no_counter() {
    let dir = tempfile::tempdir().unwrap();
    let path = before_the_costs(dir.path()).await;
    let before = counters(&path).await;

    let store = Store::open(&path).await.unwrap();
    let mut asked = store.models_without_cost().await.unwrap();
    asked.sort();
    assert_eq!(
        asked,
        ["claude-acp:sonnet", "codex-acp:gpt", "opencode:llama"]
    );
    store.backfill_costs(&models(past())).await.unwrap();

    let usage = async |id: &str| store.session_usage(id).await.unwrap();
    // 2M fresh at 2, 1M read at 1, 0.5M out at 4, and the second launch's 1M.
    let claude = usage("claude").await;
    assert_eq!(claude.cost_usd, Some(4.0 + 1.0 + 2.0 + 2.0));
    assert!(claude.cost_estimated);
    assert_eq!(usage("codex").await.cost_usd, Some(2.0));
    for id in ["local", "silent"] {
        let usage = usage(id).await;
        assert_eq!((usage.cost_usd, usage.cost_estimated), (None, false));
    }

    // Once done, it is done: other prices find nothing left to price.
    assert!(store.models_without_cost().await.unwrap().is_empty());
    store.backfill_costs(&models(flat(50.0))).await.unwrap();
    assert_eq!(usage("claude").await, claude);
    assert_eq!(usage("local").await.cost_usd, None);
    drop(store);
    assert_eq!(counters(&path).await, before);
}

/// The launch that still ran at the upgrade writes its totals again. What it
/// spent before keeps its estimate, whatever the price is now.
#[tokio::test]
async fn a_launch_that_outlives_the_upgrade_keeps_its_estimate_and_prices_the_rest() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(before_the_costs(dir.path()).await)
        .await
        .unwrap();
    store.backfill_costs(&models(past())).await.unwrap();
    let write = async |report: UsageReport| {
        store
            .upsert_session_usage("codex", "l1", report)
            .await
            .unwrap();
        let usage = store.session_usage("codex").await.unwrap();
        (usage.cost_usd, usage.cost_estimated)
    };
    assert_eq!(
        write(computed(vec![spent("gpt", 2, flat(10.0))])).await,
        (Some(2.0), true),
        "nothing is new"
    );
    assert_eq!(
        write(computed(vec![spent("gpt", 3, flat(10.0))])).await,
        (Some(12.0), true)
    );
    assert_eq!(
        write(computed(vec![spent("gpt", 4, None)])).await,
        (Some(12.0), true),
        "tokens with no price leave the cost"
    );
    assert_eq!(
        write(computed(vec![spent("gpt", 5, flat(20.0))])).await,
        (Some(32.0), true)
    );
    // The agent's own cost replaces it all, the estimate included.
    assert_eq!(
        write(reported(vec![spent("gpt", 5, flat(20.0))], 6.0, Some(5))).await,
        (Some(6.0), false)
    );
}

#[tokio::test]
async fn a_first_write_with_no_price_keeps_the_estimate_of_past_usage() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(before_the_costs(dir.path()).await)
        .await
        .unwrap();
    store.backfill_costs(&models(past())).await.unwrap();
    store
        .upsert_session_usage("codex", "l1", computed(vec![spent("gpt", 3, None)]))
        .await
        .unwrap();
    let usage = store.session_usage("codex").await.unwrap();
    assert_eq!((usage.cost_usd, usage.cost_estimated), (Some(2.0), true));
}

/// Past usage has neither its models nor its cache writes. Each model has its
/// share of it, and what the prompt gained since is a cache write first.
#[tokio::test]
async fn what_a_launch_spends_after_the_upgrade_is_told_apart_by_model_and_kind() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(before_the_costs(dir.path()).await)
        .await
        .unwrap();
    store.backfill_costs(&models(past())).await.unwrap();
    let added = async |session: &str, models| {
        store
            .upsert_session_usage(session, "l1", computed(models))
            .await
            .unwrap()
            .unwrap()
            .cost_usd
    };
    // 2M of 4M are new: 1.5M of the main model and 0.5M of the helper.
    assert_eq!(
        added(
            "codex",
            vec![spent("main", 3, flat(10.0)), spent("helper", 1, flat(2.0))]
        )
        .await,
        Some(16.0)
    );
    // 1M of the prompt is new, and it is one of the 2M cache writes.
    let claude = ModelUsage {
        model: "claude-sonnet".into(),
        tokens: TokenUsage {
            input_tokens: 4_000_000,
            cached_input_tokens: 1_000_000,
            cache_write_input_tokens: 2_000_000,
            output_tokens: 500_000,
            ..TokenUsage::default()
        },
        price: past(),
    };
    assert_eq!(added("claude", vec![claude]).await, Some(100.0));
}

/// The cost that the last launch reported before the upgrade is known, so a
/// total that carries it on after the upgrade does not count it again.
#[tokio::test]
async fn a_total_carried_on_over_the_upgrade_counts_once() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(before_the_costs(dir.path()).await)
        .await
        .unwrap();
    store.backfill_costs(&models(past())).await.unwrap();
    let before = store.session_usage("claude").await.unwrap().cost_usd;
    store
        .upsert_session_usage(
            "claude",
            "l3",
            reported(vec![spent("claude-sonnet", 1, flat(1.0))], 5.0, Some(5)),
        )
        .await
        .unwrap();
    let after = store.session_usage("claude").await.unwrap().cost_usd;
    assert_eq!(after, before.map(|before| before + 1.0));
}
