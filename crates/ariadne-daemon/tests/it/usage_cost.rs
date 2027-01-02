//! The cost of a session, a task and a goal (http-api-event-stream-and-usage):
//! a new session of each agent that has prices, the cost an agent reports
//! itself, and the one cost that usage from before the costs gets when the
//! daemon starts.
//!
//! A model's price is a power of ten apart for each kind of token, so a cost
//! says how many of each it priced.

use std::io::Write;
use std::path::Path;
use std::time::Duration;

use ariadne_api::goals::GoalDto;
use ariadne_api::sessions::SessionDto;
use ariadne_api::tasks::TaskDto;
use ariadne_api::usage::TokenUsageDto;
use ariadne_client::Client;
use ariadne_core::{SessionStatus, TaskStatus};
use ariadne_daemon::acp::AcpRuntime;
use ariadne_daemon::timeouts::Timeouts;
use ariadne_store::{AgentSession, NewSession, Store};
use serde_json::{Value, json};

use crate::common::acp::{
    StubAcpAgent, discovery_accepted, registry_home_as, script, stub_acp_agent,
};
use crate::common::daemon::Daemon;
use crate::common::{Cast, Harness, RelayCleanup, TIMEOUT, eventually, eventually_some, harness};
use crate::prices::fetched;

/// A model that costs `unit` dollars for each fresh token, and a hundredth, a
/// ten-thousandth and a millionth of it for one read from the cache, written
/// to it, and of output.
fn priced(unit: f64) -> Value {
    let million = unit * 1e6;
    json!({"cost": {"input": million, "cache_read": million / 1e2,
                    "cache_write": million / 1e4, "output": million / 1e6}})
}

fn price_document() -> String {
    json!({
        "anthropic": {"models": {
            "claude-opus-9": priced(1.0), "claude-haiku-9": priced(1000.0),
        }},
        "openai": {"models": {"gpt-one": priced(1.0), "gpt-two": priced(1000.0)}},
        "google": {"models": {"gemini-4-neon": priced(1.0), "gemini-4-ten": priced(10.0)}},
    })
    .to_string()
}

/// A harness whose agent `agent_id` is a stub that runs `scripted` and offers
/// `opus`, and whose task's column agent is pinned to `model`.
struct World {
    h: Harness,
    cast: Cast,
    stub: StubAcpAgent,
    script: Value,
    _dir: tempfile::TempDir,
}

impl World {
    async fn new(agent_id: &str, model: &str, scripted: Value) -> Self {
        Self::placed("none", agent_id, model, scripted).await
    }

    /// The same, with the agents' relays in panes of `place`.
    async fn placed(place: &str, agent_id: &str, model: &str, scripted: Value) -> Self {
        let poll = Duration::from_millis(20);
        Self::built(place, poll, agent_id, model, scripted).await
    }

    /// The same as [`Self::new`], with the transcript read each `poll`.
    async fn reading_each(poll: Duration, agent_id: &str, model: &str, scripted: Value) -> Self {
        Self::built("none", poll, agent_id, model, scripted).await
    }

    async fn built(
        place: &str,
        poll: Duration,
        agent_id: &str,
        model: &str,
        mut scripted: Value,
    ) -> Self {
        let dir = tempfile::tempdir().unwrap();
        scripted["agent_info"] = json!({"name": agent_id, "version": "1.0"});
        scripted["config_options"] = json!([{"id": "model", "name": "Model",
            "category": "model", "type": "select", "currentValue": model,
            "options": [{"value": model, "name": "Opus 9", "description": "For complex work"}]}]);
        let stub = stub_acp_agent(dir.path(), scripted.clone());
        let h = harness()
            .home(registry_home_as(&stub, agent_id))
            .session_place(place)
            .discover_agents()
            .timeouts(Timeouts {
                transcript_poll: poll,
                ..Timeouts::default()
            })
            .await;
        discovery_accepted(&h, &stub, agent_id).await;
        fetched(&h, price_document()).await;
        h.git_repo("repo");
        let cast = h.cast_pinned(&format!("{agent_id}:{model}")).await;
        let goal = h.activate(&cast.goal).await;
        h.advance(&cast.task, TaskStatus::InProgress).await;
        let task = h.store.get_task(&cast.task.id).await.unwrap();
        Self {
            h,
            cast: Cast { goal, task, ..cast },
            stub,
            script: scripted,
            _dir: dir,
        }
    }

    /// Start the develop column's agent and hand it its first prompt.
    async fn started(&self) -> AgentSession {
        let session = self
            .h
            .launcher
            .start_step_agent(&self.cast.task, self.cast.develop())
            .await
            .unwrap();
        self.prompt(&session);
        session
    }

    /// End the agent, and resume its conversation in a second one whose turn
    /// runs `prompt`.
    async fn resumed(&self, session: &AgentSession, prompt: Value) {
        self.h.launcher.kill_session(&session.id).await.unwrap();
        let mut script = self.script.clone();
        script["prompts"] = json!([prompt]);
        self.stub.reprogram(script);
        let resumed = self.started().await;
        assert_eq!(resumed.id, session.id, "the launch resumed the session");
    }

    /// Stop the daemon under a session whose relay lives on, and leave its usage
    /// as a release without costs wrote it.
    async fn stopped_before_the_costs(&self) {
        self.h.launcher.acp.detach_relays().await;
        for statement in [
            "DELETE FROM session_usage_models",
            "UPDATE session_usage SET cache_write_input_tokens = 0, cost_usd = NULL",
            "INSERT INTO usage_cost_backfill SELECT session_id, source FROM session_usage",
        ] {
            sqlx::query(statement).execute(&self.h.db).await.unwrap();
        }
    }

    /// Start the daemon after an upgrade: it gives the past usage its one cost
    /// and takes the relay over.
    async fn upgraded(&self) -> AcpRuntime {
        let prices = self.h.state.prices.clone();
        prices.backfill(&self.h.store).await;
        let runtime = AcpRuntime::with_transcripts(
            self.h.store.clone(),
            self.h.timeouts,
            self.h.transcript_homes(),
        )
        .with_prices(prices)
        .with_places(
            self.h.launcher.cfg.root.clone(),
            env!("CARGO_BIN_EXE_ariadned").into(),
            Some("none".into()),
        );
        assert_eq!(runtime.reconnect_relays().await.unwrap(), 1);
        runtime
    }

    fn prompt(&self, session: &AgentSession) {
        self.h
            .launcher
            .acp
            .send_prompt(&session.id, "Go on.".into())
            .unwrap();
    }

    async fn turns_ended(&self, session: &AgentSession, turns: usize) {
        eventually(TIMEOUT, "the turn to end", || async {
            self.stub.calls_of("session/prompt").len() == turns
                && self.h.session_status(session).await == SessionStatus::Idle
        })
        .await;
    }

    async fn usage(&self, session: &AgentSession) -> TokenUsageDto {
        let session: SessionDto = self.h.get(&format!("/v1/sessions/{}", session.id)).await;
        session.usage
    }

