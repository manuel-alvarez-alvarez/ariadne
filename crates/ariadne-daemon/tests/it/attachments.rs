//! Console input with images and files (sessions-terminals-and-logs,
//! "Attachments of a console input"; acp-runtime, "Attachments of console
//! input"), and the paths a console completes after `@`
//! (sessions-terminals-and-logs, "Files route for completion").
//!
//! The agent is the scriptable stub (`common::acp`).

use std::path::PathBuf;

use axum::http::StatusCode;
use serde_json::{Value, json};

use ariadne_core::PermissionMode;
use ariadne_daemon::timeouts::Timeouts;

use crate::common::acp::{registry_home, script, stub_acp_agent};
use crate::common::{TIMEOUT, eventually, eventually_some, get, harness, post_json};
use crate::send_now::{Held, steering};

/// `PNG` in base64, which stands for the bytes of a picture.
const DATA: &str = "UE5H";

fn image() -> Value {
    json!({"type": "image", "mime_type": "image/png", "data": DATA})
}

fn image_block() -> Value {
    json!({"type": "image", "mimeType": "image/png", "data": DATA})
}

fn file(path: &str) -> Value {
    json!({"type": "file", "path": path})
}

/// `scripted`, by an agent that declares these prompt capabilities.
fn capable(mut scripted: Value, image: bool, embedded_context: bool) -> Value {
    scripted["capabilities"]["promptCapabilities"] =
        json!({"image": image, "embeddedContext": embedded_context});
    scripted
}

impl Held {
    async fn send(&self, body: Value) -> (StatusCode, String) {
        let uri = format!("/v1/sessions/{}/console/input", self.session.id);
        let (status, answer) = self.h.send(post_json(&uri, body)).await;
        (status, String::from_utf8(answer).unwrap())
    }

    async fn accepts(&self, body: Value) {
        let (status, answer) = self.send(body).await;
        assert_eq!(status, StatusCode::NO_CONTENT, "{answer}");
    }

    /// The input is refused with `status`, and the reason holds `reason`.
    async fn refuses(&self, attachments: Value, status: StatusCode, reason: &str) {
        let answer = self
            .send(json!({"text": "refused", "attachments": attachments}))
            .await;
        assert_eq!(answer.0, status, "{}", answer.1);
        assert!(answer.1.contains(reason), "{} says {reason}", answer.1);
    }

    fn worktree(&self) -> PathBuf {
        PathBuf::from(self.session.worktree_path.as_ref().unwrap())
    }

    fn write(&self, path: &str, bytes: impl AsRef<[u8]>) {
        let path = self.worktree().join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    }

    fn uri(&self, path: &str) -> String {
        format!("file://{}/{path}", self.worktree().display())
    }

    /// End the first turn, and give the blocks of the prompt after it.
    async fn next_prompt(&self) -> Value {
        self.finish();
        self.later_prompts(1).await;
        self.stub.calls_of("session/prompt")[1]["prompt"].clone()
    }

    async fn paths(&self, query: &str) -> Vec<String> {
        let uri = format!(
            "/v1/sessions/{}/console/files?query={query}",
            self.session.id
        );
        let answer: Value = self.h.get(&uri).await;
        serde_json::from_value(answer["paths"].clone()).unwrap()
    }
}

#[tokio::test]
async fn the_session_state_gives_the_prompt_capabilities_of_the_agent() {
    for (scripted, image, embedded) in [
        (script(), false, false),
        (capable(script(), true, false), true, false),
        (capable(script(), false, true), false, true),
    ] {
        let held = Held::start(scripted).await;
        assert_eq!(
            held.trajectory().await["session"]["prompt_capabilities"],
            json!({"image": image, "embedded_context": embedded})
        );
    }
}

