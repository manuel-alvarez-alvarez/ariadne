//! Where the seat text and the skill index reach an agent
//! (prompts-and-simplified-technical-english).
//!
//! The MCP server's instructions carry both for every seat. No adapter is
//! proven to keep those instructions in its real system prompt through a
//! compaction, so an agent that takes no system prompt gets the seat text and
//! the skill index ahead of the first turn of a launch, and again ahead of
//! the first turn after a model switch. Every other turn is its own text
//! alone.
//!
//! An agent that advertises `sessionCapabilities.systemPrompt` gets them as
//! the `systemPrompt` of `session/new`, `session/resume` and `session/load`
//! instead, and no turn carries them. A relaunched session of another agent
//! gets them again in its first turn.
//!
//! The agents are the harness's stub, registered as its own `stub`, and
//! under `claude-acp` too: Claude takes the same path as every other agent.

use crate::common;

use axum::http::StatusCode;
use serde_json::json;

use ariadne_core::{SessionStatus, TaskStatus};
use ariadne_store::AgentSession;

use common::acp::script;
use common::{Cast, Harness, TIMEOUT, eventually, harness, post_json};

/// Start the develop column's agent of a task pinned to `pin`, and hand it
/// the column's first briefing, the way the scheduler does. Answers the
/// session and the briefing.
async fn briefed_develop(h: &Harness, pin: &str) -> (AgentSession, String) {
    h.git_repo("repo");
    let cast = h.cast_pinned(pin).await;
    let parent = h.activate(&cast.parent).await;
    h.advance(&cast.task, TaskStatus::InProgress).await;
    let task = h.store.get_task(&cast.task.id).await.unwrap();
    let cast = Cast {
        parent,
        task,
        ..cast
    };
    let session = h
        .launcher
        .start_step_agent(&cast.task, cast.develop())
        .await
        .unwrap();
    let steps = h.subflow(&cast.parent).await;
    let step = steps.iter().find(|s| s.id == "develop").unwrap();
    let briefing = h
        .launcher
        .step_first_briefing(&cast.task, step, "")
        .await
        .unwrap();
    h.launcher
        .acp
        .send_prompt(&session.id, briefing.clone())
        .unwrap();
    (session, briefing)
}

/// Hand `session` the prompt `text`, and answer what its agent was sent,
/// once that turn is over.
async fn turn(h: &Harness, session: &AgentSession, text: &str) -> String {
    let before = h.prompts_to(session).len();
    h.launcher
        .acp
        .send_prompt(&session.id, text.to_string())
        .unwrap();
    eventually(TIMEOUT, "the turn to reach the agent and end", || async {
        h.prompts_to(session).len() > before
            && h.session_status(session).await == SessionStatus::Idle
    })
    .await;
    h.prompts_to(session).remove(before)
}

/// The resume of the develop column, which an idle agent gets after a
/// switch on the same agent.
const RESUME: &str = "Not a new request: continue \"task\" at Develop. Check if the work is done. \
                      Make the call that ends the column, or go on. Write no reply about this nudge.";

/// Switch `session` to `stub:b`, on the same agent, and answer what its
/// agent was sent in the turn the switch starts, once that turn is over.
async fn switch_turn(h: &Harness, session: &AgentSession) -> String {
    let before = h.prompts_to(session).len();
    let (status, _) = h
        .send(post_json(
            &format!("/v1/sessions/{}/switch", session.id),
            json!({ "model": "stub:b" }),
        ))
        .await;
    assert_eq!(status, StatusCode::OK);
    eventually(TIMEOUT, "the resume to reach the agent and end", || async {
        h.prompts_to(session).len() > before
            && h.session_status(session).await == SessionStatus::Idle
    })
    .await;
    h.prompts_to(session).remove(before)
}

/// Wait until the first turn of `session` is over, and answer what it sent.
async fn first_turn(h: &Harness, session: &AgentSession) -> String {
    eventually(TIMEOUT, "the first turn to end", || async {
        !h.prompts_to(session).is_empty() && h.session_status(session).await == SessionStatus::Idle
    })
    .await;
    h.prompts_to(session).remove(0)
}