    /// Where Claude Code keeps the transcript of the stub's conversation.
    async fn claude_project(&self, session: &AgentSession) -> std::path::PathBuf {
        let worktree = self
            .h
            .store
            .get_session(&session.id)
            .await
            .unwrap()
            .worktree_path
            .unwrap();
        let slug: String = std::fs::canonicalize(worktree)
            .unwrap()
            .to_string_lossy()
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
            .collect();
        self.h.transcript_homes().claude.join("projects").join(slug)
    }
}

fn append(path: &Path, lines: &[Value]) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .unwrap();
    for line in lines {
        writeln!(file, "{line}").unwrap();
    }
}

/// One request of Claude Code: `usage` is its fresh input, cache reads, cache
/// writes and output.
fn request(id: &str, model: &str, usage: [u64; 4]) -> Value {
    let [fresh, read, written, output] = usage;
    json!({"type": "assistant", "message": {"id": id, "model": model, "usage": {
        "input_tokens": fresh, "cache_read_input_tokens": read,
        "cache_creation_input_tokens": written, "output_tokens": output,
    }}})
}

/// A turn that is held open until `release` exists.
fn held(release: &Path, updates: Value) -> Value {
    json!({"updates": updates, "wait_for": release.display().to_string()})
}

async fn reached(release: &Path) {
    let reached = release.with_extension("reached");
    eventually(TIMEOUT, "the turn to be held open", || async {
        reached.exists()
    })
    .await;
}

fn close_to(cost: Option<f64>, expected: f64) -> bool {
    cost.is_some_and(|cost| (cost - expected).abs() < 1e-6)
}

fn assert_cost(usage: &TokenUsageDto, expected: f64) {
    assert!(close_to(usage.cost_usd, expected), "{expected}: {usage:?}");
    assert!(!usage.cost_estimated, "{usage:?}");
}

/// Two fresh tokens, three read, four written and five of output of the main
/// model, and as many of the subagent's, which costs a thousand times more.
/// The session's own model is an alias that no transcript line names.
#[tokio::test]
async fn a_claude_session_costs_each_request_at_the_price_of_its_own_model() {
    let mut scripted = script();
    let gate = tempfile::tempdir().unwrap();
    let release = gate.path().join("release");
    scripted["prompts"] = json!([held(&release, json!([]))]);
    let w = World::new("claude-acp", "opus", scripted).await;
    let session = w.started().await;
    reached(&release).await;
    let project = w.claude_project(&session).await;
    let main = request("msg_1", "claude-opus-9", [2, 3, 4, 5]);
    append(&project.join("stub-session.jsonl"), &[main.clone(), main]);
    append(
        &project.join("stub-session/subagents/agent-a1.jsonl"),
        &[request("msg_2", "claude-haiku-9", [2, 3, 4, 5])],
    );
    std::fs::write(&release, "go").unwrap();
    w.turns_ended(&session, 1).await;

    let usage = w.usage(&session).await;
    assert_eq!(
        (usage.input_tokens, usage.cache_write_input_tokens),
        (18, 8)
    );
    assert_cost(&usage, 2.030405 * 1001.0);

    // The task and the goal hold the same cost, by agent and in total.
    let task: TaskDto = w.h.get(&format!("/v1/tasks/{}", w.cast.task.id)).await;
    let goal: GoalDto = w.h.get(&format!("/v1/goals/{}", w.cast.goal.id)).await;
    for total in [
        task.usage.total,
        task.usage.agents[0].usage,
        goal.usage.total,
        goal.usage.agents[0].usage,
    ] {
        assert_eq!(total, usage);
    }
    assert_eq!(goal.usage.orchestrator.cost_usd, None, "it spent nothing");
}

/// The report of a turn, as claude-agent-acp 0.120.1 sends it before the
/// turn's response: the cost and the tokens of the conversation.
fn cost_update(usd: f64, tokens: u64) -> Value {
    json!({"sessionUpdate": "usage_update", "used": 14, "size": 1000,
           "cost": {"amount": usd, "currency": "USD"},
           "cumulativeUsage": {"totalTokens": tokens}})
}

#[tokio::test]
async fn a_cost_that_claude_reports_replaces_the_computed_one() {
    let mut scripted = script();
    let gate = tempfile::tempdir().unwrap();
    let (first, second) = (gate.path().join("first"), gate.path().join("second"));
    let report = gate.path().join("report");
    let mut turn = held(&first, json!([]));
    turn["updates_when"] = json!({"file": report.display().to_string(),
                                  "updates": [cost_update(0.75, 14)]});
    scripted["prompts"] = json!([turn, held(&second, json!([]))]);
    let w = World::new("claude-acp", "opus", scripted).await;
    let session = w.started().await;
    reached(&first).await;
    let transcript = w.claude_project(&session).await.join("stub-session.jsonl");
    append(
        &transcript,
        &[request("msg_1", "claude-opus-9", [2, 3, 4, 5])],
    );
    eventually(TIMEOUT, "a computed cost while the turn runs", || async {
        close_to(w.usage(&session).await.cost_usd, 2.030405)
    })
    .await;

    std::fs::write(&report, "go").unwrap();
    eventually(TIMEOUT, "the reported cost", || async {
        close_to(w.usage(&session).await.cost_usd, 0.75)
    })
    .await;
    // A line of the turn that lands after the report is part of it.
    append(
        &transcript,
        &[request("msg_2", "claude-opus-9", [0, 0, 0, 9])],
    );
    std::fs::write(&first, "go").unwrap();
    w.turns_ended(&session, 1).await;
    let usage = w.usage(&session).await;
    assert_eq!(usage.output_tokens, 14);
    assert_cost(&usage, 0.75);

    // The next turn's tokens are priced on top until it reports too.
    w.prompt(&session);
    reached(&second).await;
    append(
        &transcript,
        &[request("msg_3", "claude-opus-9", [1, 0, 0, 0])],
    );
    std::fs::write(&second, "go").unwrap();
    w.turns_ended(&session, 2).await;
    assert_cost(&w.usage(&session).await, 1.75);
}

/// The rollout changes its model between two turns, and neither is the
/// model of the session.
#[tokio::test]
async fn a_codex_session_costs_at_the_price_of_the_model_its_rollout_names() {
    let mut scripted = script();
    scripted["prompts"] = json!([{"updates": []}]);
    let w = World::new("codex-acp", "gpt-pinned", scripted).await;
    let context = |model: &str| json!({"type": "turn_context", "payload": {"model": model}});
    let total = |input: u64, read: u64, written: u64, output: u64| {
        json!({"type": "event_msg", "payload": {"type": "token_count", "info": {
            "total_token_usage": {"input_tokens": input, "cached_input_tokens": read,
                "cache_write_input_tokens": written, "output_tokens": output}}}})
    };
    append(
        &w.h.transcript_homes()
            .codex
            .join("sessions/2026/12/30/rollout-2026-12-30T10-00-00-stub-session.jsonl"),
        &[
            context("gpt-one"),
            total(5, 2, 1, 3),
            total(9, 3, 4, 5),
            context("gpt-two"),
            total(18, 6, 8, 10),
        ],
    );
    let session = w.started().await;
    w.turns_ended(&session, 1).await;

    let usage = w.usage(&session).await;
    assert_eq!(
        (usage.input_tokens, usage.cache_write_input_tokens),
        (18, 8)
    );
    // 2 fresh, 3 read, 4 written and 5 of output on each model.
    assert_cost(&usage, 2.030405 * 1001.0);
}

