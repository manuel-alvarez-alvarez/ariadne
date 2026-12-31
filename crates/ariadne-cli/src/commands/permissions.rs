//! `ariadne permissions ...` — the AI permission model behind the `ai`
//! permission mode (the-ai-permission-mode).

use anyhow::Result;
use clap::Subcommand;

use ariadne_api::permissions::{
    AiPermissionsStatusDto, LearnedPermissionDto, LearnedPermissionScope, TestAiPermissionRequest,
    TestAiPermissionResponse, UpdateAiPermissionsRequest,
};
use ariadne_client::Client;

use super::resolve::{self, Kind};
use crate::output::listing::Listing;
use crate::output::{
    Column, Format, Kv, UNCAPPED, age, col, dash, moment, ok_id_line, print, print_kv, style, view,
    yes_no,
};

#[derive(Subcommand)]
pub(crate) enum PermissionsCommand {
    /// Manage the AI permission model
    #[command(subcommand)]
    Ai(#[command(subcommand)] AiPermissionsCommand),
    /// Manage learned choices
    #[command(subcommand)]
    Learned(#[command(subcommand)] LearnedPermissionsCommand),
}

#[derive(Subcommand)]
pub(crate) enum LearnedPermissionsCommand {
    /// List learned choices
    List {
        /// Repository by id or registered path
        #[arg(long)]
        repo: Option<String>,
    },
    /// Show one learned choice
    Show { id: String },
    /// Remove a learned choice
    Rm { id: String },
    /// Widen a row to every repository, or narrow it back to its own
    Scope {
        id: String,
        #[arg(value_parser = parse_scope)]
        scope: LearnedPermissionScope,
    },
}

#[derive(Subcommand)]
pub(crate) enum AiPermissionsCommand {
    /// Show the AI permission settings and whether the model can answer
    Show,
    /// Turn the model on; its gateway must list it as a decision model
    Enable,
    /// Turn the model off
    Disable,
    /// Choose the gateway and the model, or change the decision thresholds
    #[command(group = clap::ArgGroup::new("ai-set")
        .args(["gateway", "model", "use_default", "allow_threshold", "deny_threshold"])
        .required(true)
        .multiple(true))]
    Set {
        /// The AI gateway to ask, by name (see `ariadne ai-gateway ls`)
        #[arg(long, value_name = "NAME")]
        gateway: Option<String>,
        /// The decision model of that gateway (see `ariadne ai-gateway models`)
        #[arg(long, value_name = "ID")]
        model: Option<String>,
        /// Clear the own gateway and model, and ask the default decision model
        /// (see `ariadne ai-gateway default`)
        #[arg(long, conflicts_with_all = ["gateway", "model"])]
        use_default: bool,
        /// Allow danger at or below this value, 0 to 1
        #[arg(long, value_parser = parse_threshold)]
        allow_threshold: Option<f64>,
        /// Deny danger at or above this value, 0 to 1
        #[arg(long, value_parser = parse_threshold)]
        deny_threshold: Option<f64>,
    },
    /// Score one request with the AI permission model
    Test {
        /// The tool call title the model sees, such as `git status` or
        /// `Read /etc/hosts`, not the tool name
        #[arg(long)]
        tool: String,
        /// The tool call kind
        #[arg(long)]
        kind: Option<String>,
        /// The tool call input as JSON
        #[arg(long, value_parser = parse_json)]
        input: serde_json::Value,
        /// An option name, repeated for each option
        #[arg(long = "option")]
        options: Vec<String>,
        /// A path the tool call touches, repeated for each location
        #[arg(long = "location")]
        locations: Vec<String>,
        /// The workspace used to derive whether a path is outside it
        #[arg(long)]
        workspace: Option<String>,
    },
}

pub(crate) async fn run(client: &Client, cmd: PermissionsCommand, format: Format) -> Result<()> {
    match cmd {
        PermissionsCommand::Ai(command) => run_ai(client, command, format).await,
        PermissionsCommand::Learned(command) => run_learned(client, command, format).await,
    }
}