/// Claude takes the same path as every other agent: its first turn carries
/// the seat brief, and the nudge after it reaches the agent word for word.
#[tokio::test]
async fn a_claude_agent_gets_the_seat_brief_first_and_each_later_turn_word_for_word() {
    let h = harness().second_agent_as("claude-acp").await;
    let (session, briefing) = briefed_develop(&h, "claude-acp:a").await;
    let brief = h.launch_file(&session.id).unwrap().system_prompt;
    assert!(brief.contains("Your skills."), "{brief}");

    assert_eq!(
        first_turn(&h, &session).await,
        format!("{brief}\n\n{briefing}")
    );
    let nudge = "Continue the task at Develop.";
    assert_eq!(turn(&h, &session, nudge).await, nudge);
}

/// The first turn of a launch, and the first turn after a model switch,
/// carry the seat text and the skill index ahead of their own text. Every
/// other turn is its own text alone.
#[tokio::test]
async fn an_agent_gets_the_seat_brief_on_the_first_turn_and_after_a_switch() {
    let h = harness().await;
    let (session, briefing) = briefed_develop(&h, "stub:a").await;
    let brief = h.launch_file(&session.id).unwrap().system_prompt;
    assert!(brief.contains("Your skills."), "{brief}");

    assert_eq!(
        first_turn(&h, &session).await,
        format!("{brief}\n\n{briefing}")
    );
    assert_eq!(turn(&h, &session, "Go on.").await, "Go on.");

    assert_eq!(
        switch_turn(&h, &session).await,
        format!("{brief}\n\n{RESUME}")
    );
    assert_eq!(turn(&h, &session, "Later.").await, "Later.");
}

/// A prompt of the trajectory holds the seat brief that it carried, as its
/// own field. The prompt of the first turn of a launch and the first one
/// after a model switch hold it, each other prompt holds none, and `text`
/// is the text as it was submitted.
#[tokio::test]
async fn a_prompt_of_the_trajectory_holds_the_seat_brief_it_carried() {
    let h = harness().await;
    let (session, briefing) = briefed_develop(&h, "stub:a").await;
    let brief = h.launch_file(&session.id).unwrap().system_prompt;
    first_turn(&h, &session).await;
    turn(&h, &session, "Go on.").await;
    switch_turn(&h, &session).await;
    turn(&h, &session, "After the switch.").await;

    let snapshot: serde_json::Value = h
        .get(&format!("/v1/sessions/{}/trajectory", session.id))
        .await;
    let prompts: Vec<(String, serde_json::Value, String)> = snapshot["turns"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|turn| turn["prompt"].as_object())
        .map(|prompt| {
            (
                prompt["text"].as_str().unwrap().to_string(),
                prompt["brief"].clone(),
                prompt["content"][0]["text"].as_str().unwrap().to_string(),
            )
        })
        .collect();
    assert_eq!(
        prompts,
        vec![
            (
                briefing.clone(),
                json!(brief),
                format!("{brief}\n\n{briefing}")
            ),
            ("Go on.".into(), json!(null), "Go on.".into()),
            (RESUME.into(), json!(brief), format!("{brief}\n\n{RESUME}")),
            (
                "After the switch.".into(),
                json!(null),
                "After the switch.".into()
            ),
        ]
    );
}

/// Make every agent process started from now on advertise `systemPrompt`,
/// and hold the stored conversations `stored`.
fn takes_a_system_prompt(h: &Harness, stored: &[&str]) {
    let mut scripted = script();
    scripted["capabilities"]["sessionCapabilities"]["systemPrompt"] = json!({});
    scripted["stored_sessions"] = json!(stored);
    h.agent.reprogram(scripted);
}

/// The `systemPrompt` of each `method` request the stub received, null where
/// the request holds none.
fn system_prompts(h: &Harness, method: &str) -> Vec<serde_json::Value> {
    h.agent
        .calls_of(method)
        .iter()
        .map(|params| params["systemPrompt"].clone())
        .collect()
}

/// The `brief` of each prompt of the session's trajectory, in order.
async fn briefs(h: &Harness, session: &AgentSession) -> Vec<serde_json::Value> {
    let snapshot: serde_json::Value = h
        .get(&format!("/v1/sessions/{}/trajectory", session.id))
        .await;
    snapshot["turns"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|turn| turn["prompt"].as_object())
        .map(|prompt| prompt["brief"].clone())
        .collect()
}