/// Codex 0.179.0 carries its total on over a resume. The launch before spent
/// two tokens of the first model, and the resumed one three of the second,
/// which costs a thousand times more.
#[tokio::test]
async fn a_resumed_codex_session_prices_no_token_of_the_launch_before() {
    let mut scripted = script();
    scripted["stored_sessions"] = json!(["stub-session"]);
    scripted["prompts"] = json!([{"updates": []}]);
    let w = World::new("codex-acp", "gpt-pinned", scripted).await;
    let rollout =
        w.h.transcript_homes()
            .codex
            .join("sessions/2026/12/30/rollout-2026-12-30T10-00-00-stub-session.jsonl");
    let turn = |model: &str, total: u64, request: u64| {
        let usage = |input: u64| {
            json!({"input_tokens": input, "cached_input_tokens": 0,
                   "cache_write_input_tokens": 0, "output_tokens": 0})
        };
        [
            json!({"type": "turn_context", "payload": {"model": model}}),
            json!({"type": "event_msg", "payload": {"type": "token_count", "info": {
                "total_token_usage": usage(total), "last_token_usage": usage(request)}}}),
        ]
    };
    append(&rollout, &turn("gpt-one", 2, 2));
    let session = w.started().await;
    w.turns_ended(&session, 1).await;
    assert_cost(&w.usage(&session).await, 2.0);

    let gate = tempfile::tempdir().unwrap();
    let release = gate.path().join("release");
    w.resumed(&session, held(&release, json!([]))).await;
    reached(&release).await;
    append(&rollout, &turn("gpt-two", 5, 3));
    std::fs::write(&release, "go").unwrap();
    w.turns_ended(&session, 2).await;
    let usage = w.usage(&session).await;
    assert_eq!(usage.input_tokens, 5);
    assert_cost(&usage, 2.0 + 3000.0);
}

/// The first launch reports 3 dollars. The resumed one starts its total again
/// and reports 5 before any of its usage can be read: the response of the
/// prompt is what says that the total holds nothing of the first launch.
#[tokio::test]
async fn a_restarted_total_reported_before_its_usage_adds_to_the_launch_before() {
    let usage = |input: u64| json!({"inputTokens": input, "outputTokens": 0});
    let mut scripted = script();
    scripted["stored_sessions"] = json!(["stub-session"]);
    scripted["prompts"] = json!([{"updates": [cost_update(3.0, 300)], "usage": usage(300)}]);
    let w = World::new("claude-acp", "opus", scripted).await;
    let session = w.started().await;
    w.turns_ended(&session, 1).await;
    assert_cost(&w.usage(&session).await, 3.0);

    let gate = tempfile::tempdir().unwrap();
    let release = gate.path().join("release");
    let mut turn = held(&release, json!([cost_update(5.0, 500)]));
    turn["usage"] = usage(500);
    w.resumed(&session, turn).await;
    reached(&release).await;
    eventually(TIMEOUT, "the report to be stored", || async {
        close_to(w.usage(&session).await.cost_usd, 8.0)
    })
    .await;
    std::fs::write(&release, "go").unwrap();
    w.turns_ended(&session, 2).await;
    assert_cost(&w.usage(&session).await, 8.0);
}

/// The resumed launch reports 5 dollars and is killed before its turn ends.
/// Nothing says that they hold the 3 of the launch before.
#[tokio::test]
async fn a_total_of_an_interrupted_turn_with_no_usage_adds_to_the_launch_before() {
    let mut scripted = script();
    scripted["stored_sessions"] = json!(["stub-session"]);
    scripted["prompts"] = json!([{"updates": [cost_update(3.0, 300)],
        "usage": {"inputTokens": 300, "outputTokens": 0}}]);
    let w = World::new("claude-acp", "opus", scripted).await;
    let session = w.started().await;
    w.turns_ended(&session, 1).await;

    let gate = tempfile::tempdir().unwrap();
    let release = gate.path().join("release");
    w.resumed(&session, held(&release, json!([cost_update(5.0, 500)])))
        .await;
    reached(&release).await;
    eventually(TIMEOUT, "the report to be stored", || async {
        close_to(w.usage(&session).await.cost_usd, 8.0)
    })
    .await;
    w.h.launcher.kill_session(&session.id).await.unwrap();

    let usage = w.usage(&session).await;
    assert_cost(&usage, 8.0);
    let task: TaskDto = w.h.get(&format!("/v1/tasks/{}", w.cast.task.id)).await;
    let goal: GoalDto = w.h.get(&format!("/v1/goals/{}", w.cast.goal.id)).await;
    assert_eq!((task.usage.total, goal.usage.total), (usage, usage));
}

/// The line Claude Code ends its transcript with where its process ends in
/// order. A resume takes the total up from there.
fn saved(usd: f64) -> Value {
    json!({"type": "cost-state", "sessionId": "stub-session", "totalCostUSD": usd})
}

/// The resumed launch reports 5 dollars and is killed before any of its usage
/// can be read. What the conversation saved says how much of it is its own.
#[tokio::test]
async fn a_total_of_an_interrupted_turn_holds_what_the_conversation_saved() {
    for (state, cost) in [
        // The launch before ended in order.
        (vec![saved(3.0)], 5.0),
        // It was killed, and saved nothing: the total started again.
        (vec![], 8.0),
        // It was killed too, and an earlier one had saved a dollar.
        (vec![saved(1.0)], 7.0),
    ] {
        let mut scripted = script();
        scripted["stored_sessions"] = json!(["stub-session"]);
        let gate = tempfile::tempdir().unwrap();
        let (first, second) = (gate.path().join("first"), gate.path().join("second"));
        scripted["prompts"] = json!([held(&first, json!([cost_update(3.0, 300)]))]);
        let w = World::new("claude-acp", "opus", scripted).await;
        let session = w.started().await;
        reached(&first).await;
        let transcript = w.claude_project(&session).await.join("stub-session.jsonl");
        append(
            &transcript,
            &[request("msg_1", "claude-opus-9", [300, 0, 0, 0])],
        );
        std::fs::write(&first, "go").unwrap();
        w.turns_ended(&session, 1).await;
        append(&transcript, &state);

        w.resumed(&session, held(&second, json!([cost_update(5.0, 500)])))
            .await;
        reached(&second).await;
        eventually(TIMEOUT, "the report to be stored", || async {
            close_to(w.usage(&session).await.cost_usd, cost)
        })
        .await;
        w.h.launcher.kill_session(&session.id).await.unwrap();

        let usage = w.usage(&session).await;
        assert_cost(&usage, cost);
        let task: TaskDto = w.h.get(&format!("/v1/tasks/{}", w.cast.task.id)).await;
        let goal: GoalDto = w.h.get(&format!("/v1/goals/{}", w.cast.goal.id)).await;
        assert_eq!((task.usage.total, goal.usage.total), (usage, usage));
    }
}