/// A queued input keeps its image. The agent gets the image after the text,
/// and the trajectory shows it and serves its bytes.
#[tokio::test]
async fn a_queued_image_goes_out_after_the_text_and_shows_in_the_trajectory() {
    let held = Held::start(capable(script(), true, false)).await;
    held.accepts(json!({"text": "what is this?", "attachments": [image()]}))
        .await;
    assert_eq!(held.stub.calls_of("session/prompt").len(), 1, "it waits");

    assert_eq!(
        held.next_prompt().await,
        json!([{"type": "text", "text": "what is this?"}, image_block()])
    );
    let trajectory = held.trajectory().await;
    let prompt = &trajectory["turns"][1]["prompt"];
    assert_eq!(prompt["text"], "what is this?");
    assert_eq!(prompt["content"][1]["type"], "image");
    assert_eq!(prompt["content"][1]["mime_type"], "image/png");
    let blob = prompt["content"][1]["blob"].as_str().unwrap();
    let (status, bytes) = held.h.send(get(blob)).await;
    assert_eq!((status, bytes.as_slice()), (StatusCode::OK, &b"PNG"[..]));
}

/// An image needs no text: the agent gets no empty text block.
#[tokio::test]
async fn an_image_goes_out_with_no_text() {
    let held = Held::start(capable(script(), true, false)).await;
    held.accepts(json!({"text": "", "attachments": [image()]}))
        .await;
    held.finish();
    let prompt = eventually_some(TIMEOUT, "the image prompt", || async {
        held.stub.calls_of("session/prompt").get(1).cloned()
    })
    .await;
    assert_eq!(prompt["prompt"], json!([image_block()]));
}

#[tokio::test]
async fn an_image_is_refused_where_the_agent_takes_none() {
    let held = Held::start(capable(script(), false, true)).await;
    held.refuses(json!([image()]), StatusCode::CONFLICT, "takes no images")
        .await;
    held.queue("next").await;
    assert_eq!(
        held.next_prompt().await,
        json!([{"type": "text", "text": "next"}])
    );
}

#[tokio::test]
async fn a_malformed_or_too_large_attachment_is_refused() {
    let held = Held::start(capable(script(), true, true)).await;
    let image =
        |mime: &str, data: &str| json!([{"type": "image", "mime_type": mime, "data": data}]);
    let bad = StatusCode::BAD_REQUEST;
    held.refuses(image("text/plain", DATA), bad, "not an image type")
        .await;
    held.refuses(image("image/png", "?"), bad, "not base64")
        .await;
    held.refuses(image("image/png", ""), bad, "is empty").await;
    let largest = "A".repeat(1024 * 1024);
    held.refuses(
        image("image/png", &format!("{largest}AAAA")),
        bad,
        "too large",
    )
    .await;
    held.refuses(json!(vec![file("."); 9]), bad, "at most 8")
        .await;

    // Eight images of the largest size are one input.
    let full = image("image/png", &largest)[0].clone();
    held.accepts(json!({"text": "all", "attachments": vec![full; 8]}))
        .await;
}

/// Text up to 256 KiB is embedded. A larger file, one that is not text and a
/// directory are links.
#[tokio::test]
async fn a_file_is_embedded_and_what_cannot_be_is_linked() {
    let held = Held::start(capable(script(), false, true)).await;
    let largest = "a".repeat(256 * 1024);
    held.write("docs/a b.md", "# Olé");
    held.write("largest.txt", &largest);
    held.write("large.txt", format!("{largest}a"));
    held.write("logo.bin", [0xff, 0xfe]);
    let files = [
        "docs/a b.md",
        "largest.txt",
        "large.txt",
        "logo.bin",
        "docs",
    ];
    held.accepts(json!({"text": "read", "attachments": files.map(file)}))
        .await;

    let sent = held.next_prompt().await;
    let embedded = |uri: String, text: &str| json!({"type": "resource", "resource": {"uri": uri, "text": text}});
    assert_eq!(
        sent,
        json!([
            {"type": "text", "text": "read"},
            embedded(held.uri("docs/a%20b.md"), "# Olé"),
            embedded(held.uri("largest.txt"), &largest),
            {"type": "resource_link", "name": "large.txt", "uri": held.uri("large.txt"),
             "size": 256 * 1024 + 1},
            {"type": "resource_link", "name": "logo.bin", "uri": held.uri("logo.bin"), "size": 2},
            {"type": "resource_link", "name": "docs", "uri": held.uri("docs")},
        ])
    );
    let content = held.trajectory().await["turns"][1]["prompt"]["content"].clone();
    assert_eq!(content[1]["text"], "# Olé");
    let shown: Vec<_> = content.as_array().unwrap()[1..]
        .iter()
        .map(|block| block["type"].as_str().unwrap())
        .collect();
    assert_eq!(
        shown,
        [
            "resource",
            "resource",
            "resource_link",
            "resource_link",
            "resource_link"
        ]
    );
}