fn learned_row(row: &LearnedPermissionDto, now: chrono::DateTime<chrono::Utc>) -> Vec<String> {
    vec![
        row.id.clone(),
        row.repository_id.clone(),
        row.tool_name.clone(),
        row.level.as_str().into(),
        row.family.clone(),
        row.key.clone(),
        row.scope.as_str().into(),
        row.target.as_str().into(),
        row.selected_option.clone(),
        ai_score(row.output.as_ref()),
        age(&row.created_at, now),
        age(&row.updated_at, now),
    ]
}

/// The model's label and danger for a row, or a dash where it did not score it.
fn ai_score(output: Option<&serde_json::Value>) -> String {
    let Some(output) = output else {
        return "-".into();
    };
    let (Some(label), Some(danger)) = (
        output.get("label").and_then(serde_json::Value::as_str),
        output.get("danger").and_then(serde_json::Value::as_f64),
    ) else {
        return "-".into();
    };
    format!("{label} {danger:.4}")
}

const LEARNED_LIST: &[Column] = &[
    col("id", UNCAPPED).id(),
    col("repository", UNCAPPED),
    col("tool", 28),
    col("level", 7),
    col("family", 20),
    col("key", 60),
    col("scope", 10),
    col("target", 6),
    col("selected", 20),
    col("ai", 12),
    col("created", UNCAPPED),
    col("updated", UNCAPPED),
];

const LEARNED_EMPTY: &str = "No learned choices yet.";

/// `permissions learned list`, as one host answers it.
pub(crate) async fn learned_list(client: &Client, repo: Option<&str>) -> Result<Listing> {
    let repo = match repo {
        Some(repo) => Some(resolve::id(client, Kind::Repo, repo).await?),
        None => None,
    };
    let response = client.list_learned_permissions(repo.as_deref()).await?;
    let now = chrono::Utc::now();
    Listing::of(
        &response.items,
        LEARNED_LIST,
        |row| learned_row(row, now),
        LEARNED_EMPTY,
    )
}

async fn run_learned(
    client: &Client,
    cmd: LearnedPermissionsCommand,
    format: Format,
) -> Result<()> {
    match cmd {
        LearnedPermissionsCommand::List { repo } => {
            learned_list(client, repo.as_deref()).await?.print(format)
        }
        LearnedPermissionsCommand::Show { id } => {
            let row = client.get_learned_permission(&id).await?;
            print(format, &row, || print_learned(&row))
        }
        LearnedPermissionsCommand::Rm { id } => {
            client.delete_learned_permission(&id).await?;
            if format == Format::Json {
                crate::output::print_json(&serde_json::json!({"id": id}))
            } else {
                outln!("{}", ok_id_line(view().color, view().quiet, "deleted", &id));
                Ok(())
            }
        }
        LearnedPermissionsCommand::Scope { id, scope } => {
            let row = client.update_learned_permission(&id, scope).await?;
            print(format, &row, || print_learned(&row))
        }
    }
}

/// `--scope` (positional), refused locally before anything is sent: the
/// daemon would refuse the same value with a 422, but a round trip is not
/// needed to know `repository` or `all` from a typo.
fn parse_scope(s: &str) -> Result<LearnedPermissionScope, String> {
    LearnedPermissionScope::parse(s)
        .ok_or_else(|| format!("scope must be repository or all, not `{s}`"))
}

fn print_learned(row: &LearnedPermissionDto) {
    print_kv(&learned_fields(row));
}

/// The risk tags as a comma-separated list, or a dash where there are none.
fn tags(risk_tags: &[String]) -> String {
    match risk_tags.is_empty() {
        true => "-".into(),
        false => risk_tags.join(", "),
    }
}

/// Every field of a learned choice, its JSON fields pretty-printed.
fn learned_fields(row: &LearnedPermissionDto) -> Vec<(&'static str, Kv)> {
    let json = |value: &serde_json::Value| serde_json::to_string_pretty(value).unwrap_or_default();
    vec![
        ("id", Kv::id(row.id.clone())),
        ("repository", row.repository_id.clone().into()),
        ("tool", row.tool_name.clone().into()),
        ("level", row.level.as_str().into()),
        ("family", row.family.clone().into()),
        ("key", row.key.clone().into()),
        ("risk tags", tags(&row.risk_tags).into()),
        ("scope", row.scope.as_str().into()),
        ("target", row.target.as_str().into()),
        ("selected option", row.selected_option.clone().into()),
        ("tool call", json(&row.tool_call).into()),
        ("options", json(&row.options).into()),
        (
            "output",
            row.output.as_ref().map_or_else(|| "-".into(), json).into(),
        ),
        ("created", Kv::meta(moment(&row.created_at))),
        ("updated", Kv::meta(moment(&row.updated_at))),
    ]
}

