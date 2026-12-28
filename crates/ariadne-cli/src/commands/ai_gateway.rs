//! `ariadne ai-gateway ...` (042).
use anyhow::Result;
use ariadne_api::ai_gateways::{
    AiGatewayDto, AiGatewayModelsResponse, CreateAiGatewayRequest, UpdateAiGatewayRequest,
};
use ariadne_client::Client;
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
    /// List the models a gateway has now, and mark the decision models
    Models {
        /// The gateway to read
        #[arg(add = clap_complete::engine::ArgValueCandidates::new(crate::complete::ai_gateway_names))]
        name: String,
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
];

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
        AiGatewayCommand::Models { name } => {
            let models: AiGatewayModelsResponse =
                client.get_json(&format!("{}/models", path(&name))).await?;
            print_list(
                format,
                &models.items,
                MODELS,
                |model| {
                    vec![
                        model.id.clone(),
                        model.model_type.clone().unwrap_or_else(|| NONE.into()),
                        if model.decision { "✓" } else { NONE }.into(),
                    ]
                },
                "The gateway lists no models.",
            )?;
        }
    }
    Ok(())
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
