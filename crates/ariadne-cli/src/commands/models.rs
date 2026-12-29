//! `ariadne models ls` / `ariadne models show` — the catalogue every
//! `--model` is pinned from.

use anyhow::{Context, Result};
use clap::Subcommand;

use ariadne_api::models::{EffortDto, ModelDto, SetModelEnabledRequest};
use ariadne_client::Client;
use ariadne_core::models::ModelRank;

use super::parse_model;
use crate::cli::values::Spelling;
use crate::output::listing::{Listing, Note};
use crate::output::{
    Column, Format, Kv, UNCAPPED, col, empty_state, print, print_kv, status_line, view, yes_no,
};

/// Columns of `models ls`. The title is the whole id — `codex-acp:o3`, not
/// `o3` — because that is the string `--model` takes, and a column somebody
/// copies out of has to be copyable. `agent` repeats the half of it that
/// groups the table, which is what the eye scans by.
///
/// `efforts` is what a reader still needs to choose `--effort`, and the
/// description — the one line the agent gave about the model — is the first
/// to go on a narrow terminal: `--model` and `--effort` are the choice a
/// reader came to make, and are kept longest.
const LS: &[Column] = &[
    col("agent", UNCAPPED),
    col("title", UNCAPPED).title(),
    // Never dropped: a row a reader cannot pin is a row they have to be able
    // to tell apart, whatever the terminal is wide enough for.
    col("on", UNCAPPED),
    col("rank", UNCAPPED),
    col("efforts", 36).rank(1),
    col("description", 60).rank(0),
];

/// Where a continuation line of `models show` starts: [`print_kv`] pads its
/// keys to `description`, the longest one it prints.
const SHOW_KEY_WIDTH: usize = "description".len();

#[derive(Subcommand)]
pub(crate) enum ModelsCommand {
    /// List what every agent can be pinned to
    Ls {
        /// Only what one registry agent can be pinned to
        #[arg(long, add = clap_complete::engine::ArgValueCandidates::new(crate::complete::agent_ids))]
        agent: Option<String>,
    },
    /// Show what one model is and the efforts it takes
    Show {
        /// Model id, `<agent>:<model>` — the same spelling `--model` takes
        #[arg(value_parser = parse_model,
              add = clap_complete::engine::ArgValueCandidates::new(crate::complete::models))]
        model: String,
    },
    /// Let agents be staffed on a model again
    Enable {
        /// Model id, as `models ls` spells it
        #[arg(value_parser = parse_model,
              add = clap_complete::engine::ArgValueCandidates::new(crate::complete::models))]
        model: String,
    },
    /// Stop agents being staffed on a model
    ///
    /// It stays in the catalogue, off: the orchestrator is no longer offered
    /// it, but a user may still pin it manually. Work already staffed on it
    /// keeps running — a pin is what a task was created with, not a lookup.
    Disable {
        /// Model id, as `models ls` spells it
        #[arg(value_parser = parse_model,
              add = clap_complete::engine::ArgValueCandidates::new(crate::complete::models))]
        model: String,
    },
    /// Set or clear the user's rank of a model
    ///
    /// The rank is independent of discovery: it is what the orchestrator
    /// staffs the smallest of, not what a model can do. `fast` is quick and
    /// cheap, `balanced` is the everyday one, `frontier` is for hard work,
    /// and `flagship` is the vendor's most capable and most costly model, for
    /// the hardest work only. `local` runs on the user's own machine.
    #[command(group = clap::ArgGroup::new("rank-value").args(["rank", "clear"]).required(true))]
    Rank {
        /// Model id, as `models ls` spells it
        #[arg(value_parser = parse_model,
              add = clap_complete::engine::ArgValueCandidates::new(crate::complete::models))]
        model: String,
        /// The new rank: flagship, frontier, balanced, fast or local
        #[arg(value_parser = Spelling::<ModelRank>::new())]
        rank: Option<ModelRank>,
        /// Clear the rank, leaving the model unranked
        #[arg(long)]
        clear: bool,
    },
}

pub(crate) async fn run(client: &Client, cmd: ModelsCommand, format: Format) -> Result<()> {
    match cmd {
        ModelsCommand::Ls { agent } => ls(client, agent.as_deref()).await?.print(format),
        ModelsCommand::Show { model } => show(client, &model, format).await,
        ModelsCommand::Enable { model } => set_enabled(client, &model, true, format).await,
        ModelsCommand::Disable { model } => set_enabled(client, &model, false, format).await,
        ModelsCommand::Rank { model, rank, clear } => {
            set_rank(client, &model, if clear { None } else { rank }, format).await
        }
    }
}

