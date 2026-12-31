//! `ariadne ai-gateway ...` (ai-gateways).
use anyhow::Result;
use ariadne_api::ai_gateways::{
    AiGatewayDto, AiGatewayModelDto, AiGatewayModelsResponse, CreateAiGatewayRequest,
    DecisionModelDto, SetCodingModelsRequest, UpdateAiGatewayRequest,
};
use ariadne_client::{Client, ClientError};
use clap::Subcommand;

use super::path_segment;
use crate::error::Failure;
use crate::output::listing::Listing;
use crate::output::{Column, Format, UNCAPPED, col, print_json, print_list};

#[derive(Subcommand)]
pub(crate) enum AiGatewayCommand {
    /// List each gateway, its base URL and whether it has a key
    Ls,
    /// Add a gateway and show its row
    Add {
        /// The gateway name: letters, digits, `-` and `_`
        name: String,
        /// The address of the API, for example `http://127.0.0.1:8000/v1`
        #[arg(long)]
        base_url: String,
        /// The key the daemon sends as a bearer token
        #[arg(long)]
        api_key: Option<String>,
    },
    /// Change a gateway and show its row
    ///
    /// Only the flags you give change. Give at least one.
    Edit {
        /// The gateway to change
        #[arg(add = clap_complete::engine::ArgValueCandidates::new(crate::complete::ai_gateway_names))]
        name: String,
        /// The new address of the API
        #[arg(long)]
        base_url: Option<String>,
        /// The new key
        #[arg(long, conflicts_with = "clear_api_key")]
        api_key: Option<String>,
        /// Remove the key
        #[arg(long)]
        clear_api_key: bool,
    },
    /// Remove a gateway and print its name
    Rm {
        /// The gateway to remove
        #[arg(add = clap_complete::engine::ArgValueCandidates::new(crate::complete::ai_gateway_names))]
        name: String,
    },
    /// Show, set or clear the default decision model
    Default {
        /// The gateway that lists the decision model
        #[arg(requires = "model", add = clap_complete::engine::ArgValueCandidates::new(crate::complete::ai_gateway_names))]
        gateway: Option<String>,
        /// The decision model ID
        #[arg(requires = "gateway")]
        model: Option<String>,
        /// Clear the default
        #[arg(long, conflicts_with_all = ["gateway", "model"])]
        clear: bool,
    },
    /// Show, add or remove the models that coding agents run on
    ///
    /// Claude Code (`claude-acp`) runs a session on each one. Pin it as
    /// `claude-acp:<gateway>/<model>`.
    Coding {
        #[command(subcommand)]
        command: CodingCommand,
    },
    /// List the models a gateway has now, and mark the decision models and default
    Models {
        /// The gateway to read
        #[arg(add = clap_complete::engine::ArgValueCandidates::new(crate::complete::ai_gateway_names))]
        name: String,
    },
}

#[derive(Subcommand)]
pub(crate) enum CodingCommand {
    /// List the coding models of a gateway
    Ls {
        /// The gateway to read
        #[arg(add = clap_complete::engine::ArgValueCandidates::new(crate::complete::ai_gateway_names))]
        name: String,
    },
    /// Add coding models to a gateway and show its coding models
    ///
    /// The gateway must list each one as a chat model.
    Add {
        /// The gateway to change
        #[arg(add = clap_complete::engine::ArgValueCandidates::new(crate::complete::ai_gateway_names))]
        name: String,
        /// The model IDs, as `ariadne ai-gateway models` prints them
        #[arg(required = true)]
        models: Vec<String>,
    },
    /// Remove coding models from a gateway and show its coding models
    Rm {
        /// The gateway to change
        #[arg(add = clap_complete::engine::ArgValueCandidates::new(crate::complete::ai_gateway_names))]
        name: String,
        /// The model IDs to remove
        #[arg(required = true)]
        models: Vec<String>,
    },
}

/// What a cell with nothing to say shows.
const NONE: &str = "—";

const LS: &[Column] = &[
    col("name", UNCAPPED).title(),
    col("base_url", UNCAPPED),
    col("api_key", UNCAPPED),
];

const MODELS: &[Column] = &[
    col("id", UNCAPPED).title(),
    col("type", UNCAPPED),
    col("decision", UNCAPPED),
    col("default", UNCAPPED),
];

const CODING: &[Column] = &[col("id", UNCAPPED).title()];

const DEFAULT_MODEL: &str = "/v1/decision-model";

#[derive(serde::Serialize)]
struct ListedModel {
    #[serde(flatten)]
    model: AiGatewayModelDto,
    default: bool,
}

