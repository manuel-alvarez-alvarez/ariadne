//! The rank that the default decision model gives each unranked model at a
//! refresh (models-effort-and-pins).

use std::collections::BTreeSet;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures_util::StreamExt as _;
use futures_util::future::{BoxFuture, FutureExt, join_all};
use futures_util::stream;
use serde_json::{Value, json};
use tokio::time::timeout;

use ariadne_api::models::{ModelDto, ModelRankingDto};
use ariadne_core::models::ModelRank;
use ariadne_store::StoredAiGateway;

use crate::bus::EventBus;
use crate::http::AppState;

const INSTRUCTIONS: &str = "Rank this model of a coding agent by how capable it is. Judge from its id, its agent and its description.";

/// The ranks the decision model can give, each with its meaning as its
/// criterion. `flagship` and `local` are the user's alone.
const CRITERIA: [ModelRank; 3] = [ModelRank::Fast, ModelRank::Balanced, ModelRank::Frontier];

/// How many questions wait at the gateway together. A gateway on one machine
/// answers them in turn, so more would only spend each other's time limit.
const TOGETHER: usize = 3;

/// The ranking of this daemon: one at a time, in the background.
#[derive(Clone, Default)]
pub struct ModelRanking(Arc<Mutex<Progress>>);

#[derive(Default)]
struct Progress {
    /// A task runs the ranking.
    active: bool,
    /// A refresh came while the ranking ran: its models are ranked next.
    again: bool,
    status: ModelRankingDto,
}

impl ModelRanking {
    /// How far the ranking is, or how the last one ended.
    pub(crate) fn status(&self) -> ModelRankingDto {
        self.0.lock().unwrap().status.clone()
    }

    /// Change the status, and publish it where it moved.
    fn update(&self, events: &EventBus, change: impl FnOnce(&mut ModelRankingDto)) {
        let mut progress = self.0.lock().unwrap();
        let before = progress.status.clone();
        change(&mut progress.status);
        if progress.status != before {
            events.model_ranking_updated(progress.status.clone());
        }
    }

    /// Whether the caller is the one to run the ranking. Where one runs
    /// already, it runs once more.
    fn claim(&self) -> bool {
        let mut progress = self.0.lock().unwrap();
        progress.again = progress.active;
        !std::mem::replace(&mut progress.active, true)
    }

    /// Whether the ranking is to run once more. If not, it is over.
    fn go_on(&self) -> bool {
        let mut progress = self.0.lock().unwrap();
        progress.active = std::mem::take(&mut progress.again);
        progress.active
    }
}

/// Start to give each model of this daemon and of each ready host that has no
/// rank one from the default decision model. It answers at once: the ranking
/// runs in the background until its last question ends or the daemon stops.
pub(crate) fn start(state: &AppState) {
    if !state.model_ranking.claim() {
        return;
    }
    let state = state.clone();
    tokio::spawn(async move {
        let ranking = async {
            loop {
                if let Err(error) = rank_unranked(&state).await {
                    tracing::warn!(error = %error, "ranking the unranked models failed");
                }
                state
                    .model_ranking
                    .update(&state.events, |status| status.running = false);
                if !state.model_ranking.go_on() {
                    break;
                }
            }
        };
        tokio::select! {
            () = state.closing.cancelled() => {}
            () = ranking => {}
        }
    });
}

/// One pass over the models with no rank. Each rank is stored and pushed as
/// its answer arrives. Nothing without a default decision model.
async fn rank_unranked(state: &AppState) -> anyhow::Result<()> {
    let models = match state.store.default_decision_model().await? {
        Some((gateway, model)) => {
            let gateway = state.store.get_ai_gateway(&gateway).await?;
            Some((gateway, model, unranked(state).await?))
        }
        None => None,
    };
    let total = models.as_ref().map_or(0, |(_, _, models)| models.len());
    state.model_ranking.update(&state.events, |status| {
        *status = ModelRankingDto {
            running: total > 0,
            total,
            ..ModelRankingDto::default()
        };
    });
    let Some((gateway, decision_model, models)) = models else {
        return Ok(());
    };
    stream::iter(&models)
        .for_each_concurrent(TOGETHER, |model| {
            let (gateway, decision_model) = (&gateway, &decision_model);
            async move {
                let ranked = rank(state, gateway, decision_model, model).await;
                state.model_ranking.update(&state.events, |status| {
                    if ranked {
                        status.ranked += 1;
                    } else {
                        status.failed.push(model.id.clone());
                    }
                });
            }
        })
        .await;
    Ok(())
}

/// Ask for the rank of one model, and store it. False leaves it unranked.
async fn rank(
    state: &AppState,
    gateway: &StoredAiGateway,
    decision_model: &str,
    model: &ModelDto,
) -> bool {
    let limit = state.hosts.timeouts().model_ranking_question;
    let Some((_, rank)) = ask(gateway, decision_model, model, limit).await else {
        return false;
    };
    match crate::http::add_model_rank(state, &model.id, rank).await {
        Ok(()) => true,
        Err(error) => {
            tracing::warn!(model = %model.id, error = %error, "storing the rank of a model failed");
            false
        }
    }
}

/// The models with no rank, each once. A rank here or on a host is a rank the
/// model has.
async fn unranked(state: &AppState) -> anyhow::Result<Vec<ModelDto>> {
    let listed = listed_models(state).await;
    let mut seen: BTreeSet<String> = state.store.model_ranks().await?.into_keys().collect();
    seen.extend(
        listed
            .iter()
            .filter(|entry| entry.rank.is_some())
            .map(|entry| entry.id.clone()),
    );
    Ok(listed
        .into_iter()
        .filter(|entry| seen.insert(entry.id.clone()))
        .collect())
}

/// The models of this daemon, then those of each ready host that answers in
/// time.
async fn listed_models(state: &AppState) -> Vec<ModelDto> {
    let limit = state.hosts.timeouts().model_ranking_hosts;
    let mut models = state.agent_registry.models().await;
    let hosts = state.hosts.list().into_iter().filter_map(|host| {
        if host.name == "local" {
            return None;
        }
        let endpoint = crate::hosts::ready_endpoint(&host)?;
        let client = state.hosts.client(&host.name, &endpoint);
        let read: BoxFuture<'_, Vec<ModelDto>> = async move {
            match timeout(limit, client.get_json("/v1/models")).await {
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
    limit: Duration,
) -> Option<(String, ModelRank)> {
    let body = question(decision_model, model);
    let answer = timeout(limit, crate::ai_gateways::systemone(gateway, &body)).await;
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
        .map(|rank| (rank.as_str().to_owned(), json!(rank.meaning())))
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
    CRITERIA.into_iter().find(|rank| rank.as_str() == choice)
}