/// Relaunch `session` with the prompt `text`, and answer what its new
/// process was sent, once that turn is over.
async fn relaunch_turn(h: &Harness, session: &AgentSession, text: &str) -> String {
    let before = h.prompts_to(session).len();
    h.launcher
        .relaunch_session(&session.id, text)
        .await
        .unwrap();
    eventually(TIMEOUT, "the resumed turn to end", || async {
        h.prompts_to(session).len() > before
            && h.session_status(session).await == SessionStatus::Idle
    })
    .await;
    h.prompts_to(session).remove(before)
}

/// For an agent that advertises `systemPrompt`, `session/new` carries the
/// seat brief, and no turn does: not the first one, not the one after a model
/// switch. The trajectory still holds the brief on the first prompt.
#[tokio::test]
async fn an_agent_that_takes_a_system_prompt_gets_the_seat_brief_on_session_new() {
    let h = harness().await;
    takes_a_system_prompt(&h, &["stub-session"]);
    let (session, briefing) = briefed_develop(&h, "stub:a").await;
    let brief = h.launch_file(&session.id).unwrap().system_prompt;
    assert!(brief.contains("Your skills."), "{brief}");

    assert_eq!(first_turn(&h, &session).await, briefing);
    assert_eq!(
        system_prompts(&h, "session/new"),
        vec![json!({"mode": "append", "content": [{"type": "text", "text": brief}]})]
    );
    assert_eq!(switch_turn(&h, &session).await, RESUME);
    assert_eq!(briefs(&h, &session).await, vec![json!(brief), json!(null)]);
}

/// Each way an agent reopens a session, with and without `systemPrompt`.
const REOPENED: [(&str, bool); 4] = [
    ("session/resume", true),
    ("session/resume", false),
    ("session/load", true),
    ("session/load", false),
];

/// The script of an agent that reopens a session by `method`, and takes a
/// system prompt where `capable`.
fn reopens(method: &str, capable: bool) -> serde_json::Value {
    let mut scripted = script();
    scripted["stored_sessions"] = json!(["stub-session"]);
    if method == "session/load" {
        scripted["capabilities"] = json!({"loadSession": true, "sessionCapabilities": {}});
    }
    if capable {
        scripted["capabilities"]["sessionCapabilities"]["systemPrompt"] = json!({});
    }
    scripted
}

/// The `systemPrompt` of a request that carries `brief`.
fn as_system_prompt(brief: &str) -> serde_json::Value {
    json!({"mode": "append", "content": [{"type": "text", "text": brief}]})
}

/// Start the develop column's agent and send it no prompt. Answers once its
/// session is open.
async fn unprompted_develop(h: &Harness) -> AgentSession {
    h.git_repo("repo");
    let cast = h.cast_pinned("stub:a").await;
    h.activate(&cast.parent).await;
    h.advance(&cast.task, TaskStatus::InProgress).await;
    let task = h.store.get_task(&cast.task.id).await.unwrap();
    let session = h
        .launcher
        .start_step_agent(&task, cast.develop())
        .await
        .unwrap();
    eventually(TIMEOUT, "the session to open", || async {
        let row = h.store.get_session(&session.id).await.unwrap();
        let starts = h.store.count_session_events(&session.id, "session_start");
        row.internal_session_id.is_some() && starts.await.unwrap() > 0
    })
    .await;
    session
}

/// A resumed or loaded session of a capable agent carries the seat brief as
/// `systemPrompt` again, and no turn carries it. One of another agent gets it
/// again in its first turn.
#[tokio::test]
async fn a_resumed_session_gets_the_seat_brief_as_a_system_prompt_or_in_its_first_turn() {
    for (method, capable) in REOPENED {
        let h = harness().await;
        h.agent.reprogram(reopens(method, capable));
        let (session, _) = briefed_develop(&h, "stub:a").await;
        let brief = h.launch_file(&session.id).unwrap().system_prompt;
        first_turn(&h, &session).await;

        let sent = relaunch_turn(&h, &session, "Go on.").await;

        let (text, system, recorded) = match capable {
            true => ("Go on.".to_string(), as_system_prompt(&brief), json!(null)),
            false => (format!("{brief}\n\nGo on."), json!(null), json!(brief)),
        };
        assert_eq!(sent, text, "{method}, capable: {capable}");
        assert_eq!(
            system_prompts(&h, method),
            vec![system],
            "{method}, capable: {capable}"
        );
        assert_eq!(
            briefs(&h, &session).await,
            vec![json!(brief), recorded],
            "{method}, capable: {capable}"
        );
        assert_eq!(turn(&h, &session, "Later.").await, "Later.");
    }
}