/// The transcript of the conversation is there, and holds nothing of the
/// resumed launch. The response of the prompt then counts, and says what the
/// reported total holds.
#[tokio::test]
async fn a_resumed_launch_with_nothing_in_its_transcript_counts_its_prompt_responses() {
    // The total started again, or carries the 3 dollars on.
    for (tokens, cost) in [(500, 8.0), (200, 5.0)] {
        let mut scripted = script();
        scripted["stored_sessions"] = json!(["stub-session"]);
        let gate = tempfile::tempdir().unwrap();
        let (first, second) = (gate.path().join("first"), gate.path().join("second"));
        scripted["prompts"] = json!([held(&first, json!([cost_update(3.0, 300)]))]);
        let w = World::new("claude-acp", "opus", scripted).await;
        let session = w.started().await;
        reached(&first).await;
        let transcript = w.claude_project(&session).await.join("stub-session.jsonl");
        append(
            &transcript,
            &[request("msg_1", "claude-opus-9", [300, 0, 0, 0])],
        );
        std::fs::write(&first, "go").unwrap();
        w.turns_ended(&session, 1).await;
        assert_cost(&w.usage(&session).await, 3.0);
        if cost == 5.0 {
            append(&transcript, &[saved(3.0)]);
        }

        let mut turn = held(&second, json!([cost_update(5.0, 500)]));
        turn["usage"] = json!({"inputTokens": tokens, "outputTokens": 0});
        w.resumed(&session, turn).await;
        reached(&second).await;
        std::fs::write(&second, "go").unwrap();
        w.turns_ended(&session, 2).await;
        let usage = w.usage(&session).await;
        assert_eq!(usage.input_tokens, 300 + tokens);
        assert_cost(&usage, cost);
    }
}

/// The two prompt responses that `agy acp` 1.6.5 gave to two short prompts of
/// one session on 2026-12-30. Its `thoughtTokens` are part of the output:
/// `totalTokens` holds them once.
#[tokio::test]
async fn an_antigravity_session_costs_its_responses_at_the_price_of_its_model() {
    let mut scripted = script();
    scripted["prompts"] = json!([
        {"updates": [], "usage": {"inputTokens": 12779, "outputTokens": 28,
            "cachedReadTokens": 0, "cachedWriteTokens": 0, "thoughtTokens": 26,
            "totalTokens": 12807}},
        {"updates": [], "usage": {"inputTokens": 2298, "outputTokens": 20,
            "cachedReadTokens": 10586, "cachedWriteTokens": 0, "thoughtTokens": 18,
            "totalTokens": 12904}},
    ]);
    let w = World::new("antigravity-acp", "gemini-4-neon", scripted).await;
    let session = w.started().await;
    w.turns_ended(&session, 1).await;
    assert_cost(&w.usage(&session).await, 12779.000028);

    w.prompt(&session);
    w.turns_ended(&session, 2).await;
    let usage = w.usage(&session).await;
    assert_eq!(usage.input_tokens + usage.output_tokens, 12807 + 12904);
    assert_cost(&usage, 12779.0 + 2298.0 + 105.86 + 0.000048);
}

/// One model request as an Antigravity transcript writes it: `input` is the
/// fresh tokens alone, and the model name ends with the effort.
fn planner_response(step: u64, input: u64, read: u64, output: u64) -> Value {
    json!({"step_index": step, "source": "MODEL", "type": "PLANNER_RESPONSE", "status": "DONE",
           "model": "gemini-4-neon-high", "input_tokens": input, "cache_read_tokens": read,
           "output_tokens": output})
}

/// The prompt of a turn as an Antigravity transcript writes it. All of them
/// have one time, as prompts of the same second do.
fn user_input(step: u64) -> Value {
    json!({"step_index": step, "type": "USER_INPUT", "status": "DONE",
           "created_at": "2026-12-30T10:00:00Z"})
}

/// The prompt response of a turn that spent `input` fresh tokens.
fn antigravity_usage(input: u64, read: u64, output: u64) -> Value {
    json!({"inputTokens": input, "cachedReadTokens": read, "cachedWriteTokens": 0,
           "outputTokens": output})
}

/// The stub session's transcript, where Antigravity writes it.
fn antigravity_transcript(h: &Harness) -> std::path::PathBuf {
    h.transcript_homes()
        .antigravity
        .join("brain/stub-session/.system_generated/logs/transcript.jsonl")
}

#[tokio::test]
async fn an_antigravity_session_shows_its_tokens_and_cost_while_its_turn_runs() {
    let gate = tempfile::tempdir().unwrap();
    let release = gate.path().join("release");
    let mut scripted = script();
    let mut turn = held(&release, json!([]));
    turn["usage"] = antigravity_usage(3000, 40000, 30);
    scripted["prompts"] = json!([turn]);
    // The session's own model has no price: only the transcript's model can
    // give the running turn its cost.
    let w = World::new("antigravity-acp", "gemini-unlisted", scripted).await;
    let session = w.started().await;
    reached(&release).await;
    let path = antigravity_transcript(&w.h);

    append(&path, &[user_input(0), planner_response(1, 1000, 0, 10)]);
    eventually(TIMEOUT, "the first request", || async {
        w.usage(&session).await.input_tokens == 1000
    })
    .await;
    assert_cost(&w.usage(&session).await, 1000.00001);

    append(&path, &[planner_response(2, 2000, 40000, 20)]);
    eventually(TIMEOUT, "the second request", || async {
        w.usage(&session).await.input_tokens == 43000
    })
    .await;
    let running = w.usage(&session).await;
    assert_eq!(
        (running.cached_input_tokens, running.output_tokens),
        (40000, 30)
    );
    assert_cost(&running, 3000.0 + 400.0 + 0.00003);
    assert_eq!(w.h.session_status(&session).await, SessionStatus::Running);

    std::fs::write(&release, "go").unwrap();
    w.turns_ended(&session, 1).await;
    assert_eq!(w.usage(&session).await, running);
}

/// A request of `gemini-4-ten`, which costs ten times the session's model.
fn planner_response_of_ten(step: u64, input: u64) -> Value {
    let mut line = planner_response(step, input, 0, 0);
    line["model"] = json!("gemini-4-ten-high");
    line
}

/// A session whose two turns are each held until the test releases them.
async fn two_held_turns(
    gate: &Path,
    inputs: [u64; 2],
) -> (World, AgentSession, [std::path::PathBuf; 2]) {
    let releases = ["first", "second"].map(|name| gate.join(name));
    let mut scripted = script();
    let mut turns = releases.clone().map(|release| held(&release, json!([])));
    for (turn, input) in turns.iter_mut().zip(inputs) {
        turn["usage"] = antigravity_usage(input, 0, 0);
    }
    scripted["prompts"] = json!(turns);
    let w = World::new("antigravity-acp", "gemini-4-neon", scripted).await;
    let session = w.started().await;
    reached(&releases[0]).await;
    (w, session, releases)
}

async fn spent_input(w: &World, session: &AgentSession, input: u64) {
    eventually(TIMEOUT, "the input to be stored", || async {
        w.usage(session).await.input_tokens == input
    })
    .await;
}