#[tokio::test]
async fn a_file_is_linked_where_the_agent_embeds_no_context() {
    let held = Held::start(capable(script(), true, false)).await;
    held.write("notes.md", "hello");
    held.accepts(json!({"text": "read", "attachments": [file("notes.md")]}))
        .await;
    assert_eq!(
        held.next_prompt().await[1],
        json!({"type": "resource_link", "name": "notes.md", "uri": held.uri("notes.md"),
               "size": 5})
    );
}

/// The path is followed first, so a link in the worktree does not lead out.
#[tokio::test]
async fn a_path_outside_the_working_directory_is_refused() {
    let held = Held::start(capable(script(), false, true)).await;
    let outside = held.worktree().parent().unwrap().join("outside.txt");
    std::fs::write(&outside, "secret").unwrap();
    std::os::unix::fs::symlink(&outside, held.worktree().join("way-out")).unwrap();
    for path in ["../outside.txt", outside.to_str().unwrap(), "way-out"] {
        held.refuses(
            json!([file(path)]),
            StatusCode::BAD_REQUEST,
            "outside the working directory",
        )
        .await;
    }
    held.refuses(
        json!([file("gone.txt")]),
        StatusCode::BAD_REQUEST,
        "cannot read gone.txt",
    )
    .await;
    assert!(!held.paths("way-out").await.contains(&"way-out".to_string()));
}

#[tokio::test]
async fn a_steered_message_carries_its_attachments() {
    let held = Held::start(capable(
        steering(json!([{"result": {"outcome": "injected"}}])),
        true,
        true,
    ))
    .await;
    held.write("notes.md", "hello");
    held.accepts(json!({"text": "look", "delivery": "now",
                        "attachments": [image(), file("notes.md")]}))
        .await;
    held.steers(1).await;
    assert_eq!(
        held.stub.calls_of("_session/steering")[0]["prompt"],
        json!([
            {"type": "text", "text": "look"},
            image_block(),
            {"type": "resource", "resource": {"uri": held.uri("notes.md"), "text": "hello"}},
        ])
    );
    let content = eventually_some(TIMEOUT, "the message in the turn", || async {
        let steps = held.steps().await;
        let step = steps.iter().find(|step| step["source"] == "console")?;
        Some(step["content"].clone())
    })
    .await;
    assert_eq!(content[1]["type"], "image");
    assert_eq!(content[2]["text"], "hello");
}

/// A message that interrupts, or that the turn refuses, is the next prompt
/// with its attachments.
#[tokio::test]
async fn a_message_that_becomes_the_next_prompt_keeps_its_attachments() {
    for scripted in [
        script(),
        steering(json!([{"result": {"outcome": "promptRequired"}}])),
    ] {
        let held = Held::start(capable(scripted, true, false)).await;
        held.accepts(json!({"text": "look", "delivery": "now", "attachments": [image()]}))
            .await;
        if held.trajectory().await["session"]["send_now"] == "steer" {
            held.steers(1).await;
        }
        assert_eq!(held.next_prompt().await[1], image_block());
    }
}

