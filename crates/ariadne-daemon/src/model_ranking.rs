//! The rank that the default decision model gives each unranked model at a
//! refresh (011).

use std::collections::BTreeSet;
use std::time::Duration;

use anyhow::Context as _;
use futures_util::future::{BoxFuture, FutureExt, join_all};
use serde_json::{Value, json};
use tokio::time::{Instant, timeout_at};

use ariadne_api::models::ModelDto;
use ariadne_core::models::ModelRank;
use ariadne_store::StoredAiGateway;

use crate::http::AppState;

const INSTRUCTIONS: &str = "Rank this model of a coding agent by how capable it is. Judge from its id, its agent and its description.";

/// The ranks the decision model can give, each with its criterion. `local`
/// is the user's alone.
const CRITERIA: [(ModelRank, &str); 3] = [
    (
        ModelRank::Fast,
        "A small or cheap model, for simple and well-defined work.",
    ),
    (
        ModelRank::Balanced,
        "A mid-sized model, for everyday coding work.",
    ),
    (
        ModelRank::Frontier,
        "The most capable model class, for the hardest work.",
    ),
];

/// Give each model of this daemon and of each ready host that has no rank
/// one from the default decision model. Nothing without such a model. The
/// whole ranking, the write of the ranks included, ends at one time limit.
pub(crate) async fn rank_unranked(state: &AppState) -> anyhow::Result<()> {
    let limit = state.hosts.timeouts().model_ranking;
    let start = Instant::now();
    timeout_at(start + limit, async {
        // The last tenth is for the write of the answers there are by then.
        let ranks = ranks(state, start, limit * 9 / 10).await?;
        crate::http::add_model_ranks(state, ranks).await
    })
    .await
    .context("the ranking passed its time limit")?
}

/// The ranks that the decision model gives by `start + limit`.
async fn ranks(
    state: &AppState,
    start: Instant,
    limit: Duration,
) -> anyhow::Result<Vec<(String, ModelRank)>> {
    let deadline = start + limit;
    let Some((gateway, model)) = state.store.default_decision_model().await? else {
        return Ok(Vec::new());
    };
    let gateway = state.store.get_ai_gateway(&gateway).await?;
    // A host that does not answer leaves half the time for the questions.
    let listed = listed_models(state, start + limit / 2).await;

    // A rank here or on a host is a rank the model has.
    let mut seen: BTreeSet<String> = state.store.model_ranks().await?.into_keys().collect();
    seen.extend(
        listed
            .iter()
            .filter(|entry| entry.rank.is_some())
            .map(|entry| entry.id.clone()),
    );
    let questions = listed
        .iter()
        .filter(|entry| seen.insert(entry.id.clone()))
        .map(|entry| ask(&gateway, &model, entry, deadline));
    Ok(join_all(questions).await.into_iter().flatten().collect())
}

/// The models of this daemon, then those of each ready host that answers by
/// `deadline`.
async fn listed_models(state: &AppState, deadline: Instant) -> Vec<ModelDto> {
    let mut models = state.agent_registry.models().await;
    let hosts = state.hosts.list().into_iter().filter_map(|host| {
        if host.name == "local" {
            return None;
        }
        let endpoint = crate::hosts::ready_endpoint(&host)?;
        let client = state.hosts.client(&host.name, &endpoint);
        let read: BoxFuture<'_, Vec<ModelDto>> = async move {
            match timeout_at(deadline, client.get_json("/v1/models")).await {
                Ok(Ok(models)) => models,
                _ => {
                    tracing::warn!(host = %host.name, "no models to rank from the host");
                    Vec::new()
                }
            }
        }
        .boxed();
        Some(read)
    });
    models.extend(join_all(hosts).await.into_iter().flatten());
    models
}

/// The rank of one model. `None` leaves it unranked: a failed call, an
/// answer that is not one of the three ranks, or the time limit.
async fn ask(
    gateway: &StoredAiGateway,
    decision_model: &str,
    model: &ModelDto,
    deadline: Instant,
) -> Option<(String, ModelRank)> {
    let body = question(decision_model, model);
    let answer = timeout_at(deadline, crate::ai_gateways::systemone(gateway, &body)).await;
    match answer {
        Ok(Ok(answer)) => match rank_of(&answer) {
            Some(rank) => return Some((model.id.clone(), rank)),
            None => tracing::warn!(model = %model.id, "the decision model gave an invalid answer"),
        },
        Ok(Err(error)) => {
            tracing::warn!(model = %model.id, error = %error, "ranking a model failed");
        }
        Err(_) => tracing::warn!(model = %model.id, "the decision model gave no rank in time"),
    }
    None
}

fn question(decision_model: &str, model: &ModelDto) -> Value {
    let criteria: serde_json::Map<String, Value> = CRITERIA
        .iter()
        .map(|(rank, criterion)| (rank.as_str().to_owned(), json!(criterion)))
        .collect();
    json!({
        "model": decision_model,
        "state": {
            "model_id": model.id,
            "agent": model.agent_id,
            "description": model.description,
        },
        "questions": {
            "rank": {
                "type": "choice",
                "instructions": INSTRUCTIONS,
                "criteria": criteria,
            }
        }
    })
}

fn rank_of(answer: &Value) -> Option<ModelRank> {
    let choice = answer.pointer("/answers/rank/choice")?.as_str()?;
    CRITERIA
        .iter()
        .map(|(rank, _)| *rank)
        .find(|rank| rank.as_str() == choice)
}