/// Turn one model on or off. The daemon answers with the entry as it now
/// stands, which is what is printed: the same card `models show` prints, so
/// what changed is read where it is read every other time.
async fn set_enabled(client: &Client, model: &str, enabled: bool, format: Format) -> Result<()> {
    let body = SetModelEnabledRequest {
        id: model.to_string(),
        enabled,
    };
    let updated: ModelDto = client.put_json("/v1/models/enabled", &body).await?;
    print(format, &updated, || {
        outln!(
            "{}",
            status_line(
                view().color,
                view().quiet,
                "model",
                &updated.id,
                if updated.enabled {
                    "enabled"
                } else {
                    "disabled"
                },
            )
        )
    })?;
    Ok(())
}

/// Set or clear one entry's rank. The daemon answers with the entry as it now
/// stands, printed the same way `enable`/`disable` print theirs.
async fn set_rank(
    client: &Client,
    model: &str,
    rank: Option<ModelRank>,
    format: Format,
) -> Result<()> {
    let updated: ModelDto = client.set_model_rank(model, rank).await?;
    print(format, &updated, || {
        outln!(
            "{}",
            status_line(
                view().color,
                view().quiet,
                "model",
                &updated.id,
                &rank_word(updated.rank),
            )
        )
    })?;
    Ok(())
}

/// `models ls`, as one host answers it.
pub(crate) async fn ls(client: &Client, agent: Option<&str>) -> Result<Listing> {
    let models: Vec<ModelDto> = client.get_json("/v1/models").await?;
    // `GET /v1/models` takes no filter: the catalogue is the union, so an
    // agent narrows what it answered rather than what was asked for.
    let models = of_agent(models, agent);
    let marks_a_default = models.iter().any(|m| m.efforts.iter().any(|e| e.default));
    let listing = Listing::of(
        &models,
        LS,
        row,
        // An agent's half of the catalogue is whatever discovery found it
        // offering, which is nothing at all when it is not installed.
        match agent {
            Some(_) => empty_state("No models exist for that agent.", Some("ariadne doctor")),
            None => empty_state("No models are available.", Some("ariadne doctor")),
        },
    )?;
    // The star is only ever printed on a table a person is reading, and only
    // when it says something: `--format json`, `-q` and a catalogue with no
    // default at all all go without.
    Ok(match marks_a_default {
        true => listing.note(Note::Legend(
            "* the effort that agent runs the model at by default".into(),
        )),
        false => listing,
    })
}

async fn show(client: &Client, model: &str, format: Format) -> Result<()> {
    let models: Vec<ModelDto> = client.get_json("/v1/models").await?;
    let m = find(models, model)?;
    print(format, &m, || print_card(&m))?;
    Ok(())
}

/// A row of `models ls`, in the order [`LS`] declares its columns.
fn row(m: &ModelDto) -> Vec<String> {
    vec![
        m.agent_id.clone(),
        m.id.clone(),
        yes_no(m.enabled, "no"),
        rank_word(m.rank),
        effort_cell(&m.efforts),
        m.description.clone().unwrap_or_else(|| "-".into()),
    ]
}

/// The rank cell of `models ls`: the user's word for it, or `-` when the
/// model is unranked.
fn rank_word(rank: Option<ModelRank>) -> String {
    match rank {
        Some(rank) => rank.as_str().to_string(),
        None => "-".into(),
    }
}

/// The entry `models show` names, by exact id — the only match worth making:
/// a prefix would risk showing the wrong model for one typo, where `ariadne
/// models ls` is right there to copy the whole id from.
fn find(models: Vec<ModelDto>, id: &str) -> Result<ModelDto> {
    models
        .into_iter()
        .find(|m| m.id == id)
        .with_context(|| format!("no such model: {id} — see `ariadne models ls`"))
}

fn print_card(m: &ModelDto) {
    print_kv(&card_pairs(m));
}

/// The key/value pairs `models show` prints, in the order it prints them —
/// pulled out of [`print_card`] so the card's own content is testable
/// without printing anything.
fn card_pairs(m: &ModelDto) -> Vec<(&'static str, Kv)> {
    let indent = format!("\n{}", " ".repeat(SHOW_KEY_WIDTH + 2));
    vec![
        ("id", Kv::id(m.id.clone())),
        (
            "enabled",
            match m.enabled {
                true => "yes".to_string(),
                false => "no — nothing can be staffed on it".to_string(),
            }
            .into(),
        ),
        (
            "description",
            m.description.clone().unwrap_or_else(|| "-".into()).into(),
        ),
        ("efforts", efforts_block(&m.efforts, &indent).into()),
    ]
}