/// The last line of the first turn is written after its response: the turn
/// ends with the response's figures, and the line then takes its own model's
/// price, with no next turn.
#[tokio::test]
async fn an_antigravity_line_written_after_its_turn_takes_its_models_price() {
    let gate = tempfile::tempdir().unwrap();
    let (w, session, [first, _]) = two_held_turns(gate.path(), [3000, 0]).await;
    let path = antigravity_transcript(&w.h);
    append(&path, &[user_input(0), planner_response(1, 1000, 0, 0)]);
    std::fs::write(&first, "go").unwrap();
    w.turns_ended(&session, 1).await;
    let ended = w.usage(&session).await;
    assert_eq!(ended.input_tokens, 3000);
    assert_cost(&ended, 3000.0);

    append(&path, &[planner_response_of_ten(2, 2000)]);

    eventually(TIMEOUT, "the late line's price", || async {
        close_to(w.usage(&session).await.cost_usd, 1000.0 + 20000.0)
    })
    .await;
    assert_eq!(w.usage(&session).await.input_tokens, 3000);
}

/// The agent ends before the daemon reads the last line again.
#[tokio::test]
async fn an_antigravity_launch_reads_its_late_line_when_it_ends() {
    let gate = tempfile::tempdir().unwrap();
    let release = gate.path().join("release");
    let mut scripted = script();
    let mut turn = held(&release, json!([]));
    turn["usage"] = antigravity_usage(2000, 0, 0);
    scripted["prompts"] = json!([turn]);
    let w = World::reading_each(
        Duration::from_secs(3600),
        "antigravity-acp",
        "gemini-4-neon",
        scripted,
    )
    .await;
    let session = w.started().await;
    reached(&release).await;
    let path = antigravity_transcript(&w.h);
    append(&path, &[user_input(0)]);
    std::fs::write(&release, "go").unwrap();
    w.turns_ended(&session, 1).await;
    append(&path, &[planner_response_of_ten(1, 2000)]);

    w.h.launcher.acp.kill_and_wait(&session.id).await;

    assert_cost(&w.usage(&session).await, 20000.0);
}

#[tokio::test]
async fn an_antigravity_line_of_an_earlier_turn_leaves_the_running_turn_its_requests() {
    let gate = tempfile::tempdir().unwrap();
    let (w, session, [first, second]) = two_held_turns(gate.path(), [3000, 500]).await;
    let path = antigravity_transcript(&w.h);
    append(&path, &[user_input(0), planner_response(1, 1000, 0, 0)]);
    std::fs::write(&first, "go").unwrap();
    w.turns_ended(&session, 1).await;

    w.prompt(&session);
    reached(&second).await;
    append(&path, &[user_input(3), planner_response(4, 500, 0, 0)]);
    spent_input(&w, &session, 3500).await;

    append(&path, &[planner_response_of_ten(2, 2000)]);
    eventually(TIMEOUT, "the late line's price", || async {
        close_to(w.usage(&session).await.cost_usd, 1500.0 + 20000.0)
    })
    .await;
    assert_eq!(w.usage(&session).await.input_tokens, 3500);
    std::fs::write(&second, "go").unwrap();
    w.turns_ended(&session, 2).await;
    let usage = w.usage(&session).await;
    assert_eq!(usage.input_tokens, 3500);
    assert_cost(&usage, 1500.0 + 20000.0);
}

#[tokio::test]
async fn an_antigravity_transcript_that_appears_after_a_turn_keeps_prompts_of_one_second_apart() {
    let gate = tempfile::tempdir().unwrap();
    let (w, session, [first, second]) = two_held_turns(gate.path(), [1000, 500]).await;
    std::fs::write(&first, "go").unwrap();
    w.turns_ended(&session, 1).await;

    w.prompt(&session);
    reached(&second).await;
    append(
        &antigravity_transcript(&w.h),
        &[
            user_input(0),
            planner_response(1, 1000, 0, 0),
            user_input(2),
            planner_response(3, 500, 0, 0),
        ],
    );

    spent_input(&w, &session, 1500).await;
    assert_eq!(w.h.session_status(&session).await, SessionStatus::Running);
    assert_cost(&w.usage(&session).await, 1500.0);
    std::fs::write(&second, "go").unwrap();
    w.turns_ended(&session, 2).await;
    assert_eq!(w.usage(&session).await.input_tokens, 1500);
}

#[tokio::test]
async fn an_antigravity_transcript_that_appears_between_turns_counts_once() {
    let gate = tempfile::tempdir().unwrap();
    let (w, session, [first, second]) = two_held_turns(gate.path(), [1000, 500]).await;
    std::fs::write(&first, "go").unwrap();
    w.turns_ended(&session, 1).await;

    append(
        &antigravity_transcript(&w.h),
        &[user_input(0), planner_response_of_ten(1, 1000)],
    );

    eventually(TIMEOUT, "the line's price", || async {
        close_to(w.usage(&session).await.cost_usd, 10000.0)
    })
    .await;
    assert_eq!(w.usage(&session).await.input_tokens, 1000);
    w.prompt(&session);
    reached(&second).await;
    std::fs::write(&second, "go").unwrap();
    w.turns_ended(&session, 2).await;
    assert_eq!(w.usage(&session).await.input_tokens, 1500);
}

#[tokio::test]
async fn an_antigravity_launch_finds_its_transcript_when_it_ends() {
    let mut scripted = script();
    scripted["prompts"] = json!([{"updates": [], "usage": antigravity_usage(2000, 0, 0)}]);
    let w = World::reading_each(
        Duration::from_secs(3600),
        "antigravity-acp",
        "gemini-4-neon",
        scripted,
    )
    .await;
    let session = w.started().await;
    w.turns_ended(&session, 1).await;
    append(
        &antigravity_transcript(&w.h),
        &[user_input(0), planner_response_of_ten(1, 2000)],
    );

    w.h.launcher.acp.kill_and_wait(&session.id).await;

    assert_cost(&w.usage(&session).await, 20000.0);
}

/// The first launch leaves no transcript. It is written once the second
/// launch runs, before that launch's prompt is.
#[tokio::test]
async fn a_resumed_antigravity_session_skips_a_late_earlier_prompt_of_the_same_second() {
    let mut scripted = script();
    scripted["stored_sessions"] = json!(["stub-session"]);
    scripted["prompts"] = json!([{"updates": [], "usage": antigravity_usage(1000, 0, 0)}]);
    let w = World::new("antigravity-acp", "gemini-4-neon", scripted).await;
    let session = w.started().await;
    w.turns_ended(&session, 1).await;

    let release = w._dir.path().join("release");
    let mut turn = held(&release, json!([]));
    turn["usage"] = antigravity_usage(200, 0, 0);
    w.resumed(&session, turn).await;
    reached(&release).await;
    let path = antigravity_transcript(&w.h);
    append(
        &path,
        &[
            user_input(0),
            planner_response(1, 1000, 0, 0),
            user_input(2),
            planner_response(3, 200, 0, 0),
        ],
    );

    spent_input(&w, &session, 1200).await;
    assert_cost(&w.usage(&session).await, 1200.0);
    std::fs::write(&release, "go").unwrap();
    w.turns_ended(&session, 2).await;
    assert_eq!(w.usage(&session).await.input_tokens, 1200);
}