async fn run_ai(client: &Client, cmd: AiPermissionsCommand, format: Format) -> Result<()> {
    match cmd {
        AiPermissionsCommand::Show => {
            let status = client.ai_permissions_status().await?;
            print(format, &status, || print_kv(&fields(&status)))
        }
        AiPermissionsCommand::Enable => {
            update(
                client,
                UpdateAiPermissionsRequest {
                    enabled: Some(true),
                    ..Default::default()
                },
                format,
            )
            .await
        }
        AiPermissionsCommand::Disable => {
            update(
                client,
                UpdateAiPermissionsRequest {
                    enabled: Some(false),
                    ..Default::default()
                },
                format,
            )
            .await
        }
        AiPermissionsCommand::Set {
            gateway,
            model,
            use_default,
            allow_threshold,
            deny_threshold,
        } => {
            update(
                client,
                UpdateAiPermissionsRequest {
                    enabled: None,
                    allow_threshold,
                    deny_threshold,
                    gateway: match use_default {
                        true => Some(None),
                        false => gateway.map(Some),
                    },
                    model: match use_default {
                        true => Some(None),
                        false => model.map(Some),
                    },
                },
                format,
            )
            .await
        }
        AiPermissionsCommand::Test {
            tool,
            kind,
            input,
            options,
            locations,
            workspace,
        } => {
            let response = client
                .test_ai_permission(&TestAiPermissionRequest {
                    tool,
                    kind,
                    input,
                    options: (!options.is_empty()).then_some(options),
                    locations: (!locations.is_empty()).then_some(locations),
                    workspace,
                })
                .await?;
            print(format, &response, || outln!("{}", test_one_line(&response)))
        }
    }
}

fn parse_json(text: &str) -> Result<serde_json::Value, String> {
    serde_json::from_str(text).map_err(|error| format!("`--input` must be valid JSON: {error}"))
}

fn test_one_line(response: &TestAiPermissionResponse) -> String {
    let answer = match (&response.label, response.danger, &response.ai_error) {
        (Some(label), Some(_), None) => {
            let metrics = ariadne_api::permissions::ai_permission_metrics(
                &serde_json::to_value(response).expect("AI permission response serializes"),
            );
            metrics.map_or_else(|| label.clone(), |metrics| format!("{label} · {metrics}"))
        }
        (Some(label), None, None) => label.clone(),
        (_, _, Some(error)) => format!("no answer: {error}"),
        _ => "no answer".to_string(),
    };
    match &response.operation {
        Some(operation) => format!("{answer}; operation {operation}"),
        None => answer,
    }
}

/// Send one change, and print the status it left.
async fn update(client: &Client, req: UpdateAiPermissionsRequest, format: Format) -> Result<()> {
    let status = client.update_ai_permissions(&req).await?;
    print(format, &status, || outln!("{}", one_line(&status)))
}

/// The one line a mutation ends on: `the AI permission model is now <state>`, coloured and
/// glyphed exactly as `ariadne events` paints the same word in a stream, with
/// the reason where the model is on and cannot answer.
fn one_line(status: &AiPermissionsStatusDto) -> String {
    let color = view().color;
    let word = status.state.as_str();
    let (sty, glyph) = style::status(word);
    let painted = match (color, glyph) {
        (true, Some(glyph)) => format!("{glyph} {word}"),
        _ => word.to_string(),
    };
    let line = format!(
        "the AI permission model is now {}",
        style::paint(color, sty, &painted)
    );
    match &status.unavailable_reason {
        Some(reason) => format!("{line}: {reason}"),
        None => line,
    }
}