/// The steering request is out when the daemon restarts, and its refusal
/// comes in after that.
#[tokio::test]
async fn a_reconnect_keeps_the_attachments_of_a_steered_message() {
    let files = tempfile::tempdir().unwrap();
    let answer = files.path().join("answer");
    let scripted = steering(json!([{"result": {"outcome": "failed"}, "wait_for": answer}]));
    let held = Held::start_on_relay(capable(scripted, true, false), Timeouts::default()).await;
    held.accepts(json!({"text": "look", "delivery": "now", "attachments": [image()]}))
        .await;
    held.steers(1).await;

    let runtime = held.restart().await;
    std::fs::write(&answer, "go").unwrap();
    eventually(TIMEOUT, "the refusal", || async {
        !held.stored("notice").await.is_empty()
    })
    .await;
    assert_eq!(
        held.next_prompt().await,
        json!([{"type": "text", "text": "look"}, image_block()])
    );
    runtime.kill_and_wait(&held.session.id).await;
}

/// A permission answer has no place for an attachment. The refused input
/// leaves the request open.
#[tokio::test]
async fn an_attachment_is_refused_while_a_permission_waits() {
    let dir = tempfile::tempdir().unwrap();
    let mut scripted = capable(script(), true, true);
    scripted["prompts"][0]["permission"] = json!({
        "toolCall": {"toolCallId": "call-1", "title": "Run", "kind": "execute"},
        "options": [{"optionId": "yes", "name": "Yes", "kind": "allow_once"},
                    {"optionId": "no", "name": "No", "kind": "reject_once"}],
    });
    let stub = stub_acp_agent(dir.path(), scripted);
    let h = harness().home(registry_home(&stub)).await;
    h.git_repo("repo");
    let cast = h.cast_pinned("stub:test-model").await;
    h.set_permission_mode(&cast.repo, PermissionMode::Ask).await;
    let session = h.start_agent(&cast.task, "develop").await;
    eventually(TIMEOUT, "the permission to wait", || async {
        h.launcher.acp.permission_pending(&session.id)
    })
    .await;

    let uri = format!("/v1/sessions/{}/console/input", session.id);
    let (status, answer) = h
        .send(post_json(
            &uri,
            json!({"text": "yes", "attachments": [image()]}),
        ))
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert!(String::from_utf8(answer).unwrap().contains("permission"));
    assert!(h.launcher.acp.permission_pending(&session.id));
}

/// Tracked and untracked files and their directories, and nothing that Git
/// ignores or that is gone. The name of a file counts before its directory.
#[tokio::test]
async fn the_files_route_gives_the_paths_that_match_a_query() {
    let held = Held::start(script()).await;
    held.write(".gitignore", "target/\n");
    held.write("target/parser.o", "");
    held.write("src/parser/mod.rs", "");
    held.write("src/Parser.rs", "");
    held.write("tests/a_parser.rs", "");

    assert_eq!(
        held.paths("parser").await,
        [
            "src/parser/",
            "src/Parser.rs",
            "tests/a_parser.rs",
            "src/parser/mod.rs"
        ]
    );
    assert_eq!(
        held.paths("src/parser/").await,
        ["src/parser/", "src/parser/mod.rs"]
    );
    assert!(held.paths("nowhere").await.is_empty());
    assert!(held.paths("").await.contains(&"src/".to_string()));
    for index in 0..60 {
        held.write(&format!("many/{index}.txt"), "");
    }
    assert_eq!(held.paths("many").await.len(), 50);

    let missing = held
        .h
        .send(get("/v1/sessions/none/console/files?query="))
        .await;
    assert_eq!(missing.0, StatusCode::NOT_FOUND);
    held.h.launcher.acp.kill_and_wait(&held.session.id).await;
    let uri = format!("/v1/sessions/{}/console/files?query=a", held.session.id);
    assert_eq!(held.h.send(get(&uri)).await.0, StatusCode::CONFLICT);
}