/// The first turn's prompt never gets a line, so the second turn's line
/// reads as the first prompt's: its request adds nothing to the ended turn's
/// figure until the turn's own response does.
#[tokio::test]
async fn an_antigravity_prompt_with_no_line_delays_the_tokens_of_the_next_turn() {
    let gate = tempfile::tempdir().unwrap();
    let (w, session, [first, second]) = two_held_turns(gate.path(), [1000, 500]).await;
    std::fs::write(&first, "go").unwrap();
    w.turns_ended(&session, 1).await;

    w.prompt(&session);
    reached(&second).await;
    append(
        &antigravity_transcript(&w.h),
        &[user_input(0), planner_response_of_ten(1, 500)],
    );

    // The line is read: its 500 tokens take their model's price.
    eventually(TIMEOUT, "the line's price", || async {
        close_to(w.usage(&session).await.cost_usd, 5000.0 + 500.0)
    })
    .await;
    assert_eq!(w.usage(&session).await.input_tokens, 1000);
    std::fs::write(&second, "go").unwrap();
    w.turns_ended(&session, 2).await;
    let usage = w.usage(&session).await;
    assert_eq!(usage.input_tokens, 1500);
    assert_cost(&usage, 5000.0 + 1000.0);
}

#[tokio::test]
async fn an_antigravity_request_above_the_ended_turns_raises_the_figure_after_a_prompt_with_no_line()
 {
    let gate = tempfile::tempdir().unwrap();
    let (w, session, [first, second]) = two_held_turns(gate.path(), [1000, 1500]).await;
    std::fs::write(&first, "go").unwrap();
    w.turns_ended(&session, 1).await;

    w.prompt(&session);
    reached(&second).await;
    append(
        &antigravity_transcript(&w.h),
        &[user_input(0), planner_response(1, 1500, 0, 0)],
    );

    spent_input(&w, &session, 1500).await;
    assert_eq!(w.h.session_status(&session).await, SessionStatus::Running);
    std::fs::write(&second, "go").unwrap();
    w.turns_ended(&session, 2).await;
    assert_eq!(w.usage(&session).await.input_tokens, 2500);
}

/// The same across a resume: the resumed launch's one line reads as the
/// earlier launch's, so the launch keeps the figures of its response.
#[tokio::test]
async fn a_resumed_antigravity_launch_after_a_prompt_with_no_line_keeps_its_response_figures() {
    let mut scripted = script();
    scripted["stored_sessions"] = json!(["stub-session"]);
    scripted["prompts"] = json!([{"updates": [], "usage": antigravity_usage(1000, 0, 0)}]);
    let w = World::new("antigravity-acp", "gemini-4-neon", scripted).await;
    let session = w.started().await;
    w.turns_ended(&session, 1).await;

    let release = w._dir.path().join("release");
    let mut turn = held(&release, json!([]));
    turn["usage"] = antigravity_usage(200, 0, 0);
    w.resumed(&session, turn).await;
    reached(&release).await;
    append(
        &antigravity_transcript(&w.h),
        &[user_input(0), planner_response_of_ten(1, 200)],
    );
    std::fs::write(&release, "go").unwrap();
    w.turns_ended(&session, 2).await;

    let usage = w.usage(&session).await;
    assert_eq!(usage.input_tokens, 1200);
    assert_cost(&usage, 1200.0);
}

/// The first launch's one line is written after the second launch began.
#[tokio::test]
async fn a_resumed_antigravity_session_counts_only_the_requests_it_adds() {
    let mut scripted = script();
    scripted["stored_sessions"] = json!(["stub-session"]);
    scripted["prompts"] = json!([{"updates": [], "usage": antigravity_usage(1000, 0, 0)}]);
    let w = World::new("antigravity-acp", "gemini-4-neon", scripted).await;
    let path = antigravity_transcript(&w.h);
    append(&path, &[user_input(0)]);
    let session = w.started().await;
    w.turns_ended(&session, 1).await;

    let release = w._dir.path().join("release");
    let mut turn = held(&release, json!([]));
    turn["usage"] = antigravity_usage(200, 0, 0);
    w.resumed(&session, turn).await;
    reached(&release).await;
    append(
        &path,
        &[
            planner_response(1, 1000, 0, 0),
            user_input(2),
            planner_response(3, 200, 0, 0),
        ],
    );

    spent_input(&w, &session, 1200).await;
    assert_cost(&w.usage(&session).await, 1200.0);
    std::fs::write(&release, "go").unwrap();
    w.turns_ended(&session, 2).await;
    assert_eq!(w.usage(&session).await.input_tokens, 1200);
}

#[tokio::test]
async fn an_antigravity_transcript_with_no_usage_keeps_the_prompt_responses_figures() {
    let mut scripted = script();
    scripted["prompts"] = json!([{"updates": [], "usage": antigravity_usage(1000, 500, 7)}]);
    let w = World::new("antigravity-acp", "gemini-4-neon", scripted).await;
    append(
        &antigravity_transcript(&w.h),
        &[json!({"step_index": 0, "type": "USER_INPUT", "status": "DONE"})],
    );
    let session = w.started().await;
    w.turns_ended(&session, 1).await;

    let usage = w.usage(&session).await;
    assert_eq!(
        (
            usage.input_tokens,
            usage.cached_input_tokens,
            usage.output_tokens
        ),
        (1500, 500, 7)
    );
    assert_cost(&usage, 1000.0 + 5.0 + 0.000007);
}

#[tokio::test]
async fn a_session_whose_model_has_no_price_has_an_empty_cost() {
    let mut scripted = script();
    scripted["prompts"] = json!([{"updates": [], "usage": {"inputTokens": 10, "outputTokens": 5}}]);
    let w = World::new("antigravity-acp", "gemini-unlisted", scripted).await;
    let session = w.started().await;
    w.turns_ended(&session, 1).await;

    let answer: Value = w.h.get(&format!("/v1/sessions/{}", session.id)).await;
    assert_eq!(
        answer["usage"],
        json!({"input_tokens": 10, "cached_input_tokens": 0, "cache_write_input_tokens": 0,
               "output_tokens": 5, "cost_usd": null, "cost_estimated": false})
    );
}

/// A session of `model` that spent a hundred thousand fresh tokens before the
/// daemon kept costs, as an upgrade leaves it.
async fn past_session(store: &Store, db: &sqlx::SqlitePool, model: &str) -> String {
    let session = store
        .create_session(NewSession {
            goal_id: None,
            task_id: None,
            seat: None,
            task_agent_id: None,
            model: model.into(),
            effort: None,
            worktree_path: None,
            pull_request_id: None,
        })
        .await
        .unwrap();
    spent_before_the_costs(db, &session.id).await;
    session.id
}

async fn spent_before_the_costs(db: &sqlx::SqlitePool, session_id: &str) {
    for statement in [
        "INSERT INTO session_usage (session_id, source, input_tokens, cached_input_tokens,
                                    output_tokens, updated_at)
         VALUES (?, 'launch', 100000, 0, 0, '2026-01-01')",
        "INSERT INTO usage_cost_backfill (session_id, source) VALUES (?, 'launch')",
    ] {
        sqlx::query(statement)
            .bind(session_id)
            .execute(db)
            .await
            .unwrap();
    }
}