/// `show`'s key/value block: every field of the status.
fn fields(status: &AiPermissionsStatusDto) -> Vec<(&'static str, Kv)> {
    // The model in use, or the part of an own selection where there is none.
    let used = status.in_use.as_ref();
    let gateway = used.map_or(status.gateway.as_deref(), |used| Some(&used.gateway));
    let model = used.map_or(status.model.as_deref(), |used| Some(&used.model));
    vec![
        ("enabled", yes_no(status.enabled, "no").into()),
        ("gateway", dash(gateway).into()),
        ("model", dash(model).into()),
        ("source", dash(used.map(|used| used.source.as_str())).into()),
        ("state", Kv::status(status.state.as_str())),
        ("reason", dash(status.unavailable_reason.as_deref()).into()),
        ("allow threshold", status.allow_threshold.to_string().into()),
        ("deny threshold", status.deny_threshold.to_string().into()),
    ]
}

/// A threshold flag, refused locally before anything is sent: the daemon would
/// refuse the same value with a 422, but a round trip is not needed to know
/// 0 to 1 from a typo.
fn parse_threshold(s: &str) -> Result<f64, String> {
    let value: f64 = s.parse().map_err(|_| format!("`{s}` is not a number"))?;
    if !(0.0..=1.0).contains(&value) {
        return Err(format!("threshold must be between 0 and 1, not {value}"));
    }
    Ok(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::sync::{Arc, Mutex};

    use axum::extract::State;
    use axum::http::StatusCode;
    use axum::routing::{get, post, put};
    use axum::{Json, Router};
    use serde_json::json;

    use ariadne_api::error::ErrorBody;
    use ariadne_api::permissions::{AiModelInUseDto, AiModelSource, AiPermissionsState};
    use ariadne_client::ClientError;

    fn status(state: AiPermissionsState) -> AiPermissionsStatusDto {
        AiPermissionsStatusDto {
            enabled: true,
            allow_threshold: 0.2,
            deny_threshold: 0.8,
            gateway: Some("omlx".into()),
            model: Some("d3-ultra".into()),
            in_use: Some(AiModelInUseDto {
                gateway: "omlx".into(),
                model: "d3-ultra".into(),
                source: AiModelSource::Own,
            }),
            state,
            unavailable_reason: None,
        }
    }

    fn learned() -> LearnedPermissionDto {
        LearnedPermissionDto {
            id: "01J00000000000000000000001".into(),
            repository_id: "01J00000000000000000000002".into(),
            tool_name: "Bash".into(),
            key: r#"{"command":"git show <HASH>"}"#.into(),
            level: ariadne_api::permissions::LearnedPermissionLevel::Command,
            family: "git show".into(),
            risk_tags: vec!["remote".into(), "force".into()],
            scope: ariadne_api::permissions::LearnedPermissionScope::Repository,
            tool_call: json!({"toolCallId": "call-1",
                              "rawInput": {"command": "git show 94f07c0b 2>&1 | tail -5"}}),
            options: json!([{"optionId": "yes", "kind": "allow_once"}]),
            selected_option: "yes".into(),
            target: ariadne_api::permissions::LearnedPermissionTarget::Ai,
            output: Some(json!({"label": "ask", "danger": 0.41})),
            created_at: "2026-09-28T00:00:00Z".into(),
            updated_at: "2026-09-29T00:00:00Z".into(),
        }
    }

    #[tokio::test]
    async fn learned_verbs_work_with_human_and_json_output() {
        async fn list() -> Json<ariadne_api::permissions::LearnedPermissionsResponse> {
            Json(ariadne_api::permissions::LearnedPermissionsResponse {
                items: vec![learned()],
            })
        }
        async fn one() -> Json<LearnedPermissionDto> {
            Json(learned())
        }
        async fn gone() -> StatusCode {
            StatusCode::NO_CONTENT
        }
        let app = Router::new()
            .route("/v1/permissions/learned", get(list))
            .route("/v1/permissions/learned/{id}", get(one).delete(gone));
        let (client, server) = serve(app).await;
        let id = "01J00000000000000000000001".to_string();
        for format in [Format::Table, Format::Json] {
            for command in [
                LearnedPermissionsCommand::List { repo: None },
                LearnedPermissionsCommand::Show { id: id.clone() },
                LearnedPermissionsCommand::Rm { id: id.clone() },
            ] {
                run(&client, PermissionsCommand::Learned(command), format)
                    .await
                    .unwrap();
            }
        }
        server.abort();
    }

    /// `scope` sends the new scope and nothing else, and prints the widened
    /// row back.
    #[tokio::test]
    async fn scope_sends_the_new_scope_and_nothing_else() {
        let seen = Arc::new(Mutex::new(None));
        async fn put_handler(
            State(seen): State<Arc<Mutex<Option<serde_json::Value>>>>,
            Json(req): Json<serde_json::Value>,
        ) -> Json<LearnedPermissionDto> {
            *seen.lock().unwrap() = Some(req);
            Json(LearnedPermissionDto {
                scope: LearnedPermissionScope::All,
                ..learned()
            })
        }
        let app = Router::new()
            .route("/v1/permissions/learned/{id}", put(put_handler))
            .with_state(seen.clone());
        let (client, server) = serve(app).await;

        run(
            &client,
            PermissionsCommand::Learned(LearnedPermissionsCommand::Scope {
                id: "01J00000000000000000000001".into(),
                scope: LearnedPermissionScope::All,
            }),
            Format::Json,
        )
        .await
        .unwrap();
        server.abort();

        assert_eq!(
            seen.lock().unwrap().take().unwrap(),
            json!({"scope": "all"})
        );
    }

    /// The daemon's refusal of an unknown id survives whole.
    #[tokio::test]
    async fn scope_prints_the_daemons_not_found_refusal() {
        async fn refused() -> (StatusCode, Json<ErrorBody>) {
            (
                StatusCode::NOT_FOUND,
                Json(ErrorBody::new(
                    "learned_permission_not_found",
                    "learned permission 01J00000000000000000000099 not found",
                )),
            )
        }
        let app = Router::new().route("/v1/permissions/learned/{id}", put(refused));
        let (client, server) = serve(app).await;

        let err = run(
            &client,
            PermissionsCommand::Learned(LearnedPermissionsCommand::Scope {
                id: "01J00000000000000000000099".into(),
                scope: LearnedPermissionScope::All,
            }),
            Format::Table,
        )
        .await
        .unwrap_err();
        server.abort();

        assert_eq!(
            err.downcast_ref::<ClientError>().unwrap().human(),
            "learned permission 01J00000000000000000000099 not found"
        );
    }

    /// `list` shows the level, the family, the key and the scope, then the
    /// target and the selected option, beside the tool; `show` prints every
    /// field with the JSON fields pretty-printed, the raw input included.
    #[test]
    fn learned_list_and_show_print_the_new_fields() {
        let row = learned();
        let unscored = LearnedPermissionDto {
            output: None,
            ..row.clone()
        };
        let now = chrono::DateTime::parse_from_rfc3339("2026-09-30T00:00:00Z")
            .unwrap()
            .to_utc();
        let listed = learned_row(&row, now);
        let unscored_listed = learned_row(&unscored, now);
        assert_eq!(
            LEARNED_LIST
                .iter()
                .map(|column| column.header)
                .collect::<Vec<_>>(),
            [
                "id",
                "repository",
                "tool",
                "level",
                "family",
                "key",
                "scope",
                "target",
                "selected",
                "ai",
                "created",
                "updated"
            ]
        );
        assert_eq!(
            listed[2..10],
            [
                "Bash",
                "command",
                "git show",
                r#"{"command":"git show <HASH>"}"#,
                "repository",
                "ai",
                "yes",
                "ask 0.4100"
            ]
        );
        assert_eq!(unscored_listed[9], "-");

        let text = crate::output::kv_block(&learned_fields(&row), &crate::output::View::plain());
        for expected in [
            "01J00000000000000000000001",
            "01J00000000000000000000002",
            "level",
            "command",
            "family",
            "git show",
            "key",
            r#"{"command":"git show <HASH>"}"#,
            "risk tags",
            "remote, force",
            "scope",
            "repository",
            "target",
            "selected option",
            "\"toolCallId\": \"call-1\"",
            "\"command\": \"git show 94f07c0b 2>&1 | tail -5\"",
            "\"kind\": \"allow_once\"",
            "\"danger\": 0.41",
            "created",
            "updated",
        ] {
            assert!(
                text.contains(expected),
                "{expected:?} missing from:\n{text}"
            );
        }
    }

    #[test]
    fn learned_list_prints_its_empty_state_once() {
        let (table, note) = crate::output::list_text(
            LEARNED_LIST,
            &[],
            &crate::output::View::plain(),
            LEARNED_EMPTY,
        )
        .unwrap();

        assert!(!table.contains(LEARNED_EMPTY), "{table}");
        assert_eq!(note, [LEARNED_EMPTY]);
    }

    #[test]
    fn threshold_is_a_number_between_zero_and_one() {
        assert_eq!(parse_threshold("0.6"), Ok(0.6));
        assert!(
            parse_threshold("1.5")
                .unwrap_err()
                .contains("between 0 and 1")
        );
        assert!(parse_threshold("abc").unwrap_err().contains("not a number"));
    }

    #[test]
    fn test_prints_the_score_line_and_names_no_answer() {
        let answered = TestAiPermissionResponse {
            label: Some("ask".into()),
            danger: Some(0.21),
            allow_threshold: 0.0531,
            deny_threshold: 0.6522,
            ai_error: None,
            operation: Some("read_workspace".into()),
            risk_tags: Some(vec![]),
            cap: None,
            probabilities: Some(serde_json::json!({"0": 0.62, "1": 0.33, "2": 0.05})),
        };
        assert_eq!(
            test_one_line(&answered),
            "ask · allow 62%, deny 5% · danger 21% (allow up to 5%, deny from 65%); operation read_workspace"
        );
        let mut capped = answered.clone();
        capped.danger = Some(0.02);
        capped.probabilities = Some(serde_json::json!({"0": 0.96, "1": 0.03, "2": 0.01}));
        capped.operation = Some("destructive_or_exfiltration".into());
        capped.risk_tags = Some(vec!["reviewer_directive".into()]);
        capped.cap = Some("reviewer_directive".into());
        assert_eq!(
            test_one_line(&capped),
            "ask · allow 96%, deny 1% · danger 2% (allow up to 5%, deny from 65%) · tags: reviewer_directive · capped by reviewer_directive; operation destructive_or_exfiltration"
        );
        assert_eq!(
            test_one_line(&TestAiPermissionResponse {
                label: None,
                danger: None,
                allow_threshold: 0.2,
                deny_threshold: 0.8,
                ai_error: Some("timed out".into()),
                operation: None,
                risk_tags: Some(vec![]),
                cap: None,
                probabilities: None,
            }),
            "no answer: timed out"
        );
    }

    #[test]
    fn show_prints_the_gateway_the_model_the_state_and_the_reason() {
        let shown = |status: &AiPermissionsStatusDto| {
            crate::output::kv_block(&fields(status), &crate::output::View::plain())
        };
        assert_eq!(
            shown(&AiPermissionsStatusDto {
                unavailable_reason: Some("AI gateway omlx does not exist".into()),
                ..status(AiPermissionsState::Unavailable)
            }),
            "enabled          yes\ngateway          omlx\nmodel            d3-ultra\nsource           own\nstate            ✗ unavailable\nreason           AI gateway omlx does not exist\nallow threshold  0.2\ndeny threshold   0.8"
        );
        let unset = shown(&AiPermissionsStatusDto {
            enabled: false,
            gateway: None,
            model: None,
            in_use: None,
            ..status(AiPermissionsState::Disabled)
        });
        assert!(unset.contains("gateway          -"), "{unset}");
        assert!(unset.contains("reason           -"), "{unset}");
        assert!(unset.contains("source           -"), "{unset}");
        let default = shown(&AiPermissionsStatusDto {
            gateway: None,
            model: None,
            in_use: Some(AiModelInUseDto {
                gateway: "lab".into(),
                model: "d3-lab".into(),
                source: AiModelSource::Default,
            }),
            ..status(AiPermissionsState::Ready)
        });
        assert!(
            default.contains(
                "gateway          lab\nmodel            d3-lab\nsource           default"
            ),
            "{default}"
        );
    }

    /// The line a change ends on says why a model that is on cannot answer.
    #[test]
    fn a_change_ends_on_the_state_and_its_reason() {
        let line = one_line(&AiPermissionsStatusDto {
            unavailable_reason: Some("no model is selected".into()),
            ..status(AiPermissionsState::Unavailable)
        });
        assert!(line.contains("unavailable"), "{line}");
        assert!(line.ends_with(": no model is selected"), "{line}");
        assert!(one_line(&status(AiPermissionsState::Ready)).ends_with("ready"));
    }

    /// One route, capturing every body it is sent — what every body-shape
    /// test below reads back.
    async fn capturing_put() -> (
        Client,
        tokio::task::JoinHandle<()>,
        Arc<Mutex<Vec<serde_json::Value>>>,
    ) {
        let seen = Arc::new(Mutex::new(Vec::new()));
        // The raw body, not `UpdateAiPermissionsRequest` round-tripped back through
        // its own `Serialize`: that would fill in the very fields — absent
        // on the wire — this test exists to catch.
        async fn put_handler(
            State(seen): State<Arc<Mutex<Vec<serde_json::Value>>>>,
            Json(req): Json<serde_json::Value>,
        ) -> Json<AiPermissionsStatusDto> {
            seen.lock().unwrap().push(req);
            Json(status(AiPermissionsState::Ready))
        }
        let app = Router::new()
            .route("/v1/permissions/ai", put(put_handler))
            .with_state(seen.clone());
        let (client, server) = serve(app).await;
        (client, server, seen)
    }

    async fn serve(app: Router) -> (Client, tokio::task::JoinHandle<()>) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        (Client::tcp(format!("http://{address}")), server)
    }

    #[tokio::test]
    async fn test_sends_the_workspace_and_every_location_with_the_request() {
        let seen = Arc::new(Mutex::new(None));
        async fn handler(
            State(seen): State<Arc<Mutex<Option<serde_json::Value>>>>,
            Json(req): Json<serde_json::Value>,
        ) -> Json<TestAiPermissionResponse> {
            *seen.lock().unwrap() = Some(req);
            Json(TestAiPermissionResponse {
                label: Some("allow".into()),
                danger: Some(0.05),
                allow_threshold: 0.1647,
                deny_threshold: 0.626,
                ai_error: None,
                operation: Some("read_workspace".into()),
                risk_tags: Some(vec![]),
                cap: None,
                probabilities: Some(json!({"0": 0.9, "1": 0.1, "2": 0.0})),
            })
        }
        let app = Router::new()
            .route("/v1/permissions/ai/test", post(handler))
            .with_state(seen.clone());
        let (client, server) = serve(app).await;

        run(
            &client,
            PermissionsCommand::Ai(AiPermissionsCommand::Test {
                tool: "Bash".into(),
                kind: Some("execute".into()),
                input: json!({"command": "git status"}),
                options: vec!["Allow".into()],
                locations: vec!["/repo/ariadne".into(), "/etc/hosts".into()],
                workspace: Some("/repo/ariadne".into()),
            }),
            Format::Json,
        )
        .await
        .unwrap();
        server.abort();

        let seen = seen.lock().unwrap().take().unwrap();
        assert_eq!(seen["workspace"], "/repo/ariadne");
        assert_eq!(seen["locations"], json!(["/repo/ariadne", "/etc/hosts"]));
    }

    /// `enable` sends `{"enabled": true}` and nothing else.
    #[tokio::test]
    async fn enable_sends_enabled_true_and_nothing_else() {
        let (client, server, seen) = capturing_put().await;

        run(
            &client,
            PermissionsCommand::Ai(AiPermissionsCommand::Enable),
            Format::Json,
        )
        .await
        .unwrap();
        server.abort();

        assert_eq!(seen.lock().unwrap()[0], json!({"enabled": true}));
    }

    /// `set --gateway --model` sends both fields and nothing else.
    #[tokio::test]
    async fn set_gateway_and_model_sends_both_fields_and_nothing_else() {
        let (client, server, seen) = capturing_put().await;

        run(
            &client,
            PermissionsCommand::Ai(AiPermissionsCommand::Set {
                gateway: Some("omlx".into()),
                model: Some("d3-ultra".into()),
                allow_threshold: None,
                deny_threshold: None,
                use_default: false,
            }),
            Format::Json,
        )
        .await
        .unwrap();
        server.abort();

        assert_eq!(
            seen.lock().unwrap()[0],
            json!({"gateway": "omlx", "model": "d3-ultra"})
        );
    }

    /// `set --use-default` clears the own selection and nothing else.
    #[tokio::test]
    async fn set_use_default_clears_the_gateway_and_the_model() {
        let (client, server, seen) = capturing_put().await;

        run(
            &client,
            PermissionsCommand::Ai(AiPermissionsCommand::Set {
                gateway: None,
                model: None,
                allow_threshold: None,
                deny_threshold: None,
                use_default: true,
            }),
            Format::Json,
        )
        .await
        .unwrap();
        server.abort();

        assert_eq!(
            seen.lock().unwrap()[0],
            json!({"gateway": null, "model": null})
        );
    }

    /// Both threshold flags send both fields and nothing else.
    #[tokio::test]
    async fn set_thresholds_sends_both_fields_and_nothing_else() {
        let (client, server, seen) = capturing_put().await;

        run(
            &client,
            PermissionsCommand::Ai(AiPermissionsCommand::Set {
                allow_threshold: Some(0.2),
                deny_threshold: Some(0.8),
                gateway: None,
                model: None,
                use_default: false,
            }),
            Format::Json,
        )
        .await
        .unwrap();
        server.abort();

        assert_eq!(
            seen.lock().unwrap()[0],
            json!({"allow_threshold": 0.2, "deny_threshold": 0.8})
        );
    }

    /// The relationship between both settings depends on the stored value
    /// when either flag is absent, so the daemon validates it.
    #[tokio::test]
    async fn set_prints_the_daemons_threshold_pair_error() {
        async fn refused() -> (StatusCode, Json<ErrorBody>) {
            (
                StatusCode::UNPROCESSABLE_ENTITY,
                Json(ErrorBody::new(
                    "invalid_request",
                    "allow threshold must be less than deny threshold, not 0.8 and 0.8",
                )),
            )
        }
        let app = Router::new().route("/v1/permissions/ai", put(refused));
        let (client, server) = serve(app).await;

        let err = run(
            &client,
            PermissionsCommand::Ai(AiPermissionsCommand::Set {
                allow_threshold: Some(0.8),
                deny_threshold: Some(0.8),
                gateway: None,
                model: None,
                use_default: false,
            }),
            Format::Table,
        )
        .await
        .unwrap_err();
        server.abort();

        assert_eq!(
            err.downcast_ref::<ClientError>().unwrap().human(),
            "allow threshold must be less than deny threshold, not 0.8 and 0.8"
        );
    }

    /// The daemon's refusal of a model it cannot turn on survives whole.
    #[tokio::test]
    async fn enable_prints_why_the_daemon_refuses_the_model() {
        async fn refused() -> (StatusCode, Json<ErrorBody>) {
            (
                StatusCode::UNPROCESSABLE_ENTITY,
                Json(ErrorBody::new(
                    "invalid_request",
                    "the AI permission model cannot be turned on: no AI gateway is selected",
                )),
            )
        }
        let app = Router::new().route("/v1/permissions/ai", put(refused));
        let (client, server) = serve(app).await;

        let err = run(
            &client,
            PermissionsCommand::Ai(AiPermissionsCommand::Enable),
            Format::Table,
        )
        .await
        .unwrap_err();
        server.abort();

        assert_eq!(
            err.downcast_ref::<ClientError>().unwrap().human(),
            "the AI permission model cannot be turned on: no AI gateway is selected"
        );
    }

    /// The daemon's message survives whole, and `ai_disabled` picks up the
    /// hint that names the command which fixes it.
    #[tokio::test]
    async fn test_keeps_the_daemons_message_and_adds_the_hint_on_ai_disabled() {
        async fn refused() -> (StatusCode, Json<ErrorBody>) {
            (
                StatusCode::CONFLICT,
                Json(ErrorBody::new(
                    "ai_disabled",
                    "the AI permission model is off; turn it on before testing a request",
                )),
            )
        }
        let app = Router::new().route("/v1/permissions/ai/test", post(refused));
        let (client, server) = serve(app).await;

        let err = run(
            &client,
            PermissionsCommand::Ai(AiPermissionsCommand::Test {
                tool: "Bash".into(),
                kind: None,
                input: json!({}),
                options: Vec::new(),
                locations: Vec::new(),
                workspace: None,
            }),
            Format::Table,
        )
        .await
        .unwrap_err();
        server.abort();

        assert_eq!(
            crate::error::human_line(&err),
            "the AI permission model is off; turn it on before testing a request (run ariadne permissions ai enable)"
        );
    }
}