/// A session that is resumed or loaded before its first prompt has its brief
/// still to deliver: by `systemPrompt`, or with that first turn. The
/// trajectory records it on that prompt.
#[tokio::test]
async fn a_session_resumed_before_its_first_prompt_still_gets_and_records_the_brief() {
    for (method, capable) in REOPENED {
        let h = harness().await;
        h.agent.reprogram(reopens(method, capable));
        let session = unprompted_develop(&h).await;
        let brief = h.launch_file(&session.id).unwrap().system_prompt;

        let sent = relaunch_turn(&h, &session, "Go on.").await;

        let (expected, system) = match capable {
            true => ("Go on.".to_string(), as_system_prompt(&brief)),
            false => (format!("{brief}\n\nGo on."), json!(null)),
        };
        assert_eq!(sent, expected, "{method}, capable: {capable}");
        assert_eq!(
            system_prompts(&h, method),
            vec![system],
            "{method}, capable: {capable}"
        );
        assert_eq!(
            briefs(&h, &session).await,
            vec![json!(brief)],
            "{method}, capable: {capable}"
        );
    }
}

/// A slash command carries no brief, so a session that is resumed after
/// commands alone gets it with its next turn (acp-runtime, "Brief after a
/// command").
#[tokio::test]
async fn a_session_resumed_after_a_command_alone_gets_the_brief_with_its_next_turn() {
    let h = harness().await;
    let mut scripted = reopens("session/resume", false);
    scripted["new_updates"] = json!([{
        "sessionUpdate": "available_commands_update",
        "availableCommands": [{"name": "compact", "description": "Compact."}],
    }]);
    h.agent.reprogram(scripted);
    let session = unprompted_develop(&h).await;
    let brief = h.launch_file(&session.id).unwrap().system_prompt;
    eventually(TIMEOUT, "the offered command", || async {
        let snapshot: serde_json::Value = h
            .get(&format!("/v1/sessions/{}/trajectory", session.id))
            .await;
        snapshot["session"]["commands"][0]["name"] == "compact"
    })
    .await;
    assert_eq!(turn(&h, &session, "/compact").await, "/compact");

    assert_eq!(
        relaunch_turn(&h, &session, "Go on.").await,
        format!("{brief}\n\nGo on.")
    );
}

/// A session whose resume failed restarts with `session/new`, and gets the
/// seat brief again by the path of its agent.
#[tokio::test]
async fn a_restart_after_a_failed_resume_gets_the_seat_brief_again() {
    for capable in [true, false] {
        let h = harness().await;
        if capable {
            takes_a_system_prompt(&h, &[]);
        } else {
            let mut forgets = script();
            forgets["stored_sessions"] = json!([]);
            h.agent.reprogram(forgets);
        }
        let (session, _) = briefed_develop(&h, "stub:a").await;
        first_turn(&h, &session).await;
        h.launcher
            .relaunch_session(&session.id, "Go on.")
            .await
            .unwrap();
        eventually(TIMEOUT, "the refused resume to end the session", || async {
            !h.session_status(&session).await.is_live()
        })
        .await;

        let task = h
            .store
            .get_task(session.task_id.as_deref().unwrap())
            .await
            .unwrap();
        let agent = h
            .store
            .get_task_agent(session.task_agent_id.as_deref().unwrap())
            .await
            .unwrap();
        let restarted = h.launcher.start_step_agent(&task, &agent).await.unwrap();
        assert_ne!(restarted.id, session.id, "capable: {capable}");
        let brief = h.launch_file(&restarted.id).unwrap().system_prompt;
        let sent = turn(&h, &restarted, "Again.").await;

        let system = system_prompts(&h, "session/new");
        assert_eq!(system.len(), 2, "capable: {capable}");
        if capable {
            assert_eq!(sent, "Again.");
            assert_eq!(system[1]["content"][0]["text"], json!(brief));
        } else {
            assert_eq!(sent, format!("{brief}\n\nAgain."));
            assert_eq!(system[1], json!(null));
        }
    }
}