/// The agent's session has past usage and spends more after the upgrade. Its
/// task and its goal hold both, and say that a part is an estimate.
#[tokio::test]
async fn a_task_and_a_goal_that_hold_past_usage_have_an_estimated_cost() {
    let mut scripted = script();
    scripted["prompts"] = json!([{"updates": [], "usage": {"inputTokens": 7, "outputTokens": 0}}]);
    let w = World::new("antigravity-acp", "gemini-4-neon", scripted).await;
    let session = w.started().await;
    w.turns_ended(&session, 1).await;
    assert_cost(&w.usage(&session).await, 7.0);

    spent_before_the_costs(&w.h.db, &session.id).await;
    w.h.state.prices.backfill(&w.h.store).await;

    let task: TaskDto = w.h.get(&format!("/v1/tasks/{}", w.cast.task.id)).await;
    let goal: GoalDto = w.h.get(&format!("/v1/goals/{}", w.cast.goal.id)).await;
    for total in [
        w.usage(&session).await,
        task.usage.total,
        task.usage.agents[0].usage,
        goal.usage.total,
        goal.usage.agents[0].usage,
    ] {
        assert_eq!(total.cost_usd, Some(100007.0));
        assert!(total.cost_estimated, "{total:?}");
    }
    assert!(!goal.usage.orchestrator.cost_estimated);
}

#[tokio::test]
async fn past_usage_takes_the_price_of_what_the_alias_of_its_session_runs() {
    let w = World::new("claude-acp", "opus", script()).await;
    let past = past_session(&w.h.store, &w.h.db, "claude-acp:opus").await;

    w.h.state.prices.backfill(&w.h.store).await;

    let usage = w.h.store.session_usage(&past).await.unwrap();
    assert_eq!(usage.cost_usd, Some(100000.0));
    assert!(usage.cost_estimated);
}

/// An alias names no model while its agent does not answer. The one backfill
/// then settles its usage with no cost, and a later start changes nothing.
#[tokio::test]
async fn the_first_start_settles_all_past_usage_when_an_agent_does_not_answer() {
    let w = World::new("claude-acp", "opus", script()).await;
    let alias = past_session(&w.h.store, &w.h.db, "claude-acp:opus").await;
    let codex = past_session(&w.h.store, &w.h.db, "codex-acp:gpt-one").await;
    let cost = async |id: &str| w.h.store.session_usage(id).await.unwrap().cost_usd;
    let mut silent = w.script.clone();
    silent["protocol_version"] = json!(99);
    w.stub.reprogram(silent);
    w.h.launcher.registry.refresh().await;

    w.h.state.prices.backfill(&w.h.store).await;
    assert_eq!(cost(&codex).await, Some(100000.0));
    assert_eq!(cost(&alias).await, None);

    w.stub.reprogram(w.script.clone());
    discovery_accepted(&w.h, &w.stub, "claude-acp").await;
    w.h.state.prices.backfill(&w.h.store).await;
    assert_eq!(cost(&alias).await, None);
}

/// 100 tokens of the main model, 99 of them cache writes, are the past usage of
/// a launch that lives on. The one token of the subagent's model, which costs a
/// thousand times more, is all that gets a price after the upgrade.
#[tokio::test]
async fn a_launch_that_outlives_the_upgrade_pays_for_its_new_requests_alone() {
    let mut scripted = script();
    let gate = tempfile::tempdir().unwrap();
    let release = gate.path().join("release");
    scripted["relay_parent"] = json!(true);
    scripted["stored_sessions"] = json!(["stub-session"]);
    scripted["prompts"] = json!([held(&release, json!([]))]);
    let w = World::placed("tmux", "claude-acp", "opus", scripted).await;
    let _cleanup = RelayCleanup(w.h.launcher.cfg.root.clone());
    let session = w.started().await;
    reached(&release).await;
    let project = w.claude_project(&session).await;
    append(
        &project.join("stub-session.jsonl"),
        &[request("msg_1", "claude-opus-9", [1, 0, 99, 0])],
    );
    eventually(TIMEOUT, "the usage before the upgrade", || async {
        w.usage(&session).await.input_tokens == 100
    })
    .await;

    w.stopped_before_the_costs().await;
    append(
        &project.join("stub-session/subagents/agent-a1.jsonl"),
        &[request("msg_2", "claude-haiku-9", [1, 0, 0, 0])],
    );
    std::fs::write(&release, "go").unwrap();
    let runtime = w.upgraded().await;
    w.turns_ended(&session, 1).await;
    let usage = w.usage(&session).await;
    assert_eq!(
        (usage.input_tokens, usage.cache_write_input_tokens),
        (101, 99)
    );
    // The estimate has the 100 tokens as fresh ones of the session's model.
    assert!(close_to(usage.cost_usd, 100.0 + 1000.0), "{usage:?}");
    assert!(usage.cost_estimated);
    runtime.kill_and_wait(&session.id).await;
}

/// The same for an agent with no transcript: the responses that the relay kept
/// say what the past usage was. The old daemon can stop between the usage of a
/// response and the mark that it is done with it: the new one then takes the
/// response again.
#[tokio::test]
async fn an_antigravity_launch_that_outlives_the_upgrade_pays_for_its_new_turn_alone() {
    for processed in [true, false] {
        let mut scripted = script();
        scripted["relay_parent"] = json!(true);
        scripted["stored_sessions"] = json!(["stub-session"]);
        let gate = tempfile::tempdir().unwrap();
        let release = gate.path().join("release");
        let mut first = held(&release, json!([]));
        first["usage"] = json!({"inputTokens": 10, "outputTokens": 0, "cachedWriteTokens": 5});
        scripted["prompts"] = json!([
            first,
            {"updates": [], "usage": {"inputTokens": 3, "outputTokens": 0}},
        ]);
        let w = World::placed("tmux", "antigravity-acp", "gemini-4-neon", scripted).await;
        let _cleanup = RelayCleanup(w.h.launcher.cfg.root.clone());
        let session = w.started().await;
        reached(&release).await;
        // The daemon keeps the turn here until it is done with the response.
        let turn = w.h.launcher.cfg.root.join("relays");
        let turn = turn.join(format!("{}.turn.json", session.id));
        let kept = std::fs::read(&turn).unwrap();
        std::fs::write(&release, "go").unwrap();
        w.turns_ended(&session, 1).await;
        eventually(TIMEOUT, "the response to be done with", || async {
            responses(&w, "processed = 1").await == 1
        })
        .await;

        w.stopped_before_the_costs().await;
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "UPDATE relay_outputs SET processed = ? WHERE {PROMPT_RESPONSE}"
        )))
        .bind(processed)
        .execute(&w.h.db)
        .await
        .unwrap();
        if !processed {
            std::fs::write(&turn, kept).unwrap();
        }
        let runtime = w.upgraded().await;
        runtime.send_prompt(&session.id, "Go on.".into()).unwrap();
        w.turns_ended(&session, 2).await;
        eventually(TIMEOUT, "the usage of both turns", || async {
            w.usage(&session).await.input_tokens == 18
        })
        .await;
        let usage = w.usage(&session).await;
        assert!(
            close_to(usage.cost_usd, 15.0 + 3.0),
            "{processed}: {usage:?}"
        );
        assert!(usage.cost_estimated);
        runtime.kill_and_wait(&session.id).await;
    }
}