/// The catalogue narrowed to one registry agent, or all of it.
fn of_agent(models: Vec<ModelDto>, agent: Option<&str>) -> Vec<ModelDto> {
    models
        .into_iter()
        .filter(|m| agent.is_none_or(|id| m.agent_id == id))
        .collect()
}

/// The `efforts` cell of `models ls`: every effort this entry takes,
/// cheapest first, the default one starred — `low, medium*, high` — or `-`
/// for a model with no effort control at all.
fn effort_cell(efforts: &[EffortDto]) -> String {
    match efforts.is_empty() {
        true => "-".into(),
        false => efforts
            .iter()
            .map(|e| match e.default {
                true => format!("{}*", e.id),
                false => e.id.clone(),
            })
            .collect::<Vec<_>>()
            .join(", "),
    }
}

/// Every effort `models show` prints, cheapest first: its id, what it buys,
/// and `(default)` on the one the agent CLI runs the model at when none is
/// pinned.
fn efforts_block(efforts: &[EffortDto], indent: &str) -> String {
    match efforts.is_empty() {
        true => "-".into(),
        false => efforts
            .iter()
            .map(|e| {
                let description = e.description.as_deref().unwrap_or("-");
                match e.default {
                    true => format!("{} — {description} (default)", e.id),
                    false => format!("{} — {description}", e.id),
                }
            })
            .collect::<Vec<_>>()
            .join(indent),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::output::{View, render_table};

    fn model(id: &str, agent_id: &str) -> ModelDto {
        ModelDto {
            gateway: None,
            id: id.to_string(),
            agent_id: agent_id.to_string(),
            description: None,
            efforts: Vec::new(),
            enabled: true,
            rank: None,
        }
    }

    fn catalogue() -> Vec<ModelDto> {
        vec![
            model("claude-agent-acp:claude-fable-5", "claude-agent-acp"),
            model("claude-agent-acp:claude-opus-5", "claude-agent-acp"),
            model("codex-acp:gpt-5.6-luna", "codex-acp"),
        ]
    }

    fn ids(models: Vec<ModelDto>) -> Vec<String> {
        models.into_iter().map(|m| m.id).collect()
    }

    /// The whole catalogue by default, and one CLI's share of it when one is
    /// named.
    #[test]
    fn an_agent_narrows_the_catalogue_to_its_own() {
        assert_eq!(ids(of_agent(catalogue(), None)).len(), 3);
        assert_eq!(
            ids(of_agent(catalogue(), Some("claude-agent-acp"))),
            [
                "claude-agent-acp:claude-fable-5",
                "claude-agent-acp:claude-opus-5"
            ]
        );
        assert_eq!(
            ids(of_agent(catalogue(), Some("opencode-acp"))),
            [] as [String; 0]
        );
    }

    fn effort(id: &str, description: Option<&str>, default: bool) -> EffortDto {
        EffortDto {
            id: id.to_string(),
            description: description.map(str::to_string),
            default,
        }
    }

    /// The default effort is starred in the list it sits in, the rest are
    /// bare, and a model with no efforts at all is a dash.
    #[test]
    fn the_effort_cell_stars_the_default_and_dashes_when_there_is_none() {
        assert_eq!(
            effort_cell(&[
                effort("low", None, false),
                effort("medium", None, true),
                effort("high", None, false),
            ]),
            "low, medium*, high"
        );
        assert_eq!(effort_cell(&[]), "-");
    }

    /// `models show` lists every effort with what it buys and marks the
    /// default one, and a model with none is a dash.
    #[test]
    fn the_efforts_block_describes_each_one_and_marks_the_default() {
        assert_eq!(
            efforts_block(
                &[
                    effort("low", Some("lighter reasoning"), false),
                    effort("high", Some("greater depth"), true),
                ],
                " | ",
            ),
            "low — lighter reasoning | high — greater depth (default)"
        );
        assert_eq!(
            efforts_block(&[effort("low", None, false)], " | "),
            "low — -"
        );
        assert_eq!(efforts_block(&[], " | "), "-");
    }

    /// A model the agent described, with its default effort marked, and a
    /// bare one turned off — the shapes discovery serves.
    fn fixture() -> Vec<ModelDto> {
        vec![
            ModelDto {
                gateway: None,
                id: "codex-acp:gpt-5.6-luna".into(),
                agent_id: "codex-acp".into(),
                description: Some("balanced coding model".into()),
                efforts: vec![
                    EffortDto {
                        id: "low".into(),
                        description: Some("lighter reasoning".into()),
                        default: false,
                    },
                    EffortDto {
                        id: "medium".into(),
                        description: Some("balanced reasoning".into()),
                        default: true,
                    },
                ],
                enabled: true,
                rank: Some(ModelRank::Balanced),
            },
            // Turned off, which is the one thing a row says whatever the
            // terminal is wide enough for.
            ModelDto {
                gateway: None,
                enabled: false,
                ..model("opencode-acp:llama3", "opencode-acp")
            },
        ]
    }

    /// `models ls` carries what the agent said about a model — its efforts,
    /// the default one starred, and its description — its rank, and `-`
    /// where it said nothing or has none.
    #[test]
    fn a_row_stars_the_default_effort_and_dashes_what_is_unsaid() {
        assert_eq!(
            row(&fixture()[0]),
            [
                "codex-acp",
                "codex-acp:gpt-5.6-luna",
                "yes",
                "balanced",
                "low, medium*",
                "balanced coding model",
            ]
        );
        assert_eq!(
            row(&fixture()[1]),
            ["opencode-acp", "opencode-acp:llama3", "no", "-", "-", "-"]
        );
    }

    /// A model's rank prints as its word, and an unranked one as a dash.
    #[test]
    fn the_rank_word_names_the_rank_or_dashes_when_there_is_none() {
        assert_eq!(rank_word(Some(ModelRank::Frontier)), "frontier");
        assert_eq!(rank_word(Some(ModelRank::Local)), "local");
        assert_eq!(rank_word(None), "-");
    }

    /// The description is the first column dropped on a narrow terminal, and
    /// `--model`/`--effort`, the choice a reader came to make, are kept
    /// longest.
    #[test]
    fn the_description_drops_before_the_efforts_do() {
        let rows: Vec<Vec<String>> = fixture().iter().map(row).collect();
        let headers = |view: &View| -> Vec<String> {
            render_table(LS, &rows, view)
                .expect("renders")
                .lines()
                .next()
                .expect("a header line")
                .split_whitespace()
                .map(str::to_string)
                .collect()
        };
        assert_eq!(
            headers(&View::plain()),
            ["AGENT", "TITLE", "ON", "RANK", "EFFORTS", "DESCRIPTION"]
        );
        let narrow = headers(&View::at(40));
        assert!(!narrow.contains(&"DESCRIPTION".to_string()), "{narrow:?}");
        assert!(
            narrow.contains(&"AGENT".to_string()) && narrow.contains(&"TITLE".to_string()),
            "agent and title never drop: {narrow:?}"
        );
        assert!(
            narrow.contains(&"ON".to_string()),
            "nor does whether a row can be pinned at all: {narrow:?}"
        );
    }

    /// `models show` finds the entry whose id matches exactly, and refuses
    /// one that names no entry at all — pointing at `models ls` rather than
    /// guessing at a prefix.
    #[test]
    fn show_finds_the_exact_id_or_refuses_by_name() {
        let found = find(fixture(), "codex-acp:gpt-5.6-luna").expect("found");
        assert_eq!(found.id, "codex-acp:gpt-5.6-luna");

        let err = find(fixture(), "codex-acp:nope").expect_err("not in the catalogue");
        let err = err.to_string();
        assert!(err.contains("codex-acp:nope"), "{err}");
        assert!(err.contains("models ls"), "{err}");
    }

    /// The card carries every field the acceptance criteria name, in order:
    /// id, whether an agent can be staffed on it, description, then every
    /// effort with what it buys and the default one marked.
    #[test]
    fn the_card_carries_every_field_and_marks_the_default_effort() {
        let indent = format!("\n{}", " ".repeat(SHOW_KEY_WIDTH + 2));
        let pairs = card_pairs(&fixture()[0]);
        assert!(pairs.iter().all(|(key, _)| !key.contains('_')), "{pairs:?}");
        assert_eq!(
            pairs,
            vec![
                ("id", Kv::id("codex-acp:gpt-5.6-luna")),
                ("enabled", "yes".into()),
                ("description", "balanced coding model".into()),
                (
                    "efforts",
                    format!("low — lighter reasoning{indent}medium — balanced reasoning (default)")
                        .into(),
                ),
            ]
        );
    }

    /// An entry the agent said nothing about shows a dash for the
    /// description and the efforts, the way `models ls` shows the same entry.
    #[test]
    fn the_card_dashes_what_nothing_knows() {
        let bare = ModelDto {
            enabled: false,
            ..model("opencode-acp:llama3", "opencode-acp")
        };
        assert_eq!(
            card_pairs(&bare),
            vec![
                ("id", Kv::id("opencode-acp:llama3")),
                ("enabled", "no — nothing can be staffed on it".into()),
                ("description", "-".into()),
                ("efforts", "-".into()),
            ]
        );
    }

    /// `--format json` is the daemon's own payload and never touches the
    /// card; `--format table` (the default) renders it and nothing else.
    #[test]
    fn show_renders_the_card_for_table_and_skips_it_for_json() {
        let m = fixture()[0].clone();
        let mut card_calls = 0;
        print(Format::Json, &m, || card_calls += 1).expect("json");
        assert_eq!(card_calls, 0, "json prints the payload, not the card");
        print(Format::Table, &m, || card_calls += 1).expect("table");
        assert_eq!(card_calls, 1, "table renders the card exactly once");
    }

    /// `models rank <id> <rank>` puts the id and the rank, whole, to the
    /// daemon's own endpoint.
    #[tokio::test]
    async fn rank_puts_the_id_and_the_rank_to_the_daemon() {
        use std::sync::{Arc, Mutex};

        async fn handler(
            axum::extract::State(captured): axum::extract::State<
                Arc<Mutex<Option<serde_json::Value>>>,
            >,
            axum::Json(body): axum::Json<serde_json::Value>,
        ) -> axum::Json<ModelDto> {
            *captured.lock().unwrap() = Some(body);
            axum::Json(ModelDto {
                rank: Some(ModelRank::Fast),
                ..model("codex-acp:o3", "codex-acp")
            })
        }

        let captured = Arc::new(Mutex::new(None));
        let app = axum::Router::new()
            .route("/v1/models/rank", axum::routing::put(handler))
            .with_state(captured.clone());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

        set_rank(
            &Client::tcp(format!("http://{address}")),
            "codex-acp:o3",
            Some(ModelRank::Fast),
            Format::Json,
        )
        .await
        .unwrap();
        server.abort();

        assert_eq!(
            captured.lock().unwrap().take(),
            Some(serde_json::json!({"id": "codex-acp:o3", "rank": "fast"}))
        );
    }

    /// `--clear` puts the id with a `null` rank, which is what clears it.
    #[tokio::test]
    async fn rank_clear_puts_a_null_rank_to_the_daemon() {
        use std::sync::{Arc, Mutex};

        async fn handler(
            axum::extract::State(captured): axum::extract::State<
                Arc<Mutex<Option<serde_json::Value>>>,
            >,
            axum::Json(body): axum::Json<serde_json::Value>,
        ) -> axum::Json<ModelDto> {
            *captured.lock().unwrap() = Some(body);
            axum::Json(model("codex-acp:o3", "codex-acp"))
        }

        let captured = Arc::new(Mutex::new(None));
        let app = axum::Router::new()
            .route("/v1/models/rank", axum::routing::put(handler))
            .with_state(captured.clone());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

        // `--clear` is read as `rank: None` before `set_rank` is ever called
        // (see `ModelsCommand::Rank`'s handling in `run`), so this is what it
        // sends.
        set_rank(
            &Client::tcp(format!("http://{address}")),
            "codex-acp:o3",
            None,
            Format::Json,
        )
        .await
        .unwrap();
        server.abort();

        assert_eq!(
            captured.lock().unwrap().take(),
            Some(serde_json::json!({"id": "codex-acp:o3", "rank": null}))
        );
    }

    /// `models rank` keeps the daemon's own refusal of a model id it does not
    /// know, the way `agent refresh` keeps a refusal of its own.
    #[tokio::test]
    async fn rank_keeps_the_daemons_refusal_of_an_unknown_model() {
        async fn handler() -> (
            axum::http::StatusCode,
            axum::Json<ariadne_api::error::ErrorBody>,
        ) {
            (
                axum::http::StatusCode::NOT_FOUND,
                axum::Json(ariadne_api::error::ErrorBody::new(
                    "not_found",
                    "no model `codex-acp:nope` in the catalog",
                )),
            )
        }

        let app = axum::Router::new().route("/v1/models/rank", axum::routing::put(handler));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

        let error = set_rank(
            &Client::tcp(format!("http://{address}")),
            "codex-acp:nope",
            Some(ModelRank::Fast),
            Format::Table,
        )
        .await
        .unwrap_err();
        server.abort();

        assert_eq!(
            error
                .downcast_ref::<ariadne_client::ClientError>()
                .unwrap()
                .human(),
            "no model `codex-acp:nope` in the catalog"
        );
    }
}