pub(crate) async fn run(client: &Client, cmd: AiGatewayCommand, format: Format) -> Result<()> {
    match cmd {
        AiGatewayCommand::Ls => ls(client).await?.print(format)?,
        AiGatewayCommand::Add {
            name,
            base_url,
            api_key,
        } => {
            let gateway: AiGatewayDto = client
                .post_json(
                    "/v1/ai-gateways",
                    &CreateAiGatewayRequest {
                        name,
                        base_url,
                        api_key,
                    },
                )
                .await?;
            print_gateway(gateway, format)?;
        }
        AiGatewayCommand::Edit {
            name,
            base_url,
            api_key,
            clear_api_key,
        } => {
            if base_url.is_none() && api_key.is_none() && !clear_api_key {
                return Err(Failure::usage(
                    "nothing to change: give --base-url, --api-key or --clear-api-key",
                )
                .err());
            }
            // The route writes the whole row and adds an absent one, so this
            // read gives the URL that stays and refuses an unknown name.
            let current: AiGatewayDto = client.get_json(&path(&name)).await?;
            let request = UpdateAiGatewayRequest {
                base_url: base_url.unwrap_or(current.base_url),
                api_key: if clear_api_key {
                    Some(String::new())
                } else {
                    api_key
                },
            };
            let gateway: AiGatewayDto = client.put_json(&path(&name), &request).await?;
            print_gateway(gateway, format)?;
        }
        AiGatewayCommand::Rm { name } => {
            client
                .send_no_content::<()>(http::Method::DELETE, &path(&name), None)
                .await?;
            if format == Format::Json {
                print_json(&serde_json::json!({ "name": name }))?;
            } else {
                outln!("{name}");
            }
        }
        AiGatewayCommand::Default {
            gateway,
            model,
            clear,
        } => {
            let selection: DecisionModelDto = if clear || gateway.is_some() {
                client
                    .put_json(DEFAULT_MODEL, &DecisionModelDto { gateway, model })
                    .await?
            } else {
                client.get_json(DEFAULT_MODEL).await?
            };
            if format == Format::Json {
                print_json(&selection)?;
            } else if let (Some(gateway), Some(model)) = (selection.gateway, selection.model) {
                outln!("{gateway} {model}");
            } else {
                outln!("No default decision model.");
            }
        }
        AiGatewayCommand::Coding { command } => coding(client, command, format).await?,
        AiGatewayCommand::Models { name } => {
            let models: AiGatewayModelsResponse =
                client.get_json(&format!("{}/models", path(&name))).await?;
            let selection: DecisionModelDto = match client.get_json(DEFAULT_MODEL).await {
                Ok(selection) => selection,
                Err(ClientError::Api {
                    status: http::StatusCode::NOT_FOUND,
                    ..
                }) => DecisionModelDto::default(),
                Err(error) => return Err(error.into()),
            };
            let selected = selection
                .model
                .filter(|_| selection.gateway.as_deref() == Some(&name));
            let models: Vec<_> = models
                .items
                .into_iter()
                .map(|model| ListedModel {
                    default: selected.as_ref() == Some(&model.id),
                    model,
                })
                .collect();
            print_list(
                format,
                &models,
                MODELS,
                |row| {
                    let model = &row.model;
                    vec![
                        model.id.clone(),
                        model.model_type.clone().unwrap_or_else(|| NONE.into()),
                        if model.decision { "✓" } else { NONE }.into(),
                        if row.default { "✓" } else { NONE }.into(),
                    ]
                },
                "The gateway lists no models.",
            )?;
        }
    }
    Ok(())
}

/// Show the coding models of a gateway, after the change that `command` asks.
async fn coding(client: &Client, command: CodingCommand, format: Format) -> Result<()> {
    let (CodingCommand::Ls { name }
    | CodingCommand::Add { name, .. }
    | CodingCommand::Rm { name, .. }) = &command;
    let mut gateway: AiGatewayDto = client.get_json(&path(name)).await?;
    // The route writes the whole list, so a change starts from the stored one.
    let models = match &command {
        CodingCommand::Ls { .. } => None,
        CodingCommand::Add { models, .. } => {
            Some([gateway.coding_models.as_slice(), models].concat())
        }
        CodingCommand::Rm { models, .. } => {
            if let Some(absent) = models.iter().find(|id| !gateway.coding_models.contains(id)) {
                anyhow::bail!("{absent} is not a coding model of AI gateway {name}");
            }
            let mut kept = gateway.coding_models.clone();
            kept.retain(|id| !models.contains(id));
            Some(kept)
        }
    };
    if let Some(models) = models {
        let request = SetCodingModelsRequest {
            models,
            synced: false,
        };
        gateway = client
            .put_json(&format!("{}/coding-models", path(name)), &request)
            .await?;
    }
    if format == Format::Json {
        return print_json(&gateway.coding_models);
    }
    print_list(
        format,
        &gateway.coding_models,
        CODING,
        |id| vec![id.clone()],
        "The gateway has no coding models.",
    )
}

/// `ai-gateway ls`, as one host answers it.
pub(crate) async fn ls(client: &Client) -> Result<Listing> {
    let gateways: Vec<AiGatewayDto> = client.get_json("/v1/ai-gateways").await?;
    Listing::of(&gateways, LS, row, "No AI gateways.")
}

fn row(gateway: &AiGatewayDto) -> Vec<String> {
    vec![
        gateway.name.clone(),
        gateway.base_url.clone(),
        if gateway.api_key_set { "set" } else { NONE }.into(),
    ]
}

/// One gateway: its `ls` row, or its DTO as JSON.
fn print_gateway(gateway: AiGatewayDto, format: Format) -> Result<()> {
    if format == Format::Json {
        print_json(&gateway)
    } else {
        print_list(format, &[gateway], LS, row, "")
    }
}

fn path(name: &str) -> String {
    format!("/v1/ai-gateways/{}", path_segment(name))
}