/// A daemon takes over a relayed launch whose first line is still partly
/// missing: the ended turn keeps the figures of its response.
#[tokio::test]
async fn a_reconnected_antigravity_launch_keeps_the_figures_of_its_ended_turns() {
    let gate = tempfile::tempdir().unwrap();
    let release = gate.path().join("release");
    let mut scripted = script();
    scripted["relay_parent"] = json!(true);
    scripted["stored_sessions"] = json!(["stub-session"]);
    let mut turn = held(&release, json!([]));
    turn["usage"] = antigravity_usage(200, 0, 0);
    scripted["prompts"] = json!([
        {"updates": [], "usage": antigravity_usage(1000, 0, 0)},
        turn,
    ]);
    let w = World::placed("tmux", "antigravity-acp", "gemini-4-neon", scripted).await;
    let _cleanup = RelayCleanup(w.h.launcher.cfg.root.clone());
    let path = antigravity_transcript(&w.h);
    append(&path, &[user_input(0), planner_response(1, 500, 0, 0)]);
    let session = w.started().await;
    w.turns_ended(&session, 1).await;
    eventually(TIMEOUT, "the response to be done with", || async {
        responses(&w, "processed = 1").await == 1
    })
    .await;

    w.h.launcher.acp.detach_relays().await;
    let runtime = w.upgraded().await;
    runtime.send_prompt(&session.id, "Go on.".into()).unwrap();
    reached(&release).await;
    append(&path, &[user_input(2), planner_response(3, 200, 0, 0)]);

    spent_input(&w, &session, 1200).await;
    assert_cost(&w.usage(&session).await, 1200.0);
    std::fs::write(&release, "go").unwrap();
    w.turns_ended(&session, 2).await;
    assert_eq!(w.usage(&session).await.input_tokens, 1200);
    runtime.kill_and_wait(&session.id).await;
}

const PROMPT_RESPONSE: &str = "frame LIKE '%stopReason%'";

/// How many of the prompt responses that the relay kept are `such`.
async fn responses(w: &World, such: &str) -> i64 {
    sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT COUNT(*) FROM relay_outputs WHERE {PROMPT_RESPONSE} AND {such}"
    )))
    .fetch_one(&w.h.db)
    .await
    .unwrap()
}

/// The binary itself, on a home that a release without costs left behind.
#[tokio::test]
async fn the_daemon_gives_past_usage_its_cost_when_it_starts() {
    let home = tempfile::tempdir().unwrap();
    let path = home.path().join("ariadne.db");
    let store = Store::open(&path).await.unwrap();
    let db = sqlx::SqlitePool::connect(&format!("sqlite://{}", path.display()))
        .await
        .unwrap();
    let past = past_session(&store, &db, "codex-acp:gpt-5.5").await;
    db.close().await;
    store.close().await;

    let _daemon = Daemon::spawn(home.path(), &[]);
    let client = Client::unix(home.path().join("ariadne.sock"));
    let session: SessionDto = eventually_some(TIMEOUT, "the daemon to answer", || async {
        client.get_json(&format!("/v1/sessions/{past}")).await.ok()
    })
    .await;

    // The shipped snapshot has gpt-5.5 at 5 dollars a million.
    assert_eq!(session.usage.cost_usd, Some(0.5));
    assert!(session.usage.cost_estimated);
}

/// `tree_usage` of a task is its own usage and the usage of each subtask
/// below it, each counted once. `usage` stays its own
/// (http-api-event-stream-and-usage, "Usage of a task with its subtasks").
#[tokio::test]
async fn a_tree_counts_each_subtask_once() {
    use crate::subtasks::{fanned, subtask};
    use crate::workflow_steps::session_at;

    let h = harness().scheduler().await;
    let (task, plan) = fanned(&h).await;
    let first = subtask(&h, &task, &plan, "Write the store").await;
    let second = subtask(&h, &task, &plan, "Write the route").await;
    h.complete_step(&task, &plan, "Two subtasks are planned.")
        .await;
    let mut sessions = vec![(plan.id.clone(), 100)];
    for (item, input_tokens) in [(&first, 20), (&second, 3)] {
        let build = session_at(&h, item, "build").await;
        sessions.push((build.id, input_tokens));
    }
    for (session, input_tokens) in &sessions {
        h.store
            .upsert_session_usage(
                session,
                "/transcript.jsonl",
                ariadne_core::TokenUsage {
                    input_tokens: *input_tokens,
                    output_tokens: 1,
                    ..ariadne_core::TokenUsage::default()
                },
            )
            .await
            .unwrap();
    }

    let parent: TaskDto = h.get(&format!("/v1/tasks/{}", task.id)).await;
    assert_eq!(parent.usage.total.input_tokens, 100);
    assert_eq!(parent.tree_usage.input_tokens, 123);
    assert_eq!(parent.tree_usage.output_tokens, 3);
    let child: TaskDto = h.get(&format!("/v1/tasks/{}", first.id)).await;
    assert_eq!(child.tree_usage.input_tokens, 20);
    assert_eq!(child.tree_usage, child.usage.total);

    let page: Value = h.get(&format!("/v1/tasks?tree={}", task.id)).await;
    let row = page["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["id"] == task.id.as_str())
        .expect("the row of the parent");
    assert_eq!(row["tree_usage"]["input_tokens"], 123);
}

/// The usage that the worker of a far subtask reports counts once in the tree
/// of its parent (hosts, "Usage of far subtasks").
#[tokio::test]
async fn a_far_subtask_counts_once_in_its_tree() {
    let t = crate::far_subtasks::tree().await;
    let made = t.far_subtask("Write the index").await;
    t.pass().await;
    let (_, build) = t.on_far(&made.id, "build").await;
    for (h, session, input_tokens) in [(&t.p.local, &t.plan, 100), (&t.p.far, &build, 20)] {
        h.store
            .upsert_session_usage(
                &session.id,
                "/transcript.jsonl",
                ariadne_core::TokenUsage {
                    input_tokens,
                    output_tokens: 1,
                    ..ariadne_core::TokenUsage::default()
                },
            )
            .await
            .unwrap();
    }
    // The next report of the worker has the usage.
    let copy = t.p.far.store.get_task(&made.id).await.unwrap();
    t.p.far
        .complete_step(&copy, &build, "The index is built.")
        .await;
    eventually(TIMEOUT, "the usage of the far subtask here", async || {
        let far: TaskDto = t.p.local.get(&format!("/v1/tasks/{}", made.id)).await;
        far.tree_usage.input_tokens == 20
    })
    .await;
    let parent: TaskDto = t.p.local.get(&format!("/v1/tasks/{}", t.parent.id)).await;
    assert_eq!(parent.usage.total.input_tokens, 100);
    assert_eq!(parent.tree_usage.input_tokens, 120);
    let rows: Value =
        t.p.local
            .get(&format!("/v1/tasks?tree={}", t.parent.id))
            .await;
    let rows = rows["tasks"].as_array().unwrap();
    let row = rows.iter().find(|row| row["id"] == t.parent.id.as_str());
    assert_eq!(row.unwrap()["tree_usage"]["input_tokens"], 120);
}
