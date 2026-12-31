//! The cost of a session's usage (http-api-event-stream-and-usage): how it
//! grows with each write, what a reported cost does to it, and the one cost
//! that usage from before the costs gets after an upgrade.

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
            carried_usd: None,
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

    /// Make `launch` the session's current one, as the daemon does before it
    /// starts the process.
    async fn launched(&self, launch: &str) {
        self.store
            .set_session_launch(&self.session.id, launch)
            .await
            .unwrap();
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

/// A report can come before any usage of its launch, and the launch can end
/// there. Nothing then says that the total holds the launch before, so none of
/// it is taken off. The usage says so when it arrives.
#[tokio::test]
async fn a_total_reported_before_its_usage_keeps_its_amount_until_the_usage_tells() {
    let models = |millions| vec![spent("m", millions, flat(1.0))];
    for (usage, total) in [
        // All of the 5M are the launch's own: the total started again.
        (reported(models(5), 5.0, Some(5)), 8.0),
        (computed(models(5)), 8.0),
        // 2M are, so the total holds the 3M of the first launch.
        (reported(models(2), 5.0, Some(5)), 5.0),
        (computed(models(2)), 5.0),
    ] {
        let w = World::new().await;
        w.write("first", reported(models(3), 3.0, Some(3))).await;
        let added = w.write("second", reported(Vec::new(), 5.0, Some(5))).await;
        assert_eq!((added, w.cost().await), (Some(5.0), Some(8.0)));
        w.write("second", usage.clone()).await;
        assert_eq!(w.cost().await, Some(total), "{usage:?}");
    }
}

/// The turn that a relaunch cancelled reports what it spent only after the
/// relaunch, and the relaunch can report first. A clock that went back gave
/// the relaunch the lower id.
#[tokio::test]
async fn the_late_usage_of_an_earlier_launch_counts_once() {
    let models = |millions| vec![spent("m", millions, flat(1.0))];
    for (first, second) in [("a", "b"), ("b", "a")] {
        for late in [
            reported(models(3), 3.0, Some(3)),
            // It was cut before it could report.
            computed(models(3)),
        ] {
            let w = World::new().await;
            w.launched(first).await;
            w.launched(second).await;
            let stop = w.event().await;
            w.store
                .upsert_session_usage_of_event(
                    &w.session.id,
                    second,
                    reported(models(2), 5.0, Some(5)),
                    &stop,
                )
                .await
                .unwrap();
            assert_eq!(w.cost().await, Some(5.0));
            assert_eq!(w.write(first, late.clone()).await, None, "{late:?}");
            assert_eq!(w.cost().await, Some(5.0), "{late:?}");
            w.write(second, reported(models(3), 6.0, Some(6))).await;
            assert_eq!(w.cost().await, Some(6.0), "{late:?}");
        }
        // A total that started again holds none of it.
        let w = World::new().await;
        w.launched(first).await;
        w.launched(second).await;
        w.write(second, reported(models(5), 5.0, Some(5))).await;
        let late = reported(models(3), 3.0, Some(3));
        assert_eq!(w.write(first, late).await, Some(3.0));
        assert_eq!(w.cost().await, Some(8.0));
    }
}

/// The daemon restarts on a clock that went back, so the resumed launch has
/// the lower id. Its total still holds what the launch before it spent.
#[tokio::test]
async fn a_resumed_launch_with_a_lower_id_comes_after_the_one_it_resumes() {
    let w = World::new().await;
    let models = |millions| vec![spent("m", millions, flat(1.0))];
    w.launched("b").await;
    w.write("b", reported(models(3), 3.0, Some(3))).await;
    w.launched("a").await;
    w.write("a", reported(models(2), 5.0, Some(5))).await;
    assert_eq!(w.cost().await, Some(5.0));
}

/// Claude Code saves its total where it ends in order. The second launch was
/// killed after it reported 5, so the third takes up the 3 of the first.
/// Measured on 2.1.355: 0.0026965, then 0.0029484, then 0.0029488.
#[tokio::test]
async fn a_total_holds_what_the_agent_says_it_carried_on() {
    let w = World::new().await;
    let carrying = |usd, carried_usd| UsageReport {
        models: Vec::new(),
        reported: Some(ReportedCost {
            usd,
            tokens: None,
            carried_usd,
        }),
    };
    w.write("first", carrying(3.0, None)).await;
    w.write("second", carrying(5.0, Some(3.0))).await;
    assert_eq!(w.cost().await, Some(5.0));
    w.write("third", carrying(4.0, Some(3.0))).await;
    assert_eq!(w.cost().await, Some(3.0 + 2.0 + 1.0));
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

/// What the launch `l1` of `session` spent before the costs, by model.
async fn split(store: &Store, session: &str, past: Vec<ModelUsage>) {
    let models = past
        .into_iter()
        .map(|part| (part.model, part.tokens))
        .collect();
    store
        .split_past_usage(session, "l1", &models)
        .await
        .unwrap();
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
    split(&store, "codex", vec![spent("gpt", 2, None)]).await;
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

/// The first write after the upgrade adds one token of another model, or of
/// another kind. It prices that token alone, at its own price.
#[tokio::test]
async fn the_first_write_after_the_upgrade_prices_only_the_new_tokens() {
    let of = |model: &str, input, cache_write, price| ModelUsage {
        model: model.into(),
        tokens: TokenUsage {
            input_tokens: input,
            cache_write_input_tokens: cache_write,
            ..TokenUsage::default()
        },
        price,
    };
    let million = 1_000_000;
    for (past_models, now) in [
        (
            vec![of("a", 2 * million, 0, None)],
            vec![of("a", 2 * million, 0, flat(1e6)), of("b", 1, 0, flat(1e3))],
        ),
        (
            vec![of("a", 2 * million, 2 * million, None)],
            vec![of(
                "a",
                2 * million + 1,
                2 * million,
                Some(Price {
                    input: 1e3,
                    cache_read: 1e6,
                    cache_write: 1e6,
                    output: 1e6,
                }),
            )],
        ),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(before_the_costs(dir.path()).await)
            .await
            .unwrap();
        store.backfill_costs(&models(past())).await.unwrap();
        let held = store.past_usage("codex", "l1").await.unwrap().unwrap();
        assert_eq!(held.input_tokens, 2 * million);
        split(&store, "codex", past_models).await;
        assert_eq!(store.past_usage("codex", "l1").await.unwrap(), None);
        store
            .upsert_session_usage("codex", "l1", computed(now))
            .await
            .unwrap();
        let cost = store.session_usage("codex").await.unwrap().cost_usd;
        assert!((cost.unwrap() - 2.001).abs() < 1e-9, "{cost:?}");
    }
}

/// Where nobody could tell the past usage apart, the first write is the point
/// that the prices start from: no old token gets a second price.
#[tokio::test]
async fn past_usage_that_cannot_be_told_apart_is_never_priced_again() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(before_the_costs(dir.path()).await)
        .await
        .unwrap();
    store.backfill_costs(&models(past())).await.unwrap();
    for (millions, cost) in [(3, 2.0), (4, 12.0)] {
        store
            .upsert_session_usage(
                "codex",
                "l1",
                computed(vec![spent("gpt", millions, flat(10.0))]),
            )
            .await
            .unwrap();
        let usage = store.session_usage("codex").await.unwrap();
        assert_eq!((usage.cost_usd, usage.cost_estimated), (Some(cost), true));
    }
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
